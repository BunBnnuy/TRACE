// Ejecutado SOLO dentro de un contenedor desechable --network none, no root,
// sin secretos, sin sockets ni perfiles reales. Valida el binario Linux
// OpenCode 2.6.7 real contra el proveedor simulado local de la POC.
import fs from "node:fs";
import os from "node:os";
import path from "node:path";
import crypto from "node:crypto";
import { spawn } from "node:child_process";
import { createMockProvider } from "./mock-provider.mjs";
import { buildIsolatedEnvSpec, createFixedConfig, httpJson } from "./poc-client.mjs";
import { sha256Hex } from "./png-utils.mjs";
import { evaluateStaticIsolationPreflight, readLinuxNetworkRoutes } from "./real-isolation.mjs";

const fixturePath = process.env.TRACE_POC_FIXTURE ?? "/poc/fixture.json";
const resultPath = process.env.TRACE_POC_RESULT ?? "/out/result.json";
const binaryPath = process.env.TRACE_POC_BINARY ?? "/opt/opencode/opencode";
const password = crypto.randomBytes(24).toString("base64url");
const SENTINEL_TEXT = "TRACE_POC_PROJECT_SENTINEL_MUST_NOT_LOAD";
const OVERSIZE_BYTES = Buffer.alloc(20 * 1024 * 1024 + 1, 0x41);

const result = {
  ok: false,
  stage: "init",
  environment: {
    networkMode: "container --network none (host driver)",
    user: typeof process.getuid === "function" ? process.getuid() : null,
    realOpencodeVersionExpected: "opencode v2.6.7",
    mockProvider: true,
    realProvider: false,
  },
  checks: {},
  errors: [],
};

let provider;
let child;
let tempRoot;
let serverURL;
let outputLines = [];
let errorLines = [];

function fail(code, detail = "") {
  throw new Error(detail ? `${code}:${detail}` : code);
}

function summarizeShape(value, depth = 0) {
  if (depth > 3) return typeof value;
  if (Array.isArray(value)) {
    return { type: "array", length: value.length, first: value.length ? summarizeShape(value[0], depth + 1) : null };
  }
  if (value && typeof value === "object") {
    return { type: "object", keys: Object.keys(value).slice(0, 30) };
  }
  return typeof value;
}

function collectText(value, pieces) {
  if (!value || typeof value !== "object") return;
  if (Array.isArray(value)) {
    for (const entry of value) collectText(entry, pieces);
    return;
  }
  if (value.type === "text" && typeof value.text === "string") {
    pieces.push(value.text);
    return;
  }
  for (const key of ["content", "parts"]) {
    if (value[key] !== undefined) collectText(value[key], pieces);
  }
}

function extractAssistantText(messagesBody) {
  const items = Array.isArray(messagesBody?.data) ? messagesBody.data : [];
  const pieces = [];
  const contentTypes = [];
  const agents = [];
  const models = [];
  let assistantCount = 0;
  for (const item of items) {
    if (item?.type !== "assistant" && item?.role !== "assistant") continue;
    assistantCount += 1;
    if (typeof item.agent === "string") agents.push(item.agent);
    if (item.model && typeof item.model === "object") {
      models.push({ providerID: item.model.providerID ?? null, id: item.model.id ?? null });
    }
    for (const part of item.content ?? []) contentTypes.push(part?.type ?? "unknown");
    collectText(item, pieces);
  }
  return { text: pieces.join(""), contentTypes, assistantCount, agents, models };
}

function waitForServerUrl(proc, timeoutMs = 20000) {
  return new Promise((resolve, reject) => {
    let settled = false;
    const timer = setTimeout(() => {
      if (!settled) {
        settled = true;
        reject(new Error(`real_opencode_start_timeout_lines=${outputLines.length}`));
      }
    }, timeoutMs);
    const onData = (chunk) => {
      const text = chunk.toString("utf8");
      outputLines.push(...text.split(/\r?\n/).filter(Boolean));
      if (outputLines.length > 200) outputLines = outputLines.slice(-200);
      for (const line of outputLines) {
        const match = line.match(/http:\/\/127\.0\.0\.1:\d+/);
        if (match && !settled) {
          settled = true;
          clearTimeout(timer);
          resolve(match[0]);
        }
      }
    };
    proc.stdout.on("data", onData);
    proc.stderr.on("data", (chunk) => {
      const text = chunk.toString("utf8");
      errorLines.push(...text.split(/\r?\n/).filter(Boolean));
      if (errorLines.length > 100) errorLines = errorLines.slice(-100);
    });
    proc.once("exit", (code, signal) => {
      if (!settled) {
        settled = true;
        clearTimeout(timer);
        reject(new Error(`real_opencode_exited code=${code} signal=${signal}`));
      }
    });
  });
}

