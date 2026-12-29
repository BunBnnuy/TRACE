#!/usr/bin/env node
// Preparación separada (requiere red pública y Docker local):
// - jala la imagen oficial Node fijada por digest;
// - descarga el paquete npm oficial @opencode/cli-linux-x64@2.6.7;
// - verifica integridad SHA-512/SHA-1 del tarball y SHA-256 del binario;
// - construye una imagen local mínima (sin datos del proyecto) con etiquetas
//   verificables para el arnés Docker opt-in.
import crypto from "node:crypto";
import fs from "node:fs";
import os from "node:os";
import path from "node:path";
import { spawnSync } from "node:child_process";

const NODE_IMAGE = "node:22.12.0-bookworm-slim";
const NODE_DIGEST = "sha256:35531c52ce27b6575d69755c73e65d4468dba93a25644eed56dc12879cae9213";
const EXPECTED_PACKAGE = "@opencode/cli-linux-x64";
const EXPECTED_VERSION = "2.6.7";
const EXPECTED_INTEGRITY =
  "sha512-4pfpm0qmYurFPWJe30ev/hw6BTub0mgdLkBgqukTsQxwOh/DIF0erJsB0mSbT6VSMJS8i/ZyHlMOQVAvSfbvRA==";
const EXPECTED_SHASUM = "0efad9896ba8caf580d9948a201fec92a217a8a0";
const EXPECTED_BINARY_SHA256 = "e92f7128630d206bd32ae5a8e9adfed106b1c97082ffdc591e742ae6a396d34f";
const IMAGE_NAME = process.env.TRACE_OPENCODE_DOCKER_IMAGE ?? "trace-opencode-poc:2.6.7-local";
const DOCKER = process.env.DOCKER ?? "docker";
const TAR = process.env.TAR ?? "tar";

function run(program, args, options = {}) {
  const result = spawnSync(program, args, {
    encoding: "utf8",
    windowsHide: true,
    maxBuffer: 8 * 1024 * 1024,
    ...options,
  });
  if (result.error) throw new Error(`${path.basename(program)}_launch_failed`);
  return result;
}

function requireOk(result, label) {
  if (result.status !== 0) {
    throw new Error(`${label}_failed`);
  }
  return result;
}

async function download(url) {
  const response = await fetch(url, {
    headers: { "user-agent": "TRACE-offline-poc-prep" },
  });
  if (!response.ok) throw new Error(`download_failed_status_${response.status}`);
  return Buffer.from(await response.arrayBuffer());
}

