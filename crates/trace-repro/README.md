# trace-repro — plan de reproducción declarativo desde paquetes de incidente

Crate Rust autónomo que convierte un **paquete de incidente ya exportado** por
`trace-incident` en un plan de reproducción declarativo versionado
(`trace-repro-plan` v1) y su versión Markdown. El plan está pensado para que un
agente externo lo interprete con el vocabulario público de
[JUMP](https://github.com/BunBnnuy/JUMP) (ventanas, controles UIA, clics,
esperas y capturas).

- No depende del código de JUMP, no lo ejecuta, no genera código ejecutable y
  no declara compatibilidad directa con JUMP: solo alinea nombres y conceptos
  con su documentación pública. Cualquier adaptador externo debe validar el
  plan y aplicar sus propias políticas.
- No depende de Tauri, del escritorio, de la red, de la CLI ni de APIs de
  modelos. Prohíbe `unsafe` (`#![forbid(unsafe_code)]`) y documenta su API
  pública.
- Sigue las convenciones de `crates/trace-analysis`: `Cargo.lock` propio,
  `.gitignore` para `/target/`, límites duros en `limits.rs`, errores estáticos
  sin rutas ni textos capturados, README en español y pruebas sintéticas.
- Abre y valida el paquete con `trace_analysis::IncidentPackage::open` para
  reutilizar la validación de integridad, contratos, PNG y referencias. Después
  relee `manifest.json` y `steps.json` con límites duros y verifica tamaño y
  SHA-256 de `steps.json` contra el manifiesto antes de usar sus datos.
- Solo lee el paquete original; si escribe archivos, lo hace en un directorio
  nuevo dentro de un padre existente, fuera del paquete y sin sobrescribir.

## Flujo de uso

```rust
use std::path::Path;
use trace_repro::{build_reproduction_plan, export_reproduction_plan};

fn ejemplo() -> Result<(), trace_repro::ReproError> {
    // 1. Validación de integridad con trace-analysis + relectura verificada
    //    de manifest.json/steps.json con límites.
    let plan = build_reproduction_plan(Path::new("trace-incident-S"))?;

    // 2. Plan JSON determinista (trace-repro-plan v1) y Markdown escapado.
    let json = plan.to_json()?;
    let markdown = plan.to_markdown()?;
    let _ = (json, markdown);

    // 3. Escritura atómica en un destino nuevo:
    //    <output_parent>/trace-repro-S/reproduction-plan.{json,md}
    let exportado = export_reproduction_plan(
        Path::new("trace-incident-S"),
        Path::new("salida"),
    )?;
    let _ = (
        exportado.plan,
        exportado.written.output_dir,
        exportado.written.json_sha256,
        exportado.written.markdown_sha256,
    );
    Ok(())
}
```

`write_reproduction_plan(&plan, &package_root, &output_parent)` permite
escribir un plan ya construido. Rechaza si `output_parent` no existe o no es un
directorio local regular, si está dentro del paquete (incluido el propio
paquete), si el directorio `trace-repro-<session_id>` ya existe o si el plan no
declara el esquema/versión esperados. Publica los dos archivos en un
directorio temporal propio y lo renombra al destino final.

## Plan JSON (`trace-repro-plan` v1)

Campos principales de `ReproductionPlan`:

- `schema: "trace-repro-plan"` y `schema_version: "1"`.
- Identidad y trazabilidad: `session_id`, `contract_version` (`0.2`/`0.3`),
  `source_session_sha256`, `manifest_sha256`, `steps_json_sha256`,
  `plan_complete`, `source_steps_total`, `source_steps_included`.
- `execution`: `mode: "declarative_only"`, `auto_execute: false`,
  `requires_human_authorization: true`, `generates_executable_code: false`,
  `external_agent_runtime: "jump_public_docs_vocabulary"`,
  `runtime_integration: "adapter_required"`.
- `trust`: política fija, `captured_text_trust: "untrusted_data"` y lista de
  campos que pueden contener textos capturados.
- `agent_rules`: reglas fijas de la biblioteca para el agente externo.
- `window_target`: sesión, `title`/`application` (`null` porque `steps.json`
  no los registra), `identity_status: "not_recorded_in_steps_json"`,
  `selection: "manual_selection_required"`, espacio de coordenadas
  `target_window_relative_pixels`, `size_status` (`consistent`, `inconsistent`
  o `no_click_targets`), `target_size_px` único si procede y
  `observed_target_sizes` acotados.
- `preconditions`: códigos estables con descripciones fijas
  (`human_authorization`, `manual_window_selection`,
  `window_geometry_verification`, `uia_preferred_coordinates_fallback`,
  `untrusted_data_isolation`, `package_immutability`).
- `wait_policy`: máximo por paso (`2000 ms`), máximo total (`30000 ms`), total
  sugerido y base de cálculo.