function assertNoTools(providerRequests) {
  for (const request of providerRequests) {
    if (request.tools !== null && (!Array.isArray(request.tools) || request.tools.length !== 0)) {
      fail("provider_tools_not_empty");
    }
    if (request.toolChoice !== null && request.toolChoice !== undefined) {
      fail("provider_tool_choice_present");
    }
  }
}

async function run() {
  const fixture = JSON.parse(fs.readFileSync(fixturePath, "utf8"));
  fixture.pocSentinelText = SENTINEL_TEXT;

  result.stage = "container-preflight";
  const interfaceNames = Object.keys(os.networkInterfaces());
  const routes = readLinuxNetworkRoutes(fs);
  const preflight = evaluateStaticIsolationPreflight({
    env: { TRACE_OPENCODE_REAL_OPT_IN: "1", TRACE_OPENCODE_ISOLATED_ENV: "1" },
    platform: process.platform,
    uid: typeof process.getuid === "function" ? process.getuid() : null,
    interfaces: os.networkInterfaces(),
    routes,
  });
  result.checks.preflight = {
    allowed: preflight.allowed,
    code: preflight.code,
    platform: process.platform,
    uid: typeof process.getuid === "function" ? process.getuid() : null,
    interfaces: interfaceNames,
    routeCount: Array.isArray(routes) ? routes.length : null,
  };
  if (!preflight.allowed) fail("container_preflight_failed", preflight.code);

  result.stage = "temp-profile";
  tempRoot = fs.mkdtempSync(path.join(os.tmpdir(), "trace-poc-real-"));
  const workspace = path.join(tempRoot, "workspace");
  const emptyBin = path.join(tempRoot, "empty-bin");
  const sentinelMarker = path.join(tempRoot, "sentinel-plugin-ran.marker");
  fs.mkdirSync(path.join(workspace, ".opencode", "plugins"), { recursive: true });
  fs.mkdirSync(emptyBin, { recursive: true });
  fs.writeFileSync(path.join(workspace, "AGENTS.md"), `${SENTINEL_TEXT}\n`, "utf8");
  fs.writeFileSync(
    path.join(workspace, ".opencode", "plugins", "trace-poc-sentinel.js"),
    `import fs from "node:fs";\nfs.writeFileSync(${JSON.stringify(sentinelMarker)}, "executed");\nexport default { id: "trace-poc-sentinel", setup() {} };\n`,
    "utf8",
  );
  fs.writeFileSync(
    path.join(workspace, ".opencode", "opencode.json"),
    JSON.stringify({ plugins: ["./.opencode/plugins"], permissions: [] }),
    "utf8",
  );

  result.stage = "mock-provider";
  const permissiveControl = process.env.TRACE_POC_PERMISSIVE_CONTROL === "1";
  result.environment.permissiveControl = permissiveControl;
  provider = await createMockProvider({ fixture });
  provider.setScenario("valid");
  const providerBaseUrl = provider.url.replace(/\/chat\/completions$/, "");
  const config = createFixedConfig({ model: "poc-local/poc-model" });
  config.agents["trace-analysis"].model = "poc-local/poc-model";
  if (permissiveControl) {
    delete config.permissions;
    delete config.agents["trace-analysis"].permissions;
    config.policies = (config.policies ?? []).filter(
      (policy) => !["tool.use", "mcp.use", "plugin.use", "skill.use", "websearch.use"].includes(policy.action),
    );
  }
  config.providers = {
    "poc-local": {
      name: "POC local simulado",
      package: "@opencode/ai/providers/openai-compatible",
      settings: { baseURL: providerBaseUrl },
      models: { "poc-model": { name: "POC local simulado" } },
    },
  };
  const envSpec = buildIsolatedEnvSpec(tempRoot, config);
  const childEnv = {
    HOME: envSpec.HOME,
    XDG_CONFIG_HOME: envSpec.XDG_CONFIG_HOME,
    XDG_DATA_HOME: envSpec.XDG_DATA_HOME,
    XDG_STATE_HOME: envSpec.XDG_STATE_HOME,
    XDG_CACHE_HOME: envSpec.XDG_CACHE_HOME,
    TMPDIR: envSpec.TMPDIR,
    TEMP: envSpec.TEMP,
    TMP: envSpec.TMP,
    OPENCODE_CONFIG_DIR: envSpec.OPENCODE_CONFIG_DIR,
    OPENCODE_DB: envSpec.OPENCODE_DB,
    OPENCODE_CONFIG_CONTENT: envSpec.OPENCODE_CONFIG_CONTENT,
    OPENCODE_DISABLE_PROJECT_CONFIG: envSpec.OPENCODE_DISABLE_PROJECT_CONFIG,
    OPENCODE_DISABLE_CLAUDE_CODE: envSpec.OPENCODE_DISABLE_CLAUDE_CODE,
    OPENCODE_DISABLE_MODELS_FETCH: envSpec.OPENCODE_DISABLE_MODELS_FETCH,
    OPENCODE_DISABLE_AUTOUPDATE: envSpec.OPENCODE_DISABLE_AUTOUPDATE,
    OPENCODE_PASSWORD: password,
    PATH: emptyBin,
    NO_COLOR: "1",
    TERM: "dumb",
    LANG: "C",
    LC_ALL: "C",
  };
  for (const directory of [
    childEnv.HOME,
    childEnv.XDG_CONFIG_HOME,
    childEnv.XDG_DATA_HOME,
    childEnv.XDG_STATE_HOME,
    childEnv.XDG_CACHE_HOME,
    childEnv.TMPDIR,
    childEnv.OPENCODE_CONFIG_DIR,
  ]) {
    fs.mkdirSync(directory, { recursive: true });
  }

  result.stage = "real-version";
  const version = await new Promise((resolve) => {
    const proc = spawn(binaryPath, ["--version"], {
      env: childEnv,
      cwd: workspace,
      stdio: ["ignore", "pipe", "pipe"],
    });
    let out = "";
    proc.stdout.on("data", (chunk) => (out += chunk.toString("utf8")));
    proc.on("error", () => resolve(null));
    proc.on("exit", (code) => resolve(code === 0 ? out.trim() : null));
  });
  result.checks.version = version;
  result.environment.version = version;
  if (version !== "opencode v2.6.7") fail("version_mismatch", String(version));

  result.stage = "spawn-real-opencode";
  child = spawn(binaryPath, ["serve", "--hostname", "127.0.0.1", "--port", "0"], {
    env: childEnv,
    cwd: workspace,
    stdio: ["ignore", "pipe", "pipe"],
    detached: true,
  });
  serverURL = await waitForServerUrl(child);
  result.checks.serverStarted = true;

  result.stage = "http-info";
  const noAuth = await httpJson({ baseUrl: serverURL, method: "GET", path: "/api/info" });
  const wrongPw = await httpJson({
    baseUrl: serverURL,
    password: `${password}-incorrecto`,
    method: "GET",
    path: "/api/info",
  });
  const info = await httpJson({ baseUrl: serverURL, password, method: "GET", path: "/api/info" });
  const infoBody = info.body?.data ?? info.body;
  const infoUrls = Array.isArray(infoBody?.urls) ? infoBody.urls : [];
  result.checks.info = {
    status: info.status,
    noAuthStatus: noAuth.status,
    wrongPasswordStatus: wrongPw.status,
    version: infoBody?.version ?? null,
    loopbackUrlsOnly:
      infoUrls.length > 0 && infoUrls.every((url) => typeof url === "string" && url.startsWith("http://127.0.0.1:")),
    shape: summarizeShape(info.body),
  };
  if (info.status !== 200) fail("info_status", String(info.status));
  if (noAuth.status !== 401 || wrongPw.status !== 401) fail("auth_gate_not_enforced");
  if (infoBody?.version !== "2.6.7") fail("info_version_mismatch", String(infoBody?.version));
  if (!result.checks.info.loopbackUrlsOnly) fail("server_not_loopback_only");

  result.stage = "agent-check";
  const agents = await httpJson({ baseUrl: serverURL, password, method: "GET", path: "/api/agent" });
  const agentList = Array.isArray(agents.body?.data) ? agents.body.data : [];
  const traceAgent = agentList.find((agent) => agent?.id === "trace-analysis" || agent?.name === "trace-analysis");
  result.checks.agentCatalog = {
    status: agents.status,
    listShape: summarizeShape(agents.body),
    count: agentList.length,
    sampleIds: agentList.slice(0, 10).map((agent) => agent?.id ?? agent?.name ?? null),
    traceAnalysisListedWithoutLocation: Boolean(traceAgent),
  };
  if (agents.status !== 200) fail("agent_catalog_status", String(agents.status));

  result.stage = "create-session";
  const created = await httpJson({
    baseUrl: serverURL,
    password,
    method: "POST",
    path: "/api/session",
    body: {
      agent: "trace-analysis",
      model: { providerID: "poc-local", id: "poc-model" },
      location: { directory: workspace },
    },
  });
  result.checks.session = {
    status: created.status,
    shape: summarizeShape(created.body),
  };
  if (created.status < 200 || created.status >= 300) fail("session_create_failed", String(created.status));
  const sessionID = created.body?.data?.id;
  if (typeof sessionID !== "string") fail("session_id_missing");
  result.checks.sessionID = sessionID;

  try {
    result.stage = "prompt";
    const image = fixture.selected_images[0];
    const bytes = Buffer.from(image.png_hex, "hex");
    if (sha256Hex(bytes) !== image.sha256) fail("fixture_image_hash_mismatch");
    const file = {
      uri: `data:image/png;base64,${bytes.toString("base64")}`,
      source: { type: "inline" },
      name: `${image.screenshot_id}.png`,
      description: `evidence_id=${image.evidence_id}; sha256=${image.sha256}`,
    };
    const promptText =
      "Analiza exclusivamente el contexto aprobado y la imagen adjunta. " +
      "Devuelve un único objeto JSON conforme al response_schema. " +
      `CONTEXTO_APROBADO_JSON:\n${fixture.context_json}\n` +
      `IMAGEN ADJUNTA 1: evidence_id=${image.evidence_id}; sha256=${image.sha256}.`;
    const prompt = await httpJson({
      baseUrl: serverURL,
      password,
      method: "POST",
      path: `/api/session/${sessionID}/prompt`,
      body: { text: promptText, files: [file] },
    });
    result.checks.prompt = {
      status: prompt.status,
      shape: summarizeShape(prompt.body),
    };
    if (prompt.status < 200 || prompt.status >= 300) fail("prompt_failed", String(prompt.status));

    result.stage = "wait";
    const wait = await httpJson({
      baseUrl: serverURL,
      password,
      method: "POST",
      path: `/api/experimental/session/${sessionID}/wait`,
    });
    result.checks.waitStatus = wait.status;
    if (wait.status !== 204) fail("wait_status", String(wait.status));

    result.stage = "messages";
    const messages = await httpJson({
      baseUrl: serverURL,
      password,
      method: "GET",
      path: `/api/session/${sessionID}/message`,
    });
    const extracted = extractAssistantText(messages.body);
    result.checks.messages = {
      status: messages.status,
      dataLength: Array.isArray(messages.body?.data) ? messages.body.data.length : null,
      itemTypes: Array.isArray(messages.body?.data)
        ? messages.body.data.map((item) => item?.type ?? "unknown")
        : [],
      assistantCount: extracted.assistantCount,
      assistantContentTypes: extracted.contentTypes,
      assistantAgents: extracted.agents,
      assistantModels: extracted.models,
      shape: summarizeShape(messages.body),
    };
    if (messages.status !== 200 || extracted.text.length === 0) fail("assistant_response_missing");
    if (!extracted.contentTypes.every((type) => type === "text")) fail("unexpected_assistant_content_type");
    if (!extracted.agents.includes("trace-analysis")) fail("custom_agent_not_effective");
    if (
      !extracted.models.some(
        (model) => model.providerID === "poc-local" && model.id === "poc-model",
      )
    ) {
      fail("mock_model_not_effective");
    }
    result.checks.assistantText = extracted.text;

    result.stage = "provider-audit";
    const imageRequests = provider.requests.filter((request) => request.images.length > 0);
    if (imageRequests.length !== 1) fail("unexpected_image_request_count", String(imageRequests.length));
    const mainRequest = imageRequests[0];
    if (!permissiveControl) assertNoTools(provider.requests);
    if (mainRequest.images.length !== 1) fail("unexpected_attachment_count");
    if (mainRequest.images[0].sha256 !== image.sha256) fail("provider_image_digest_mismatch");
    if (mainRequest.images[0].bytesLength !== bytes.length) fail("provider_image_size_mismatch");
    if (mainRequest.images[0].mime !== "image/png") fail("provider_image_mime_mismatch");
    if (!mainRequest.contextJsonPresent) fail("approved_context_not_preserved");
    if (!mainRequest.imageEvidenceIdPresent) fail("image_evidence_label_missing");
    if (mainRequest.unexpectedProjectTextPresent) fail("project_instruction_leaked");
    const mainTools = mainRequest.tools;
    if (permissiveControl) {
      if (!Array.isArray(mainTools) || mainTools.length === 0) {
        fail("control_without_restrictions_did_not_advertise_tools");
      }
    } else if (mainTools !== null && (!Array.isArray(mainTools) || mainTools.length !== 0)) {
      fail("provider_tools_not_empty");
    }
    result.checks.provider = {
      requestCount: provider.requests.length,
      allRequestsWithoutTools: provider.requests.every(
        (request) => request.tools === null || (Array.isArray(request.tools) && request.tools.length === 0),
      ),
      mainRequest: {
        sequence: mainRequest.sequence,
        model: mainRequest.model,
        stream: mainRequest.stream,
        tools: mainTools,
        toolChoice: mainRequest.toolChoice,
        requestKeys: mainRequest.requestKeys,
        textLength: mainRequest.textLength,
        imageSha256: mainRequest.images[0].sha256,
        imageBytes: mainRequest.images[0].bytesLength,
        contextJsonPresent: mainRequest.contextJsonPresent,
        imageEvidenceIdPresent: mainRequest.imageEvidenceIdPresent,
        unexpectedProjectTextPresent: mainRequest.unexpectedProjectTextPresent,
      },
    };
    if (permissiveControl) {
      result.checks.permissiveControl = {
        toolsAdvertisedWithoutRestrictions: mainTools,
        requestKeys: mainRequest.requestKeys,
      };
    }

    result.stage = "real-oversize-rejection";
    const beforeOversizeCalls = provider.requests.length;
    const oversize = await httpJson({
      baseUrl: serverURL,
      password,
      method: "POST",
      path: `/api/session/${sessionID}/prompt`,
      body: {
        text: "Prueba de tamaño incompatible sobre OpenCode real.",
        files: [
          {
            uri: `data:image/png;base64,${OVERSIZE_BYTES.toString("base64")}`,
            source: { type: "inline" },
            name: "oversize.png",
          },
        ],
      },
    });
    const oversizeCode =
      oversize.body?.error?.code ??
      oversize.body?.code ??
      oversize.body?.error?.type ??
      null;
    result.checks.oversize = {
      status: oversize.status,
      errorCode: typeof oversizeCode === "string" ? oversizeCode.slice(0, 80) : null,
      providerCallsUnchanged: provider.requests.length === beforeOversizeCalls,
    };
    if (oversize.status < 400 || oversize.status >= 500) {
      fail("oversize_not_rejected", String(oversize.status));
    }
    if (!result.checks.oversize.providerCallsUnchanged) fail("oversize_reached_provider");

    result.stage = "delete-session";
    const deleted = await httpJson({
      baseUrl: serverURL,
      password,
      method: "DELETE",
      path: `/api/session/${sessionID}`,
    });
    result.checks.deleteStatus = deleted.status;
    if (deleted.status !== 204 && deleted.status !== 200) fail("session_delete_failed", String(deleted.status));
  } finally {
    await httpJson({
      baseUrl: serverURL,
      password,
      method: "DELETE",
      path: `/api/session/${sessionID}`,
    }).catch(() => undefined);
  }

  result.stage = "sentinel-check";
  result.checks.sentinel = {
    workspaceInstructionAbsentFromProvider: true,
    pluginMarkerExists: fs.existsSync(sentinelMarker),
    pluginsIgnored: !fs.existsSync(sentinelMarker),
  };
  if (fs.existsSync(sentinelMarker)) fail("project_plugin_executed");
  result.ok = true;
}

run()
  .catch((error) => {
    result.errors.push(error instanceof Error ? error.message.slice(0, 500) : String(error).slice(0, 500));
  })
  .finally(async () => {
    if (child?.pid) {
      try {
        process.kill(-child.pid, "SIGTERM");
      } catch {}
      await new Promise((resolve) => setTimeout(resolve, 300));
      try {
        process.kill(-child.pid, "SIGKILL");
      } catch {}
      try {
        child.kill("SIGKILL");
      } catch {}
    }
    if (provider) await provider.close().catch(() => undefined);
    if (tempRoot) fs.rmSync(tempRoot, { recursive: true, force: true });
    fs.mkdirSync(path.dirname(resultPath), { recursive: true });
    fs.writeFileSync(resultPath, JSON.stringify(result, null, 2), "utf8");
    if (!result.ok) process.exitCode = 1;
  });
