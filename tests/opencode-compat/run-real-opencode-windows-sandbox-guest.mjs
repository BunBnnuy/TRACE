// Ejecutado SOLO dentro de Windows Sandbox con Networking=Disable y mappings de
// solo lectura C:\TRACE\{lab,tools,opencode}. No usa el perfil del host, no lee
// credenciales, no conecta red externa y no habilita producción. Prueba el
// binario Windows real OpenCode 2.6.7 contra un proveedor simulado loopback.
import crypto from "node:crypto";
import fs from "node:fs";
import os from "node:os";
import path from "node:path";
import { spawn, spawnSync } from "node:child_process";
import { createMockProvider } from "./mock-provider.mjs";
import {
  assertIsolatedEnvSpec,
  buildIsolatedEnvSpec,
  createFixedConfig,
  httpJson,
  runHelperJson,
  validateResponseWithRealTrace,
} from "./poc-client.mjs";
import { sha256Hex } from "./png-utils.mjs";

const ROOT = "C:\\TRACE";
const LAB = path.win32.join(ROOT, "lab");
const TOOLS = path.win32.join(ROOT, "tools");
const OPENCODE = path.win32.join(ROOT, "opencode");
const MANIFEST = "stage-manifest.json";
const REQUIRED_FILES = [
  "opencode\\opencode.exe",
  "tools\\node.exe",
  "tools\\trace-opencode-contract-helper.exe",
  "lab\\run-real-opencode-windows-sandbox-guest.mjs",
  "lab\\guest.cmd",
];
const SENTINEL_TEXT = "TRACE_POC_PROJECT_SENTINEL_MUST_NOT_LOAD";
const OVERSIZE_BYTES = Buffer.alloc(20 * 1024 * 1024 + 1, 0x41);

class GuestError extends Error {
  constructor(code) {
    super(code);
    this.code = code;
  }
}

function fail(code) {
  throw new GuestError(code);
}

function sha256File(filePath) {
  const descriptor = fs.openSync(filePath, "r");
  try {
    const hash = crypto.createHash("sha256");
    const buffer = Buffer.allocUnsafe(1024 * 1024);
    for (;;) {
      const read = fs.readSync(descriptor, buffer, 0, buffer.length, null);
      if (read === 0) break;
      hash.update(buffer.subarray(0, read));
    }
    return hash.digest("hex");
  } finally {
    fs.closeSync(descriptor);
  }
}

function verifyGuestPreflight() {
  if (process.platform !== "win32" || process.env.TRACE_OPENCODE_WINDOWS_SANDBOX_GUEST !== "1") {
    fail("sandbox_guest_required");
  }
  const interfaces = os.networkInterfaces();
  const entries = Object.entries(interfaces).flatMap(([name, addresses]) =>
    (addresses ?? []).map((address) => ({ name, address })),
  );
  if (entries.length === 0) fail("network_interfaces_unverifiable");
  if (entries.some(({ address }) => address?.internal !== true)) {
    fail("non_loopback_interface_present");
  }
  const manifestPath = path.win32.join(LAB, MANIFEST);
  let manifest;
  try {
    manifest = JSON.parse(fs.readFileSync(manifestPath, "utf8"));
  } catch {
    fail("stage_manifest_invalid");
  }
  if (
    !manifest ||
    manifest.schema !== 1 ||
    manifest.expectedVersion !== "opencode v2.6.7" ||
    manifest.sandboxRoot !== ROOT ||
    manifest.networking !== "Disabled" ||
    manifest.mappedFoldersReadOnly !== true ||
    typeof manifest.files !== "object" ||
    manifest.files === null
  ) {
    fail("stage_manifest_invalid");
  }
  const rootPrefix = `${ROOT.toLowerCase()}\\`;
  for (const [relative, expected] of Object.entries(manifest.files)) {
    if (
      typeof relative !== "string" ||
      typeof expected !== "string" ||
      !/^[0-9a-f]{64}$/i.test(expected) ||
      relative.includes("..") ||
      path.win32.isAbsolute(relative) ||
      path.win32.normalize(relative) !== relative
    ) {
      fail("stage_manifest_invalid");
    }
    const absolute = path.win32.join(ROOT, relative);
    if (!absolute.toLowerCase().startsWith(rootPrefix)) fail("stage_manifest_invalid");
    let stat;
    try {
      stat = fs.lstatSync(absolute);
    } catch {
      fail("stage_file_missing");
    }
    if (stat.isSymbolicLink() || !stat.isFile()) fail("stage_file_invalid");
    if (sha256File(absolute) !== expected.toLowerCase()) fail("stage_file_hash_mismatch");
  }
  for (const required of REQUIRED_FILES) {
    if (typeof manifest.files[required] !== "string") fail("stage_manifest_incomplete");
  }
  return manifest;
}

