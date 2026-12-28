//! Saneado en origen, validación PNG en memoria y huellas SHA-256.
//!
//! No se lee ni escribe ningún archivo: los PNG llegan como bytes en memoria.

use std::fmt::Write as _;
use std::io::Cursor;

use sha2::{Digest, Sha256};
use trace_evidence::uia::{is_editable_control_type, UiaControl, UiaNameOmission};
use trace_evidence::{
    filter_text, has_sensitive_content, Sha256Digest, TargetApplication, WindowsEnvironment,
    MAX_FIELD_CHARS, MAX_IMAGE_DIMENSION, MAX_LABEL_CHARS, MAX_UIA_EXTENT,
};

use crate::error::ReplayError;
use crate::limits::MAX_DECODED_PNG_BYTES;
use crate::model::CaptureTarget;

/// Normaliza texto a una línea, redacta secretos conocidos y lo acota.
pub(crate) fn clean_text(raw: &str, max_chars: usize) -> String {
    let mut normalized = String::with_capacity(raw.len());
    for ch in raw.chars() {
        normalized.push(if ch.is_control() { ' ' } else { ch });
    }
    filter_text(&normalized, max_chars).trim().to_owned()
}

/// Sanea un texto obligatorio; devuelve `None` si queda vacío.
pub(crate) fn clean_required(raw: &str, max_chars: usize) -> Option<String> {
    let cleaned = clean_text(raw, max_chars);
    if cleaned.is_empty() {
        None
    } else {
        Some(cleaned)
    }
}

/// Sanea un texto opcional; un resultado vacío se convierte en `None`.
pub(crate) fn clean_optional(value: &Option<String>, max_chars: usize) -> Option<String> {
    value
        .as_deref()
        .and_then(|text| clean_required(text, max_chars))
}

/// Aplica redacción y límites a los metadatos del objetivo antes de retenerlos.
pub(crate) fn sanitize_target(target: &CaptureTarget) -> Result<CaptureTarget, ReplayError> {
    let application_name = clean_required(&target.application.name, MAX_FIELD_CHARS).ok_or(
        ReplayError::InvalidTarget {
            field: "application.name",
            reason: "no puede estar vacío",
        },
    )?;
    let application_version = clean_optional(&target.application.version, MAX_FIELD_CHARS);
    let executable = clean_optional(&target.application.executable, MAX_FIELD_CHARS);
    if let Some(executable) = &executable {
        if !valid_executable(executable) {
            return Err(ReplayError::InvalidTarget {
                field: "application.executable",
                reason: "solo se admite un nombre de archivo seguro",
            });
        }
    }

    let os_version = clean_required(&target.environment.os_version, MAX_FIELD_CHARS).ok_or(
        ReplayError::InvalidTarget {
            field: "environment.os_version",
            reason: "no puede estar vacío",
        },
    )?;
    let os_build = clean_optional(&target.environment.os_build, MAX_FIELD_CHARS);
    let locale = clean_optional(&target.environment.locale, MAX_FIELD_CHARS);
    let display_scale_percent = target.environment.display_scale_percent;
    if let Some(scale) = display_scale_percent {
        if !(25..=500).contains(&scale) {
            return Err(ReplayError::InvalidTarget {
                field: "environment.display_scale_percent",
                reason: "debe estar entre 25 y 500",
            });
        }
    }

    Ok(CaptureTarget {
        target_id: target.target_id.clone(),
        application: TargetApplication {
            name: application_name,
            version: application_version,
            executable,
        },
        environment: WindowsEnvironment {
            os_version,
            os_build,
            locale,
            display_scale_percent,
        },
    })
}

fn valid_executable(executable: &str) -> bool {
    !executable.starts_with('.')
        && !executable.ends_with('.')
        && !executable.contains("..")
        && executable
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'.' | b'_' | b'-'))
}

