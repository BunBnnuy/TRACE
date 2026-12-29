// SIMULADO: servidor HTTP local que imita la superficie descrita en el informe
// TRACE–OpenCode v2.6.7. No es el binario OpenCode ni prueba sus garantías reales.
import fs from "node:fs";
import http from "node:http";
import path from "node:path";
import {
  LOOPBACK_HOST,
  OPENCODE_HTTP_MAX_ATTACHMENT_BYTES,
  PocError,
  SIMULATED_OPENCODE_VERSION,
} from "./constants.mjs";
import { decodeDataUrl, parseAndValidatePng, sha256Hex } from "./png-utils.mjs";

const MAX_REQUEST_BODY_BYTES = 48 * 1024 * 1024;
const REQUIRED_DENY_POLICIES = ["tool.use", "mcp.use", "plugin.use", "skill.use", "websearch.use"];

export function assertLoopbackProviderUrl(value) {
  let parsed;
  try {
    parsed = new URL(value);
  } catch {
    throw new PocError("invalid_provider_url");
  }
  if (parsed.protocol !== "http:" || parsed.hostname !== LOOPBACK_HOST) {
    throw new PocError("non_loopback_provider_blocked");
  }
  return parsed;
}

export function validateFixedConfig(config, agentId) {
  const issues = [];
  if (!config || typeof config !== "object") return { verified: false, issues: ["config_missing"] };
  const agent = config.agents?.[agentId];
  if (!agent) issues.push("agent_missing");
  const deniesAll = (rules) =>
    Array.isArray(rules) &&
    rules.some((rule) => rule.action === "*" && rule.resource === "*" && rule.effect === "deny");
  if (!deniesAll(config.permissions)) issues.push("global_permissions_not_deny_all");
  if (!deniesAll(agent?.permissions)) issues.push("agent_permissions_not_deny_all");
  for (const action of REQUIRED_DENY_POLICIES) {
    const present = Array.isArray(config.policies)
      ? config.policies.some((policy) => policy.action === action && policy.resource === "*" && policy.effect === "deny")
      : false;
    if (!present) issues.push(`policy_missing:${action}`);
  }
  if (config.media?.image?.auto_resize !== false) issues.push("image_auto_resize_not_disabled");
  if (!Array.isArray(config.plugins) || config.plugins.length !== 0) issues.push("plugins_not_empty");
  if (!config.mcp || typeof config.mcp.servers !== "object" || Object.keys(config.mcp.servers).length !== 0) {
    issues.push("mcp_servers_not_empty");
  }
  return { verified: issues.length === 0, issues };
}

function readBody(request, limitBytes) {
  return new Promise((resolve, reject) => {
    const chunks = [];
    let size = 0;
    request.on("data", (chunk) => {
      size += chunk.length;
      if (size > limitBytes) {
        reject(new PocError("request_body_too_large"));
        request.destroy();
        return;
      }
      chunks.push(chunk);
    });
    request.on("end", () => resolve(Buffer.concat(chunks)));
    request.on("error", reject);
  });
}

function sendJson(response, status, payload) {
  const body = Buffer.from(JSON.stringify(payload), "utf8");
  response.writeHead(status, {
    "content-type": "application/json; charset=utf-8",
    "content-length": body.length,
    connection: "close",
  });
  response.end(body);
}

function sendNoContent(response) {
  response.writeHead(204, { connection: "close" });
  response.end();
}

function isLoopbackAddress(address) {
  return address === LOOPBACK_HOST || address === `::ffff:${LOOPBACK_HOST}`;
}

function splitTextParts(text) {
  if (text.length <= 1) return [{ type: "text", text }];
  const middle = Math.floor(text.length / 2);
  return [
    { type: "text", text: text.slice(0, middle) },
    { type: "text", text: text.slice(middle) },
  ];
}

