// Plan puro y compuerta por defecto para el laboratorio Windows Sandbox de
// OpenCode 2.6.7. No arranca procesos, servicios, VMs ni Sandbox: solo valida
// opt-in, disponibilidad local y el contenido XML/mapping seguro.
import fs from "node:fs";
import path from "node:path";

export const WINDOWS_SANDBOX_OPT_IN_ENV = "TRACE_OPENCODE_WINDOWS_SANDBOX_OPT_IN";
export const WINDOWS_SANDBOX_PREP_OPT_IN_ENV = "TRACE_OPENCODE_WINDOWS_SANDBOX_PREP_OPT_IN";
export const WINDOWS_SANDBOX_BLOCKED_EXIT = 78;
export const WINDOWS_SANDBOX_ROOT = "C:\\TRACE";
export const WINDOWS_SANDBOX_GUEST_ROOT = "C:\\TRACE\\lab";
export const WINDOWS_SANDBOX_TOOLS_ROOT = "C:\\TRACE\\tools";
export const WINDOWS_SANDBOX_OPENCODE_ROOT = "C:\\TRACE\\opencode";
export const WINDOWS_SANDBOX_LOGON_COMMAND =
  "C:\\Windows\\System32\\cmd.exe /k C:\\TRACE\\lab\\guest.cmd";
export const WINDOWS_SANDBOX_MAPPED_FOLDERS = Object.freeze([
  Object.freeze({ hostName: "lab", sandboxFolder: WINDOWS_SANDBOX_GUEST_ROOT }),
  Object.freeze({ hostName: "tools", sandboxFolder: WINDOWS_SANDBOX_TOOLS_ROOT }),
  Object.freeze({ hostName: "opencode", sandboxFolder: WINDOWS_SANDBOX_OPENCODE_ROOT }),
]);
export const WINDOWS_SANDBOX_LAB_SOURCE_FILES = Object.freeze([
  "run-real-opencode-windows-sandbox-guest.mjs",
  "mock-provider.mjs",
  "poc-client.mjs",
  "png-utils.mjs",
  "constants.mjs",
]);
export const WINDOWS_SANDBOX_LAB_STAGE_FILES = Object.freeze([
  ...WINDOWS_SANDBOX_LAB_SOURCE_FILES,
  "guest.cmd",
  "stage-manifest.json",
]);
export const WINDOWS_SANDBOX_TOOLS_STAGE_FILES = Object.freeze([
  "node.exe",
  "trace-opencode-contract-helper.exe",
]);
export const WINDOWS_SANDBOX_OPENCODE_STAGE_FILES = Object.freeze(["opencode.exe"]);
export const WINDOWS_SANDBOX_ALLOWED_STAGE_FILES = Object.freeze([
  ...WINDOWS_SANDBOX_LAB_STAGE_FILES.map((name) => `lab\\${name}`),
  ...WINDOWS_SANDBOX_TOOLS_STAGE_FILES.map((name) => `tools\\${name}`),
  ...WINDOWS_SANDBOX_OPENCODE_STAGE_FILES.map((name) => `opencode\\${name}`),
]);

export function detectWindowsSandboxHost({
  platform = process.platform,
  env = process.env,
  fsModule = fs,
} = {}) {
  const systemRoot = env?.SystemRoot ?? env?.WINDIR ?? "C:\\Windows";
  const executablePath = path.win32.join(systemRoot, "System32", "WindowsSandbox.exe");
  let available = false;
  if (platform === "win32") {
    try {
      const stat = fsModule.lstatSync(executablePath);
      available = !stat.isSymbolicLink() && stat.isFile();
    } catch {
      available = false;
    }
  }
  return {
    available,
    code: available ? "windows_sandbox_executable_present" : "windows_sandbox_unavailable",
    platform,
    executablePath,
  };
}

export function evaluateWindowsSandboxGate({
  env = {},
  platform = process.platform,
  sandboxAvailable = false,
  binaryPinned = true,
} = {}) {
  if (env?.[WINDOWS_SANDBOX_OPT_IN_ENV] !== "1") {
    return { allowed: false, code: "real_windows_sandbox_opt_in_required" };
  }
  if (platform !== "win32") {
    return { allowed: false, code: "windows_sandbox_host_windows_required" };
  }
  if (sandboxAvailable !== true) {
    return { allowed: false, code: "windows_sandbox_unavailable" };
  }
  if (binaryPinned !== true) {
    return { allowed: false, code: "windows_sandbox_binary_pin_required" };
  }
  return { allowed: true, code: "windows_sandbox_preflight_ok" };
}

