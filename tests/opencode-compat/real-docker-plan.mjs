export const REAL_DOCKER_OPT_IN_ENV = "TRACE_OPENCODE_REAL_DOCKER_OPT_IN";
export const REAL_DOCKER_BLOCKED_EXIT = 78;
export const REAL_DOCKER_IMAGE_DEFAULT = "trace-opencode-poc:2.6.7-local";
export const REAL_DOCKER_EXPECTED_BINARY_SHA256 =
  "e92f7128630d206bd32ae5a8e9adfed106b1c97082ffdc591e742ae6a396d34f";

export function evaluateRealDockerOptIn(env = process.env) {
  if (env?.[REAL_DOCKER_OPT_IN_ENV] !== "1") {
    return { allowed: false, code: "real_docker_opt_in_required" };
  }
  return { allowed: true, code: "real_docker_opt_in_ok" };
}

export function buildRealDockerRunArgs({
  image,
  containerName,
  mountDir,
  outDir,
  resultFile = "result.json",
  extraEnv = [],
}) {
  if (typeof image !== "string" || image.length === 0) {
    throw new Error("real_docker_image_required");
  }
  if (typeof containerName !== "string" || !/^trace-opencode-poc-[0-9a-f]{12}$/.test(containerName)) {
    throw new Error("real_docker_container_name_invalid");
  }
  if (!/^[A-Za-z0-9._-]+$/.test(resultFile)) {
    throw new Error("real_docker_result_file_invalid");
  }
  for (const dir of [mountDir, outDir]) {
    if (typeof dir !== "string" || dir.length === 0 || !dir.includes("trace-opencode-docker-")) {
      throw new Error("real_docker_temp_dir_required");
    }
  }
  const safeExtraEnv = Array.isArray(extraEnv)
    ? extraEnv.flatMap((entry) =>
        typeof entry === "string" && /^[A-Z][A-Z0-9_]*=[A-Za-z0-9._/-]*$/.test(entry)
          ? ["-e", entry]
          : (() => {
              throw new Error("real_docker_extra_env_invalid");
            })(),
      )
    : [];
  return [
    "run",
    "--rm",
    "--name",
    containerName,
    "--network",
    "none",
    "--user",
    "1000:1000",
    "--read-only",
    "--cap-drop",
    "ALL",
    "--security-opt",
    "no-new-privileges",
    "--tmpfs",
    "/tmp:rw,nosuid,nodev,size=512m",
    "--pids-limit",
    "256",
    "--mount",
    `type=bind,src=${mountDir},dst=/poc,readonly`,
    "--mount",
    `type=bind,src=${outDir},dst=/out`,
    "-e",
    "TRACE_POC_FIXTURE=/poc/fixture.json",
    "-e",
    `TRACE_POC_RESULT=/out/${resultFile}`,
    ...safeExtraEnv,
    image,
    "node",
    "/poc/run-real-opencode-container.mjs",
  ];
}

export function assertRealDockerRunArgsSafe(args) {
  const tokens = Array.isArray(args) ? args : [];
  const requiredPairs = [
    ["--network", "none"],
    ["--user", "1000:1000"],
  ];
  for (const [flag, value] of requiredPairs) {
    const index = tokens.indexOf(flag);
    if (index < 0 || tokens[index + 1] !== value) return { safe: false, code: `missing_${flag}` };
  }
  for (const token of ["--read-only", "--rm", "--cap-drop", "ALL", "--security-opt", "no-new-privileges"]) {
    if (!tokens.includes(token)) return { safe: false, code: `missing_${token}` };
  }
  const forbidden = [
    "--privileged",
    "--publish",
    "-p",
    "--pid",
    "--ipc",
    "--uts",
    "--network=host",
    "--network=bridge",
    "--net=host",
    "--net=bridge",
    "host",
    "/var/run/docker.sock",
    "/run/docker.sock",
  ];
  for (const token of tokens) {
    if (forbidden.includes(token)) return { safe: false, code: "forbidden_docker_argument" };
    if (token.startsWith("--publish=") || token.startsWith("--pid=") || token.startsWith("--ipc=")) {
      return { safe: false, code: "forbidden_docker_argument" };
    }
  }
  const mounts = tokens.filter((token, index) => tokens[index - 1] === "--mount");
  if (mounts.length !== 2) return { safe: false, code: "unexpected_mount_count" };
  if (!mounts.some((mount) => mount.endsWith(",dst=/poc,readonly"))) {
    return { safe: false, code: "poc_mount_not_readonly" };
  }
  if (!mounts.some((mount) => mount.endsWith(",dst=/out"))) {
    return { safe: false, code: "out_mount_missing" };
  }
  return { safe: true, code: "docker_run_args_safe" };
}
