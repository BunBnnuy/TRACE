# Pruebas UI · integración de exportación de incidentes

Pruebas headless de la conexión entre `App`/`ReviewPage`, `IncidentExport`,
el puente `src/lib/incident.ts` y el contrato del backend Tauri. Usan fixtures
sintéticos y un mock de `@tauri-apps/api/core`; no abren ventanas visibles, no
usan el escritorio ni mueven el ratón.

## Comandos (desde la raíz del repositorio)

```powershell
.\node_modules\.bin\tsc.cmd --noEmit --pretty false
.\node_modules\.bin\tsc.cmd -p tests\incident-integration-ui\tsconfig.json --noEmit --pretty false
node tests\incident-integration-ui\run-incident-integration-ui-tests.mjs
```

La prueba headless limpia su directorio temporal y devuelve código distinto de
0 si alguna comprobación falla.

## Cobertura

- Paquete v0.3 abierto por token: panel de exportación montado en `ReviewPage`,
  miniaturas solicitadas solo por ID del catálogo, selección explícita de una
  captura, destino opaco por `choose_incident_destination` sin argumentos y
  exportación por `export_incident` con token y selección exactos.
- Paquete v0.2 con revisión persistida: bloqueo de exportación con cambios
  pendientes, guardado en `save_review` con token y envío posterior de la
  revisión guardada; selección vacía válida sin PNG.
- Destino inválido con apariencia de ruta rechazado sin mostrarlo; errores
  estáticos (`output_already_exists`), errores crudos traducidos a mensaje
  genérico, resultado fuera de contrato rechazado y reintento válido.
