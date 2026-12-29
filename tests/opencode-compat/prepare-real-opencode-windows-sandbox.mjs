#!/usr/bin/env node
// Preparación opt-in de un staging mínimo de solo lectura para Windows Sandbox.
// No arranca Windows Sandbox, VMs, Docker, servicios, OpenCode ni modelos.
// Requiere exclusivamente un binario oficial Windows 2.6.7 fijado por SHA-256.
import crypto from "node:crypto";
import fs from "node:fs";
import os from "node:os";
import path from "node:path";
import { spawnSync } from "node:child_process";
import { fileURLToPath } from "node:url";
import { verifyPinnedBinary } from "./real-isolation.mjs";
import {
  WINDOWS_SANDBOX_ALLOWED_STAGE_FILES,
  WINDOWS_SANDBOX_BLOCKED_EXIT,
  WINDOWS_SANDBOX_GUEST_ROOT,
  WINDOWS_SANDBOX_LAB_SOURCE_FILES,
  WINDOWS_SANDBOX_OPENCODE_ROOT,
  WINDOWS_SANDBOX_PREP_OPT_IN_ENV,
  WINDOWS_SANDBOX_ROOT,
  WINDOWS_SANDBOX_TOOLS_ROOT,
  assertWindowsSandboxConfigSafe,
  assertWindowsSandboxStageFilesSafe,
  buildWindowsSandboxConfig,
  detectWindowsSandboxHost,
  evaluateWindowsSandboxPrepGate,
} from "./real-windows-sandbox-plan.mjs";

const scriptDir = path.dirname(fileURLToPath(import.meta.url));
const repoRoot = path.resolve(scriptDir, "..", "..");
const helperDir = path.join(scriptDir, "contract-helper");
const helperManifest = path.join(helperDir, "Cargo.toml");
const targetDir =
  process.env.TRACE_OPENCODE_POC_TARGET_DIR ?? path.join(helperDir, "target");

function blocked(code) {
  console.error(`BLOQUEADO (${code}): no se creó staging ni se arrancó nada.`);
  process.exitCode = WINDOWS_SANDBOX_BLOCKED_EXIT;
}

function regularFile(filePath, code) {
  if (typeof filePath !== "string" || filePath.length === 0 || !path.isAbsolute(filePath)) {
    throw new Error(code);
  }
  let stat;
  try {
    stat = fs.lstatSync(filePath);
  } catch {
    throw new Error(code);
  }
  if (stat.isSymbolicLink() || !stat.isFile()) throw new Error(code);
  return stat;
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
        CARGO_TARGET_DIR: targetDir,
      },
    },
  );
  if (result.error || result.status !== 0) {
    throw new Error("contract_helper_build_failed");
  }
  const helper = path.join(targetDir, "debug", "trace-opencode-contract-helper.exe");
  regularFile(helper, "contract_helper_missing");
  return helper;
}

function makeReadOnlyTree(root) {
  for (const entry of fs.readdirSync(root, { withFileTypes: true })) {
    const entryPath = path.join(root, entry.name);
    if (entry.isDirectory()) {
      makeReadOnlyTree(entryPath);
    } else if (entry.isFile()) {
      fs.chmodSync(entryPath, 0o444);
    }
  }
}

