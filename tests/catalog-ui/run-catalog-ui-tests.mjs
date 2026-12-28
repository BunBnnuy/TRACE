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
const harnessRoot = path.join(repoRoot, "tests", "catalog-ui");

function stripComments(text) {
  return text.replace(/\/\*[\s\S]*?\*\//g, "").replace(/(^|[^:])\/\/.*$/gm, "$1");
}

function listFiles(dir, pattern) {
  const files = [];
  for (const entry of fs.readdirSync(dir, { withFileTypes: true })) {
    const full = path.join(dir, entry.name);
    if (entry.isDirectory()) files.push(...listFiles(full, pattern));
    else if (pattern.test(entry.name)) files.push(full);
  }
  return files;
}

function checkCssScoped() {
  const cssPath = path.join(repoRoot, "src", "features", "catalog", "catalog.css");
  const raw = fs.readFileSync(cssPath, "utf8");
  const withoutComments = raw.replace(/\/\*[\s\S]*?\*\//g, "");
  if (withoutComments.includes("@import")) {
    throw new Error("El CSS del catálogo no debe importar hojas globales.");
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
      if (!selector.includes(".trace-catalog")) {
        throw new Error(`Selector CSS no acotado al prefijo .trace-catalog: ${selector}`);
      }
    }
  }
  if (selectorCount === 0) throw new Error("No se encontraron selectores CSS del catálogo.");
  return selectorCount;
}

function checkBoundaries() {
  const featureDir = path.join(repoRoot, "src", "features", "catalog");
  const featureFiles = listFiles(featureDir, /\.(ts|tsx|css)$/);
  if (featureFiles.length === 0) throw new Error("No se encontraron archivos de producción del catálogo.");
  const forbiddenInFeature = [
    "@tauri-apps/",
    "plugin-shell",
    "plugin-fs",
    "plugin-http",
    "child_process",
    "XMLHttpRequest",
    "fetch(",
    "console.",
    "localStorage",
    "sessionStorage",
    "../lib/",
    "../../lib/",
    "private_root",
    "privateRoot",
    "RUTA_PRIVADA_9F3A",
    "PersonaPrivada",
    "C:\\\\",
  ];
  for (const file of featureFiles) {
    const ext = path.extname(file);
    const code =
      ext === ".css"
        ? fs.readFileSync(file, "utf8").replace(/\/\*[\s\S]*?\*\//g, "")
        : stripComments(fs.readFileSync(file, "utf8"));
    for (const token of forbiddenInFeature) {
      if (code.includes(token)) {
        throw new Error(
          `Frontera del feature violada en ${path.relative(repoRoot, file)}: ${token}`,
        );
      }
    }
  }

  const bridgePath = path.join(repoRoot, "src", "lib", "catalog.ts");
  const bridgeCode = stripComments(fs.readFileSync(bridgePath, "utf8"));
  for (const command of [
    "create_catalog_project",
    "update_catalog_project",
    "archive_catalog_project",
    "unarchive_catalog_project",
    "search_catalog_projects",
    "list_catalog_references",
    "verify_catalog_reference",
    "verify_catalog_project_references",
    "verify_all_catalog_references",
    "unlink_catalog_reference",
    "choose_and_register_catalog_session",
    "choose_and_register_catalog_incident",
    "open_catalog_reference_in_review",
  ]) {
    if (!bridgeCode.includes(command)) {
      throw new Error(`src/lib/catalog.ts no invoca el comando ${command}.`);
    }
  }
  if (/\b(path|root|filePath|directory|selectedPath)\s*:/.test(bridgeCode)) {
    throw new Error("src/lib/catalog.ts no debe enviar rutas al backend.");
  }
  for (const forbidden of ["plugin-fs", "readDir", "private_root", "PersonaPrivada"]) {
    if (bridgeCode.includes(forbidden)) {
      throw new Error(`src/lib/catalog.ts contiene un patrón prohibido: ${forbidden}`);
    }
  }

  const backendDir = path.join(repoRoot, "src-tauri", "src", "catalog");
  const forbiddenInBackend = [
    "std::process::Command",
    "Command::new(",
    "reqwest",
    "TcpStream",
    "UdpSocket",
    "println!",
    "eprintln!",
    "dbg!",
    "read_dir",
    "WalkDir",
    "private_root",
  ];
  for (const name of ["mod.rs", "logic.rs", "windows.rs"]) {
    const file = path.join(backendDir, name);
    const code = stripComments(fs.readFileSync(file, "utf8"));
    for (const token of forbiddenInBackend) {
      if (code.includes(token)) {
        throw new Error(`Operación prohibida en backend (${name}): ${token}`);
      }
    }
    if (/\b(?:log|tracing)::/.test(code)) {
      throw new Error(`Operación de registro prohibida en backend (${name}).`);
    }
  }

  const catalogCargo = fs.readFileSync(
    path.join(repoRoot, "crates", "trace-catalog", "Cargo.toml"),
    "utf8",
  );
  if (/^\s*tauri\b/m.test(catalogCargo)) {
    throw new Error("trace-catalog debe seguir siendo independiente de Tauri.");
  }
  const cargo = fs.readFileSync(path.join(repoRoot, "src-tauri", "Cargo.toml"), "utf8");
  if (!cargo.includes('trace-catalog = { path = "../crates/trace-catalog" }')) {
    throw new Error("src-tauri/Cargo.toml no declara la dependencia local trace-catalog.");
  }
  const libRs = fs.readFileSync(path.join(repoRoot, "src-tauri", "src", "lib.rs"), "utf8");
  if (!libRs.includes("app.path().app_data_dir()")) {
    throw new Error("src-tauri/src/lib.rs no resuelve el directorio de datos de la aplicación.");
  }
  if (!libRs.includes("catalog::DATABASE_FILE_NAME")) {
    throw new Error("src-tauri/src/lib.rs no usa el nombre fijo de la base del catálogo.");
  }
  if (!libRs.includes("app.manage(manager)")) {
    throw new Error("src-tauri/src/lib.rs no gestiona CatalogManager.");
  }
  for (const command of [
    "create_catalog_project",
    "update_catalog_project",
    "archive_catalog_project",
    "unarchive_catalog_project",
    "search_catalog_projects",
    "list_catalog_references",
    "get_catalog_reference",
    "verify_catalog_reference",
    "verify_catalog_project_references",
    "verify_all_catalog_references",
    "unlink_catalog_reference",
    "choose_and_register_catalog_session",
    "choose_and_register_catalog_incident",
    "open_catalog_reference_in_review",
  ]) {
    if (!libRs.includes(`catalog::${command}`)) {
      throw new Error(`src-tauri/src/lib.rs no registra ${command}.`);
    }
  }

  const app = fs.readFileSync(path.join(repoRoot, "src", "App.tsx"), "utf8");
  const sidebar = fs.readFileSync(
    path.join(repoRoot, "src", "components", "Sidebar.tsx"),
    "utf8",
  );
  if (!app.includes('view === "projects"') || !app.includes("<ProjectsPage")) {
    throw new Error("src/App.tsx no integra la vista de Proyectos.");
  }
  if (!sidebar.includes('onSelectView("projects")') || !sidebar.includes("Proyectos")) {
    throw new Error("src/components/Sidebar.tsx no ofrece la entrada Proyectos.");
  }

  return {
    featureFiles: featureFiles.length,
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
  throw new Error("No se encontró Chrome o Edge para la prueba headless sin escritorio.");
}

function mimeFor(filePath) {
  if (filePath.endsWith(".html")) return "text/html; charset=utf-8";
  if (filePath.endsWith(".js")) return "text/javascript; charset=utf-8";
  if (filePath.endsWith(".css")) return "text/css; charset=utf-8";
  if (filePath.endsWith(".json")) return "application/json; charset=utf-8";
  if (filePath.endsWith(".png")) return "image/png";
  return "application/octet-stream";
}

async function main() {
  const checks = checkBoundaries();
  console.log(
    `Comprobaciones estáticas OK: ${checks.selectors} selectores CSS acotados, ${checks.featureFiles} archivos de feature sin Tauri ni rutas, backend de catálogo sin logs ni escaneo.`,
  );

  const tempRoot = fs.mkdtempSync(path.join(os.tmpdir(), "trace-catalog-ui-"));
  const outDir = path.join(tempRoot, "dist");
  const profileDir = path.join(tempRoot, "chrome-profile");
  fs.mkdirSync(profileDir, { recursive: true });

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
      console.error(stderr.slice(0, 3000));
      console.error(stdout.slice(0, 3000));
      process.exitCode = 1;
      return;
    }
    const decoded = Buffer.from(match[1], "base64").toString("utf-8");
    const results = JSON.parse(decoded);
    if (results.failed > 0) {
      console.error(
        `Catálogo UI: ${results.passed} superadas, ${results.failed} fallidas.`,
      );
      for (const error of results.errors) console.error(`- ${error}`);
      process.exitCode = 1;
    } else {
      console.log(
        `Catálogo UI OK: ${results.passed} pruebas superadas (sin escritorio, Chrome headless).`,
      );
      for (const name of results.completed) console.log(`- ${name}`);
    }
  } finally {
    fs.rmSync(tempRoot, { recursive: true, force: true });
  }
}

await main();