export function evaluateWindowsSandboxPrepGate({
  env = {},
  platform = process.platform,
  sandboxAvailable = false,
} = {}) {
  if (env?.[WINDOWS_SANDBOX_PREP_OPT_IN_ENV] !== "1") {
    return { allowed: false, code: "real_windows_sandbox_prep_opt_in_required" };
  }
  if (platform !== "win32") {
    return { allowed: false, code: "windows_sandbox_host_windows_required" };
  }
  if (sandboxAvailable !== true) {
    return { allowed: false, code: "windows_sandbox_unavailable" };
  }
  return { allowed: true, code: "windows_sandbox_prep_preflight_ok" };
}

export function assertWindowsSandboxStageFilesSafe(files = WINDOWS_SANDBOX_ALLOWED_STAGE_FILES) {
  if (!Array.isArray(files) || files.length === 0) {
    return { safe: false, code: "windows_sandbox_stage_files_invalid" };
  }
  const allowed = new Set(WINDOWS_SANDBOX_ALLOWED_STAGE_FILES.map((value) => value.toLowerCase()));
  const seen = new Set();
  for (const file of files) {
    if (typeof file !== "string" || file.length === 0) {
      return { safe: false, code: "windows_sandbox_stage_files_invalid" };
    }
    if (
      path.win32.isAbsolute(file) ||
      file.includes("..") ||
      file.includes("/") ||
      file.includes("\0") ||
      !allowed.has(file.toLowerCase()) ||
      seen.has(file.toLowerCase())
    ) {
      return { safe: false, code: "windows_sandbox_stage_files_not_allowlisted" };
    }
    seen.add(file.toLowerCase());
  }
  if (seen.size !== WINDOWS_SANDBOX_ALLOWED_STAGE_FILES.length) {
    return { safe: false, code: "windows_sandbox_stage_files_incomplete" };
  }
  return { safe: true, code: "windows_sandbox_stage_files_safe" };
}

function normalizeWindowsStageDir(stageDir) {
  if (typeof stageDir !== "string" || stageDir.length === 0 || stageDir.includes("\0")) {
    throw new Error("windows_sandbox_stage_dir_invalid");
  }
  if (!/^[A-Za-z]:\\/.test(stageDir)) {
    throw new Error("windows_sandbox_stage_dir_absolute_required");
  }
  const normalized = path.win32.resolve(stageDir);
  if (!/^[A-Za-z]:\\/.test(normalized) || normalized.includes("..")) {
    throw new Error("windows_sandbox_stage_dir_invalid");
  }
  return normalized;
}

function xmlEscape(value) {
  return String(value)
    .replaceAll("&", "&amp;")
    .replaceAll("<", "&lt;")
    .replaceAll(">", "&gt;")
    .replaceAll('"', "&quot;")
    .replaceAll("'", "&apos;");
}

function xmlUnescape(value) {
  return String(value)
    .replaceAll("&lt;", "<")
    .replaceAll("&gt;", ">")
    .replaceAll("&quot;", '"')
    .replaceAll("&apos;", "'")
    .replaceAll("&amp;", "&");
}

export function buildWindowsSandboxConfig({ stageDir } = {}) {
  const stageRoot = normalizeWindowsStageDir(stageDir);
  const mapped = WINDOWS_SANDBOX_MAPPED_FOLDERS.map(({ hostName, sandboxFolder }) => {
    const hostFolder = path.win32.join(stageRoot, hostName);
    return [
      "    <MappedFolder>",
      `      <HostFolder>${xmlEscape(hostFolder)}</HostFolder>`,
      `      <SandboxFolder>${xmlEscape(sandboxFolder)}</SandboxFolder>`,
      "      <ReadOnly>true</ReadOnly>",
      "    </MappedFolder>",
    ].join("\n");
  }).join("\n");
  return [
    "<Configuration>",
    "  <VGpu>Disable</VGpu>",
    "  <Networking>Disable</Networking>",
    "  <ClipboardRedirection>Disable</ClipboardRedirection>",
    "  <AudioInput>Disable</AudioInput>",
    "  <VideoInput>Disable</VideoInput>",
    "  <PrinterRedirection>Disable</PrinterRedirection>",
    "  <ProtectedClient>Enable</ProtectedClient>",
    "  <MappedFolders>",
    mapped,
    "  </MappedFolders>",
    "  <LogonCommand>",
    `    <Command>${xmlEscape(WINDOWS_SANDBOX_LOGON_COMMAND)}</Command>`,
    "  </LogonCommand>",
    "</Configuration>",
    "",
  ].join("\n");
}

function singleTagValue(xml, tag) {
  const matches = [...xml.matchAll(new RegExp(`<${tag}>([\\s\\S]*?)</${tag}>`, "g"))];
  if (matches.length !== 1) return null;
  return xmlUnescape(matches[0][1]);
}

