# Pruebas UI · detección local de CLIs

Pruebas reproducibles sin escritorio del panel `src/features/cli-discovery/` y de su
acceso desde Configuración en `src/App.tsx`.

## Comandos (desde la raíz del repositorio)

```powershell
.\node_modules\.bin\tsc.cmd --noEmit --pretty false
.\node_modules\.bin\tsc.cmd -p tests\cli-discovery-ui\tsconfig.json --noEmit --pretty false
node tests\cli-discovery-ui\run-cli-discovery-ui-tests.mjs
```

La prueba usa fixtures sintéticos, un mock de `@tauri-apps/api/core`, Vite y
Chrome/Edge en modo headless con salida DOM. No abre ventanas visibles, no
ejecuta herramientas reales, no lee rutas privadas y elimina su directorio
temporal al terminar. Si el navegador no está en una ruta estándar, definir
`CHROME_PATH`.

## Cobertura

- Entrada visible a Configuración desde la navegación lateral y la barra
  superior; el panel no lanza detección, selector ni limpieza automáticamente.
- Copia explícita de detección frente a capacidades sin verificar, privacidad y
  ausencia de lenguaje de disponibilidad.
- Acción explícita `Detectar con PATH`, informe por proveedor en orden canónico,
  origen `PATH (entrada N)` / `Ubicación explícita N`, clase ejecutable/shim,
  selección por precedencia, orígenes repetidos, extensiones efectivas y
  diagnósticos con textos estáticos; refresco que reemplaza el informe.
- Selector nativo en modos `folders` y `files` limitado a `{ mode }`, conteo en
  memoria, cancelación, limpieza explícita y error de límite sin rutas.
- Errores estáticos con contadores, errores crudos del host convertidos en
  mensajes seguros y rechazo de informes con campos de ruta privados.
- Validadores TypeScript del contrato v0.1, catálogo completo de diagnósticos y
  textos, y comprobación de que el feature no importa Tauri ni usa red.
- Estado ocupado accesible (`aria-busy`, botones deshabilitados, región de
  estado) y liberación del estado del backend al desmontar el panel.
