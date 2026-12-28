//! Análisis de la línea de comandos de arranque.
//!
//! La ruta del paquete y las autorizaciones explícitas de imágenes y logs se
//! fijan una sola vez al iniciar el proceso. Las herramientas MCP nunca leen
//! opciones, entorno ni rutas del sistema.

use std::ffi::OsString;
use std::fmt;
use std::path::PathBuf;

use crate::error::CliError;
use crate::limits::{SERVER_NAME, SERVER_VERSION};

/// Texto de ayuda mostrado por `--help` / `-h`.
pub const HELP_TEXT: &str = "\
trace-mcp - servidor MCP stdio local y de solo lectura para un paquete de incidente exportado

USO:
    trace-mcp --package <RUTA_DEL_PAQUETE>
              [--allow-image <SCREENSHOT_ID>]...
              [--allow-log <ENTRY_ID>]...
    trace-mcp --help
    trace-mcp --version

OPCIONES:
    --package <RUTA>          Paquete exportado por trace-incident, seleccionado al iniciar.
                              Es la única ruta aceptada; las herramientas no aceptan rutas.
    --allow-image <ID>        Autoriza explícitamente una captura para esta ejecución.
                              Repetible. Sin esta opción no se exponen imágenes ni leyendas.
    --allow-log <ID>          Autoriza explícitamente una entrada de log filtrada.
                              Repetible. Sin esta opción no se exponen entradas de log.
    -h, --help                Muestra esta ayuda.
    -V, --version             Muestra la versión.

Las opciones --package=VALOR, --allow-image=VALOR y --allow-log=VALOR también se aceptan.
No se admiten argumentos posicionales. El paquete se valida al iniciar con trace-analysis y
trace-repro; la salida estándar queda reservada al protocolo MCP stdio (JSON-RPC por línea).
";

/// Configuración de arranque ya interpretada. Su `Debug` no muestra la ruta.
#[derive(Clone)]
pub struct StartupConfig {
    pub(crate) package_root: PathBuf,
    pub(crate) allowed_images: Vec<String>,
    pub(crate) allowed_logs: Vec<String>,
}

impl fmt::Debug for StartupConfig {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("StartupConfig")
            .field("package_root", &"<redacted>")
            .field("allowed_images", &self.allowed_images.len())
            .field("allowed_logs", &self.allowed_logs.len())
            .finish()
    }
}

/// Acción solicitada en la línea de comandos.
#[derive(Debug)]
pub enum CliAction {
    /// Mostrar la ayuda y terminar con éxito.
    Help,
    /// Mostrar la versión y terminar con éxito.
    Version,
    /// Cargar el paquete y servir MCP por stdio.
    Run(StartupConfig),
}

/// Interpreta los argumentos (sin incluir el nombre del ejecutable).
pub fn parse_args<I>(args: I) -> Result<CliAction, CliError>
where
    I: IntoIterator<Item = OsString>,
{
    let mut iter = args.into_iter();
    let mut package: Option<PathBuf> = None;
    let mut allowed_images = Vec::new();
    let mut allowed_logs = Vec::new();

    while let Some(arg) = iter.next() {
        let Some(text) = arg.to_str() else {
            return Err(CliError::UnexpectedPositional);
        };
        match text {
            "-h" | "--help" => return Ok(CliAction::Help),
            "-V" | "--version" => return Ok(CliAction::Version),
            "--package" => {
                if package.is_some() {
                    return Err(CliError::DuplicatePackage);
                }
                let value = iter.next().ok_or(CliError::MissingOptionValue)?;
                if value.is_empty() {
                    return Err(CliError::EmptyOptionValue);
                }
                package = Some(PathBuf::from(value));
            }
            "--allow-image" => {
                let value = iter.next().ok_or(CliError::MissingOptionValue)?;
                allowed_images.push(option_text(value)?);
            }
            "--allow-log" => {
                let value = iter.next().ok_or(CliError::MissingOptionValue)?;
                allowed_logs.push(option_text(value)?);
            }
            _ if text.starts_with("--package=") => {
                if package.is_some() {
                    return Err(CliError::DuplicatePackage);
                }
                let value = &text["--package=".len()..];
                if value.is_empty() {
                    return Err(CliError::EmptyOptionValue);
                }
                package = Some(PathBuf::from(value));
            }
            _ if text.starts_with("--allow-image=") => {
                let value = &text["--allow-image=".len()..];
                if value.is_empty() {
                    return Err(CliError::EmptyOptionValue);
                }
                allowed_images.push(value.to_owned());
            }
            _ if text.starts_with("--allow-log=") => {
                let value = &text["--allow-log=".len()..];
                if value.is_empty() {
                    return Err(CliError::EmptyOptionValue);
                }
                allowed_logs.push(value.to_owned());
            }
            _ if text.starts_with('-') => return Err(CliError::UnknownOption),
            _ => return Err(CliError::UnexpectedPositional),
        }
    }

    let package_root = package.ok_or(CliError::MissingPackage)?;
    Ok(CliAction::Run(StartupConfig {
        package_root,
        allowed_images,
        allowed_logs,
    }))
}

