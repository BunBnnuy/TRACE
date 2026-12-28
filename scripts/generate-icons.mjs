import { execFileSync } from "node:child_process";
import { cpSync, existsSync, mkdirSync, mkdtempSync, rmSync } from "node:fs";
import { tmpdir } from "node:os";
import { dirname, join } from "node:path";
import { fileURLToPath } from "node:url";

// Genera los iconos de escritorio de Windows a partir del SVG fuente.
// Los recursos móviles (Android/iOS) y de Microsoft Store no se conservan
// porque este esqueleto solo empaqueta para Windows.
const projectRoot = join(dirname(fileURLToPath(import.meta.url)), "..");
const cliEntry = join(projectRoot, "node_modules", "@tauri-apps", "cli", "tauri.js");
const sourceIcon = join(projectRoot, "src-tauri", "icon-source.svg");
const outputDirectory = join(projectRoot, "src-tauri", "icons");
const desktopFiles = ["32x32.png", "128x128.png", "128x128@2x.png", "icon.ico"];

if (!existsSync(cliEntry)) {
  console.error("No se encontró @tauri-apps/cli. Ejecuta primero «npm ci».");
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

  console.log(`Iconos de Windows actualizados en ${outputDirectory}`);
} finally {
  rmSync(temporaryDirectory, { recursive: true, force: true });
}