export function validateWindowsSandboxConfig(xml, { stageDir } = {}) {
  if (typeof xml !== "string" || xml.length === 0) {
    return { safe: false, code: "windows_sandbox_config_missing" };
  }
  if (typeof stageDir !== "string" || stageDir.length === 0) {
    return { safe: false, code: "windows_sandbox_stage_dir_required" };
  }
  let stageRoot;
  try {
    stageRoot = normalizeWindowsStageDir(stageDir).toLowerCase();
  } catch {
    return { safe: false, code: "windows_sandbox_stage_dir_invalid" };
  }
  const requiredSettings = {
    VGpu: "Disable",
    Networking: "Disable",
    ClipboardRedirection: "Disable",
    AudioInput: "Disable",
    VideoInput: "Disable",
    PrinterRedirection: "Disable",
    ProtectedClient: "Enable",
  };
  for (const [tag, expected] of Object.entries(requiredSettings)) {
    if (singleTagValue(xml, tag) !== expected) {
      return { safe: false, code: "windows_sandbox_setting_invalid", setting: tag };
    }
  }
  if (xml.includes("<Networking>Enable") || xml.includes("<Networking>Default")) {
    return { safe: false, code: "windows_sandbox_network_enabled" };
  }
  if (xml.includes("<ReadOnly>false</ReadOnly>")) {
    return { safe: false, code: "windows_sandbox_mapping_writable" };
  }
  const mappedBlocks = [...xml.matchAll(/<MappedFolder>([\s\S]*?)<\/MappedFolder>/g)].map(
    (match) => match[1],
  );
  if (mappedBlocks.length !== WINDOWS_SANDBOX_MAPPED_FOLDERS.length) {
    return { safe: false, code: "windows_sandbox_mapping_count_invalid" };
  }
  const expectedBySandbox = new Map(
    WINDOWS_SANDBOX_MAPPED_FOLDERS.map(({ hostName, sandboxFolder }) => [
      sandboxFolder.toLowerCase(),
      { hostName, sandboxFolder },
    ]),
  );
  const seenSandbox = new Set();
  for (const block of mappedBlocks) {
    const hostFolder = singleTagValue(block, "HostFolder");
    const sandboxFolder = singleTagValue(block, "SandboxFolder");
    const readOnly = singleTagValue(block, "ReadOnly");
    if (!hostFolder || !sandboxFolder || readOnly !== "true") {
      return { safe: false, code: "windows_sandbox_mapping_invalid" };
    }
    const expected = expectedBySandbox.get(sandboxFolder.toLowerCase());
    if (!expected || seenSandbox.has(expected.sandboxFolder.toLowerCase())) {
      return { safe: false, code: "windows_sandbox_mapping_folder_invalid" };
    }
    let normalizedHost;
    try {
      normalizedHost = path.win32.resolve(hostFolder);
    } catch {
      return { safe: false, code: "windows_sandbox_mapping_host_invalid" };
    }
    const expectedHost = path.win32.resolve(path.win32.join(stageRoot, expected.hostName));
    if (
      normalizedHost.toLowerCase() !== expectedHost.toLowerCase() ||
      path.win32.dirname(normalizedHost).toLowerCase() !== stageRoot
    ) {
      return { safe: false, code: "windows_sandbox_mapping_host_outside_stage" };
    }
    if (
      hostFolder.toLowerCase().includes(".ssh") ||
      hostFolder.toLowerCase().includes(".aws") ||
      hostFolder.toLowerCase().includes(".azure") ||
      hostFolder.toLowerCase().includes(".config") ||
      hostFolder.toLowerCase().includes("credentials")
    ) {
      return { safe: false, code: "windows_sandbox_mapping_secret_path" };
    }
    seenSandbox.add(expected.sandboxFolder.toLowerCase());
  }
  if (seenSandbox.size !== expectedBySandbox.size) {
    return { safe: false, code: "windows_sandbox_mapping_incomplete" };
  }
  const logonCommands = [...xml.matchAll(/<LogonCommand>/g)];
  const commandTags = [...xml.matchAll(/<Command>([\s\S]*?)<\/Command>/g)];
  if (logonCommands.length !== 1 || commandTags.length !== 1) {
    return { safe: false, code: "windows_sandbox_logon_command_invalid" };
  }
  if (xmlUnescape(commandTags[0][1]).trim() !== WINDOWS_SANDBOX_LOGON_COMMAND) {
    return { safe: false, code: "windows_sandbox_logon_command_invalid" };
  }
  return { safe: true, code: "windows_sandbox_config_safe" };
}

export function assertWindowsSandboxConfigSafe(xml, { stageDir } = {}) {
  const result = validateWindowsSandboxConfig(xml, { stageDir });
  if (!result.safe) {
    throw new Error(result.code);
  }
  return result;
}
