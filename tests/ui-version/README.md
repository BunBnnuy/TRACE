# Pruebas UI — versión en ejecución

Regresión headless de la versión mostrada en `Sidebar` y `StatusBar` de TRACE.

## Comandos (desde la raíz del repositorio)

```powershell
.\node_modules\.bin\tsc.cmd --noEmit --pretty false
.\node_modules\.bin\tsc.cmd -p tests\ui-version\tsconfig.json --noEmit --pretty false
node tests\ui-version\run-ui-version-tests.mjs
```

La prueba usa Vite, un mock de `@tauri-apps/api/core`, otro de `@tauri-apps/api/app`
(`getVersion`) y Chrome/Edge en modo headless con salida DOM. No abre ventanas
visibles, no usa red externa y elimina su directorio temporal al terminar.
