import fs from "node:fs";
import http from "node:http";
import os from "node:os";
import path from "node:path";
import { spawn } from "node:child_process";
import { fileURLToPath } from "node:url";
import { build } from "vite";
import react from "@vitejs/plugin-react";

const scriptDir = path.dirname(fileURLToPath(import.meta.url));
const repoRoot = path.resolve(scriptDir, "../..");
const harnessRoot = path.join(repoRoot, "tests", "repro-integration-ui");
const tempRoot = fs.mkdtempSync(path.join(os.tmpdir(), "trace-repro-integration-ui-"));
const outDir = path.join(tempRoot, "dist");
const profileDir = path.join(tempRoot, "chrome-profile");
fs.mkdirSync(profileDir, { recursive: true });

function findChrome() {
  const candidates = [
    process.env.CHROME_PATH,
    "C:\\Program Files\\Google\\Chrome\\Application\\chrome.exe",
    "C:\\Program Files (x86)\\Google\\Chrome\\Application\\chrome.exe",
    path.join(process.env.LOCALAPPDATA ?? "", "Google", "Chrome", "Application", "chrome.exe"),
    "C:\\Program Files\\Microsoft\\Edge\\Application\\msedge.exe",
    "C:\\Program Files (x86)\\Microsoft\\Edge\\Application\\msedge.exe",
  ].filter(Boolean);
  for (const candidate of candidates) {
    if (fs.existsSync(candidate)) return candidate;
  }
  throw new Error("No se encontró Chrome o Edge para la prueba de integración sin escritorio.");
}

function mimeFor(filePath) {
  if (filePath.endsWith(".html")) return "text/html; charset=utf-8";
  if (filePath.endsWith(".js")) return "text/javascript; charset=utf-8";
  if (filePath.endsWith(".css")) return "text/css; charset=utf-8";
  if (filePath.endsWith(".json")) return "application/json; charset=utf-8";
  if (filePath.endsWith(".png")) return "image/png";
  if (filePath.endsWith(".svg")) return "image/svg+xml";
  return "application/octet-stream";
}

let server = null;
try {
  await build({
    configFile: false,
    root: harnessRoot,
    base: "./",
    plugins: [react()],
    resolve: {
      alias: {
        "@tauri-apps/api/core": path.join(harnessRoot, "mock-core.ts"),
        "@tauri-apps/api/window": path.join(harnessRoot, "mock-window.ts"),
      },
    },
    build: {
      outDir,
      emptyOutDir: true,
      target: "es2022",
      rollupOptions: {
        input: path.join(harnessRoot, "ui-harness.html"),
      },
    },
    logLevel: "warn",
  });

  server = http.createServer((request, response) => {
    const requestUrl = new URL(request.url ?? "/", "http://127.0.0.1");
    let relative = decodeURIComponent(requestUrl.pathname);
    if (relative === "/") relative = "/ui-harness.html";
    const filePath = path.resolve(outDir, `.${relative}`);
    if (!filePath.startsWith(outDir)) {
      response.writeHead(403);
      response.end();
      return;
    }
    fs.readFile(filePath, (error, data) => {
      if (error) {
        response.writeHead(404);
        response.end("No encontrado");
        return;
      }
      response.writeHead(200, {
        "Content-Type": mimeFor(filePath),
        "Cache-Control": "no-store",
      });
      response.end(data);
    });
  });

  await new Promise((resolve) => server.listen(0, "127.0.0.1", resolve));
  const address = server.address();
  if (!address || typeof address === "string") {
    throw new Error("No se pudo iniciar el servidor local de la prueba.");
  }
  const url = `http://127.0.0.1:${address.port}/ui-harness.html`;
  const chrome = findChrome();
  const args = [
    "--headless=new",
    "--disable-gpu",
    "--no-sandbox",
    "--disable-dev-shm-usage",
    "--no-first-run",
    "--no-default-browser-check",
    "--disable-extensions",
    "--disable-background-networking",
    "--disable-component-update",
    "--disable-sync",
    "--metrics-recording-only",
    "--mute-audio",
    "--hide-scrollbars",
    `--user-data-dir=${profileDir}`,
    "--virtual-time-budget=60000",
    "--dump-dom",
    url,
  ];

  const { stdout, stderr, code } = await new Promise((resolve, reject) => {
    const child = spawn(chrome, args, {
      windowsHide: true,
      stdio: ["ignore", "pipe", "pipe"],
    });
    let stdoutText = "";
    let stderrText = "";
    child.stdout.on("data", (chunk) => {
      stdoutText += chunk.toString("utf-8");
    });
    child.stderr.on("data", (chunk) => {
      stderrText += chunk.toString("utf-8");
    });
    const timer = setTimeout(() => {
      child.kill();
      reject(new Error("Tiempo agotado ejecutando Chrome headless."));
    }, 90000);
    child.on("error", (error) => {
      clearTimeout(timer);
      reject(error);
    });
    child.on("close", (exitCode) => {
      clearTimeout(timer);
      resolve({ stdout: stdoutText, stderr: stderrText, code: exitCode });
    });
  });

  server.close();

  const match = stdout.match(/<pre id="test-results">([^<]*)<\/pre>/);
  if (!match || !match[1]) {
    console.error("No se encontraron resultados en la salida de Chrome.");
    console.error(`Código Chrome: ${code}`);
    console.error(stderr.slice(0, 2000));
    console.error(stdout.slice(0, 2000));
    process.exitCode = 1;
  } else {
    const decoded = Buffer.from(match[1], "base64").toString("utf-8");
    const results = JSON.parse(decoded);
    if (results.failed > 0) {
      console.error(
        `UI integración plan de reproducción: ${results.passed} superadas, ${results.failed} fallidas.`,
      );
      for (const error of results.errors) console.error(`- ${error}`);
      process.exitCode = 1;
    } else {
      console.log(
        `UI integración plan de reproducción OK: ${results.passed} pruebas superadas.`,
      );
      for (const name of results.completed) console.log(`- ${name}`);
    }
  }
} finally {
  if (server) server.close();
  fs.rmSync(tempRoot, { recursive: true, force: true });
}
