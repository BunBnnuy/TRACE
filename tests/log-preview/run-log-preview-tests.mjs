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
const harnessRoot = path.join(repoRoot, "tests", "log-preview");

function checkCssScoped() {
  const cssPath = path.join(repoRoot, "src", "features", "logs", "logPreview.css");
  const raw = fs.readFileSync(cssPath, "utf8");
  const withoutComments = raw.replace(/\/\*[\s\S]*?\*\//g, "");
  if (withoutComments.includes("@import")) {
    throw new Error("El CSS del feature no debe importar hojas globales.");
  }
  const headerPattern = /([^{}]+)\{/g;
  let match;
  let selectorCount = 0;
  while ((match = headerPattern.exec(withoutComments))) {
    const header = match[1].trim();
    if (!header || header.startsWith("@")) continue;
    if (/^(from|to|\d+(?:\.\d+)?%)$/i.test(header)) continue;
    for (const selector of header
      .split(",")
      .map((part) => part.trim())
      .filter(Boolean)) {
      selectorCount += 1;
      if (!selector.includes(".trace-logs-review")) {
        throw new Error(`Selector CSS no acotado al prefijo del componente: ${selector}`);
      }
    }
  }
  if (selectorCount === 0) throw new Error("No se encontraron selectores CSS del componente.");
  return selectorCount;
}

function checkNoProductionFixtures() {
  const featureDir = path.join(repoRoot, "src", "features", "logs");
  const forbidden = [
    "sintétic",
    "sintetic",
    "log-000001",
    "sesion-logs-sintetica",
    "seleccion-sintetica",
  ];
  for (const file of fs.readdirSync(featureDir)) {
    if (!/\.(ts|tsx|css)$/.test(file)) continue;
    const text = fs.readFileSync(path.join(featureDir, file), "utf8");
    const lower = text.toLowerCase();
    for (const token of forbidden) {
      if (lower.includes(token.toLowerCase())) {
        throw new Error(`Dato sintético o de prueba dentro de producción (${file}): ${token}`);
      }
    }
  }
}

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
  throw new Error("No se encontró Chrome o Edge para la prueba headless sin escritorio.");
}

function mimeFor(filePath) {
  if (filePath.endsWith(".html")) return "text/html; charset=utf-8";
  if (filePath.endsWith(".js")) return "text/javascript; charset=utf-8";
  if (filePath.endsWith(".css")) return "text/css; charset=utf-8";
  if (filePath.endsWith(".json")) return "application/json; charset=utf-8";
  return "application/octet-stream";
}

async function main() {
  const selectorCount = checkCssScoped();
  checkNoProductionFixtures();
  console.log(
    `Comprobaciones estáticas OK: ${selectorCount} selectores CSS acotados; sin datos sintéticos en producción.`,
  );

  const tempRoot = fs.mkdtempSync(path.join(os.tmpdir(), "trace-log-preview-"));
  const outDir = path.join(tempRoot, "dist");
  const profileDir = path.join(tempRoot, "chrome-profile");
  fs.mkdirSync(profileDir, { recursive: true });

  try {
    await build({
      configFile: false,
      root: harnessRoot,
      base: "./",
      plugins: [react()],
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

    const server = http.createServer((request, response) => {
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
      "--virtual-time-budget=30000",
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
      return;
    }
    const decoded = Buffer.from(match[1], "base64").toString("utf-8");
    const results = JSON.parse(decoded);
    if (results.failed > 0) {
      console.error(
        `Revisión de logs UI: ${results.passed} superadas, ${results.failed} fallidas.`,
      );
      for (const error of results.errors) console.error(`- ${error}`);
      process.exitCode = 1;
    } else {
      console.log(
        `Revisión de logs UI OK: ${results.passed} pruebas superadas (sin escritorio, Chrome headless).`,
      );
      for (const name of results.completed) console.log(`- ${name}`);
    }
  } finally {
    fs.rmSync(tempRoot, { recursive: true, force: true });
  }
}

await main();
