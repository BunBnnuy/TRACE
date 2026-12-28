# trace-evidence · Contratos v0.1 y v0.2

Crate Rust autónomo para el registro y la exportación de evidencia QA de
**TRACE Test Reproduction & AI Capture Engine** en sesiones Windows.

- **v0.1** (`TraceSession`) se conserva sin cambios para la captura puntual.
- **v0.2** (`InteractionSession`) añade sesiones manuales de interacción con
  solo clics izquierdo/derecho, coordenadas relativas al objetivo y vínculos
  explícitos (o explícitamente no atribuidos) entre clic y capturas.
- Usa `serde` y `serde_json`; no depende de JUMP ni de ningún framework de UI.
- Prohíbe `unsafe` (`#![forbid(unsafe_code)]`).
- No lee ni escribe archivos: recibe un modelo, lo valida y devuelve JSON o
  Markdown como `String`.
- No genera binarios PNG: el modelo solo contiene referencias relativas
  validadas a PNG que deben vivir en la raíz del bundle de evidencia.

## Contenido

| Ruta | Descripción |
| --- | --- |
| `docs/CONTRACT-v0.1.md` | Especificación normativa del contrato de captura/evidencia |
| `docs/CONTRACT-v0.2.md` | Especificación normativa de sesiones manuales de interacción |
| `src/model.rs` | Sesión v0.1, eventos, UIA, logs, capturas, esperado/observado |
| `src/interaction.rs` | Sesión v0.2 de interacción, validación y exportadores |
| `src/types.rs` | Identificadores, timestamp UTC, ruta PNG relativa y SHA-256 |
| `src/redact.rs` | Redacción defensiva de secretos y acotado de textos |
| `src/export/` | Exportadores JSON y Markdown v0.1 |
| `examples/synthetic_session.rs` | Construye y exporta la sesión sintética |
| `examples/synthetic/session.json` | Salida JSON sintética de ejemplo |
| `examples/synthetic/session.md` | Salida Markdown sintética de ejemplo |

## Uso

```rust
use trace_evidence::{export_json, export_markdown, TraceSession};

fn exportar(session: &TraceSession) -> Result<(String, String), trace_evidence::ContractError> {
    session.validate()?;
    let json = export_json(session)?;
    let markdown = export_markdown(session)?;
    Ok((json, markdown))
}
```

Los exportadores validan siempre la sesión antes de emitir contenido. Si un
texto contiene un posible secreto sin redactar, una ruta PNG es insegura, los
eventos no están ordenados o la política de logs no se cumple, la exportación
falla sin producir salida parcial. Para sanear datos de entrada antes de
validarlos puede usarse `TraceSession::sanitized`, que aplica redacción y
límites de longitud a los textos libres.

Para sesiones manuales de interacción se usa el módulo `interaction`:

```rust
use trace_evidence::interaction::{
    export_interaction_json, export_interaction_markdown, InteractionSession,
};

fn exportar_interaccion(
    session: &InteractionSession,
) -> Result<(String, String), trace_evidence::ContractError> {
    session.validate()?;
    let json = export_interaction_json(session)?;
    let markdown = export_interaction_markdown(session)?;
    Ok((json, markdown))
}
```

El contrato v0.2 solo admite clics izquierdo y derecho con coordenadas
relativas al objetivo; no tiene campos para teclado, texto, portapapeles,
recorrido del puntero ni coordenadas absolutas. Véase
[`docs/CONTRACT-v0.2.md`](docs/CONTRACT-v0.2.md).

## Flujo recomendado

1. Capturar metadatos, acciones, capturas, UIA y logs **sin** secretos,
   contraseñas, valores de campos sensibles, portapapeles ni pulsaciones
   sensibles.
2. Pasar los logs por `LogEvent::filtered` y describir las acciones con
   resúmenes, nunca con entradas crudas.
3. Referenciar PNG con `RelativePngPath` (`screenshots/...png`) y colocarlos
   bajo la misma raíz que `session.json` y `session.md`.
4. Validar con `TraceSession::validate` y exportar con `export_json` /
   `export_markdown`.

## Ejemplo sintético

```powershell
cargo check --lib --examples
cargo run --example synthetic_session
cargo run --example synthetic_session -- examples/synthetic
```

La invocación con directorio escribe `session.json` y `session.md` en ese
directorio. Los archivos versionados en `examples/synthetic/` muestran la
salida esperada. Las imágenes `screenshots/01-nota-inicial.png` y
`screenshots/02-tras-anadir.png` son referencias ficticias: este crate no
incluye binarios PNG ni comprueba que existan, sus dimensiones o su hash.

## Límites de seguridad

La redacción es una defensa en profundidad basada en patrones; no sustituye la
exclusión de secretos en el punto de captura. El contrato no autentica el
origen de la evidencia, no firma los archivos, no inspecciona imágenes PNG y no
verifica que el reloj o los offsets `at_ms` provengan de una fuente monotónica
del sistema. Véanse los detalles y límites en
[`docs/CONTRACT-v0.1.md`](docs/CONTRACT-v0.1.md).
