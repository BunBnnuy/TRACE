#!/usr/bin/env node
// Compuerta Windows Sandbox, solo preflight: NO arranca Sandbox, VMs, servicios,
// Docker, OpenCode ni ningún proceso hijo. Por defecto queda bloqueada (78).
import {
  WINDOWS_SANDBOX_BLOCKED_EXIT,
  detectWindowsSandboxHost,
  evaluateWindowsSandboxGate,
} from "./real-windows-sandbox-plan.mjs";

function main() {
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
    console.error(
      `BLOQUEADO (${gate.code}): Windows Sandbox no está disponible para ejecutar el laboratorio; no se arrancó nada ni se leyó el binario.`,
    );
    process.exitCode = WINDOWS_SANDBOX_BLOCKED_EXIT;
    return;
  }
  console.log("PREFLIGHT_OK: Windows Sandbox disponible y opt-in explícito; esta compuerta no arranca la VM.");
  console.log("Prepara el staging y usa run-real-opencode-windows-sandbox.mjs según REAL-OPENCODE-WINDOWS-SANDBOX.md.");
}

main();
