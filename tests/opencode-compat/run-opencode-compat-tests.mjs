import assert from "node:assert/strict";
import crypto from "node:crypto";
import fs from "node:fs";
import os from "node:os";
import path from "node:path";
import { spawnSync } from "node:child_process";
import { fileURLToPath } from "node:url";
import {
  LOOPBACK_HOST,
  OPENCODE_HTTP_MAX_ATTACHMENT_BYTES,
  PocError,
  SIMULATED_OPENCODE_VERSION,
} from "./constants.mjs";
import { createMockProvider } from "./mock-provider.mjs";
import { createMockOpenCodeServer } from "./mock-opencode.mjs";
import {
  assertIsolatedEnvSpec,
  buildIsolatedEnvSpec,
  createFixedConfig,
  httpJson,
  runHelperJson,
  runOpenCodeHttpFlow,
  validateImageForOpenCode,
  validateResponseWithRealTrace,
} from "./poc-client.mjs";
import { encodePngDataUrl, sha256Hex } from "./png-utils.mjs";

const scriptDir = path.dirname(fileURLToPath(import.meta.url));
const repoRoot = path.resolve(scriptDir, "..", "..");
const helperDir = path.join(scriptDir, "contract-helper");
const helperManifest = path.join(helperDir, "Cargo.toml");
const targetDir =
  process.env.TRACE_OPENCODE_POC_TARGET_DIR ?? path.join(helperDir, "target");
const helperBinary = path.join(
  targetDir,
  "debug",
  process.platform === "win32" ? "trace-opencode-contract-helper.exe" : "trace-opencode-contract-helper",
);
const tempRoot = fs.mkdtempSync(path.join(os.tmpdir(), "trace-opencode-compat-"));
const workspaceDir = path.join(tempRoot, "workspace");
const tmpDir = path.join(tempRoot, "tmp");
fs.mkdirSync(workspaceDir, { recursive: true });
fs.mkdirSync(tmpDir, { recursive: true });

const MODEL = "poc-local/poc-model";
let responseSequence = 0;
const results = [];

function buildHelper() {
  const cargo = process.env.CARGO ?? "cargo";
  const build = spawnSync(
    cargo,
    ["build", "--manifest-path", helperManifest, "--locked", "--offline", "--quiet"],
    {
      cwd: repoRoot,
      encoding: "utf8",
      windowsHide: true,
      env: {
        ...process.env,
        CARGO_NET_OFFLINE: "true",
        CARGO_TARGET_DIR: targetDir,
      },
    },
  );
  if (build.status !== 0) {
    throw new Error(`No se pudo compilar el contrato Rust offline: ${(build.stderr ?? "").trim()}`);
  }
}

async function test(name, fn) {
  try {
    await fn();
    results.push({ name, ok: true });
    console.log(`ok - ${name}`);
  } catch (error) {
    const safe = error instanceof PocError ? error.code : error?.message ?? String(error);
    results.push({ name, ok: false, error: safe });
    console.log(`not ok - ${name}: ${safe}`);
  }
}

async function assertRejectsCode(fn, expectedCode) {
  let caught;
  try {
    await fn();
  } catch (error) {
    caught = error;
  }
  assert.ok(caught, `se esperaba error ${expectedCode}`);
  assert.ok(caught instanceof PocError, `error no controlado: ${caught?.message ?? caught}`);
  assert.equal(caught.code, expectedCode);
  return caught;
}

function assertThrowsCode(fn, expectedCode) {
  let caught;
  try {
    fn();
  } catch (error) {
    caught = error;
  }
  assert.ok(caught, `se esperaba error ${expectedCode}`);
  assert.ok(caught instanceof PocError, `error no controlado: ${caught?.message ?? caught}`);
  assert.equal(caught.code, expectedCode);
  return caught;
}

