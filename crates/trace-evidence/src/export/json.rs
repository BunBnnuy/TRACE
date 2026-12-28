use crate::error::ContractError;
use crate::model::TraceSession;

/// Valida la sesión y la serializa como JSON legible (2 espacios) con salto
/// de línea final.
///
/// No escribe archivos ni resuelve rutas del sistema. Ante cualquier
/// infracción del contrato devuelve error sin generar una salida parcial.
pub fn export_json(session: &TraceSession) -> Result<String, ContractError> {
    session.validate()?;
    let mut output = serde_json::to_string_pretty(session)
        .map_err(|error| ContractError::Serialization(error.to_string()))?;
    output.push('\n');
    Ok(output)
}