fn option_text(value: OsString) -> Result<String, CliError> {
    let text = value.to_str().ok_or(CliError::InvalidOptionValue)?;
    if text.is_empty() {
        return Err(CliError::EmptyOptionValue);
    }
    Ok(text.to_owned())
}

/// Línea de versión estable.
pub fn version_line() -> String {
    format!("{SERVER_NAME} {SERVER_VERSION}")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn args(values: &[&str]) -> Vec<OsString> {
        values.iter().map(OsString::from).collect()
    }

    #[test]
    fn parses_package_and_explicit_authorizations() {
        let parsed = parse_args(args(&[
            "--package",
            "C:\\sintetico\\paquete",
            "--allow-image",
            "shot-1",
            "--allow-image=shot-2",
            "--allow-log=entry-1",
        ]))
        .expect("argumentos válidos");
        let CliAction::Run(config) = parsed else {
            panic!("se esperaba Run");
        };
        assert_eq!(config.package_root, PathBuf::from("C:\\sintetico\\paquete"));
        assert_eq!(config.allowed_images, vec!["shot-1", "shot-2"]);
        assert_eq!(config.allowed_logs, vec!["entry-1"]);
        assert!(!format!("{config:?}").contains("sintetico"));
    }

    #[test]
    fn defaults_to_no_authorizations() {
        let CliAction::Run(config) =
            parse_args(args(&["--package=C:\\sintetico"])).expect("paquete")
        else {
            panic!("se esperaba Run");
        };
        assert!(config.allowed_images.is_empty());
        assert!(config.allowed_logs.is_empty());
    }

    #[test]
    fn rejects_invalid_forms_with_static_errors() {
        assert!(matches!(
            parse_args(args(&[])),
            Err(CliError::MissingPackage)
        ));
        assert!(matches!(
            parse_args(args(&["--package"])),
            Err(CliError::MissingOptionValue)
        ));
        assert!(matches!(
            parse_args(args(&["--package="])),
            Err(CliError::EmptyOptionValue)
        ));
        assert!(matches!(
            parse_args(args(&["--package", "a", "--package", "b"])),
            Err(CliError::DuplicatePackage)
        ));
        assert!(matches!(
            parse_args(args(&["--allow-image"])),
            Err(CliError::MissingOptionValue)
        ));
        assert!(matches!(
            parse_args(args(&["--allow-log="])),
            Err(CliError::EmptyOptionValue)
        ));
        assert!(matches!(
            parse_args(args(&["--package", "a", "--desconocida"])),
            Err(CliError::UnknownOption)
        ));
        assert!(matches!(
            parse_args(args(&["paquete"])),
            Err(CliError::UnexpectedPositional)
        ));
        assert!(!CliError::UnknownOption.message().contains("desconocida"));
    }

    #[test]
    fn help_and_version_win_without_a_package() {
        assert!(matches!(parse_args(args(&["--help"])), Ok(CliAction::Help)));
        assert!(matches!(
            parse_args(args(&["--version"])),
            Ok(CliAction::Version)
        ));
        assert!(HELP_TEXT.contains("--allow-image"));
        assert!(HELP_TEXT.contains("--allow-log"));
        assert!(!HELP_TEXT.contains("T3"));
        assert_eq!(
            version_line(),
            format!("trace-mcp {}", env!("CARGO_PKG_VERSION"))
        );
    }
}
