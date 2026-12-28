# Integración combinada de revisión, logs y exportación

- Base: `da2c6b2` (`da2c6b218667265dbcdef67591875aa9167f419b`)
- Cherry-pick fuente: `515e680` (`515e680c8276a51480115d3b0b5efd1fd4a966cd`)
- Commit de integración (conflicto resuelto): `4b98006`
- Rama local: `t3/trace-012-unificar-exportacion-y-panel`
- Sin push y sin modificar otros worktrees.

## Alcance

- Se conservan los paneles de revisión de sesión, revisión de logs y exportación de incidentes en la misma vista, cada uno con su clave por token de sesión.
- `ReviewPage` mantiene el estado sucio combinado de notas y selección de logs, lo notifica al anfitrión y lo pasa a la exportación para bloquearla mientras haya cambios pendientes.
- El bloqueo de exportación se levanta al guardar o descartar notas, al guardar la selección de logs y al limpiar la selección. El cambio de sesión reinicia los paneles y el estado sucio tras confirmar el descarte.
- La exportación sigue excluyendo logs por defecto: no se preseleccionan entradas de log ni capturas, la petición solo contiene `selected_screenshots` y el backend mantiene la omisión de `app.log` y `logs.json` en paquete y ZIP.

## Resolución del conflicto

- `src/components/ReviewPage.tsx`: se conservan `LogReviewPanel`, `IncidentExportSection`, los estados `sessionDirty`/`logsDirty` y el callback combinado; la exportación recibe el estado sucio combinado además del indicador del anfitrión.
- El resto del cherry-pick se aplicó sin conflictos.

## Pruebas añadidas o ajustadas

- `tests/incident-integration-ui/ui-harness.tsx`: dos pruebas conjuntas nuevas:
  - ambos paneles visibles, bloqueo combinado por notas y por selección de logs, desbloqueo al descartar/guardar y exportación final sin logs ni capturas por defecto;
  - cambio de sesión con logs pendientes: confirmación de descarte, cancelación que conserva el bloqueo y apertura confirmada que reinicia los paneles.
- `tests/incident-integration-ui/mock-core.ts`: soporte del mock para los comandos de logs usados por el panel.
- `tests/log-editor/ui-harness.tsx`: la comprobación de llamadas al montar el panel de logs ignora las cargas de miniaturas del panel de exportación.
- `tests/incident-integration-ui/README.md`: cobertura actualizada.

## Validación ejecutada

- `npm ci`: OK (28 paquetes, 0 vulnerabilidades).
- `npm run build` (`tsc --noEmit && vite build`): OK.
- `tsc -p tests/incident-integration-ui/tsconfig.json --noEmit --pretty false`: OK.
- `cargo fmt --check` en `src-tauri`: OK.
- `cargo clippy --manifest-path src-tauri/Cargo.toml --all-targets -- -D warnings`: OK.
- `cargo test --manifest-path src-tauri/Cargo.toml`: 49 superadas, 0 fallidas.
- `cargo test --manifest-path crates/trace-incident/Cargo.toml`: 9 de integración y 1 doc-test superadas.
- UI headless sin escritorio:
  - exportación de incidente: 8 superadas;
  - integración conjunta revisión/logs/exportación: 5 superadas;
  - revisión: 2 superadas;
  - logs: 8 superadas y 195 selectores CSS acotados;
  - vista previa de logs: 9 superadas y 195 selectores CSS acotados.

## Límites

- Las pruebas de UI usan Vite, Chrome/Edge en modo headless, fixtures sintéticos y mocks de los comandos nativos; no abren el escritorio ni diálogos nativos reales.
- La compilación Rust se ejecutó sin escritorio, con `CARGO_PROFILE_DEV_DEBUG=0`, `CARGO_INCREMENTAL=0` y un directorio de destino temporal para ajustarse al espacio libre.
- La verificación de integración no sustituye una prueba manual de la app Tauri empaquetada.
