#!/usr/bin/env node
// Arnés opt-in para validar el binario Linux OpenCode 2.6.7 real dentro de un
// contenedor desechable --network none, no root, sin puertos, secretos, socket
// ni perfiles del host. Por defecto está bloqueado.
import assert from "node:assert/strict";
import crypto from "node:crypto";
import fs from "node:fs";
import os from "node:os";
import path from "node:path";
import { spawnSync } from "node:child_process";
import { fileURLToPath } from "node:url";
import {
  REAL_DOCKER_BLOCKED_EXIT,
  REAL_DOCKER_EXPECTED_BINARY_SHA256,
  REAL_DOCKER_IMAGE_DEFAULT,
  assertRealDockerRunArgsSafe,
  buildRealDockerRunArgs,
  evaluateRealDockerOptIn,
} from "./real-docker-plan.mjs";
import { runHelperJson } from "./poc-client.mjs";

const scriptDir = path.dirname(fileURLToPath(import.meta.url));
const repoRoot = path.resolve(scriptDir, "..", "..");
const DOCKER = process.env.DOCKER ?? "docker";
const image = process.env.TRACE_OPENCODE_DOCKER_IMAGE ?? REAL_DOCKER_IMAGE_DEFAULT;
const helperDir = path.join(scriptDir, "contract-helper");
const helperManifest = path.join(helperDir, "Cargo.toml");
const helperTarget =
  process.env.TRACE_OPENCODE_POC_TARGET_DIR ?? path.join(helperDir, "target");
const helperBinary = path.join(
  helperTarget,
  "debug",
  process.platform === "win32" ? "trace-opencode-contract-helper.exe" : "trace-opencode-contract-helper",
);

function runDocker(args, { timeout = 20000, allowFailure = false } = {}) {
  const result = spawnSync(DOCKER, args, {
    encoding: "utf8",
    windowsHide: true,
    timeout,
    maxBuffer: 16 * 1024 * 1024,
    env: process.env,
  });
  if (result.error) throw new Error(`docker_launch_failed`);
  if (!allowFailure && result.status !== 0) throw new Error(`docker_command_failed`);
  return result;
}

function buildContractHelper() {
  const cargo = process.env.CARGO ?? "cargo";
  const result = spawnSync(
    cargo,
    ["build", "--manifest-path", helperManifest, "--locked", "--offline", "--quiet"],
    {
      cwd: repoRoot,
      encoding: "utf8",
      windowsHide: true,
      env: {
        ...process.env,
        CARGO_NET_OFFLINE: "true",
        CARGO_TARGET_DIR: helperTarget,
      },
      timeout: 180000,
    },
  );
  if (result.error || result.status !== 0) throw new Error("contract_helper_build_failed");
}

function verifyPreparedImage() {
  const id = runDocker(["image", "inspect", image, "--format", "{{.Id}}"]).stdout.trim();
  const user = runDocker(["image", "inspect", image, "--format", "{{.Config.User}}"]).stdout.trim();
  const labels = JSON.parse(
    runDocker(["image", "inspect", image, "--format", "{{json .Config.Labels}}"]).stdout.trim(),
  );
  if (
    !id.startsWith("sha256:") ||
    user !== "1000:1000" ||
    labels?.["trace.poc"] !== "opencode-compat" ||
    labels?.["trace.opencode.version"] !== "2.6.7" ||
    labels?.["trace.opencode.binary.sha256"] !== REAL_DOCKER_EXPECTED_BINARY_SHA256
  ) {
    throw new Error("real_docker_image_unverified");
  }
}

function removeOwnContainer(containerName) {
  if (!containerName) return;
  try {
    runDocker(["rm", "-f", containerName], { allowFailure: true, timeout: 15000 });
  } catch {
    // solo se intenta retirar el nombre propio generado para esta ejecución
  }
}