/// Valida un PNG completo en memoria y devuelve sus dimensiones reales.
///
/// Se decodifica la imagen entera con un límite de memoria de salida para
/// detectar PNG truncados, corruptos o bombas de descompresión. El resultado
/// no se retiene: solo se conservan los bytes PNG originales y sus dimensiones.
pub(crate) fn validate_png(bytes: &[u8]) -> Result<(u32, u32), ReplayError> {
    if bytes.is_empty() {
        return Err(ReplayError::InvalidPng);
    }
    let decoder = png::Decoder::new_with_limits(
        Cursor::new(bytes),
        png::Limits {
            bytes: MAX_DECODED_PNG_BYTES,
        },
    );
    let mut reader = decoder.read_info().map_err(|_| ReplayError::InvalidPng)?;
    let (width, height) = {
        let info = reader.info();
        (info.width, info.height)
    };
    if width == 0 || height == 0 || width > MAX_IMAGE_DIMENSION || height > MAX_IMAGE_DIMENSION {
        return Err(ReplayError::InvalidPng);
    }
    let buffer_size = reader.output_buffer_size().ok_or(ReplayError::InvalidPng)?;
    if buffer_size > MAX_DECODED_PNG_BYTES {
        return Err(ReplayError::InvalidPng);
    }
    let mut buffer = vec![0u8; buffer_size];
    let frame = reader
        .next_frame(&mut buffer)
        .map_err(|_| ReplayError::InvalidPng)?;
    if frame.width != width || frame.height != height {
        return Err(ReplayError::InvalidPng);
    }
    Ok((width, height))
}

/// Calcula el SHA-256 en minúsculas de los bytes exactos.
pub(crate) fn sha256_digest(bytes: &[u8]) -> Sha256Digest {
    let digest = Sha256::digest(bytes);
    let mut hex = String::with_capacity(digest.len() * 2);
    for byte in digest {
        let _ = write!(hex, "{byte:02x}");
    }
    Sha256Digest::new(hex).expect("un SHA-256 siempre tiene 64 dígitos hexadecimales")
}

/// Comprueba palabras, correos y secuencias numéricas sensibles en nombres UIA.
///
/// Reproduce la política de privacidad del contrato v0.3 para que el nombre de
/// un control nunca se retenga si parece contener datos de una persona.
fn is_sensitive_uia_name(value: &str) -> bool {
    if has_sensitive_content(value) || value.contains('@') {
        return true;
    }
    let lower = value.to_lowercase();
    for word in lower.split(|ch: char| !ch.is_alphanumeric()) {
        if matches!(
            word,
            "password"
                | "passwd"
                | "pwd"
                | "passcode"
                | "secret"
                | "secreto"
                | "token"
                | "credencial"
                | "credenciales"
                | "credential"
                | "credentials"
                | "contraseña"
                | "contrasena"
                | "cookie"
                | "bearer"
                | "cvv"
                | "otp"
                | "pin"
        ) {
            return true;
        }
    }
    let mut digit_run = 0usize;
    for ch in value.chars() {
        if ch.is_ascii_digit() {
            digit_run += 1;
            if digit_run >= 8 {
                return true;
            }
        } else {
            digit_run = 0;
        }
    }
    false
}