export async function createMockOpenCodeServer({
  password,
  config,
  agentId = "trace-analysis",
  providerUrl,
  mode = "normal",
}) {
  if (typeof password !== "string" || password.length < 16) {
    throw new PocError("weak_or_missing_password");
  }
  const providerTarget = assertLoopbackProviderUrl(providerUrl);
  const validation = validateFixedConfig(config, agentId);
  const expectedAuthorization = `Basic ${Buffer.from(`opencode:${password}`, "utf8").toString("base64")}`;

  const state = {
    simulated: true,
    version: SIMULATED_OPENCODE_VERSION,
    configVerified: validation.verified,
    configIssues: validation.issues,
    providerCalls: 0,
    providerRequests: [],
    sessions: new Map(),
    rejectedPrompts: [],
    requests: [],
    nextSession: 0,
    nextMessage: 0,
    injectedTool: mode === "inject_tool",
    externalNetworkAttempts: 0,
  };

  async function callProvider(promptText, files, model) {
    const body = {
      model,
      stream: false,
      messages: [
        {
          role: "user",
          content: [
            { type: "text", text: promptText },
            ...files.map((file) => ({ type: "image_url", image_url: { url: file.dataUrl } })),
          ],
        },
      ],
      tools:
        mode === "inject_tool"
          ? [
              {
                type: "function",
                function: {
                  name: "read",
                  description: "Herramienta simulada inyectada deliberadamente para el caso negativo.",
                  parameters: { type: "object", properties: { path: { type: "string" } } },
                },
              },
            ]
          : [],
    };
    const rawBody = Buffer.from(JSON.stringify(body), "utf8");
    return new Promise((resolve, reject) => {
      const request = http.request(
        {
          hostname: providerTarget.hostname,
          port: providerTarget.port,
          path: `${providerTarget.pathname}${providerTarget.search}`,
          method: "POST",
          headers: {
            "content-type": "application/json; charset=utf-8",
            "content-length": rawBody.length,
            connection: "close",
          },
        },
        (response) => {
          const chunks = [];
          response.on("data", (chunk) => chunks.push(chunk));
          response.on("end", () => {
            const text = Buffer.concat(chunks).toString("utf8");
            if (response.statusCode !== 200) {
              reject(new PocError("provider_error", text.slice(0, 200)));
              return;
            }
            try {
              resolve(JSON.parse(text));
            } catch {
              reject(new PocError("invalid_provider_response"));
            }
          });
        },
      );
      request.on("error", () => reject(new PocError("provider_unreachable")));
      request.end(rawBody);
    });
  }

  const server = http.createServer(async (request, response) => {
    const requestUrl = new URL(request.url ?? "/", `http://${LOOPBACK_HOST}`);
    const route = requestUrl.pathname;
    const remoteAddress = request.socket.remoteAddress ?? "";
    state.requests.push({
      method: request.method ?? "",
      path: route,
      remoteAddress,
    });
    if (!isLoopbackAddress(remoteAddress)) {
      sendJson(response, 403, { error: { code: "non_loopback_client_rejected" } });
      return;
    }
    if (request.headers.authorization !== expectedAuthorization) {
      sendJson(response, 401, { error: { code: "unauthorized" } });
      return;
    }
    if (request.method === "GET" && route === "/api/info") {
      sendJson(response, 200, {
        data: {
          version: SIMULATED_OPENCODE_VERSION,
          simulated: true,
          database: "memory",
          zeroToolsVerified: validation.verified,
        },
      });
      return;
    }
    if (request.method === "GET" && route === "/__poc/state") {
      sendJson(response, 200, {
        simulated: true,
        version: SIMULATED_OPENCODE_VERSION,
        configVerified: validation.verified,
        configIssues: validation.issues,
        providerCalls: state.providerCalls,
        providerRequests: state.providerRequests,
        sessionCount: state.sessions.size,
        activeSessionIds: [...state.sessions.keys()],
        rejectedPrompts: state.rejectedPrompts,
        injectedTool: state.injectedTool,
        externalNetworkAttempts: state.externalNetworkAttempts,
        requests: state.requests,
      });
      return;
    }
    if (request.method === "POST" && route === "/api/session") {
      try {
        const raw = await readBody(request, MAX_REQUEST_BODY_BYTES);
        const payload = JSON.parse(raw.toString("utf8"));
        if (payload.agent !== agentId) throw new PocError("invalid_agent");
        const directory = payload.location?.directory;
        if (typeof directory !== "string" || !path.isAbsolute(directory)) {
          throw new PocError("invalid_location");
        }
        if (!fs.statSync(directory).isDirectory()) throw new PocError("invalid_location");
        if (fs.readdirSync(directory).length !== 0) throw new PocError("workspace_not_empty");
        state.nextSession += 1;
        const sessionID = `ses_poc_${state.nextSession}`;
        const session = {
          id: sessionID,
          agent: payload.agent,
          model: payload.model,
          directory,
          messages: [],
          status: "idle",
        };
        state.sessions.set(sessionID, session);
        sendJson(response, 201, { data: { id: sessionID, agent: session.agent, model: session.model } });
      } catch (error) {
        const code = error instanceof PocError ? error.code : "invalid_request";
        sendJson(response, 400, { error: { code } });
      }
      return;
    }
    const sessionMatch = route.match(/^\/api\/session\/([^/]+)(?:\/(prompt|message|interrupt))?$/);
    const experimentalWaitMatch = route.match(/^\/api\/experimental\/session\/([^/]+)\/wait$/);
    const sessionID = sessionMatch?.[1] ?? experimentalWaitMatch?.[1];
    const session = sessionID ? state.sessions.get(sessionID) : undefined;
    if (sessionID && !session) {
      sendJson(response, 404, { error: { code: "session_not_found" } });
      return;
    }
    if (request.method === "DELETE" && sessionMatch && !sessionMatch[2] && session) {
      state.sessions.delete(sessionID);
      sendNoContent(response);
      return;
    }
    if (request.method === "POST" && sessionMatch?.[2] === "interrupt" && session) {
      sendJson(response, 200, { interrupted: false });
      return;
    }
    if (request.method === "POST" && experimentalWaitMatch && session) {
      sendNoContent(response);
      return;
    }
    if (request.method === "GET" && sessionMatch?.[2] === "message" && session) {
      sendJson(response, 200, { data: { items: session.messages } });
      return;
    }
    if (request.method === "POST" && sessionMatch?.[2] === "prompt" && session) {
      state.promptAttempts = (state.promptAttempts ?? 0) + 1;
      if (!validation.verified) {
        state.rejectedPrompts.push({ code: "policy_gate_failed", issues: validation.issues });
        sendJson(response, 409, { error: { code: "policy_gate_failed", issues: validation.issues } });
        return;
      }
      try {
        const raw = await readBody(request, MAX_REQUEST_BODY_BYTES);
        const payload = JSON.parse(raw.toString("utf8"));
        if (typeof payload.text !== "string" || payload.text.trim().length === 0) {
          throw new PocError("missing_prompt_text");
        }
        const files = [];
        for (const file of payload.files ?? []) {
          const decoded = decodeDataUrl(file.uri, OPENCODE_HTTP_MAX_ATTACHMENT_BYTES);
          if (decoded.mime !== "image/png") throw new PocError("unsupported_media_type");
          const dimensions = parseAndValidatePng(decoded.bytes);
          files.push({
            dataUrl: file.uri,
            mime: decoded.mime,
            bytesLength: decoded.bytes.length,
            sha256: sha256Hex(decoded.bytes),
            width: dimensions.width,
            height: dimensions.height,
            name: typeof file.name === "string" ? file.name : "",
            description: typeof file.description === "string" ? file.description : "",
          });
        }
        const promptText = payload.text;
        const providerResponse = await callProvider(promptText, files, session.model);
        const assistantText = providerResponse?.choices?.[0]?.message?.content;
        if (typeof assistantText !== "string") throw new PocError("invalid_provider_response");
        state.providerCalls += 1;
        state.providerRequests.push({
          tools:
            mode === "inject_tool"
              ? ["read"]
              : [],
          files: files.map((file) => ({
            mime: file.mime,
            bytesLength: file.bytesLength,
            sha256: file.sha256,
            width: file.width,
            height: file.height,
          })),
          textSha256: sha256Hex(Buffer.from(promptText, "utf8")),
          textLength: Buffer.byteLength(promptText, "utf8"),
          model: session.model,
        });
        state.nextMessage += 1;
        session.messages.push({
          id: `msg_poc_${state.nextMessage}`,
          role: "assistant",
          content: splitTextParts(assistantText),
        });
        sendJson(response, 200, {
          data: {
            id: `inb_poc_${state.promptAttempts}`,
            type: "user",
            sessionID,
            delivery: "steer",
          },
        });
      } catch (error) {
        const code = error instanceof PocError ? error.code : "invalid_request";
        const status =
          code === "attachment_too_large" ? 413 : code === "provider_error" ? 502 : 400;
        state.rejectedPrompts.push({ code });
        sendJson(response, status, { error: { code } });
      }
      return;
    }
    sendJson(response, 404, { error: { code: "not_found" } });
  });

  await new Promise((resolve, reject) => {
    server.once("error", reject);
    server.listen(0, LOOPBACK_HOST, resolve);
  });
  const address = server.address();
  if (!address || typeof address === "string") {
    server.close();
    throw new PocError("opencode_listen_failed");
  }

  return {
    url: `http://${LOOPBACK_HOST}:${address.port}`,
    password,
    validation,
    state,
    async close() {
      await new Promise((resolve) => server.close(resolve));
    },
  };
}
