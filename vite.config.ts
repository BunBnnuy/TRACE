import { defineConfig } from "vite";
import react from "@vitejs/plugin-react";

// La configuración es intencionalmente fija: Tauri carga el frontend en el
// puerto 1420 y falla si ese puerto ya está ocupado.
export default defineConfig({
  plugins: [react()],
  clearScreen: false,
  server: {
    port: 1420,
    strictPort: true,
    watch: {
      ignored: ["**/src-tauri/**"],
    },
  },
  build: {
    target: "es2022",
  },
});
