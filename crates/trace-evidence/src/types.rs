//! Tipos fuertes compartidos por el contrato v0.1.

use std::fmt;
use std::str::FromStr;

use serde::{Deserialize, Serialize};

use crate::error::ContractError;
use crate::redact::has_sensitive_content;

/// Versión del contrato de evidencia soportada por este crate.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum ContractVersion {
    /// Contrato v0.1.
    #[default]
    #[serde(rename = "0.1")]
    V0_1,
}

impl ContractVersion {
    /// Versión actual del contrato.
    pub const CURRENT: Self = Self::V0_1;
    /// Representación canónica en JSON y Markdown.
    pub const AS_STR: &'static str = "0.1";
}

impl fmt::Display for ContractVersion {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(Self::AS_STR)
    }
}

/// Identificador corto y seguro para sesiones, capturas, fuentes y nodos UIA.
///
/// Reglas: 1..=64 caracteres ASCII; comienza con letra o dígito; continúa con
/// letras, dígitos, `.`, `_` o `-`; no puede parecer un secreto.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(try_from = "String", into = "String")]
pub struct Identifier(String);

/// Longitud máxima de un [`Identifier`].
pub const MAX_IDENTIFIER_CHARS: usize = 64;

impl Identifier {
    /// Valida y crea un identificador.
    pub fn new(value: impl Into<String>) -> Result<Self, ContractError> {
        let value = value.into();
        if value.is_empty() || value.len() > MAX_IDENTIFIER_CHARS || !value.is_ascii() {
            return Err(ContractError::InvalidIdentifier);
        }
        let bytes = value.as_bytes();
        if !bytes[0].is_ascii_alphanumeric() {
            return Err(ContractError::InvalidIdentifier);
        }
        if !bytes
            .iter()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'.' | b'_' | b'-'))
        {
            return Err(ContractError::InvalidIdentifier);
        }
        if has_sensitive_content(&value) {
            return Err(ContractError::InvalidIdentifier);
        }
        Ok(Self(value))
    }

    /// Devuelve el identificador como texto.
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl fmt::Display for Identifier {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

impl AsRef<str> for Identifier {
    fn as_ref(&self) -> &str {
        &self.0
    }
}

impl TryFrom<String> for Identifier {
    type Error = ContractError;

    fn try_from(value: String) -> Result<Self, Self::Error> {
        Self::new(value)
    }
}

impl From<Identifier> for String {
    fn from(value: Identifier) -> Self {
        value.0
    }
}

impl FromStr for Identifier {
    type Err = ContractError;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        Self::new(s)
    }
}

/// Instante UTC canónico en RFC 3339, por ejemplo `2026-12-24T09:00:00Z`.
///
/// Se admiten fracciones de segundo de 1 a 9 dígitos (`.sss`), años de cuatro
/// dígitos y segundos `00..=59`. No se admiten offsets distintos de `Z`,
/// fechas imposibles, segundos bisiestos ni zonas horarias locales.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(try_from = "String", into = "String")]
pub struct Timestamp(String);

impl Timestamp {
    /// Valida y crea un instante UTC RFC 3339.
    pub fn new(value: impl Into<String>) -> Result<Self, ContractError> {
        let value = value.into();
        validate_timestamp(&value)?;
        Ok(Self(value))
    }