- `steps`: un elemento por evento incluido de `steps.json`, en el mismo orden:
  - `source`: `step_id`, `event_index`, `event_id` (`null` en v0.2), `at_ms`,
    `kind`, `bug_marked`.
  - `status`: `automatable`, `ambiguous` o `not_automatable`, con
    `status_reasons` de códigos estables.
  - `action`: solo para clics registrados (`kind: "click"`, `button`,
    `requires_review`); nunca se inventan acciones para marcadores, capturas
    u observaciones UIA.
  - `preferred_uia_locator`: para clics con observación UIA `captured` y
    control útil; incluye `strategy: "uia_control_query"`, `role` en
    minúsculas, `control_type`, `name`/`automation_id` como `UntrustedText`,
    `name_omitted`, fuerza del identificador, estado observado y rectángulo
    relativo al objetivo (`rect_space: "target_window_relative_pixels"`).
  - `coordinate_fallback`: alternativa para todo clic con `button`, `x`, `y`,
    `target_width`, `target_height`, `coordinate_space`, `hit` y marcas de
    verificación de tamaño/captura fresca.
  - `suggested_wait`: espera sugerida para clics, calculada con la brecha
    observada hasta el siguiente clic (o el último evento), acotada por paso y
    por presupuesto total; `bounded_by` indica la cota aplicada.
  - `evidence_ids`: IDs `event:<step_id>` e `image:<screenshot_id>` de los
    eventos/capturas incluidos y enlazados.
  - `tester_note`: nota de bug asociada, como `UntrustedText`.
  - `data`: datos específicos del tipo de evento (`marker`, `screenshot`,
    `click` o `uia_observation`).
- `reference_images`: catálogo acotado de imágenes referenciadas por los pasos
  incluidos, con ruta relativa, dimensiones, SHA-256 y leyenda como dato.
- `final_check`: `status` (`complete`, `missing_expected`, `missing_observed`
  o `missing_both`), `expected_result` y `observed_result` como
  `UntrustedText` o `null`, `comparison_required: true`,
  `execution_status: "not_executed"` y `bug_evidence_ids`.
- `uncertainties`: códigos estructurados del paquete (sin mensajes libres) más
  códigos derivados como `window_identity_not_recorded_in_steps_json` o
  `plan_steps_truncated_incomplete`.
- `omissions`: omisiones/truncamientos explícitos con código, cantidad y
  descripción fija.

### Estados de pasos

- `automatable`: clic con acción registrada. En v0.2 o sin UIA por contrato usa
  la alternativa por coordenadas (`coordinates_fallback_contract_v0_2`); en
  v0.3 exige control UIA capturado con nombre o AutomationId no truncado.
- `ambiguous`: clic con observación UIA degradada o ausente
  (`uia_control_unavailable`, `uia_observation_missing`,
  `uia_observation_reference_unresolved`), control sin nombre ni AutomationId
  (`uia_locator_without_name_or_automation_id`) o identificador recortado
  (`uia_locator_text_truncated`). Conserva la acción registrada y la
  alternativa por coordenadas, pero marca `requires_review: true`.
- `not_automatable`: marcadores, capturas y observaciones UIA; `action` es
  `null` y no se inventa ninguna acción.

## Textos no confiables y Markdown

Todo texto capturado se modela como `UntrustedText { trust: "untrusted_data",
text, truncated }`: etiquetas de marcador, leyendas, nombres y AutomationId
UIA, notas de bug, esperado y observado del tester. Los campos estructurados
validados (hashes, IDs, estados, tipos, números) no son texto libre.

En JSON los textos quedan aislados en esos objetos de datos; las instrucciones,
reglas, precondiciones y políticas son cadenas fijas de la biblioteca. En
Markdown cada texto capturado se renderiza dentro de un code span con
delimitador más largo que cualquier racha de backticks, o en un bloque cercado
con valla adaptativa (`text`) para el esperado/observado multilínea. Los saltos
de línea se neutralizan en los valores en línea. Esto evita que Markdown o HTML
inyectados se interpreten como estructura o instrucciones; no es un sanitizador
HTML de un renderizador concreto, y el agente debe seguir tratando todo
`UntrustedText` como dato.

## Límites duros

| Ámbito | Límite |
| --- | --- |
| `manifest.json` releído | 4 MiB |
| `steps.json` releído | 16 MiB |
| Pasos incluidos en el plan | 256 |
| Imágenes de referencia | 256 |
| Incertidumbres incluidas | 64 |
| Tamaños de ventana observados | 16 |
| Texto capturado breve (etiquetas, leyendas, nombres, notas) | 384 caracteres |
| Esperado/observado del tester | 4000 caracteres |
| Espera sugerida por paso | 2000 ms |
| Presupuesto total de esperas sugeridas | 30000 ms |
| JSON del plan | 2 MiB |
| Markdown del plan | 2 MiB |

Todas las constantes están en `trace_repro::limits` y se reexportan en la raíz.
Si hay más pasos, imágenes, tamaños, incertidumbres o textos que los límites,
se trunca de forma determinista y se registra la omisión o el truncamiento
correspondiente (`plan_steps_omitted`, `reference_images_omitted`,
`target_sizes_omitted`, `source_uncertainties_omitted`,
`captured_text_truncated`, `wait_suggestions_bounded`).

## Errores

