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
import {
  REAL_ISOLATION_EXIT_BLOCKED,
  evaluateStaticIsolationPreflight,
  parseProcNetIpv6Route,
  parseProcNetRoute,
  verifyPinnedBinary,
} from "./real-isolation.mjs";
import {
  REAL_DOCKER_BLOCKED_EXIT,
  REAL_DOCKER_IMAGE_DEFAULT,
  assertRealDockerRunArgsSafe,
  buildRealDockerRunArgs,
  evaluateRealDockerOptIn,
} from "./real-docker-plan.mjs";
import {
  WINDOWS_SANDBOX_ALLOWED_STAGE_FILES,
  WINDOWS_SANDBOX_BLOCKED_EXIT,
  WINDOWS_SANDBOX_OPT_IN_ENV,
  WINDOWS_SANDBOX_PREP_OPT_IN_ENV,
  assertWindowsSandboxStageFilesSafe,
  buildWindowsSandboxConfig,
  evaluateWindowsSandboxGate,
  evaluateWindowsSandboxPrepGate,
  validateWindowsSandboxConfig,
} from "./real-windows-sandbox-plan.mjs";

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

  await test("compuerta de aislamiento real: evaluación pura y pin de binario", async () => {
    const loopbackInterfaces = {
      lo: [{ address: "127.0.0.1", family: "IPv4", internal: true }],
    };
    const base = {
      env: { TRACE_OPENCODE_REAL_OPT_IN: "1", TRACE_OPENCODE_ISOLATED_ENV: "1" },
      platform: "linux",
      uid: 1000,
      interfaces: loopbackInterfaces,
      routes: [],
    };
    const allowed = evaluateStaticIsolationPreflight(base);
    assert.equal(allowed.allowed, true);
    assert.equal(allowed.code, "isolation_preflight_ok");
    assert.equal(evaluateStaticIsolationPreflight({ ...base, env: {} }).code, "real_binary_opt_in_required");
    assert.equal(
      evaluateStaticIsolationPreflight({ ...base, env: { TRACE_OPENCODE_REAL_OPT_IN: "1" } }).code,
      "isolated_environment_ack_required",
    );
    assert.equal(
      evaluateStaticIsolationPreflight({ ...base, platform: "win32" }).code,
      "isolation_unverified_platform",
    );
    assert.equal(evaluateStaticIsolationPreflight({ ...base, uid: 0 }).code, "non_root_user_required");
    assert.equal(
      evaluateStaticIsolationPreflight({
        ...base,
        interfaces: {
          ...loopbackInterfaces,
          eth0: [{ address: "192.0.2.10", family: "IPv4", internal: false }],
        },
      }).code,
      "non_loopback_interface_present",
    );
    assert.equal(
      evaluateStaticIsolationPreflight({ ...base, routes: null }).code,
      "network_routes_unverifiable",
    );
    assert.equal(
      evaluateStaticIsolationPreflight({
        ...base,
        routes: [{ family: 4, iface: "eth0", default: true }],
      }).code,
      "default_route_present",
    );
    assert.equal(
      evaluateStaticIsolationPreflight({
        ...base,
        routes: [{ family: 4, iface: "eth0", default: false }],
      }).code,
      "non_loopback_route_present",
    );
    assert.equal(
      evaluateStaticIsolationPreflight({
        ...base,
        routes: [{ family: 6, iface: "lo", default: true }],
      }).allowed,
      true,
    );

    const ipv4Routes = parseProcNetRoute(
      "Iface Destination Gateway Flags RefCnt Use Metric Mask MTU Window IRTT\n" +
        "eth0 00000000 0101A8C0 0003 0 0 0 00000000 0 0 0\n" +
        "lo 0000007F 00000000 0001 0 0 0 000000FF 0 0 0\n",
    );
    assert.equal(ipv4Routes.length, 2);
    assert.equal(ipv4Routes[0].default, true);
    assert.equal(ipv4Routes[0].iface, "eth0");
    assert.equal(ipv4Routes[1].default, false);
    const ipv6Routes = parseProcNetIpv6Route(
      "00000000000000000000000000000000 00 00000000000000000000000000000000 00 " +
        "00000000000000000000000000000000 00000100 00000000 00000000 00000001 lo\n",
    );
    assert.equal(ipv6Routes.length, 1);
    assert.equal(ipv6Routes[0].default, true);
    assert.equal(ipv6Routes[0].iface, "lo");

    const syntheticBinary = path.join(tempRoot, "synthetic-opencode-pin");
    fs.writeFileSync(syntheticBinary, "poc-synthetic-binary-only");
    if (process.platform !== "win32") fs.chmodSync(syntheticBinary, 0o755);
    const digest = sha256Hex(Buffer.from("poc-synthetic-binary-only", "utf8"));
    assert.equal(
      verifyPinnedBinary({ binaryPath: syntheticBinary, expectedSha256: digest }).ok,
      true,
    );
    assert.equal(
      verifyPinnedBinary({ binaryPath: syntheticBinary, expectedSha256: "0".repeat(64) }).code,
      "real_binary_hash_mismatch",
    );
    assert.equal(
      verifyPinnedBinary({ binaryPath: "relative/path", expectedSha256: digest }).code,
      "real_binary_path_required",
    );
  });

  await test("compuerta de aislamiento real: script bloquea por defecto sin ejecutar centinela", async () => {
    const marker = path.join(tempRoot, "sentinel-ran.marker");
    const sentinel =
      process.platform === "win32"
        ? path.join(tempRoot, "sentinel-opencode.cmd")
        : path.join(tempRoot, "sentinel-opencode");
    if (process.platform === "win32") {
      fs.writeFileSync(sentinel, `@echo off\r\necho ran > "${marker}"\r\n`);
    } else {
      fs.writeFileSync(sentinel, `#!/bin/sh\ntouch "${marker}"\n`);
      fs.chmodSync(sentinel, 0o755);
    }
    const script = path.join(scriptDir, "check-real-opencode-isolation.mjs");
    const baseEnv = {
      SystemRoot: process.env.SystemRoot ?? "",
      WINDIR: process.env.WINDIR ?? "",
      SystemDrive: process.env.SystemDrive ?? "",
      TEMP: tmpDir,
      TMP: tmpDir,
      TMPDIR: tmpDir,
    };
    const noFlags = spawnSync(process.execPath, [script], {
      encoding: "utf8",
      windowsHide: true,
      env: baseEnv,
    });
    assert.equal(noFlags.status, REAL_ISOLATION_EXIT_BLOCKED);
    assert.match(`${noFlags.stdout ?? ""}${noFlags.stderr ?? ""}`, /real_binary_opt_in_required/);
    assert.equal(fs.existsSync(marker), false);

    const optIn = spawnSync(process.execPath, [script], {
      encoding: "utf8",
      windowsHide: true,
      env: {
        ...baseEnv,
        TRACE_OPENCODE_REAL_OPT_IN: "1",
        TRACE_OPENCODE_ISOLATED_ENV: "1",
        TRACE_OPENCODE_REAL_BIN: sentinel,
        TRACE_OPENCODE_REAL_SHA256: sha256Hex(fs.readFileSync(sentinel)),
      },
    });
    assert.equal(fs.existsSync(marker), false);
    if (process.platform === "win32") {
      assert.equal(optIn.status, REAL_ISOLATION_EXIT_BLOCKED);
      assert.match(`${optIn.stdout ?? ""}${optIn.stderr ?? ""}`, /isolation_unverified_platform/);
    } else if (process.platform === "linux") {
      assert.ok(
        optIn.status === REAL_ISOLATION_EXIT_BLOCKED || optIn.status === 0,
        `estado inesperado de la compuerta: ${optIn.status}`,
      );
      assert.match(`${optIn.stdout ?? ""}${optIn.stderr ?? ""}`, /BLOQUEADO|PREFLIGHT_OK/);
    } else {
      assert.equal(optIn.status, REAL_ISOLATION_EXIT_BLOCKED);
    }
  });

  await test("arnés Docker real: opt-in bloqueado por defecto y especificación aislada", async () => {
    assert.equal(evaluateRealDockerOptIn({}).allowed, false);
    assert.equal(evaluateRealDockerOptIn({}).code, "real_docker_opt_in_required");
    assert.equal(
      evaluateRealDockerOptIn({ TRACE_OPENCODE_REAL_DOCKER_OPT_IN: "1" }).allowed,
      true,
    );
    const args = buildRealDockerRunArgs({
      image: REAL_DOCKER_IMAGE_DEFAULT,
      containerName: "trace-opencode-poc-0123456789ab",
      mountDir: path.join(tempRoot, "trace-opencode-docker-mount"),
      outDir: path.join(tempRoot, "trace-opencode-docker-out"),
    });
    const plan = assertRealDockerRunArgsSafe(args);
    assert.equal(plan.safe, true);
    assert.equal(plan.code, "docker_run_args_safe");
    assert.equal(args[args.indexOf("--network") + 1], "none");
    assert.ok(args.includes("--read-only"));
    assert.ok(args.includes("--cap-drop"));
    assert.ok(args.includes("ALL"));
    assert.ok(!args.includes("-p") && !args.includes("--publish"));
    assert.ok(!args.some((token) => String(token).includes("docker.sock")));
    assert.equal(assertRealDockerRunArgsSafe([...args, "-p", "8080:8080"]).safe, false);
    assert.equal(assertRealDockerRunArgsSafe([...args, "--privileged"]).safe, false);

    const baseEnv = {
      SystemRoot: process.env.SystemRoot ?? "",
      WINDIR: process.env.WINDIR ?? "",
      SystemDrive: process.env.SystemDrive ?? "",
      TEMP: tmpDir,
      TMP: tmpDir,
      TMPDIR: tmpDir,
    };
    const blocked = spawnSync(
      process.execPath,
      [path.join(scriptDir, "run-real-opencode-docker.mjs")],
      { encoding: "utf8", windowsHide: true, env: baseEnv },
    );
    assert.equal(blocked.status, REAL_DOCKER_BLOCKED_EXIT);
    assert.match(`${blocked.stdout ?? ""}${blocked.stderr ?? ""}`, /real_docker_opt_in_required/);

    const prepBlocked = spawnSync(
      process.execPath,
      [path.join(scriptDir, "prepare-real-opencode-image.mjs")],
      { encoding: "utf8", windowsHide: true, env: baseEnv },
    );
    assert.equal(prepBlocked.status, REAL_DOCKER_BLOCKED_EXIT);
    assert.match(`${prepBlocked.stdout ?? ""}${prepBlocked.stderr ?? ""}`, /real_docker_prep_opt_in_required/);
  });

  await test("Windows Sandbox: plan puro, red desactivada, mappings read-only y staging mínimo sin perfiles", async () => {
    const base = {
      env: { [WINDOWS_SANDBOX_OPT_IN_ENV]: "1" },
      platform: "win32",
      sandboxAvailable: true,
      binaryPinned: true,
    };
    assert.equal(evaluateWindowsSandboxGate(base).allowed, true);
    assert.equal(evaluateWindowsSandboxGate(base).code, "windows_sandbox_preflight_ok");
    assert.equal(
      evaluateWindowsSandboxGate({ ...base, env: {} }).code,
      "real_windows_sandbox_opt_in_required",
    );
    assert.equal(
      evaluateWindowsSandboxGate({ ...base, platform: "linux" }).code,
      "windows_sandbox_host_windows_required",
    );
    assert.equal(
      evaluateWindowsSandboxGate({ ...base, sandboxAvailable: false }).code,
      "windows_sandbox_unavailable",
    );
    assert.equal(
      evaluateWindowsSandboxGate({ ...base, binaryPinned: false }).code,
      "windows_sandbox_binary_pin_required",
    );
    assert.equal(
      evaluateWindowsSandboxPrepGate({ env: {}, platform: "win32", sandboxAvailable: true }).code,
      "real_windows_sandbox_prep_opt_in_required",
    );
    assert.equal(
      evaluateWindowsSandboxPrepGate({
        env: { [WINDOWS_SANDBOX_PREP_OPT_IN_ENV]: "1" },
        platform: "win32",
        sandboxAvailable: false,
      }).code,
      "windows_sandbox_unavailable",
    );
    assert.equal(
      evaluateWindowsSandboxPrepGate({
        env: { [WINDOWS_SANDBOX_PREP_OPT_IN_ENV]: "1" },
        platform: "linux",
        sandboxAvailable: true,
      }).code,
      "windows_sandbox_host_windows_required",
    );
    assert.equal(
      evaluateWindowsSandboxPrepGate({
        env: { [WINDOWS_SANDBOX_PREP_OPT_IN_ENV]: "1" },
        platform: "win32",
        sandboxAvailable: true,
      }).allowed,
      true,
    );

    const stageDir = "C:\\trace-opencode-winlab-test\\stage";
    const xml = buildWindowsSandboxConfig({ stageDir });
    const valid = validateWindowsSandboxConfig(xml, { stageDir });
    assert.equal(valid.safe, true);
    assert.equal(valid.code, "windows_sandbox_config_safe");
    assert.match(xml, /<Networking>Disable<\/Networking>/);
    assert.match(xml, /<VGpu>Disable<\/VGpu>/);
    assert.match(xml, /<ClipboardRedirection>Disable<\/ClipboardRedirection>/);
    assert.match(xml, /<AudioInput>Disable<\/AudioInput>/);
    assert.match(xml, /<VideoInput>Disable<\/VideoInput>/);
    assert.match(xml, /<PrinterRedirection>Disable<\/PrinterRedirection>/);
    assert.match(xml, /<ProtectedClient>Enable<\/ProtectedClient>/);
    assert.equal((xml.match(/<ReadOnly>true<\/ReadOnly>/g) ?? []).length, 3);
    assert.equal((xml.match(/<MappedFolder>/g) ?? []).length, 3);
    for (const expected of ["C:\\TRACE\\lab", "C:\\TRACE\\tools", "C:\\TRACE\\opencode"]) {
      assert.ok(xml.includes(`<SandboxFolder>${expected}</SandboxFolder>`));
    }
    for (const name of ["lab", "tools", "opencode"]) {
      assert.ok(xml.includes(`<HostFolder>${path.win32.join(stageDir, name)}</HostFolder>`));
    }
    assert.ok(!xml.includes("Users\\Admin"));
    assert.ok(!xml.includes(".ssh") && !xml.includes(".aws") && !xml.includes(".config"));
    assert.equal(
      validateWindowsSandboxConfig(
        xml.replace("<Networking>Disable</Networking>", "<Networking>Enable</Networking>"),
        { stageDir },
      ).safe,
      false,
    );
    assert.equal(
      validateWindowsSandboxConfig(xml.replace("<ReadOnly>true</ReadOnly>", "<ReadOnly>false</ReadOnly>"), {
        stageDir,
      }).code,
      "windows_sandbox_mapping_writable",
    );
    assert.equal(
      validateWindowsSandboxConfig(
        xml.replace(
          `<HostFolder>${path.win32.join(stageDir, "lab")}</HostFolder>`,
          "<HostFolder>C:\\Users\\Admin</HostFolder>",
        ),
        { stageDir },
      ).safe,
      false,
    );
    assert.equal(
      validateWindowsSandboxConfig(
        xml.replace("C:\\Windows\\System32\\cmd.exe /k C:\\TRACE\\lab\\guest.cmd", "C:\\Windows\\System32\\cmd.exe"),
        { stageDir },
      ).code,
      "windows_sandbox_logon_command_invalid",
    );

    assert.equal(assertWindowsSandboxStageFilesSafe().safe, true);
    const joined = WINDOWS_SANDBOX_ALLOWED_STAGE_FILES.join("|").toLowerCase();
    for (const forbidden of [".ssh", ".aws", ".azure", ".config", "credential", "cookie", "login data", "ntuser"]) {
      assert.ok(!joined.includes(forbidden), forbidden);
    }
    assert.equal(
      assertWindowsSandboxStageFilesSafe([
        ...WINDOWS_SANDBOX_ALLOWED_STAGE_FILES,
        "C:\\Users\\Admin\\.ssh\\id_rsa",
      ]).safe,
      false,
    );
    assert.equal(
      assertWindowsSandboxStageFilesSafe(
        WINDOWS_SANDBOX_ALLOWED_STAGE_FILES.filter((file) => !file.endsWith("opencode.exe")),
      ).code,
      "windows_sandbox_stage_files_incomplete",
    );

    for (const name of [
      "real-windows-sandbox-plan.mjs",
      "check-real-opencode-windows-sandbox.mjs",
      "prepare-real-opencode-windows-sandbox.mjs",
      "run-real-opencode-windows-sandbox.mjs",
      "run-real-opencode-windows-sandbox-guest.mjs",
    ]) {
      const syntax = spawnSync(process.execPath, ["--check", path.join(scriptDir, name)], {
        encoding: "utf8",
        windowsHide: true,
      });
      assert.equal(syntax.status, 0, `${name}: ${syntax.stderr ?? ""}`);
    }
  });

  await test("Windows Sandbox: compuertas por defecto bloqueadas sin lanzar Sandbox ni leer configuración", async () => {
    const baseEnv = {
      SystemRoot: process.env.SystemRoot ?? "",
      WINDIR: process.env.WINDIR ?? "",
      SystemDrive: process.env.SystemDrive ?? "",
      TEMP: tmpDir,
      TMP: tmpDir,
      TMPDIR: tmpDir,
    };
    const launchBlocked = spawnSync(
      process.execPath,
      [path.join(scriptDir, "run-real-opencode-windows-sandbox.mjs")],
      {
        encoding: "utf8",
        windowsHide: true,
        env: { ...baseEnv, TRACE_OPENCODE_WINDOWS_SANDBOX_CONFIG: path.join(tempRoot, "missing.wsb") },
      },
    );
    assert.equal(launchBlocked.status, WINDOWS_SANDBOX_BLOCKED_EXIT);
    assert.match(`${launchBlocked.stdout ?? ""}${launchBlocked.stderr ?? ""}`, /real_windows_sandbox_opt_in_required/);
    assert.equal(fs.existsSync(path.join(tempRoot, "missing.wsb")), false);

    const prepBlocked = spawnSync(
      process.execPath,
      [path.join(scriptDir, "prepare-real-opencode-windows-sandbox.mjs")],
      {
        encoding: "utf8",
        windowsHide: true,
        env: {
          ...baseEnv,
          TRACE_OPENCODE_WINDOWS_BIN: path.join(tempRoot, "synthetic-opencode.exe"),
          TRACE_OPENCODE_WINDOWS_BIN_SHA256: "0".repeat(64),
        },
      },
    );
    assert.equal(prepBlocked.status, WINDOWS_SANDBOX_BLOCKED_EXIT);
    assert.match(`${prepBlocked.stdout ?? ""}${prepBlocked.stderr ?? ""}`, /real_windows_sandbox_prep_opt_in_required/);

    const checkBlocked = spawnSync(
      process.execPath,
      [path.join(scriptDir, "check-real-opencode-windows-sandbox.mjs")],
      { encoding: "utf8", windowsHide: true, env: baseEnv },
    );
    assert.equal(checkBlocked.status, WINDOWS_SANDBOX_BLOCKED_EXIT);
    assert.match(`${checkBlocked.stdout ?? ""}${checkBlocked.stderr ?? ""}`, /real_windows_sandbox_opt_in_required/);

    const checkOptIn = spawnSync(
      process.execPath,
      [path.join(scriptDir, "check-real-opencode-windows-sandbox.mjs")],
      {
        encoding: "utf8",
        windowsHide: true,
        env: { ...baseEnv, [WINDOWS_SANDBOX_OPT_IN_ENV]: "1" },
      },
    );
    assert.ok(checkOptIn.status === 0 || checkOptIn.status === WINDOWS_SANDBOX_BLOCKED_EXIT);
    if (checkOptIn.status === WINDOWS_SANDBOX_BLOCKED_EXIT) {
      assert.match(`${checkOptIn.stdout ?? ""}${checkOptIn.stderr ?? ""}`, /BLOQUEADO/);
    }

    const invalidConfig = path.join(tempRoot, "invalid-config.wsb");
    fs.writeFileSync(
      invalidConfig,
      "<Configuration><Networking>Enable</Networking><VGpu>Disable</VGpu></Configuration>",
      "utf8",
    );
    const launchInvalid = spawnSync(
      process.execPath,
      [path.join(scriptDir, "run-real-opencode-windows-sandbox.mjs")],
      {
        encoding: "utf8",
        windowsHide: true,
        env: {
          ...baseEnv,
          [WINDOWS_SANDBOX_OPT_IN_ENV]: "1",
          TRACE_OPENCODE_WINDOWS_SANDBOX_CONFIG: invalidConfig,
        },
      },
    );
    assert.equal(launchInvalid.status, WINDOWS_SANDBOX_BLOCKED_EXIT);
    assert.match(`${launchInvalid.stdout ?? ""}${launchInvalid.stderr ?? ""}`, /BLOQUEADO/);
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