/// Sanea un control UIA antes de almacenarlo: omite nombres sensibles,
/// nombres de campos editables, AutomationId sensible y texto de una línea.
pub(crate) fn sanitize_uia_control(control: &UiaControl) -> UiaControl {
    let mut clean = control.clone();

    clean.automation_id = match &control.automation_id {
        Some(raw) => {
            if raw.trim().is_empty() || has_sensitive_content(raw) {
                None
            } else {
                let cleaned = clean_text(raw, MAX_FIELD_CHARS);
                if cleaned.is_empty() || has_sensitive_content(&cleaned) {
                    None
                } else {
                    Some(cleaned)
                }
            }
        }
        None => None,
    };

    clean.name = match &control.name {
        Some(raw_name) => {
            if control.name_omitted == Some(UiaNameOmission::PasswordField) {
                clean.name_omitted = Some(UiaNameOmission::PasswordField);
                None
            } else if is_editable_control_type(&control.control_type) {
                clean.name_omitted = Some(UiaNameOmission::EditableField);
                None
            } else if has_sensitive_content(raw_name) || is_sensitive_uia_name(raw_name) {
                clean.name_omitted = Some(UiaNameOmission::SensitiveText);
                None
            } else {
                let cleaned = clean_text(raw_name, MAX_LABEL_CHARS);
                if cleaned.is_empty() {
                    clean.name_omitted = None;
                    None
                } else if has_sensitive_content(&cleaned) || is_sensitive_uia_name(&cleaned) {
                    clean.name_omitted = Some(UiaNameOmission::SensitiveText);
                    None
                } else {
                    clean.name_omitted = None;
                    Some(cleaned)
                }
            }
        }
        None => {
            clean.name_omitted = control.name_omitted;
            None
        }
    };

    clean
}

/// Valida forma, tipo, nombre y geometría relativa de un control UIA ya saneado.
pub(crate) fn validate_uia_control(
    control: &UiaControl,
    target_width: u32,
    target_height: u32,
) -> Result<(), ReplayError> {
    if !trace_evidence::uia::is_supported_control_type(&control.control_type) {
        return Err(ReplayError::InvalidUia {
            field: "uia.control.control_type",
            reason: "tipo de control UIA no admitido",
        });
    }
    if let Some(automation_id) = &control.automation_id {
        if automation_id.trim().is_empty()
            || automation_id.chars().count() > MAX_FIELD_CHARS
            || automation_id.chars().any(char::is_control)
            || has_sensitive_content(automation_id)
        {
            return Err(ReplayError::InvalidUia {
                field: "uia.control.automation_id",
                reason: "AutomationId inválido o sensible",
            });
        }
    }
    match (&control.name, control.name_omitted) {
        (Some(_), Some(_)) => {
            return Err(ReplayError::InvalidUia {
                field: "uia.control.name",
                reason: "un nombre incluido no puede declararse omitido",
            });
        }
        (Some(name), None) => {
            if is_editable_control_type(&control.control_type) {
                return Err(ReplayError::InvalidUia {
                    field: "uia.control.name",
                    reason: "los campos editables no pueden incluir nombre",
                });
            }
            if name.trim().is_empty()
                || name.chars().count() > MAX_LABEL_CHARS
                || name.chars().any(char::is_control)
                || has_sensitive_content(name)
                || is_sensitive_uia_name(name)
            {
                return Err(ReplayError::InvalidUia {
                    field: "uia.control.name",
                    reason: "nombre de control inválido o sensible",
                });
            }
        }
        (None, _) => {}
    }

    let rect = control.rect;
    if rect.width == 0
        || rect.height == 0
        || rect.width > MAX_UIA_EXTENT
        || rect.height > MAX_UIA_EXTENT
        || rect.x > MAX_UIA_EXTENT
        || rect.y > MAX_UIA_EXTENT
    {
        return Err(ReplayError::InvalidUia {
            field: "uia.control.rect",
            reason: "rectángulo UIA fuera de rango",
        });
    }
    let right = rect
        .x
        .checked_add(rect.width)
        .ok_or(ReplayError::InvalidUia {
            field: "uia.control.rect",
            reason: "rectángulo UIA desbordado",
        })?;
    let bottom = rect
        .y
        .checked_add(rect.height)
        .ok_or(ReplayError::InvalidUia {
            field: "uia.control.rect",
            reason: "rectángulo UIA desbordado",
        })?;
    if right > target_width || bottom > target_height {
        return Err(ReplayError::InvalidUia {
            field: "uia.control.rect",
            reason: "el rectángulo UIA debe quedar dentro del objetivo del clic",
        });
    }
    Ok(())
}