    /// Devuelve el instante como texto RFC 3339.
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl fmt::Display for Timestamp {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

impl TryFrom<String> for Timestamp {
    type Error = ContractError;

    fn try_from(value: String) -> Result<Self, Self::Error> {
        Self::new(value)
    }
}

impl From<Timestamp> for String {
    fn from(value: Timestamp) -> Self {
        value.0
    }
}

fn all_digits(bytes: &[u8]) -> bool {
    bytes.iter().all(u8::is_ascii_digit)
}

fn parse_digits(bytes: &[u8]) -> Option<u32> {
    let mut value = 0u32;
    for &b in bytes {
        if !b.is_ascii_digit() {
            return None;
        }
        value = value * 10 + u32::from(b - b'0');
    }
    Some(value)
}

fn validate_timestamp(value: &str) -> Result<(), ContractError> {
    let bytes = value.as_bytes();
    if bytes.len() < 20 || bytes.len() > 30 {
        return Err(ContractError::InvalidTimestamp);
    }
    if bytes[4] != b'-'
        || bytes[7] != b'-'
        || bytes[10] != b'T'
        || bytes[13] != b':'
        || bytes[16] != b':'
        || *bytes.last().ok_or(ContractError::InvalidTimestamp)? != b'Z'
    {
        return Err(ContractError::InvalidTimestamp);
    }
    let fraction = &bytes[19..bytes.len() - 1];
    if !fraction.is_empty() {
        if fraction.len() < 2
            || fraction.len() > 10
            || fraction[0] != b'.'
            || !all_digits(&fraction[1..])
        {
            return Err(ContractError::InvalidTimestamp);
        }
    }
    if !all_digits(&bytes[0..4])
        || !all_digits(&bytes[5..7])
        || !all_digits(&bytes[8..10])
        || !all_digits(&bytes[11..13])
        || !all_digits(&bytes[14..16])
        || !all_digits(&bytes[17..19])
    {
        return Err(ContractError::InvalidTimestamp);
    }

    let year = parse_digits(&bytes[0..4]).ok_or(ContractError::InvalidTimestamp)?;
    let month = parse_digits(&bytes[5..7]).ok_or(ContractError::InvalidTimestamp)?;
    let day = parse_digits(&bytes[8..10]).ok_or(ContractError::InvalidTimestamp)?;
    let hour = parse_digits(&bytes[11..13]).ok_or(ContractError::InvalidTimestamp)?;
    let minute = parse_digits(&bytes[14..16]).ok_or(ContractError::InvalidTimestamp)?;
    let second = parse_digits(&bytes[17..19]).ok_or(ContractError::InvalidTimestamp)?;

    if hour > 23 || minute > 59 || second > 59 {
        return Err(ContractError::InvalidTimestamp);
    }
    let leap = year % 4 == 0 && (year % 100 != 0 || year % 400 == 0);
    let max_day = match month {
        1 | 3 | 5 | 7 | 8 | 10 | 12 => 31,
        4 | 6 | 9 | 11 => 30,
        2 if leap => 29,
        2 => 28,
        _ => return Err(ContractError::InvalidTimestamp),
    };
    if day == 0 || day > max_day {
        return Err(ContractError::InvalidTimestamp);
    }
    Ok(())
}

/// Referencia relativa y segura a una captura PNG.
///
/// Se usa siempre `/` como separador. El valor debe ser ASCII, no vacío,
/// terminar en `.png` minúscula, tener como máximo 240 caracteres y 16
/// segmentos, y cada segmento debe empezar por letra o dígito, contener solo
/// `[A-Za-z0-9._-]`, no terminar en punto y no ser un nombre reservado de
/// Windows. Se rechazan rutas absolutas, `..`, `.`, `\\`, `:`, unidades,
/// UNC, ADS, percent-encoding, caracteres de control y posibles secretos.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(try_from = "String", into = "String")]
pub struct RelativePngPath(String);

/// Longitud máxima de una [`RelativePngPath`].
pub const MAX_RELATIVE_PNG_PATH_CHARS: usize = 240;
/// Número máximo de segmentos de una [`RelativePngPath`].
pub const MAX_PNG_PATH_SEGMENTS: usize = 16;
/// Longitud máxima de un segmento de [`RelativePngPath`].
pub const MAX_PNG_SEGMENT_CHARS: usize = 80;

impl RelativePngPath {
    /// Valida y crea una referencia relativa a un PNG.
    pub fn new(value: impl Into<String>) -> Result<Self, ContractError> {
        let value = value.into();
        validate_png_path(&value)?;
        Ok(Self(value))
    }

    /// Devuelve la ruta relativa tal como se exporta.
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl fmt::Display for RelativePngPath {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

impl TryFrom<String> for RelativePngPath {
    type Error = ContractError;

    fn try_from(value: String) -> Result<Self, Self::Error> {
        Self::new(value)
    }
}

impl From<RelativePngPath> for String {
    fn from(value: RelativePngPath) -> Self {
        value.0
    }
}

fn unsafe_path(rule: &'static str) -> ContractError {
    ContractError::UnsafePngPath { rule }
}

fn validate_png_path(value: &str) -> Result<(), ContractError> {
    if value.is_empty() {
        return Err(unsafe_path("vacío"));
    }
    if value.chars().count() > MAX_RELATIVE_PNG_PATH_CHARS {
        return Err(unsafe_path("demasiado_largo"));
    }
    if !value.is_ascii() {
        return Err(unsafe_path("solo_ascii"));
    }
    if value.starts_with('/') {
        return Err(unsafe_path("sin_ruta_absoluta"));
    }
    if value.contains('\\') {
        return Err(unsafe_path("sin_barra_invertida"));
    }
    if value.contains(':') {
        return Err(unsafe_path("sin_dos_puntos"));
    }
    if value.contains("//") {
        return Err(unsafe_path("segmento_vacio"));
    }
    let segments: Vec<&str> = value.split('/').collect();
    if segments.len() > MAX_PNG_PATH_SEGMENTS {
        return Err(unsafe_path("demasiados_segmentos"));
    }
    for segment in &segments {
        if segment.is_empty() {
            return Err(unsafe_path("segmento_vacio"));
        }
        if *segment == "." || *segment == ".." {
            return Err(unsafe_path("sin_navegacion"));
        }
        if segment.chars().count() > MAX_PNG_SEGMENT_CHARS {
            return Err(unsafe_path("segmento_demasiado_largo"));
        }
        if segment.starts_with('.') {
            return Err(unsafe_path("segmento_oculto"));
        }
        if segment.ends_with('.') {
            return Err(unsafe_path("punto_final"));
        }
        if !segment
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'.' | b'_' | b'-'))
        {
            return Err(unsafe_path("caracter_no_permitido"));
        }
        if !segment
            .as_bytes()
            .first()
            .is_some_and(u8::is_ascii_alphanumeric)
        {
            return Err(unsafe_path("inicio_de_segmento"));
        }
        let stem = segment.split('.').next().unwrap_or(segment);
        if is_reserved_windows_name(stem) {
            return Err(unsafe_path("nombre_reservado_windows"));
        }
    }
    if !value.ends_with(".png") {
        return Err(unsafe_path("extension_png_requerida"));
    }
    if has_sensitive_content(value) {
        return Err(unsafe_path("posible_secreto"));
    }
    Ok(())
}

fn is_reserved_windows_name(stem: &str) -> bool {
    let upper = stem.to_ascii_uppercase();
    if matches!(upper.as_str(), "CON" | "PRN" | "AUX" | "NUL") {
        return true;
    }
    let bytes = upper.as_bytes();
    bytes.len() == 4
        && (upper.starts_with("COM") || upper.starts_with("LPT"))
        && matches!(bytes[3], b'1'..=b'9')
}

/// Resumen SHA-256 opcional de los bytes exactos del PNG referenciado.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(try_from = "String", into = "String")]
pub struct Sha256Digest(String);

impl Sha256Digest {
    /// Valida un resumen de 64 dígitos hexadecimales en minúscula.
    pub fn new(value: impl Into<String>) -> Result<Self, ContractError> {
        let value = value.into();
        if value.len() != 64
            || !value
                .bytes()
                .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
        {
            return Err(ContractError::InvalidSha256);
        }
        Ok(Self(value))
    }

    /// Devuelve el resumen como texto hexadecimal.
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl fmt::Display for Sha256Digest {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

impl TryFrom<String> for Sha256Digest {
    type Error = ContractError;

    fn try_from(value: String) -> Result<Self, Self::Error> {
        Self::new(value)
    }
}

impl From<Sha256Digest> for String {
    fn from(value: Sha256Digest) -> Self {
        value.0
    }
}
