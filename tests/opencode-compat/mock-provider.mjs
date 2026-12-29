// SIMULADO: proveedor LLM local mínimo. No hay modelo, red externa ni credenciales.
import http from "node:http";
import { LOOPBACK_HOST, PocError } from "./constants.mjs";
import { decodeDataUrl, sha256Hex } from "./png-utils.mjs";

const MAX_PROVIDER_BODY_BYTES = 8 * 1024 * 1024;

function readBody(request, limitBytes) {
  return new Promise((resolve, reject) => {
    const chunks = [];
    let size = 0;
    request.on("data", (chunk) => {
      size += chunk.length;
      if (size > limitBytes) {
        reject(new PocError("provider_body_too_large"));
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

function evidenceIdFor(fixture, prefix, fallbackIndex = 0) {
  const ids = fixture.evidence_ids.filter((id) => id.startsWith(prefix));
  return ids[fallbackIndex] ?? fixture.evidence_ids[fallbackIndex] ?? fixture.evidence_ids[0];
}

function buildValidResponse(fixture) {
  const imageId = fixture.selected_images[0]?.evidence_id ?? evidenceIdFor(fixture, "image:");
  const secondaryId =
    fixture.evidence_ids.find((id) => id.startsWith("event:") || id.startsWith("log:")) ??
    evidenceIdFor(fixture, "annotation:");
  return {
    summary: "Análisis sintético válido de la prueba offline.",
    findings: [
      {
        statement: "Hallazgo sintético sobre la captura PNG inline aprobada.",
        kind: "observation",
        evidence_ids: [imageId],
      },
      {
        statement: "Hallazgo sintético de prueba con cita del contexto aprobado.",
        kind: "tester_report",
        evidence_ids: [secondaryId],
      },
    ],
    limitations: ["Respuesta generada por el proveedor simulado; no proviene de un modelo real."],
  };
}

function buildScenarioText(fixture, scenario) {
  const valid = buildValidResponse(fixture);
  const imageId = fixture.selected_images[0]?.evidence_id ?? evidenceIdFor(fixture, "image:");
  const annotationId = evidenceIdFor(fixture, "annotation:");
  switch (scenario) {
    case "valid":
      return JSON.stringify(valid);
    case "markdown_wrapped":
      return `\`\`\`json\n${JSON.stringify(valid)}\n\`\`\``;
    case "extra_field":
      return JSON.stringify({ ...valid, extra: true });
    case "missing_required": {
      const { limitations: _limitations, ...rest } = valid;
      return JSON.stringify(rest);
    }
    case "invented_citation":
      return JSON.stringify({
        ...valid,
        findings: [
          {
            statement: "Hallazgo con cita inventada.",
            kind: "observation",
            evidence_ids: ["image:no-existe-en-el-contexto"],
          },
        ],
      });
    case "duplicate_citation":
      return JSON.stringify({
        ...valid,
        findings: [
          {
            statement: "Hallazgo con cita duplicada.",
            kind: "observation",
            evidence_ids: [imageId, imageId],
          },
        ],
      });
    case "empty_findings":
      return JSON.stringify({ ...valid, findings: [] });
    case "annotation_only_observation":
      return JSON.stringify({
        ...valid,
        findings: [
          {
            statement: "Hallazgo que intenta usar solo una anotación como observación.",
            kind: "observation",
            evidence_ids: [annotationId],
          },
        ],
      });
    case "oversize_whitespace":
      return `${" ".repeat(70 * 1024)}${JSON.stringify(valid)}`;
    default:
      throw new PocError("unknown_provider_scenario", scenario);
  }
}

export async function createMockProvider({ fixture }) {
  let scenario = "valid";
  const requests = [];

  const server = http.createServer(async (request, response) => {
    try {
      if (request.method !== "POST" || request.url !== "/v1/chat/completions") {
        sendJson(response, 404, { error: { code: "not_found" } });
        return;
      }
      const raw = await readBody(request, MAX_PROVIDER_BODY_BYTES);
      const payload = JSON.parse(raw.toString("utf8"));
      const textParts = [];
      const images = [];
      for (const message of payload.messages ?? []) {
        const content = Array.isArray(message?.content) ? message.content : [];
        for (const part of content) {
          if (part?.type === "text" && typeof part.text === "string") textParts.push(part.text);
          if (part?.type === "image_url" && typeof part.image_url?.url === "string") {
            const decoded = decodeDataUrl(part.image_url.url, 20 * 1024 * 1024);
            images.push({
              mime: decoded.mime,
              bytesLength: decoded.bytes.length,
              sha256: sha256Hex(decoded.bytes),
            });
          }
        }
      }
      const combinedText = textParts.join("\n");
      const record = {
        sequence: requests.length + 1,
        scenario,
        model: payload.model,
        stream: payload.stream === true,
        requestKeys: Object.keys(payload).sort(),
        tools: Array.isArray(payload.tools) ? payload.tools.map((tool) => tool?.function?.name ?? tool?.name ?? "unknown") : null,
        toolChoice: payload.tool_choice ?? null,
        textSha256: sha256Hex(Buffer.from(combinedText, "utf8")),
        textLength: Buffer.byteLength(combinedText, "utf8"),
        contextJsonPresent: typeof fixture?.context_json === "string" && combinedText.includes(fixture.context_json),
        imageEvidenceIdPresent:
          Array.isArray(fixture?.selected_images) &&
          fixture.selected_images.some((image) => combinedText.includes(image.evidence_id)),
        unexpectedProjectTextPresent:
          typeof fixture?.pocSentinelText === "string" && combinedText.includes(fixture.pocSentinelText),
        images,
        remoteAddress: request.socket.remoteAddress ?? null,
      };
      requests.push(record);
      const assistantText = buildScenarioText(fixture, scenario);
      if (payload.stream === true) {
        const id = `poccmpl_${record.sequence}`;
        const created = Math.floor(Date.now() / 1000);
        const middle = Math.floor(assistantText.length / 2);
        const chunks = [
          { choices: [{ index: 0, delta: { role: "assistant", content: assistantText.slice(0, middle) }, finish_reason: null }] },
          { choices: [{ index: 0, delta: { content: assistantText.slice(middle) }, finish_reason: null }] },
          { choices: [{ index: 0, delta: {}, finish_reason: "stop" }], usage: { prompt_tokens: 10, completion_tokens: 10, total_tokens: 20 } },
        ];
        response.writeHead(200, {
          "content-type": "text/event-stream; charset=utf-8",
          "cache-control": "no-cache",
          connection: "close",
        });
        for (const chunk of chunks) {
          response.write(
            `data: ${JSON.stringify({ id, object: "chat.completion.chunk", created, model: payload.model, ...chunk })}\n\n`,
          );
        }
        response.end("data: [DONE]\n\n");
        return;
      }
      sendJson(response, 200, {
        id: `poccmpl_${record.sequence}`,
        object: "chat.completion",
        choices: [
          {
            index: 0,
            message: { role: "assistant", content: assistantText },
            finish_reason: "stop",
          },
        ],
        usage: { prompt_tokens: 10, completion_tokens: 10, total_tokens: 20 },
      });
    } catch (error) {
      const code = error instanceof PocError ? error.code : "provider_internal_error";
      sendJson(response, 500, { error: { code } });
    }
  });

  await new Promise((resolve, reject) => {
    server.once("error", reject);
    server.listen(0, LOOPBACK_HOST, resolve);
  });
  const address = server.address();
  if (!address || typeof address === "string") {
    server.close();
    throw new PocError("provider_listen_failed");
  }

  return {
    url: `http://${LOOPBACK_HOST}:${address.port}/v1/chat/completions`,
    get scenario() {
      return scenario;
    },
    setScenario(next) {
      if (typeof next !== "string") throw new PocError("invalid_provider_scenario");
      scenario = next;
    },
    requests,
    async close() {
      await new Promise((resolve) => server.close(resolve));
    },
  };
}
