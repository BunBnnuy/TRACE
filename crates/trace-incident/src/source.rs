//! Origen local validado de un paquete de incidente.

use std::path::{Path, PathBuf};

use crate::digest::sha256_hex;
use crate::error::IncidentError;
use crate::fs_safe::{canonical_real_directory, read_regular_file_within, SafeReadError};
use crate::limits::{MAX_REVIEW_JSON_BYTES, MAX_SESSION_JSON_BYTES};
use crate::review::ReviewAnnotations;
use crate::session::IncidentSession;

const SESSION_FILE_NAME: &str = "session.json";
const REVIEW_FILE_NAME: &str = "review.json";

/// Conjunto validado de sesión y, opcionalmente, anotaciones de review.
///
/// `root` es la carpeta local que contiene `session.json`, el `review.json`
/// opcional y los PNG seleccionados. Esa ruta solo se usa en tiempo de
/// ejecución y nunca se incorpora a los artefactos generados.
#[derive(Debug, Clone)]
pub struct IncidentSource {
    root: PathBuf,
    session: IncidentSession,
    review: Option<ReviewAnnotations>,
    session_sha256: String,
}

impl IncidentSource {
    /// Abre un bundle local con `session.json` validado y `review.json` opcional.
    ///
    /// Solo lee esos dos archivos; ignora cualquier otro contenido del origen,
    /// incluidos logs o capturas no seleccionadas. Rechaza enlaces simbólicos,
    /// puntos de reanálisis, rutas no regulares y archivos por encima de los
    /// límites duros. Si existe `review.json`, exige `review_version: "1"`,
    /// la misma sesión y el SHA-256 exacto de `session.json`.
    pub fn open(root: &Path) -> Result<Self, IncidentError> {
        let canonical_root =
            canonical_real_directory(root).ok_or(IncidentError::InvalidSourceRoot)?;

        let session_bytes =
            read_regular_file_within(&canonical_root, SESSION_FILE_NAME, MAX_SESSION_JSON_BYTES)
                .map_err(|error| map_read_error(error, "session.json", MAX_SESSION_JSON_BYTES))?;
        let session_sha256 = sha256_hex(&session_bytes);
        let session = IncidentSession::parse_json_bytes(&session_bytes)?;

        let review = match read_regular_file_within(
            &canonical_root,
            REVIEW_FILE_NAME,
            MAX_REVIEW_JSON_BYTES,
        ) {
            Ok(bytes) => {
                let annotations = ReviewAnnotations::parse_persisted_json(
                    &bytes,
                    session.session_id().as_str(),
                    &session_sha256,
                )?;
                Some(annotations.normalized_for(&session)?)
            }
            Err(SafeReadError::Missing) => None,
            Err(error) => {
                return Err(map_read_error(error, "review.json", MAX_REVIEW_JSON_BYTES));
            }
        };

        Ok(Self {
            root: canonical_root,
            session,
            review,
            session_sha256,
        })
    }

    /// Construye un origen desde una sesión ya tipada y anotaciones opcionales.
    ///
    /// `root` debe ser un directorio local existente que contenga los PNG
    /// seleccionados. El `session_sha256` asociado es el SHA-256 de la
    /// serialización JSON canónica validada de `session`.
    pub fn from_parts(
        root: &Path,
        session: IncidentSession,
        review: Option<ReviewAnnotations>,
    ) -> Result<Self, IncidentError> {
        let canonical_root =
            canonical_real_directory(root).ok_or(IncidentError::InvalidSourceRoot)?;
        session.validate()?;
        let review = review
            .map(|annotations| annotations.normalized_for(&session))
            .transpose()?;
        let canonical_json = session.canonical_json()?;
        let session_sha256 = sha256_hex(canonical_json.as_bytes());
        Ok(Self {
            root: canonical_root,
            session,
            review,
            session_sha256,
        })
    }

    /// Sesión validada que se exportará.
    pub fn session(&self) -> &IncidentSession {
        &self.session
    }

    /// Anotaciones de review normalizadas, si el origen las incluye.
    pub fn review(&self) -> Option<&ReviewAnnotations> {
        self.review.as_ref()
    }

    /// SHA-256 de la sesión de origen (texto exacto de `session.json` en
    /// [`IncidentSource::open`], o JSON canónico en [`IncidentSource::from_parts`]).
    pub fn session_sha256(&self) -> &str {
        &self.session_sha256
    }

    pub(crate) fn root(&self) -> &Path {
        &self.root
    }
}

fn map_read_error(error: SafeReadError, file: &'static str, max: usize) -> IncidentError {
    match error {
        SafeReadError::UnsafePath => IncidentError::UnsafeSourcePath,
        SafeReadError::Missing => IncidentError::SourceFileMissing,
        SafeReadError::NotRegular => IncidentError::SourceFileNotRegular,
        SafeReadError::TooLarge => IncidentError::SourceFileTooLarge { max },
        SafeReadError::Io => IncidentError::Io {
            operation: match file {
                "session.json" => "read_session",
                _ => "read_review",
            },
        },
    }
}
