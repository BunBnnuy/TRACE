import crypto from "node:crypto";
import fs from "node:fs";
import os from "node:os";
import path from "node:path";

export const REAL_ISOLATION_EXIT_BLOCKED = 78;
export const LOOPBACK_INTERFACE = "lo";

/**
 * Compuerta pura de aislamiento para ejecutar el binario real de OpenCode.
 * No conoce ni arranca el binario: solo autoriza si el entorno declara opt-in
 * explícito y demuestra una red Linux con únicamente loopback y sin rutas.
 */
export function evaluateStaticIsolationPreflight({
  env = {},
  platform = process.platform,
  uid = null,
  interfaces = {},
  routes = null,
} = {}) {
  const checks = [];
  const pass = (name) => checks.push({ name, ok: true });
  const fail = (name, code) => {
    checks.push({ name, ok: false, code });
    return { allowed: false, code, checks };
  };

  if (env?.TRACE_OPENCODE_REAL_OPT_IN !== "1") {
    return fail("opt_in", "real_binary_opt_in_required");
  }
  pass("opt_in");
  if (env?.TRACE_OPENCODE_ISOLATED_ENV !== "1") {
    return fail("isolated_env_ack", "isolated_environment_ack_required");
  }
  pass("isolated_env_ack");
  if (platform !== "linux") {
    return fail("platform", "isolation_unverified_platform");
  }
  pass("platform");
  if (!Number.isInteger(uid) || uid <= 0) {
    return fail("non_root", "non_root_user_required");
  }
  pass("non_root");

  const names = Object.keys(interfaces ?? {});
  if (names.length === 0 || names.some((name) => name !== LOOPBACK_INTERFACE)) {
    return fail("interfaces", "non_loopback_interface_present");
  }
  const addresses = Object.values(interfaces).flat();
  if (addresses.length === 0 || addresses.some((address) => address?.internal !== true)) {
    return fail("loopback_only", "non_loopback_address_present");
  }
  pass("loopback_only");

  if (!Array.isArray(routes)) {
    return fail("routes", "network_routes_unverifiable");
  }
  // En un network namespace con solo `lo`, el kernel puede publicar una ruta
  // IPv6 por defecto unreachable sobre `lo`; no sale del host. Una ruta por
  // defecto o cualquier ruta por una interfaz distinta de `lo` sí bloquea.
  if (routes.some((route) => route?.default === true && route?.iface !== LOOPBACK_INTERFACE)) {
    return fail("routes", "default_route_present");
  }
  if (routes.some((route) => typeof route?.iface !== "string" || route.iface.length === 0 || route.iface !== LOOPBACK_INTERFACE)) {
    return fail("routes", "non_loopback_route_present");
  }
  pass("routes");

  return { allowed: true, code: "isolation_preflight_ok", checks };
}

export function parseProcNetRoute(text) {
  const lines = String(text).split(/\r?\n/).filter((line) => line.trim().length > 0);
  return lines.slice(1).map((line) => {
    const columns = line.trim().split(/\s+/);
    const destination = columns[1] ?? "";
    const mask = columns[7] ?? "";
    return {
      family: 4,
      iface: columns[0] ?? "",
      destination,
      mask,
      default: destination === "00000000" && mask === "00000000",
    };
  });
}

export function parseProcNetIpv6Route(text) {
  const lines = String(text).split(/\r?\n/).filter((line) => line.trim().length > 0);
  return lines.map((line) => {
    const columns = line.trim().split(/\s+/);
    const destination = columns[0] ?? "";
    const prefix = columns[1] ?? "";
    return {
      family: 6,
      iface: columns[9] ?? "",
      destination,
      prefix,
      default: /^0+$/.test(destination) && /^0+$/.test(prefix),
    };
  });
}

export function readLinuxNetworkRoutes(fsModule = fs) {
  try {
    const ipv4 = fsModule.readFileSync("/proc/net/route", "utf8");
    const ipv6 = fsModule.readFileSync("/proc/net/ipv6_route", "utf8");
    return [...parseProcNetRoute(ipv4), ...parseProcNetIpv6Route(ipv6)];
  } catch {
    return null;
  }
}

export function verifyPinnedBinary({
  binaryPath,
  expectedSha256,
  fsModule = fs,
  cryptoModule = crypto,
  requireExecutable = process.platform !== "win32",
} = {}) {
  if (typeof expectedSha256 !== "string" || !/^[0-9a-f]{64}$/i.test(expectedSha256)) {
    return { ok: false, code: "real_binary_pin_required" };
  }
  if (typeof binaryPath !== "string" || !path.isAbsolute(binaryPath)) {
    return { ok: false, code: "real_binary_path_required" };
  }
  let initial;
  try {
    initial = fsModule.lstatSync(binaryPath);
  } catch {
    return { ok: false, code: "real_binary_inspection_failed" };
  }
  if (initial.isSymbolicLink() || !initial.isFile()) {
    return { ok: false, code: "real_binary_not_regular" };
  }
  if (requireExecutable && (initial.mode & 0o111) === 0) {
    return { ok: false, code: "real_binary_not_executable" };
  }
  let resolved;
  try {
    resolved = fsModule.realpathSync(binaryPath);
  } catch {
    return { ok: false, code: "real_binary_inspection_failed" };
  }
  let resolvedStat;
  try {
    resolvedStat = fsModule.lstatSync(resolved);
  } catch {
    return { ok: false, code: "real_binary_inspection_failed" };
  }
  if (
    resolvedStat.isSymbolicLink() ||
    !resolvedStat.isFile() ||
    (requireExecutable && (resolvedStat.mode & 0o111) === 0)
  ) {
    return { ok: false, code: "real_binary_not_regular" };
  }
  let descriptor;
  try {
    descriptor = fsModule.openSync(resolved, "r");
    const hash = cryptoModule.createHash("sha256");
    const buffer = Buffer.allocUnsafe(1024 * 1024);
    for (;;) {
      const read = fsModule.readSync(descriptor, buffer, 0, buffer.length, null);
      if (read === 0) break;
      hash.update(buffer.subarray(0, read));
    }
    const actual = hash.digest("hex");
    if (actual !== expectedSha256.toLowerCase()) {
      return { ok: false, code: "real_binary_hash_mismatch" };
    }
    return { ok: true, code: "real_binary_pin_ok" };
  } catch {
    return { ok: false, code: "real_binary_inspection_failed" };
  } finally {
    if (descriptor !== undefined) {
      try {
        fsModule.closeSync(descriptor);
      } catch {
        // sin salida con rutas ni contenido
      }
    }
  }
}

export function collectCurrentHostStaticInput(env = process.env) {
  return {
    env,
    platform: process.platform,
    uid: typeof process.getuid === "function" ? process.getuid() : null,
    interfaces: os.networkInterfaces(),
    routes: process.platform === "linux" ? readLinuxNetworkRoutes(fs) : null,
  };
}
