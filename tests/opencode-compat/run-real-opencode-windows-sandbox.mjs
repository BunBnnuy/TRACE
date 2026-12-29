#!/usr/bin/env node
// Lanzador opt-in del laboratorio Windows Sandbox. Por defecto bloquea (78)
// antes de leer archivos, ejecutar WindowsSandbox.exe o tocar perfiles.
import fs from "node:fs";
import path from "node:path";
import { spawnSync } from "node:child_process";
import {
  WINDOWS_SANDBOX_BLOCKED_EXIT,
  WINDOWS_SANDBOX_OPT_IN_ENV,
  detectWindowsSandboxHost,
  evaluateWindowsSandboxGate,
  validateWindowsSandboxConfig,
} from "./real-windows-sandbox-plan.mjs";

function blocked(code) {
  console.error(`BLOQUEADO (${code}): no se lanzó Windows Sandbox.`);
  process.exitCode = WINDOWS_SANDBOX_BLOCKED_EXIT;
}

function main() {
  if (process.env[WINDOWS_SANDBOX_OPT_IN_ENV] !== "1") {
    blocked("real_windows_sandbox_opt_in_required");
    return;
  }
  const configPath = process.env.TRACE_OPENCODE_WINDOWS_SANDBOX_CONFIG;
  if (
    typeof configPath !== "string" ||
    configPath.length === 0 ||
    !path.isAbsolute(configPath) ||
    !configPath.toLowerCase().endsWith(".wsb")
  ) {
    blocked("windows_sandbox_config_required");
    return;
  }
  let configText;
  try {
    const stat = fs.lstatSync(configPath);
    if (stat.isSymbolicLink() || !stat.isFile()) {
      blocked("windows_sandbox_config_not_regular");
      return;
    }
    configText = fs.readFileSync(configPath, "utf8");
  } catch {
    blocked("windows_sandbox_config_unreadable");
    return;
  }
  const validation = validateWindowsSandboxConfig(configText, {
    stageDir: path.dirname(configPath),
  });
  if (!validation.safe) {
    blocked(validation.code);
    return;
  }
  const host = detectWindowsSandboxHost({
    platform: process.platform,
    env: process.env,
  });
  const gate = evaluateWindowsSandboxGate({
    env: process.env,
    platform: process.platform,
    sandboxAvailable: host.available,
    binaryPinned: true,
  });
  if (!gate.allowed) {
    blocked(gate.code);
    return;
  }
  const launched = spawnSync(host.executablePath, [configPath], {
    windowsHide: false,
    stdio: "ignore",
  });
  if (launched.error || launched.status !== 0) {
    console.error("ERROR (windows_sandbox_launch_failed)");
    process.exitCode = 1;
    return;
  }
  console.log("WINDOWS_SANDBOX_LAUNCHED");
}

main();