function validResponseForFixture(fixture) {
  const imageId = fixture.selected_images[0].evidence_id;
  const secondaryId =
    fixture.evidence_ids.find((id) => id.startsWith("event:") || id.startsWith("log:")) ??
    fixture.evidence_ids.find((id) => id.startsWith("annotation:"));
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

function validateAgainstTrace(helperPath, fixture, text) {
  responseSequence += 1;
  return validateResponseWithRealTrace({
    helperPath,
    packageDir: fixture.package_dir,
    responseText: text,
    tempRoot,
    sequence: responseSequence,
  });
}

async function withServers({ config, mode = "normal" }, fn, fixture) {
  const provider = await createMockProvider({ fixture });
  const password = crypto.randomBytes(24).toString("base64url");
  let opencode;
  try {
    opencode = await createMockOpenCodeServer({
      password,
      config,
      providerUrl: provider.url,
      mode,
    });
    return await fn({ provider, opencode });
  } finally {
    if (opencode) await opencode.close().catch(() => undefined);
    await provider.close().catch(() => undefined);
  }
}

let helperPath = "";
let fixture = null;
let cleanupOk = true;

try {
  buildHelper();
  helperPath = helperBinary;
  fixture = runHelperJson(helperPath, ["fixture", "--out-dir", tempRoot], { tempRoot });
  const fixedConfig = createFixedConfig({ model: MODEL });
  const isolatedEnv = buildIsolatedEnvSpec(tempRoot, fixedConfig);

  await test("fixture real TRACE, aprobación, límites y alteraciones de hash", async () => {
    assert.equal(fixture.session_id, "TRACE-SINTETICA-02");
    assert.equal(fixture.selected_images.length, 1);
    const image = fixture.selected_images[0];
    assert.equal(image.evidence_id, "image:shot-inicial");
    assert.equal(image.media_type, "image/png");
    assert.equal(image.width, 4);
    assert.equal(image.height, 3);
    assert.equal(image.png_hex.slice(0, 16), "89504e470d0a1a0a");
    assert.equal(sha256Hex(Buffer.from(image.png_hex, "hex")), image.sha256);
    assert.ok(fixture.context_json.includes('"schema":"trace-analysis-model-input"'));
    assert.ok(fixture.evidence_ids.includes("image:shot-inicial"));
    assert.ok(fixture.evidence_ids.some((id) => id.startsWith("annotation:")));
    assert.equal(fixture.trace_limits.max_image_file_bytes, 32 * 1024 * 1024);
    assert.equal(fixture.trace_limits.max_selected_image_bytes_total, 64 * 1024 * 1024);
    assert.equal(fixture.trace_limits.max_response_bytes, 64 * 1024);

    const approvalCases = runHelperJson(
      helperPath,
      ["approval-cases", "--package-dir", fixture.package_dir],
      { tempRoot },
    );
    assert.equal(approvalCases.baseline.ok, true);
    assert.equal(approvalCases.tampered_bytes.error_code, "selected_image_reverification_failed");
    assert.equal(approvalCases.tampered_sha256.error_code, "selected_image_reverification_failed");
    assert.equal(approvalCases.tampered_evidence_id.error_code, "selected_image_reverification_failed");

    const valid = validateAgainstTrace(helperPath, fixture, JSON.stringify(validResponseForFixture(fixture)));
    assert.equal(valid.ok, true);
    assert.equal(valid.findings, 2);
    assert.equal(valid.citations, 2);
  });

  await test("HTTP feliz: PNG inline, sin herramientas, sesión en memoria y validación TRACE real", async () => {
    assert.equal(assertIsolatedEnvSpec(isolatedEnv, tempRoot), true);
    const config = JSON.parse(isolatedEnv.OPENCODE_CONFIG_CONTENT);
    await withServers({ config }, async ({ provider, opencode }) => {
      provider.setScenario("valid");
      const flow = await runOpenCodeHttpFlow({
        opencode,
        fixture,
        workspaceDir,
        model: MODEL,
      });
      assert.equal(flow.providerRequest.tools.length, 0);
      assert.equal(flow.providerRequest.files.length, 1);
      assert.equal(flow.providerRequest.files[0].sha256, fixture.selected_images[0].sha256);
      assert.equal(provider.requests.length, 1);
      assert.deepEqual(provider.requests[0].tools, []);
      assert.equal(provider.requests[0].images.length, 1);
      assert.equal(provider.requests[0].images[0].sha256, fixture.selected_images[0].sha256);
      assert.ok(
        provider.requests[0].remoteAddress === LOOPBACK_HOST ||
          provider.requests[0].remoteAddress === `::ffff:${LOOPBACK_HOST}`,
      );
      const state = (
        await httpJson({
          baseUrl: opencode.url,
          password: opencode.password,
          method: "GET",
          path: "/__poc/state",
        })
      ).body;
      assert.equal(state.sessionCount, 0);
      assert.equal(state.providerCalls, 1);
      assert.equal(state.externalNetworkAttempts, 0);
      assert.ok(state.requests.every((entry) => entry.remoteAddress === LOOPBACK_HOST || entry.remoteAddress === `::ffff:${LOOPBACK_HOST}`));
      const validation = validateAgainstTrace(helperPath, fixture, flow.text);
      assert.equal(validation.ok, true);
      assert.equal(validation.findings, 2);
      assert.equal(validation.citations, 2);
    }, fixture);
  });

  await test("rechazo de PNG >20 MiB, PNG inválido y alteración de hash antes de HTTP", async () => {
    const tampered = { ...fixture.selected_images[0] };
    const tamperedBytes = Buffer.from(tampered.png_hex, "hex");
    tamperedBytes[tamperedBytes.length - 1] ^= 0xff;
    tampered.png_hex = tamperedBytes.toString("hex");
    assertThrowsCode(() => validateImageForOpenCode(tampered), "selected_image_hash_mismatch");

    const oversizedBytes = Buffer.alloc(OPENCODE_HTTP_MAX_ATTACHMENT_BYTES + 1, 0x41);
    const oversizedImage = {
      ...fixture.selected_images[0],
      sha256: sha256Hex(oversizedBytes),
      bytes: oversizedBytes,
      bytes_len: oversizedBytes.length,
    };
    assertThrowsCode(
      () => validateImageForOpenCode(oversizedImage),
      "selected_image_exceeds_opencode_limit",
    );
    assert.ok(fixture.trace_limits.max_image_file_bytes > OPENCODE_HTTP_MAX_ATTACHMENT_BYTES);

    const config = JSON.parse(isolatedEnv.OPENCODE_CONFIG_CONTENT);
    await withServers({ config }, async ({ provider, opencode }) => {
      provider.setScenario("valid");
      const created = await httpJson({
        baseUrl: opencode.url,
        password: opencode.password,
        method: "POST",
        path: "/api/session",
        body: { agent: "trace-analysis", model: MODEL, location: { directory: workspaceDir } },
      });
      assert.equal(created.status, 201);
      const sessionID = created.body.data.id;
      try {
        const oversizePrompt = await httpJson({
          baseUrl: opencode.url,
          password: opencode.password,
          method: "POST",
          path: `/api/session/${sessionID}/prompt`,
          body: {
            text: "Prueba de tamaño incompatible",
            files: [
              {
                uri: encodePngDataUrl(oversizedBytes),
                source: { type: "inline" },
                name: "oversize.png",
              },
            ],
          },
        });
        assert.equal(oversizePrompt.status, 413);
        assert.equal(oversizePrompt.body.error.code, "attachment_too_large");
        const invalidPng = await httpJson({
          baseUrl: opencode.url,
          password: opencode.password,
          method: "POST",
          path: `/api/session/${sessionID}/prompt`,
          body: {
            text: "Prueba de PNG inválido",
            files: [
              {
                uri: encodePngDataUrl(Buffer.from("no-es-png", "utf8")),
                source: { type: "inline" },
                name: "invalido.png",
              },
            ],
          },
        });
        assert.equal(invalidPng.status, 400);
        assert.equal(invalidPng.body.error.code, "invalid_png");
        assert.equal(provider.requests.length, 0);
        assert.equal(opencode.state.providerCalls, 0);
      } finally {
        await httpJson({
          baseUrl: opencode.url,
          password: opencode.password,
          method: "DELETE",
          path: `/api/session/${sessionID}`,
        });
      }
      assert.equal(opencode.state.sessions.size, 0);
    }, fixture);
  });

  await test("respuesta estricta y citas: casos negativos con trace-analysis/trace-runner reales", async () => {
    const cases = [
      ["markdown_wrapped", "invalid_response_json"],
      ["extra_field", "invalid_response_json"],
      ["missing_required", "invalid_response_json"],
      ["invented_citation", "unknown_evidence_id"],
      ["duplicate_citation", "invalid_response"],
      ["empty_findings", "invalid_response"],
      ["annotation_only_observation", "invalid_response"],
      ["oversize_whitespace", "invalid_response"],
    ];
    const config = JSON.parse(isolatedEnv.OPENCODE_CONFIG_CONTENT);
    await withServers({ config }, async ({ provider, opencode }) => {
      for (const [scenario, expectedCode] of cases) {
        provider.setScenario(scenario);
        const flow = await runOpenCodeHttpFlow({
          opencode,
          fixture,
          workspaceDir,
          model: MODEL,
        });
        assert.equal(flow.providerRequest.tools.length, 0);
        const validation = validateAgainstTrace(helperPath, fixture, flow.text);
        assert.equal(validation.ok, false, `${scenario} debía fallar`);
        assert.equal(validation.error_code, expectedCode, `${scenario} devolvió ${validation.error_code}`);
        assert.equal(opencode.state.sessions.size, 0);
      }
      assert.equal(provider.requests.length, cases.length);
      assert.equal(opencode.state.providerCalls, cases.length);
    }, fixture);
  });

  await test("negativos: configuración no verificable, herramientas inyectadas, entorno y loopback", async () => {
    const badConfig = createFixedConfig({ model: MODEL, omitPolicy: "plugin.use" });
    await withServers({ config: badConfig }, async ({ provider, opencode }) => {
      assert.equal(opencode.validation.verified, false);
      assert.ok(opencode.validation.issues.includes("policy_missing:plugin.use"));
      await assertRejectsCode(
        () => runOpenCodeHttpFlow({ opencode, fixture, workspaceDir, model: MODEL }),
        "opencode_config_unverified",
      );
      assert.equal(provider.requests.length, 0);

      const created = await httpJson({
        baseUrl: opencode.url,
        password: opencode.password,
        method: "POST",
        path: "/api/session",
        body: { agent: "trace-analysis", model: MODEL, location: { directory: workspaceDir } },
      });
      assert.equal(created.status, 201);
      const sessionID = created.body.data.id;
      try {
        const prompt = await httpJson({
          baseUrl: opencode.url,
          password: opencode.password,
          method: "POST",
          path: `/api/session/${sessionID}/prompt`,
          body: {
            text: "Debe rechazarse por configuración no verificada",
            files: [
              {
                uri: encodePngDataUrl(Buffer.from(fixture.selected_images[0].png_hex, "hex")),
                source: { type: "inline" },
                name: "shot-inicial.png",
              },
            ],
          },
        });
        assert.equal(prompt.status, 409);
        assert.equal(prompt.body.error.code, "policy_gate_failed");
        assert.equal(provider.requests.length, 0);
      } finally {
        await httpJson({
          baseUrl: opencode.url,
          password: opencode.password,
          method: "DELETE",
          path: `/api/session/${sessionID}`,
        });
      }
    }, fixture);

    const config = JSON.parse(isolatedEnv.OPENCODE_CONFIG_CONTENT);
    await withServers({ config, mode: "inject_tool" }, async ({ provider, opencode }) => {
      provider.setScenario("valid");
      await assertRejectsCode(
        () => runOpenCodeHttpFlow({ opencode, fixture, workspaceDir, model: MODEL }),
        "provider_tools_not_empty",
      );
      assert.equal(provider.requests.length, 1);
      assert.deepEqual(provider.requests[0].tools, ["read"]);
      assert.equal(opencode.state.sessions.size, 0);
    }, fixture);

    const envDb = { ...isolatedEnv, OPENCODE_DB: path.join(tempRoot, "persistent.db") };
    assertThrowsCode(() => assertIsolatedEnvSpec(envDb, tempRoot), "config_isolation_unverified");
    const envProject = { ...isolatedEnv };
    delete envProject.OPENCODE_DISABLE_PROJECT_CONFIG;
    assertThrowsCode(() => assertIsolatedEnvSpec(envProject, tempRoot), "config_isolation_unverified");
    const envOutside = { ...isolatedEnv, XDG_CONFIG_HOME: path.dirname(tempRoot) };
    assertThrowsCode(() => assertIsolatedEnvSpec(envOutside, tempRoot), "config_isolation_unverified");
    const envBadContent = { ...isolatedEnv, OPENCODE_CONFIG_CONTENT: "{no-json" };
    assertThrowsCode(() => assertIsolatedEnvSpec(envBadContent, tempRoot), "config_isolation_unverified");

    const validPassword = crypto.randomBytes(24).toString("base64url");
    await assertRejectsCode(
      () =>
        createMockOpenCodeServer({
          password: validPassword,
          config,
          providerUrl: "https://api.example.invalid/v1/chat/completions",
        }),
      "non_loopback_provider_blocked",
    );
    await assertRejectsCode(
      () =>
        httpJson({
          baseUrl: "https://api.example.invalid",
          password: "no-usada",
          method: "GET",
          path: "/api/info",
        }),
      "non_loopback_http_blocked",
    );

    await withServers({ config }, async ({ provider, opencode }) => {
      const wrong = await httpJson({
        baseUrl: opencode.url,
        password: "credencial-simulada-incorrecta",
        method: "GET",
        path: "/api/info",
      });
      assert.equal(wrong.status, 401);
      const missing = await httpJson({
        baseUrl: opencode.url,
        method: "GET",
        path: "/api/info",
      });
      assert.equal(missing.status, 401);
      assert.equal(provider.requests.length, 0);
      assert.equal(opencode.state.providerCalls, 0);
    }, fixture);
  });

  await test("limpieza: workspace vacío y sesiones del simulador cerradas", async () => {
    assert.deepEqual(fs.readdirSync(workspaceDir), []);
    assert.equal(fixture.trace_limits.max_image_file_bytes, 32 * 1024 * 1024);
    assert.equal(OPENCODE_HTTP_MAX_ATTACHMENT_BYTES, 20 * 1024 * 1024);
    assert.equal(SIMULATED_OPENCODE_VERSION, "2.6.7");
  });
} catch (error) {
  results.push({
    name: "preparación del arnés",
    ok: false,
    error: error instanceof PocError ? error.code : error?.message ?? String(error),
  });
  console.log(`not ok - preparación del arnés: ${results.at(-1).error}`);
} finally {
  try {
    fs.rmSync(tempRoot, { recursive: true, force: true });
    cleanupOk = !fs.existsSync(tempRoot);
  } catch {
    cleanupOk = false;
  }
}

const failed = results.filter((result) => !result.ok);
console.log(
  `\nResumen: ${results.length - failed.length}/${results.length} pruebas superadas; ` +
    `temporal=${cleanupOk ? "eliminado" : "presente"}; versión simulada=${SIMULATED_OPENCODE_VERSION}`,
);
if (!cleanupOk) {
  console.error("No se pudo eliminar el directorio temporal de la prueba.");
}
if (failed.length > 0 || !cleanupOk) process.exitCode = 1;
