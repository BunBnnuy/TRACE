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
const harnessRoot = path.join(repoRoot, "tests", "replay-ui");
const tempRoot = fs.mkdtempSync(path.join(os.tmpdir(), "trace-replay-ui-"));
const outDir = path.join(tempRoot, "dist");

// Tamaño de la ronda gráfica (cliente 1280x820) y mínimo soportado por
// src-tauri/tauri.conf.json (minWidth 1024, minHeight 700).
const VIEWPORTS = [
  { name: "ronda 1280x820", width: 1280, height: 820 },
  { name: "mínima 1024x700", width: 1024, height: 700 },
];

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
  throw new Error("No se encontró Chrome o Edge para la prueba headless.");
}

function mimeFor(filePath) {
  if (filePath.endsWith(".html")) return "text/html; charset=utf-8";
  if (filePath.endsWith(".js")) return "text/javascript; charset=utf-8";
  if (filePath.endsWith(".css")) return "text/css; charset=utf-8";
  if (filePath.endsWith(".json")) return "application/json; charset=utf-8";
  if (filePath.endsWith(".png")) return "image/png";
  return "application/octet-stream";
}

function sleep(ms) {
  return new Promise((resolve) => setTimeout(resolve, ms));
}

async function waitForDevToolsUrl(child, state) {
  const started = Date.now();
  while (Date.now() - started < 15000) {
    const match = state.output.match(/DevTools listening on (ws:\/\/[^\s]+)/);
    if (match) return match[1];
    if (state.exited) {
      throw new Error(`Chrome headless terminó antes de abrir DevTools: ${state.output.slice(-2000)}`);
    }
    await sleep(50);
  }
  throw new Error(`Tiempo agotado esperando DevTools de Chrome: ${state.output.slice(-2000)}`);
}

async function findPageTarget(port) {
  const started = Date.now();
  let lastError = null;
  while (Date.now() - started < 8000) {
    try {
      const response = await fetch(`http://127.0.0.1:${port}/json/list`);
      if (response.ok) {
        const targets = await response.json();
        const page = targets.find((target) => target.type === "page" && target.webSocketDebuggerUrl);
        if (page) return page;
      }
    } catch (error) {
      lastError = error;
    }
    await sleep(100);
  }
  throw new Error(`No se encontró la página headless de Chrome: ${lastError ?? "sin objetivo page"}`);
}

function connectCdp(webSocketUrl) {
  return new Promise((resolve, reject) => {
    const socket = new WebSocket(webSocketUrl);
    const pending = new Map();
    let nextId = 1;
    socket.addEventListener("message", (event) => {
      let message;
      try {
        message = JSON.parse(String(event.data));
      } catch {
        return;
      }
      if (!message.id || !pending.has(message.id)) return;
      const request = pending.get(message.id);
      pending.delete(message.id);
      if (message.error) {
        request.reject(new Error(`CDP ${request.method}: ${message.error.message}`));
      } else {
        request.resolve(message.result);
      }
    });
    socket.addEventListener("open", () => {
      resolve({
        send(method, params = {}) {
          return new Promise((requestResolve, requestReject) => {
            const id = nextId++;
            pending.set(id, { resolve: requestResolve, reject: requestReject, method });
            socket.send(JSON.stringify({ id, method, params }));
          });
        },
        close() {
          try {
            socket.close();
          } catch {
            // Ignorar cierre ya cerrado.
          }
        },
      });
    });
    socket.addEventListener("error", () => {
      reject(new Error("No se pudo conectar al WebSocket de DevTools de Chrome headless."));
    });
  });
}

async function runViewportSuite(chrome, url, viewport, index) {
  const profileDir = path.join(tempRoot, `chrome-profile-${index}`);
  fs.mkdirSync(profileDir, { recursive: true });
  const child = spawn(
    chrome,
    [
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
      "--remote-debugging-port=0",
      `--user-data-dir=${profileDir}`,
      "about:blank",
    ],
    {
      windowsHide: true,
      stdio: ["ignore", "pipe", "pipe"],
    },
  );

  const state = { output: "", exited: false };
  child.stdout.on("data", (chunk) => {
    state.output += chunk.toString("utf-8");
  });
  child.stderr.on("data", (chunk) => {
    state.output += chunk.toString("utf-8");
  });
  child.on("close", () => {
    state.exited = true;
  });

  let cdp = null;
  try {
    const browserUrl = await waitForDevToolsUrl(child, state);
    const port = new URL(browserUrl).port;
    const target = await findPageTarget(port);
    cdp = await connectCdp(target.webSocketDebuggerUrl);
    await cdp.send("Page.enable");
    await cdp.send("Runtime.enable");
    await cdp.send("Emulation.setDeviceMetricsOverride", {
      width: viewport.width,
      height: viewport.height,
      deviceScaleFactor: 1,
      mobile: false,
      screenWidth: viewport.width,
      screenHeight: viewport.height,
    });
    await cdp.send("Page.navigate", {
      url: `${url}?viewport=${viewport.width}x${viewport.height}`,
    });

    const started = Date.now();
    let results = null;
    while (Date.now() - started < 90000) {
      const evaluation = await cdp.send("Runtime.evaluate", {
        expression: `(() => {
          const node = document.getElementById("test-results");
          return node ? node.textContent : "";
        })()`,
        returnByValue: true,
      });
      const encoded = evaluation?.result?.value;
      if (typeof encoded === "string" && encoded.length > 0) {
        results = JSON.parse(Buffer.from(encoded, "base64").toString("utf-8"));
        break;
      }
      await sleep(100);
    }
    if (!results) {
      throw new Error(`Tiempo agotado ejecutando la suite headless (${viewport.name}).`);
    }
    return results;
  } finally {
    if (cdp) cdp.close();
    if (!state.exited) {
      child.kill();
      await new Promise((resolve) => {
        const timeout = setTimeout(resolve, 3000);
        child.once("close", () => {
          clearTimeout(timeout);
          resolve();
        });
      });
    }
    await sleep(50);
    fs.rmSync(profileDir, { recursive: true, force: true });
  }
}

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

  let totalPassed = 0;
  const failures = [];
  const completed = [];
  try {
    for (const [index, viewport] of VIEWPORTS.entries()) {
      const results = await runViewportSuite(chrome, url, viewport, index);
      totalPassed += results.passed;
      for (const name of results.completed) {
        completed.push(`[${viewport.name}] ${name}`);
      }
      for (const error of results.errors) {
        failures.push(`[${viewport.name}] ${error}`);
      }
      if (results.failed === 0) {
        console.log(`UI retroactiva ${viewport.name}: ${results.passed} superadas.`);
      }
    }
  } finally {
    await new Promise((resolve) => server.close(resolve));
  }

  if (failures.length > 0) {
    console.error(`UI retroactiva: ${totalPassed} superadas, ${failures.length} fallidas.`);
    for (const error of failures) console.error(`- ${error}`);
    process.exitCode = 1;
  } else {
    console.log(`UI retroactiva OK: ${totalPassed} pruebas superadas.`);
    for (const name of completed) console.log(`- ${name}`);
  }
} finally {
  fs.rmSync(tempRoot, { recursive: true, force: true });
}