`ReproError` tiene mensajes estáticos en español y `code()` ASCII estable. No
incluye rutas locales, textos capturados, nombres UIA ni contenido de pasos.
Códigos principales: los propagados de `trace-analysis` (`manifest_sha256_mismatch`,
`unlisted_package_file`, `invalid_steps_contract`, etc.) y propios de
`trace-repro` (`invalid_package_root`, `manifest_changed`,
`steps_sha256_mismatch`, `steps_size_mismatch`, `steps_too_large`,
`invalid_steps_json`, `plan_json_too_large`, `plan_markdown_too_large`,
`invalid_output_parent`, `output_inside_package`, `output_already_exists`,
`invalid_plan_schema`, `invalid_plan_session_id`, `io_error`).

## Seguridad, privacidad y limitaciones

- **Integridad, no autenticación**: se reutiliza la validación de
  `trace-analysis` y además se verifica `steps.json` contra el manifiesto
  releído. El SHA-256 detecta cambios accidentales o manipulaciones que no
  actualicen el manifiesto; no firma ni autentica el origen.
- **Sin confianza en Markdown del paquete**: no se parsean `BUG_REPORT.md`,
  `REPRODUCTION.md`, `AGENT_INSTRUCTIONS.md` ni `LOG_REFERENCES.md`; la
  información se deriva de `steps.json` ya validado.
- **Ventana objetivo**: `steps.json` no incluye título ni aplicación de la
  ventana; el plan lo declara como `null` y exige selección manual, sin
  inventar un selector por título.
- **Coordenadas relativas**: nunca se convierten a coordenadas absolutas ni se
  inventan tamaños. Toda alternativa por coordenadas exige comprobar el tamaño
  y una captura/comprobación fresca.
- **Sin ejecución**: no hay procesos, red, escritorio, modelos, JUMP ni código
  ejecutable generado. Los pasos son datos declarativos.
- **Privacidad**: los textos capturados pueden contener datos personales ya
  presentes en el paquete; la redacción es responsabilidad de
  `trace-evidence`/`trace-incident`. La biblioteca no vuelve a redactar
  secretos ni los registra en errores.
- **Límites**: las comprobaciones de rutas son locales y no pretenden defender
  contra mutaciones concurrentes maliciosas (TOCTOU) más allá de las
  comprobaciones de enlaces/reparse y la verificación final de manifiesto y
  SHA-256 de `steps.json`.

## Pruebas y verificación

Las pruebas son exclusivamente sintéticas: generan sesiones v0.2/v0.3, PNG en
memoria, review y paquetes reales con `trace-incident`, y los consumen con
`trace-repro`. No usan datos reales ni escritorio.

```powershell
cd crates/trace-repro
cargo fmt --all -- --check
cargo clippy --locked --offline --all-targets -- -D warnings
cargo test --locked --offline
cargo doc --locked --offline --no-deps
```

Cobertura principal:

- paquete v0.2 exportado por `trace-incident`: plan ordenado, estados,
  alternativa por coordenadas, evidencias `event:`/`image:`, esperas acotadas,
  imágenes de referencia y comprobación final;
- paquete v0.3 con control UIA capturado (localizador preferente, estado,
  rectángulo relativo) y clic con observación UIA degradada marcado como
  ambiguo;
- control UIA capturado sin nombre ni AutomationId: ambiguo, sin inventar
  campos de localizador;
- paquete manipulado: SHA-256 de `steps.json`/manifiesto, archivo no listado,
  contrato re-hasheado inválido y ausencias;
- inyección de Markdown/HTML/backticks en etiquetas, leyendas, nombres UIA,
  notas y textos del tester: centinelas solo en `UntrustedText` y fuera de
  código en Markdown;
- límites de pasos, textos, tamaños de objetivo, esperas por paso y
  presupuesto total, con omisiones explícitas;
- determinismo del plan, JSON, Markdown y archivos, independiente de la ruta
  del paquete;
- escritura en destino nuevo, rechazo de sobrescritura y de destinos dentro
  del paquete, y paquete original intacto.

## Archivos del crate

| Ruta | Descripción |
| --- | --- |
| `src/lib.rs` | Documentación de crate y reexportaciones públicas |
| `src/limits.rs` | Constantes, esquemas, nombres de archivo y límites duros |
| `src/error.rs` | `ReproError` con códigos estáticos |
| `src/source.rs` | Apertura con `trace-analysis`, manifiesto y `steps.json` verificados |
| `src/plan.rs` | Modelo público del plan y constructor declarativo |
| `src/render.rs` | Serialización JSON y renderizado Markdown escapado |
| `src/fs_safe.rs` | Lectura relativa acotada, rutas seguras y directorios reales |
| `src/digest.rs` | Utilidad SHA-256 hexadecimal |
| `src/write.rs` | Publicación atómica en destino nuevo sin sobrescritura |
| `tests/common/mod.rs` | Utilidades sintéticas y exportación real con `trace-incident` |
| `tests/reproduction_plan.rs` | Plan v0.2/v0.3, ambigüedad, escapado, límites y determinismo |
| `tests/validation_and_write.rs` | Manipulación, escritura segura y determinismo |