async function main() {
  if (process.env.TRACE_OPENCODE_DOCKER_PREP_OPT_IN !== "1") {
    console.error("BLOQUEADO (real_docker_prep_opt_in_required): ejecutar solo como preparación explícita.");
    process.exitCode = 78;
    return;
  }
  const pull = run(DOCKER, ["pull", NODE_IMAGE]);
  requireOk(pull, "docker_pull_node");
  const digestsText = requireOk(
    run(DOCKER, ["image", "inspect", NODE_IMAGE, "--format", "{{json .RepoDigests}}"]),
    "docker_inspect_node",
  ).stdout.trim();
  const digests = JSON.parse(digestsText);
  if (!Array.isArray(digests) || !digests.includes(`node@${NODE_DIGEST}`)) {
    throw new Error("node_image_digest_mismatch");
  }

  const metadata = JSON.parse(
    (await download(`https://registry.npmjs.org/${EXPECTED_PACKAGE}/${EXPECTED_VERSION}`)).toString("utf8"),
  );
  if (
    metadata.name !== EXPECTED_PACKAGE ||
    metadata.version !== EXPECTED_VERSION ||
    metadata.dist?.integrity !== EXPECTED_INTEGRITY ||
    metadata.dist?.shasum !== EXPECTED_SHASUM ||
    typeof metadata.dist?.tarball !== "string" ||
    !metadata.dist.tarball.startsWith(`https://registry.npmjs.org/${EXPECTED_PACKAGE}/-/`)
  ) {
    throw new Error("npm_metadata_mismatch");
  }
  const tarball = await download(metadata.dist.tarball);
  const integrity = `sha512-${crypto.createHash("sha512").update(tarball).digest("base64")}`;
  const shasum = crypto.createHash("sha1").update(tarball).digest("hex");
  if (integrity !== EXPECTED_INTEGRITY || shasum !== EXPECTED_SHASUM) {
    throw new Error("npm_tarball_integrity_mismatch");
  }

  const tempRoot = fs.mkdtempSync(path.join(os.tmpdir(), "trace-opencode-image-prep-"));
  try {
    const tarballPath = path.join(tempRoot, "opencode-cli-linux-x64-2.6.7.tgz");
    const extractDir = path.join(tempRoot, "extract");
    const contextDir = path.join(tempRoot, "context");
    fs.writeFileSync(tarballPath, tarball);
    fs.mkdirSync(extractDir, { recursive: true });
    fs.mkdirSync(contextDir, { recursive: true });
    requireOk(
      run(TAR, ["-xzf", tarballPath, "-C", extractDir, "package/bin/opencode"]),
      "tar_extract",
    );
    const binarySource = path.join(extractDir, "package", "bin", "opencode");
    const binaryBytes = fs.readFileSync(binarySource);
    const binarySha256 = crypto.createHash("sha256").update(binaryBytes).digest("hex");
    if (binarySha256 !== EXPECTED_BINARY_SHA256) {
      throw new Error("opencode_binary_sha256_mismatch");
    }
    fs.copyFileSync(binarySource, path.join(contextDir, "opencode"));
    fs.writeFileSync(
      path.join(contextDir, "Dockerfile"),
      [
        `FROM node@${NODE_DIGEST}`,
        `LABEL trace.poc="opencode-compat" trace.opencode.version="${EXPECTED_VERSION}" trace.opencode.binary.sha256="${EXPECTED_BINARY_SHA256}"`,
        "COPY opencode /opt/opencode/opencode",
        "RUN chmod 0755 /opt/opencode/opencode",
        "USER 1000:1000",
        "",
      ].join("\n"),
      "utf8",
    );
    requireOk(
      run(DOCKER, ["build", "--network", "none", "--pull=false", "--quiet", "-t", IMAGE_NAME, contextDir]),
      "docker_build",
    );
    const imageId = requireOk(
      run(DOCKER, ["image", "inspect", IMAGE_NAME, "--format", "{{.Id}}"]),
      "docker_inspect_built",
    ).stdout.trim();
    const labels = JSON.parse(
      requireOk(
        run(DOCKER, ["image", "inspect", IMAGE_NAME, "--format", "{{json .Config.Labels}}"]),
        "docker_inspect_labels",
      ).stdout.trim(),
    );
    const configuredUser = requireOk(
      run(DOCKER, ["image", "inspect", IMAGE_NAME, "--format", "{{.Config.User}}"]),
      "docker_inspect_user",
    ).stdout.trim();
    if (
      labels?.["trace.poc"] !== "opencode-compat" ||
      labels?.["trace.opencode.version"] !== EXPECTED_VERSION ||
      labels?.["trace.opencode.binary.sha256"] !== EXPECTED_BINARY_SHA256 ||
      configuredUser !== "1000:1000"
    ) {
      throw new Error("built_image_metadata_mismatch");
    }
    console.log(
      JSON.stringify({
        ok: true,
        image: IMAGE_NAME,
        imageId,
        nodeDigest: NODE_DIGEST,
        packageIntegrityVerified: true,
        binarySha256: EXPECTED_BINARY_SHA256,
      }),
    );
  } finally {
    fs.rmSync(tempRoot, { recursive: true, force: true });
  }
}

main().catch((error) => {
  console.error(`ERROR (${error instanceof Error ? error.message : String(error)})`);
  process.exitCode = 1;
});
