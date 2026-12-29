#!/usr/bin/env node
// Compuerta opt-in, solo preflight: NO arranca OpenCode ni ningún proceso hijo.
// Por defecto queda bloqueada; ver REAL-OPENCODE-ISOLATED.md.
import fs from "node:fs";
import {
  REAL_ISOLATION_EXIT_BLOCKED,
  collectCurrentHostStaticInput,
  evaluateStaticIsolationPreflight,
  verifyPinnedBinary,
} from "./real-isolation.mjs";

function main() {
  const staticResult = evaluateStaticIsolationPreflight(collectCurrentHostStaticInput(process.env));
  if (!staticResult.allowed) {
    console.error(
      `BLOQUEADO (${staticResult.code}): aislamiento no verificado; no se arrancó OpenCode ni se inspeccionó el binario.`,
    );
    process.exitCode = REAL_ISOLATION_EXIT_BLOCKED;
    return;
  }

  const pinned = verifyPinnedBinary({
    binaryPath: process.env.TRACE_OPENCODE_REAL_BIN,
    expectedSha256: process.env.TRACE_OPENCODE_REAL_SHA256,
    fsModule: fs,
  });
  if (!pinned.ok) {
    console.error(`BLOQUEADO (${pinned.code}): binario real no fijado; no se arrancó OpenCode.`);
    process.exitCode = REAL_ISOLATION_EXIT_BLOCKED;
    return;
  }

  console.log("PREFLIGHT_OK: aislamiento estático y pin del binario verificados.");
  console.log("Esta compuerta no ejecuta OpenCode; seguir el protocolo manual de REAL-OPENCODE-ISOLATED.md.");
}

main();