function extractAssistantText(messagesBody) {
  const items = Array.isArray(messagesBody?.data) ? messagesBody.data : [];
  const pieces = [];
  const contentTypes = [];
  const agents = [];
  const models = [];
  for (const item of items) {
    if (item?.type !== "assistant" && item?.role !== "assistant") continue;
    if (typeof item.agent === "string") agents.push(item.agent);
    if (item.model && typeof item.model === "object") {
      models.push({ providerID: item.model.providerID ?? null, id: item.model.id ?? null });
    }
    for (const part of item.content ?? []) {
      contentTypes.push(part?.type ?? "unknown");
      if (part?.type === "text" && typeof part.text === "string") pieces.push(part.text);
    }
  }
  return { text: pieces.join(""), contentTypes, agents, models };
}

function waitForServerUrl(proc, timeoutMs = 20000) {
  return new Promise((resolve, reject) => {
    let settled = false;
    let outputBytes = 0;
    let pending = "";
    const urls = new Set();
    const finish = (fn, value) => {
      if (settled) return;
      settled = true;
      clearTimeout(timer);
      fn(value);
    };
    const timer = setTimeout(() => finish(reject, new GuestError("server_start_timeout")), timeoutMs);
    const inspect = (chunk) => {
      outputBytes += chunk.length;
      if (outputBytes > 64 * 1024) {
        finish(reject, new GuestError("server_output_limit"));
        return;
      }
      pending += chunk.toString("utf8");
      for (const match of pending.matchAll(/http:\/\/127\.0\.0\.1:(\d+)/g)) {
        const port = Number(match[1]);
        if (!Number.isInteger(port) || port <= 0 || port > 65535) {
          finish(reject, new GuestError("server_url_invalid"));
          return;
        }
        urls.add(match[0]);
      }
      if (urls.size > 1) {
        finish(reject, new GuestError("server_url_ambiguous"));
        return;
      }
      if (urls.size === 1) finish(resolve, [...urls][0]);
    };
    proc.stdout.on("data", inspect);
    proc.stderr.on("data", (chunk) => {
      outputBytes += chunk.length;
      if (outputBytes > 64 * 1024) finish(reject, new GuestError("server_output_limit"));
    });
    proc.once("error", () => finish(reject, new GuestError("server_spawn_failed")));
    proc.once("exit", () => finish(reject, new GuestError("server_exited")));
  });
}

function runVersion(binaryPath, childEnv, workspace, timeoutMs = 15000) {
  return new Promise((resolve) => {
    const proc = spawn(binaryPath, ["--version"], {
      cwd: workspace,
      env: childEnv,
      windowsHide: true,
      stdio: ["ignore", "pipe", "pipe"],
    });
    let stdout = "";
    let bytes = 0;
    const timer = setTimeout(() => {
      try {
        proc.kill();
      } catch {
        // sin salida
      }
    }, timeoutMs);
    const collect = (chunk) => {
      bytes += chunk.length;
      if (bytes <= 64 * 1024) stdout += chunk.toString("utf8");
    };
    proc.stdout.on("data", collect);
    proc.stderr.on("data", (chunk) => {
      bytes += chunk.length;
    });
    proc.once("error", () => {
      clearTimeout(timer);
      resolve({ ok: false, version: null });
    });
    proc.once("close", (code) => {
      clearTimeout(timer);
      const version = bytes <= 64 * 1024 ? stdout.trim() : null;
      resolve({ ok: code === 0 && version === "opencode v2.6.7", version });
    });
  });
}

