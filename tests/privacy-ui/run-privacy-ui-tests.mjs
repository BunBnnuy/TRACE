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
const harnessRoot = scriptDir;
const featureDir = path.join(repoRoot, "src", "features", "privacy");

function listFeatureFiles(dir) {
  const files = [];
  for (const entry of fs.readdirSync(dir, { withFileTypes: true })) {
    const full = path.join(dir, entry.name);
    if (entry.isDirectory()) files.push(...listFeatureFiles(full));
    else if (/\.(ts|tsx|css)$/.test(entry.name)) files.push(full);
  }
  return files;
}

function checkCssScoped() {
  const cssPath = path.join(featureDir, "privacy.css");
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
      if (!selector.includes(".trace-privacy")) {
        throw new Error(`Selector CSS no acotado al prefijo del componente: ${selector}`);
      }
    }
  }
  if (selectorCount === 0) throw new Error("No se encontraron selectores CSS del componente.");
  return selectorCount;
}

function checkBoundaries() {
  const files = listFeatureFiles(featureDir);
  if (files.length === 0) throw new Error("No se encontraron archivos de producción del feature.");
  const forbiddenTokens = [
    "@tauri-apps/",
    "plugin-http",
    "plugin-fs",
    "child_process",
    "node:",
    "fetch(",
    "XMLHttpRequest",
    "WebSocket",
    "EventSource",
    "sendBeacon",
    "window.confirm",
    "window.alert",
    "window.prompt",
    "console.",
    "localStorage",
    "sessionStorage",
    "indexedDB",
    "document.cookie",
    "dangerouslySetInnerHTML",
    "innerHTML",
    "eval(",
    "new Function",
    "PersonaPrivada",
    "token-secreto-123",
    "step-999999",
    "captura-secreta-sintetica-no-debe-filtrarse",
  ];
  let importCount = 0;
  for (const file of files) {
    const text = fs.readFileSync(file, "utf8");
    const relative = path.relative(repoRoot, file);
    for (const token of forbiddenTokens) {
      if (text.includes(token)) {
        throw new Error(`Frontera del feature violada en ${relative}: ${token}`);
      }
    }
    if (!file.endsWith(".css")) {
      const importRe = /\bfrom\s+["']([^"']+)["']/g;
      let match;
      while ((match = importRe.exec(text))) {
        const specifier = match[1];
        importCount += 1;
        const allowed =
          specifier === "react" ||
          specifier.startsWith("./") ||
          specifier.startsWith("../");
        if (!allowed) {
          throw new Error(`Import externo no permitido en ${relative}: ${specifier}`);
        }
      }
    }
  }
  return {
    files: files.length,
    imports: importCount,
    selectors: checkCssScoped(),
  };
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
  throw new Error("No se encontró Chrome o Edge para la prueba de UI sin escritorio.");
}

function mimeFor(filePath) {
  if (filePath.endsWith(".html")) return "text/html; charset=utf-8";
  if (filePath.endsWith(".js")) return "text/javascript; charset=utf-8";
  if (filePath.endsWith(".css")) return "text/css; charset=utf-8";
  if (filePath.endsWith(".json")) return "application/json; charset=utf-8";
  if (filePath.endsWith(".svg")) return "image/svg+xml";
  return "application/octet-stream";
}

let server = null;
const tempRoot = fs.mkdtempSync(path.join(os.tmpdir(), "trace-privacy-ui-"));
const outDir = path.join(tempRoot, "dist");
const profileDir = path.join(tempRoot, "chrome-profile");
fs.mkdirSync(profileDir, { recursive: true });

try {
  const checks = checkBoundaries();
  console.log(
    `Comprobaciones estáticas OK: ${checks.files} archivos de feature, ${checks.imports} imports locales/React, ${checks.selectors} selectores CSS acotados; sin Tauri, red, almacenamiento ni APIs de escritorio.`,
  );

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
    "--virtual-time-budget=90000",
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
    }, 150000);
    child.on("error", (error) => {
      clearTimeout(timer);
      reject(error);
    });
    child.on("close", (exitCode) => {
      clearTimeout(timer);
      resolve({ stdout: stdoutText, stderr: stderrText, code: exitCode });
    });
  });

  const match = stdout.match(/<pre id="test-results">([^<]*)<\/pre>/);
  if (!match || !match[1]) {
    console.error("No se encontraron resultados en la salida de Chrome.");
    console.error(`Código Chrome: ${code}`);
    console.error(stderr.slice(0, 3000));
    console.error(stdout.slice(0, 3000));
    process.exitCode = 1;
  } else {
    const decoded = Buffer.from(match[1], "base64").toString("utf-8");
    const results = JSON.parse(decoded);
    if (results.failed > 0) {
      console.error(
        `UI regiones sensibles: ${results.passed} superadas, ${results.failed} fallidas.`,
      );
      for (const error of results.errors) console.error(`- ${error}`);
      process.exitCode = 1;
    } else {
      console.log(
        `UI regiones sensibles OK: ${results.passed} pruebas superadas.`,
      );
      for (const name of results.completed) console.log(`- ${name}`);
    }
  }
} finally {
  if (server) server.close();
  fs.rmSync(tempRoot, { recursive: true, force: true });
}
