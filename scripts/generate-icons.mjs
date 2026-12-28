import { execFileSync } from "node:child_process";
import { cpSync, existsSync, mkdirSync, mkdtempSync, rmSync } from "node:fs";
import { tmpdir } from "node:os";
import { dirname, join } from "node:path";
import { fileURLToPath } from "node:url";

// Genera los iconos de TRACE (Tracie) a partir de la ilustración original
// docs/assets/trace.png, sin redibujarla ni modificar el original.
// El ICO multirresolución de Tauri incluye 16, 24, 32, 48, 64 y 256 px.
// Los recursos móviles (Android/iOS) y de Microsoft Store no se conservan
// porque este esqueleto solo empaqueta para Windows.
const projectRoot = join(dirname(fileURLToPath(import.meta.url)), "..");
const cliEntry = join(projectRoot, "node_modules", "@tauri-apps", "cli", "tauri.js");
const sourceIcon = join(projectRoot, "docs", "assets", "trace.png");
const outputDirectory = join(projectRoot, "src-tauri", "icons");
const publicDirectory = join(projectRoot, "public");
const desktopFiles = ["32x32.png", "128x128.png", "128x128@2x.png", "icon.ico"];

if (!existsSync(cliEntry)) {
  console.error("No se encontró @tauri-apps/cli. Ejecuta primero «npm ci».");
  process.exit(1);
}

if (!existsSync(sourceIcon)) {
  console.error("No se encontró la ilustración original docs/assets/trace.png.");
  process.exit(1);
}

const temporaryDirectory = mkdtempSync(join(tmpdir(), "trace-icons-"));

try {
  execFileSync(
    process.execPath,
    [cliEntry, "icon", sourceIcon, "--output", temporaryDirectory],
    { cwd: projectRoot, stdio: "inherit" },
  );

  mkdirSync(outputDirectory, { recursive: true });
  for (const file of desktopFiles) {
    cpSync(join(temporaryDirectory, file), join(outputDirectory, file));
  }

  mkdirSync(publicDirectory, { recursive: true });
  cpSync(join(temporaryDirectory, "32x32.png"), join(publicDirectory, "favicon.png"));

  console.log(`Iconos de Windows y favicon actualizados desde ${sourceIcon}`);
} finally {
  rmSync(temporaryDirectory, { recursive: true, force: true });
}