function stopChild(proc) {
  if (!proc || !Number.isInteger(proc.pid)) return;
  const taskkill = path.win32.join(process.env.SystemRoot ?? "C:\\Windows", "System32", "taskkill.exe");
  try {
    spawnSync(taskkill, ["/PID", String(proc.pid), "/T", "/F"], {
      windowsHide: true,
      stdio: "ignore",
    });
  } catch {
    // el sandbox es desechable; se intenta también el kill directo
  }
  try {
    proc.kill();
  } catch {
    // sin salida
  }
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
  const result = {
    ok: false,
    stage: "preflight",
    environment: {
      platform: process.platform,
      guest: true,
      networking: "WindowsSandbox Host Networking=Disable",
      provider: "mock loopback",
      opencodeReal: true,
    },
    checks: {},
    error: null,
  };
  let provider;
  let child;
  let tempRoot;
  let sessionID;
  let manifest;
  try {
    manifest = verifyGuestPreflight();
    result.stage = "temp-profile";
    tempRoot = fs.mkdtempSync(path.join(os.tmpdir(), "trace-opencode-winlab-guest-"));
    const workspace = path.join(tempRoot, "workspace");
    const emptyBin = path.join(tempRoot, "empty-bin");
    const appData = path.join(tempRoot, "appdata");
    const localAppData = path.join(tempRoot, "localappdata");
    const sentinelMarker = path.join(tempRoot, "sentinel-plugin-ran.marker");
    fs.mkdirSync(path.join(workspace, ".opencode", "plugins"), { recursive: true });
    fs.mkdirSync(emptyBin, { recursive: true });
    fs.mkdirSync(appData, { recursive: true });
    fs.mkdirSync(localAppData, { recursive: true });
    fs.mkdirSync(path.join(tempRoot, "tmp"), { recursive: true });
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

    result.stage = "fixture";
    const helperPath = path.win32.join(TOOLS, "trace-opencode-contract-helper.exe");
    const binaryPath = path.win32.join(OPENCODE, "opencode.exe");
    const fixture = runHelperJson(
      helperPath,
      ["fixture", "--out-dir", path.join(tempRoot, "fixture-out")],
      { tempRoot },
    );
    fixture.pocSentinelText = SENTINEL_TEXT;
    const image = fixture.selected_images[0];
    const imageBytes = Buffer.from(image.png_hex, "hex");
    if (image.media_type !== "image/png" || sha256Hex(imageBytes) !== image.sha256) {
      fail("fixture_image_invalid");
    }

    result.stage = "mock-provider";
    provider = await createMockProvider({ fixture });
    provider.setScenario("valid");
    const config = createFixedConfig({ model: "poc-local/poc-model" });
    config.agents["trace-analysis"].model = "poc-local/poc-model";
    config.providers = {
      "poc-local": {
        name: "POC local simulado",
        package: "@opencode/ai/providers/openai-compatible",
        settings: { baseURL: provider.url.replace(/\/chat\/completions$/, "") },
        models: { "poc-model": { name: "POC local simulado" } },
      },
    };
    const envSpec = buildIsolatedEnvSpec(tempRoot, config);
    assertIsolatedEnvSpec(envSpec, tempRoot);
    for (const directory of [
      envSpec.HOME,
      envSpec.USERPROFILE,
      envSpec.XDG_CONFIG_HOME,
      envSpec.XDG_DATA_HOME,
      envSpec.XDG_STATE_HOME,
      envSpec.XDG_CACHE_HOME,
      envSpec.TEMP,
      envSpec.TMP,
      envSpec.TMPDIR,
      envSpec.OPENCODE_CONFIG_DIR,
    ]) {
      fs.mkdirSync(directory, { recursive: true });
    }
    const password = crypto.randomBytes(24).toString("base64url");
    const childEnv = {
      HOME: envSpec.HOME,
      USERPROFILE: envSpec.USERPROFILE,
      APPDATA: appData,
      LOCALAPPDATA: localAppData,
      XDG_CONFIG_HOME: envSpec.XDG_CONFIG_HOME,
      XDG_DATA_HOME: envSpec.XDG_DATA_HOME,
      XDG_STATE_HOME: envSpec.XDG_STATE_HOME,
      XDG_CACHE_HOME: envSpec.XDG_CACHE_HOME,
      TEMP: envSpec.TEMP,
      TMP: envSpec.TMP,
      TMPDIR: envSpec.TMPDIR,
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
    for (const key of ["SystemRoot", "WINDIR", "SystemDrive"]) {
      if (process.env[key]) childEnv[key] = process.env[key];
    }
    if (!childEnv.SystemRoot) fail("windows_system_root_missing");

    result.stage = "real-version";
    const version = await runVersion(binaryPath, childEnv, workspace);
    result.checks.version = version.version;
    if (!version.ok) fail("version_mismatch");

    result.stage = "spawn-real-opencode";
    child = spawn(binaryPath, ["serve", "--hostname", "127.0.0.1", "--port", "0"], {
      cwd: workspace,
      env: childEnv,
      windowsHide: true,
      stdio: ["ignore", "pipe", "pipe"],
    });
    const serverURL = await waitForServerUrl(child);

    result.stage = "http-info";
    const noAuth = await httpJson({ baseUrl: serverURL, method: "GET", path: "/api/info" });
    const wrongPw = await httpJson({
      baseUrl: serverURL,
      password: `${password}-incorrecto`,
      method: "GET",
      path: "/api/info",
    });
    const info = await httpJson({
      baseUrl: serverURL,
      password,
      method: "GET",
      path: "/api/info",
    });
    const infoBody = info.body?.data ?? info.body;
    const infoUrls = Array.isArray(infoBody?.urls) ? infoBody.urls : [];
    result.checks.info = {
      status: info.status,
      noAuthStatus: noAuth.status,
      wrongPasswordStatus: wrongPw.status,
      version: infoBody?.version ?? null,
      loopbackUrlsOnly:
        infoUrls.length > 0 &&
        infoUrls.every((url) => typeof url === "string" && url.startsWith("http://127.0.0.1:")),
    };
    if (info.status !== 200) fail("info_status");
    if (noAuth.status !== 401 || wrongPw.status !== 401) fail("auth_gate_not_enforced");
    if (infoBody?.version !== "2.6.7") fail("info_version_mismatch");
    if (!result.checks.info.loopbackUrlsOnly) fail("server_not_loopback_only");

    result.stage = "agent-check";
    const agents = await httpJson({
      baseUrl: serverURL,
      password,
      method: "GET",
      path: "/api/agent",
    });
    result.checks.agentCatalogStatus = agents.status;
    if (agents.status !== 200) fail("agent_catalog_status");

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
    result.checks.sessionStatus = created.status;
    if (created.status < 200 || created.status >= 300) fail("session_create_failed");
    sessionID = created.body?.data?.id;
    if (typeof sessionID !== "string") fail("session_id_missing");

    try {
      result.stage = "prompt";
      const file = {
        uri: `data:image/png;base64,${imageBytes.toString("base64")}`,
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
      result.checks.promptStatus = prompt.status;
      if (prompt.status < 200 || prompt.status >= 300) fail("prompt_failed");

      result.stage = "wait";
      const wait = await httpJson({
        baseUrl: serverURL,
        password,
        method: "POST",
        path: `/api/experimental/session/${sessionID}/wait`,
      });
      result.checks.waitStatus = wait.status;
      if (wait.status !== 204) fail("wait_status");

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
        assistantCount: extracted.agents.length,
        assistantAgents: extracted.agents,
        assistantModels: extracted.models,
        assistantTextLength: extracted.text.length,
      };
      if (messages.status !== 200 || extracted.text.length === 0) {
        fail("assistant_response_missing");
      }
      if (!extracted.contentTypes.every((type) => type === "text")) {
        fail("unexpected_assistant_content_type");
      }
      if (!extracted.agents.includes("trace-analysis")) fail("custom_agent_not_effective");
      if (
        !extracted.models.some(
          (model) => model.providerID === "poc-local" && model.id === "poc-model",
        )
      ) {
        fail("mock_model_not_effective");
      }

      result.stage = "provider-audit";
      assertNoTools(provider.requests);
      const imageRequests = provider.requests.filter((request) => request.images.length > 0);
      if (imageRequests.length !== 1) fail("unexpected_image_request_count");
      const mainRequest = imageRequests[0];
      if (mainRequest.images.length !== 1) fail("unexpected_attachment_count");
      if (mainRequest.images[0].sha256 !== image.sha256) fail("provider_image_digest_mismatch");
      if (mainRequest.images[0].bytesLength !== imageBytes.length) fail("provider_image_size_mismatch");
      if (mainRequest.images[0].mime !== "image/png") fail("provider_image_mime_mismatch");
      if (!mainRequest.contextJsonPresent) fail("approved_context_not_preserved");
      if (!mainRequest.imageEvidenceIdPresent) fail("image_evidence_label_missing");
      if (mainRequest.unexpectedProjectTextPresent) fail("project_instruction_leaked");
      result.checks.provider = {
        requestCount: provider.requests.length,
        requestKeys: mainRequest.requestKeys,
        tools: mainRequest.tools,
        toolChoice: mainRequest.toolChoice,
        imageSha256: mainRequest.images[0].sha256,
        imageBytes: mainRequest.images[0].bytesLength,
        imageMime: mainRequest.images[0].mime,
        contextJsonPresent: mainRequest.contextJsonPresent,
        imageEvidenceIdPresent: mainRequest.imageEvidenceIdPresent,
        unexpectedProjectTextPresent: mainRequest.unexpectedProjectTextPresent,
      };

      result.stage = "real-helper-validation";
      const validation = validateResponseWithRealTrace({
        helperPath,
        packageDir: fixture.package_dir,
        responseText: extracted.text,
        tempRoot,
        sequence: 1,
      });
      result.checks.helperValidation = validation;
      if (validation.ok !== true) fail("helper_validation_failed");

      result.stage = "real-oversize-rejection";
      const beforeOversizeCalls = provider.requests.length;
      const oversize = await httpJson({
        baseUrl: serverURL,
        password,
        method: "POST",
        path: `/api/session/${sessionID}/prompt`,
        body: {
          text: "Prueba de tamaño incompatible sobre OpenCode real Windows.",
          files: [
            {
              uri: `data:image/png;base64,${OVERSIZE_BYTES.toString("base64")}`,
              source: { type: "inline" },
              name: "oversize.png",
            },
          ],
        },
      });
      result.checks.oversize = {
        status: oversize.status,
        providerCallsUnchanged: provider.requests.length === beforeOversizeCalls,
      };
      if (oversize.status < 400 || oversize.status >= 500) fail("oversize_not_rejected");
      if (!result.checks.oversize.providerCallsUnchanged) fail("oversize_reached_provider");

      result.stage = "delete-session";
      const deleted = await httpJson({
        baseUrl: serverURL,
        password,
        method: "DELETE",
        path: `/api/session/${sessionID}`,
      });
      result.checks.deleteStatus = deleted.status;
      if (deleted.status !== 204 && deleted.status !== 200) fail("session_delete_failed");
      sessionID = undefined;

      result.stage = "sentinel-check";
      result.checks.sentinel = {
        workspaceInstructionAbsentFromProvider: true,
        pluginMarkerExists: fs.existsSync(sentinelMarker),
        pluginsIgnored: !fs.existsSync(sentinelMarker),
      };
      if (fs.existsSync(sentinelMarker)) fail("project_plugin_executed");
      result.ok = true;
      result.stage = "done";
    } finally {
      if (sessionID) {
        await httpJson({
          baseUrl: serverURL,
          password,
          method: "DELETE",
          path: `/api/session/${sessionID}`,
        }).catch(() => undefined);
      }
    }
    result.checks.binaryManifestVersion = manifest.expectedVersion;
  } catch (error) {
    result.error = error instanceof GuestError ? error.code : "unexpected_error";
  } finally {
    if (child) stopChild(child);
    if (provider) await provider.close().catch(() => undefined);
    if (tempRoot) {
      try {
        fs.rmSync(tempRoot, { recursive: true, force: true });
      } catch {
        // el sandbox es desechable
      }
    }
  }
  console.log(JSON.stringify(result));
  if (!result.ok) process.exitCode = 1;
}

run().catch(() => {
  console.log(JSON.stringify({ ok: false, stage: "unexpected", error: "unexpected_error" }));
  process.exitCode = 1;
});
