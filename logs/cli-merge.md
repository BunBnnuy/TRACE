# Integración de detección CLI sobre logs

## Base e integración

- Base: `da2c6b2` (revisión, selección y reapertura de logs).
- Commit integrado mediante `git cherry-pick`: `4b56f17c522f1ce4d00d975311580866c460cb8e`.
- Checkout aislado de trabajo, sin escritorio, sin proveedores reales y sin leer credenciales.

## Resolución de conflictos

- `src-tauri/Cargo.toml`: se conservan `trace-cli` y `trace-logs` como dependencias locales.
- `src-tauri/src/lib.rs`: se conservan el módulo y los comandos de `cli_discovery` junto con los de `logs`; se registran ambos estados (`CliDiscoveryManager` y `LogsManager`).
- `src-tauri/Cargo.lock`: mantiene las entradas de `trace-cli` y `trace-logs`.

## Navegación a Configuración y edición pendiente

- `App.handleSelectView` aplica la confirmación de descarte al salir de la revisión, también cuando el destino es Configuración.
- `ReviewPage` combina el estado pendiente de notas de sesión y de selección de logs antes de notificarlo a `App`.
- Se añadió la prueba headless «navegar a Configuración respeta edición pendiente de notas y logs» en `tests/review/ui-harness.tsx`:
  - Con una nota pendiente, cancelar desde la miga superior mantiene la revisión y la edición; confirmar desde la barra lateral abre Configuración.
  - Con una selección de logs pendiente, cancelar desde la barra lateral conserva la selección; confirmar desde la miga superior abre Configuración y desmonta la revisión.
  - Al salir de Configuración se invoca la limpieza de ubicaciones CLI; al desmontar la revisión se descartan la vista previa y la selección de logs.
- `tests/review/mock-core.ts` añade respuestas simuladas para los comandos de detección CLI usados en la navegación.

## Verificación ejecutada

- `npm ci`: 28 paquetes instalados, 0 vulnerabilidades.
- `npm run build`: correcto.
- `tsc -p tests/cli-discovery-ui/tsconfig.json --noEmit --pretty false`: correcto.
- `node tests/cli-discovery-ui/run-cli-discovery-ui-tests.mjs`: 6 pruebas superadas (headless).
- `node tests/review/run-review-ui-tests.mjs`: 3 pruebas superadas (headless), incluida la nueva prueba de navegación.
- `node tests/log-preview/run-log-preview-tests.mjs`: 9 pruebas superadas (headless).
- `node tests/log-editor/run-log-editor-tests.mjs`: 8 pruebas superadas (headless).
- `cargo test` en `crates/trace-cli`: 8 unitarias + 6 de contrato/privacidad + 15 de descubrimiento Windows = 29 superadas, 0 fallidas.
- `cargo test` en `src-tauri`: 49 pruebas superadas, 0 fallidas, incluyendo `cli_discovery` y `logs`.
- `cargo fmt --all -- --check` en `src-tauri`, `crates/trace-cli` y `crates/trace-logs`: correcto.
- `cargo clippy --all-targets -- -D warnings` en `src-tauri` y `crates/trace-cli`: correcto.

Todas las pruebas UI usan fixtures sintéticos y navegador en modo headless. No se ejecutaron proveedores, herramientas CLI reales ni se accedió a credenciales.
