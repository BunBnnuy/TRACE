# Integración de exportación de incidentes con logs

- Base: `e283885` (`e283885e5eb2361514deff4b294c6261d6cf717f`)
- Cherry-pick fuente: `4042bbb076542cd9d46814474ca082b667d9c5cb`
- Rama: `t3/trace-012-integrar-exportacion-con-el`
- Alcance: integrar la exportación de incidentes sin retirar los comandos ni el estado de logs de la base. El editor de logs no publicado queda fuera de esta integración.

## Resolución de conflictos

- `src-tauri/Cargo.toml` y `src-tauri/Cargo.lock`: se conservan las dependencias `trace-logs` y `trace-incident`.
- `src-tauri/src/lib.rs`: se registran ambos estados (`LogsManager` e `IncidentManager`) y todos los comandos de logs, revisión y exportación.
- `src-tauri/src/review/mod.rs`: se conservan las exportaciones internas de revisión y logs (`open_bundle_at` solo en pruebas), `OpenedBundleRef`, `bundle_ref`, `insert_bundle_for_test`, y `close_review_bundle` sigue invalidando artefactos de logs.
- `src-tauri/src/review/logic.rs`: la fusión automática conserva `verify_session_unchanged` y `export_ref`/`OpenedBundleRef`.
- `src-tauri/src/incident/tests.rs`: cobertura de regresión para comprobar que `app.log` y `logs.json` no entran en el paquete/ZIP y que los originales no se modifican.

## Validación ejecutada

- `npm ci`: OK (28 paquetes, 0 vulnerabilidades).
- `npm run build` (`tsc --noEmit && vite build`): OK.
- `tsc -p tests/incident-integration-ui/tsconfig.json --noEmit --pretty false`: OK.
- `cargo fmt --check` en `src-tauri`: OK.
- `cargo clippy --all-targets -- -D warnings` en `src-tauri`: OK.
- `cargo test` en `src-tauri`: 49 superadas, 0 fallidas.
- `cargo test` en `crates/trace-incident`: 9 de integración y 1 doc-test superadas.
- UI headless:
  - exportación de incidente: 8 superadas;
  - integración exportación/revisión: 3 superadas;
  - revisión: 2 superadas;
  - logs: 9 superadas y 190 selectores CSS acotados.

Notas: compilación Rust ejecutada sin escritorio y con `CARGO_PROFILE_DEV_DEBUG=0`/`CARGO_INCREMENTAL=0` para ajustarse al espacio libre; no se modificaron otros worktrees ni se hizo push. La omisión de logs en el ZIP está cubierta por las pruebas de `incident` y `trace-incident`.