function main() {
  const host = detectWindowsSandboxHost({ platform: process.platform, env: process.env });
  const gate = evaluateWindowsSandboxPrepGate({
    env: process.env,
    platform: process.platform,
    sandboxAvailable: host.available,
  });
  if (!gate.allowed) {
    blocked(gate.code);
    return;
  }

  const binaryPath = process.env.TRACE_OPENCODE_WINDOWS_BIN;
  const expectedSha256 = process.env.TRACE_OPENCODE_WINDOWS_BIN_SHA256;
  if (
    typeof binaryPath !== "string" ||
    !path.isAbsolute(binaryPath) ||
    !binaryPath.toLowerCase().endsWith(".exe")
  ) {
    blocked("windows_binary_path_required");
    return;
  }
  const pinned = verifyPinnedBinary({
    binaryPath,
    expectedSha256,
    fsModule: fs,
  });
  if (!pinned.ok) {
    blocked(pinned.code);
    return;
  }
  const nodeSource = process.env.TRACE_OPENCODE_WINDOWS_NODE ?? process.execPath;
  try {
    regularFile(nodeSource, "windows_node_missing");
  } catch (error) {
    blocked(error.message);
    return;
  }
  const allowlist = assertWindowsSandboxStageFilesSafe();
  if (!allowlist.safe) {
    blocked(allowlist.code);
    return;
  }

  let stageRoot;
  try {
    const helper = buildContractHelper();
    for (const name of WINDOWS_SANDBOX_LAB_SOURCE_FILES) {
      regularFile(path.join(scriptDir, name), "windows_sandbox_lab_file_missing");
    }
    regularFile(path.join(scriptDir, "windows-sandbox-guest.cmd"), "windows_sandbox_guest_cmd_missing");
    regularFile(helper, "contract_helper_missing");

    stageRoot = fs.mkdtempSync(path.join(os.tmpdir(), "trace-opencode-winlab-"));
    const labDir = path.join(stageRoot, "lab");
    const toolsDir = path.join(stageRoot, "tools");
    const opencodeDir = path.join(stageRoot, "opencode");
    for (const directory of [labDir, toolsDir, opencodeDir]) {
      fs.mkdirSync(directory, { recursive: true });
    }
    for (const name of WINDOWS_SANDBOX_LAB_SOURCE_FILES) {
      fs.copyFileSync(path.join(scriptDir, name), path.join(labDir, name));
    }
    fs.copyFileSync(
      path.join(scriptDir, "windows-sandbox-guest.cmd"),
      path.join(labDir, "guest.cmd"),
    );
    fs.copyFileSync(nodeSource, path.join(toolsDir, "node.exe"));
    fs.copyFileSync(helper, path.join(toolsDir, "trace-opencode-contract-helper.exe"));
    fs.copyFileSync(binaryPath, path.join(opencodeDir, "opencode.exe"));

    const manifestFiles = {};
    for (const relative of WINDOWS_SANDBOX_ALLOWED_STAGE_FILES) {
      if (relative === "lab\\stage-manifest.json") continue;
      const absolute = path.win32.join(stageRoot, relative);
      manifestFiles[relative] = sha256File(absolute);
    }
    const manifest = {
      schema: 1,
      expectedVersion: "opencode v2.6.7",
      sandboxRoot: WINDOWS_SANDBOX_ROOT,
      guestRoot: WINDOWS_SANDBOX_GUEST_ROOT,
      toolsRoot: WINDOWS_SANDBOX_TOOLS_ROOT,
      opencodeRoot: WINDOWS_SANDBOX_OPENCODE_ROOT,
      networking: "Disabled",
      mappedFoldersReadOnly: true,
      files: manifestFiles,
    };
    fs.writeFileSync(
      path.join(labDir, "stage-manifest.json"),
      `${JSON.stringify(manifest, null, 2)}\n`,
      "utf8",
    );
    const config = buildWindowsSandboxConfig({ stageDir: stageRoot });
    const validated = assertWindowsSandboxConfigSafe(config, { stageDir: stageRoot });
    if (!validated.safe) throw new Error(validated.code);
    const configPath = path.join(stageRoot, "trace-opencode-windows-sandbox.wsb");
    fs.writeFileSync(configPath, config, "utf8");
    for (const directory of [labDir, toolsDir, opencodeDir]) {
      makeReadOnlyTree(directory);
    }
    fs.chmodSync(configPath, 0o444);
    console.log(
      JSON.stringify(
        {
          ok: true,
          launched: false,
          stageDir: stageRoot,
          configPath,
          networking: "Disabled",
          mappedFoldersReadOnly: true,
          sandboxMappedFolders: ["C:\\TRACE\\lab", "C:\\TRACE\\tools", "C:\\TRACE\\opencode"],
          opencodeSha256: manifestFiles["opencode\\opencode.exe"],
          versionExpected: manifest.expectedVersion,
        },
        null,
        2,
      ),
    );
  } catch (error) {
    if (stageRoot) {
      try {
        fs.rmSync(stageRoot, { recursive: true, force: true });
      } catch {
        // sin salida con contenido sensible
      }
    }
    const code = error instanceof Error && /^[a-z0-9_]+$/.test(error.message)
      ? error.message
      : "windows_sandbox_stage_failed";
    console.error(`ERROR (${code})`);
    process.exitCode = 1;
  }
}

main();