async function main() {
  const optIn = evaluateRealDockerOptIn(process.env);
  if (!optIn.allowed) {
    console.error(`BLOQUEADO (${optIn.code}): no se ejecutó Docker ni OpenCode.`);
    process.exitCode = REAL_DOCKER_BLOCKED_EXIT;
    return;
  }

  let tempRoot;
  const ownedContainers = [];
  try {
    verifyPreparedImage();
    buildContractHelper();

    tempRoot = fs.mkdtempSync(path.join(os.tmpdir(), "trace-opencode-docker-"));
    const mountDir = path.join(tempRoot, "poc-mount");
    const outDir = path.join(tempRoot, "out");
    fs.mkdirSync(mountDir, { recursive: true });
    fs.mkdirSync(outDir, { recursive: true });

    const runContainer = ({ containerName, resultFile = "result.json", extraEnv = [] }) => {
      ownedContainers.push(containerName);
      const args = buildRealDockerRunArgs({
        image,
        containerName,
        mountDir,
        outDir,
        resultFile,
        extraEnv,
      });
      const plan = assertRealDockerRunArgsSafe(args);
      if (!plan.safe) throw new Error(`real_docker_plan_rejected:${plan.code}`);
      const run = runDocker(args, { timeout: 180000, allowFailure: true });
      const resultPath = path.join(outDir, resultFile);
      let result;
      if (fs.existsSync(resultPath)) {
        result = JSON.parse(fs.readFileSync(resultPath, "utf8"));
      }
      if (run.status !== 0) {
        const errors = Array.isArray(result?.errors) ? result.errors.join(",") : "no_result";
        throw new Error(`real_docker_container_failed:${run.status}:${errors.slice(0, 300)}`);
      }
      if (!result?.ok) {
        throw new Error(`real_docker_result_not_ok:${(result?.errors ?? []).join(",")}`);
      }
      return result;
    };

    const fixture = runHelperJson(
      helperBinary,
      ["fixture", "--out-dir", path.join(tempRoot, "fixture-gen")],
      { tempRoot },
    );
    fs.writeFileSync(path.join(mountDir, "fixture.json"), JSON.stringify(fixture), "utf8");
    for (const file of [
      "run-real-opencode-container.mjs",
      "mock-provider.mjs",
      "poc-client.mjs",
      "png-utils.mjs",
      "constants.mjs",
      "real-isolation.mjs",
    ]) {
      fs.copyFileSync(path.join(scriptDir, file), path.join(mountDir, file));
    }

    const safeContainerName = `trace-opencode-poc-${crypto.randomBytes(6).toString("hex")}`;
    const result = runContainer({ containerName: safeContainerName });
    const checks = result.checks;
    assert.equal(checks.version, "opencode v2.6.7");
    assert.equal(result.environment.user, 1000);
    assert.equal(checks.preflight.allowed, true);
    assert.deepEqual(checks.preflight.interfaces, ["lo"]);
    assert.equal(checks.info.status, 200);
    assert.equal(checks.info.noAuthStatus, 401);
    assert.equal(checks.info.wrongPasswordStatus, 401);
    assert.equal(checks.info.version, "2.6.7");
    assert.equal(checks.info.loopbackUrlsOnly, true);
    assert.equal(checks.session.status, 200);
    assert.equal(checks.prompt.status, 200);
    assert.equal(checks.waitStatus, 204);
    assert.equal(checks.messages.status, 200);
    assert.ok(checks.messages.assistantContentTypes.every((type) => type === "text"));
    assert.ok(checks.messages.assistantAgents.includes("trace-analysis"));
    assert.ok(
      checks.messages.assistantModels.some(
        (model) => model.providerID === "poc-local" && model.id === "poc-model",
      ),
    );
    assert.equal(checks.provider.allRequestsWithoutTools, true);
    const main = checks.provider.mainRequest;
    assert.ok(main.tools === null || (Array.isArray(main.tools) && main.tools.length === 0));
    assert.ok(!main.requestKeys.includes("tools"));
    assert.equal(main.imageSha256, fixture.selected_images[0].sha256);
    assert.equal(main.imageBytes, fixture.selected_images[0].bytes_len);
    assert.equal(main.contextJsonPresent, true);
    assert.equal(main.imageEvidenceIdPresent, true);
    assert.equal(main.unexpectedProjectTextPresent, false);
    assert.equal(checks.sentinel.pluginsIgnored, true);
    assert.equal(checks.sentinel.pluginMarkerExists, false);
    assert.ok(checks.oversize.status >= 400 && checks.oversize.status < 500);
    assert.equal(checks.oversize.providerCallsUnchanged, true);
    assert.ok([200, 204].includes(checks.deleteStatus));

    const responseFile = path.join(tempRoot, "response-from-real-opencode.json");
    fs.writeFileSync(responseFile, checks.assistantText, "utf8");
    const validated = runHelperJson(
      helperBinary,
      ["validate-response", "--package-dir", fixture.package_dir, "--response-file", responseFile],
      { tempRoot },
    );
    assert.equal(validated.ok, true, `respuesta real rechazada por TRACE: ${validated.error_code}`);

    const controlContainerName = `trace-opencode-poc-${crypto.randomBytes(6).toString("hex")}`;
    const control = runContainer({
      containerName: controlContainerName,
      resultFile: "control-result.json",
      extraEnv: ["TRACE_POC_PERMISSIVE_CONTROL=1"],
    });
    const controlTools = control.checks?.permissiveControl?.toolsAdvertisedWithoutRestrictions;
    assert.ok(Array.isArray(controlTools) && controlTools.length > 0);
    assert.ok(controlTools.includes("read"));
    assert.ok(controlTools.includes("shell"));
    assert.ok(controlTools.includes("webfetch"));
    assert.ok(controlTools.includes("execute"));
    assert.equal(control.checks.provider.allRequestsWithoutTools, false);
    assert.equal(control.checks.provider.mainRequest.requestKeys.includes("tools"), true);

    console.log(
      `ok - OpenCode real ${checks.version} en contenedor --network none; ` +
        `proveedor simulado pidió tools=${main.tools === null ? "ausente" : "0"}; ` +
        `PNG inline exacto; oversize HTTP=${checks.oversize.status}; ` +
        `TRACE validó ${validated.findings} hallazgos y ${validated.citations} citas.`,
    );
    console.log(
      `ok - control negativo sin restricciones: OpenCode real anunció ` +
        `${controlTools.length} herramientas (${controlTools.join(",")}); ` +
        "la configuración fija las elimina en la corrida principal.",
    );
  } finally {
    for (const name of ownedContainers) removeOwnContainer(name);
    if (tempRoot) fs.rmSync(tempRoot, { recursive: true, force: true });
  }
}

main().catch((error) => {
  console.error(`ERROR (${error instanceof Error ? error.message : String(error)})`);
  process.exitCode = 1;
});
