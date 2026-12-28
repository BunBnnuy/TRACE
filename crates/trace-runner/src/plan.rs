//! Perfil de aislamiento verificado con la ayuda local de Codex CLI y
//! construcción determinista de argumentos/entorno.
//!
//! La ayuda de `codex-cli 0.180.0` documenta `--sandbox read-only`,
//! `--ask-for-approval never`, `--ignore-user-config`, `--ignore-rules`,
//! `--ephemeral`, `--no-subagents`, `--no-read-memories`,
//! `--web-search disabled`, `--image`, `--output-schema`,
//! `--output-last-message` y `--cd`, pero ninguna opción que desactive todas
//! las herramientas integradas ni que impida leer rutas absolutas del proyecto
//! o secretos. Además, `codex features list` mantiene activas otras funciones
//! con herramientas (`unified_exec`, `image_generation`, `in_app_browser`,
//! `browser_annotation_api`, etc.) y `codex debug prompt-input` con
//! `--disable shell_tool --disable view_image --disable apps --disable plugins
//! --disable hooks --disable computer_use --disable browser_use --disable
//! code_mode_host` sigue mostrando herramientas como `functions.exec`
//! (orquestador JavaScript), `wait`, `sleep`, `request_user_input_async` y
//! colaboración/subagentes. Por eso el perfil endurecido se conserva para
//! transparencia y pruebas, pero la ejecución real permanece bloqueada.

#[cfg(test)]
use std::ffi::OsString;
#[cfg(test)]
use std::path::Path;

use crate::limits::VERIFIED_CODEX_CLI_VERSION;

/// Motivo estático por el que la ejecución real de Codex sigue bloqueada.
pub const BLOCKED_REASON: &str = "codex-cli 0.180.0 no ofrece un modo documentado sin herramientas: codex features list mantiene shell_tool, view_image, apps, plugins, hooks, computer_use, browser_use, code_mode_host, unified_exec, image_generation e in_app_browser, y codex debug prompt-input con --disable de las funciones indicadas aún expone functions.exec (ejecución de código JavaScript) y herramientas de espera/colaboración; --sandbox read-only solo limita escrituras y no impide leer proyecto o secretos";

/// Evaluación pública del soporte de modo restringido del CLI oficial.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct IsolationCapability {
    /// Versión de CLI cuya ayuda local se verificó.
    pub cli_version: &'static str,
    /// Indica si puede garantizarse un modo sin herramientas ni acceso a
    /// proyecto/secretos. Actualmente siempre es `false`.
    pub supports_guaranteed_restricted_mode: bool,
    /// Motivo estático del bloqueo cuando no puede garantizarse.
    pub blocking_reason: &'static str,
    /// Opciones relevantes confirmadas en `--help` local.
    pub verified_help_options: &'static [&'static str],
}

/// Devuelve la evaluación de aislamiento del CLI oficial verificado.
pub const fn codex_isolation_capability() -> IsolationCapability {
    IsolationCapability {
        cli_version: VERIFIED_CODEX_CLI_VERSION,
        supports_guaranteed_restricted_mode: false,
        blocking_reason: BLOCKED_REASON,
        verified_help_options: &[
            "--ask-for-approval never",
            "--sandbox read-only",
            "--cd",
            "--ignore-user-config",
            "--ignore-rules",
            "--ephemeral",
            "--no-subagents",
            "--no-read-memories",
            "--web-search disabled",
            "--image",
            "--output-schema",
            "--output-last-message",
            "--color never",
        ],
    }
}

/// Esquema JSON fijo solicitado al CLI mediante `--output-schema`.
///
/// Repite las cotas estructurales de `trace-analysis`; la validación de citas
/// contra `evidence_index` se realiza siempre después con
/// [`crate::ApprovedAnalysis::validate_response_json`].
pub const RESPONSE_JSON_SCHEMA: &str = r#"{
  "$schema": "https://json-schema.org/draft/2020-12/schema",
  "type": "object",
  "additionalProperties": false,
  "required": ["summary", "findings", "limitations"],
  "properties": {
    "summary": { "type": "string", "minLength": 1, "maxLength": 4000 },
    "findings": {
      "type": "array",
      "minItems": 1,
      "maxItems": 32,
      "items": {
        "type": "object",
        "additionalProperties": false,
        "required": ["statement", "kind", "evidence_ids"],
        "properties": {
          "statement": { "type": "string", "minLength": 1, "maxLength": 1000 },
          "kind": { "type": "string", "enum": ["observation", "tester_report", "hypothesis"] },
          "evidence_ids": {
            "type": "array",
            "minItems": 1,
            "maxItems": 8,
            "items": { "type": "string", "minLength": 1 }
          }
        }
      }
    },
    "limitations": {
      "type": "array",
      "maxItems": 16,
      "items": { "type": "string", "minLength": 1, "maxLength": 500 }
    }
  }
}"#;

#[cfg(test)]
pub(crate) fn build_codex_args(
    work_dir: &Path,
    image_paths: &[std::path::PathBuf],
    schema_path: &Path,
    output_path: &Path,
) -> Vec<OsString> {
    let mut args: Vec<OsString> = Vec::with_capacity(24 + image_paths.len() * 2);
    for value in [
        "--ask-for-approval",
        "never",
        "--sandbox",
        "read-only",
        "--cd",
    ] {
        args.push(OsString::from(value));
    }
    args.push(work_dir.as_os_str().to_os_string());
    for value in [
        "exec",
        "--ignore-user-config",
        "--ignore-rules",
        "--ephemeral",
        "--skip-git-repo-check",
        "--no-subagents",
        "--no-read-memories",
        "--web-search",
        "disabled",
        "--color",
        "never",
    ] {
        args.push(OsString::from(value));
    }
    for image_path in image_paths {
        args.push(OsString::from("--image"));
        args.push(image_path.as_os_str().to_os_string());
    }
    args.push(OsString::from("--output-schema"));
    args.push(schema_path.as_os_str().to_os_string());
    args.push(OsString::from("--output-last-message"));
    args.push(output_path.as_os_str().to_os_string());
    args.push(OsString::from("-"));
    args
}

/// Construye un entorno mínimo sin variables heredadas de credenciales,
/// perfiles, proxies ni `PATH`. En Windows solo conserva la raíz del sistema
/// necesaria para cargar el ejecutable nativo.
#[cfg(test)]
pub(crate) fn build_minimal_env(
    home: &Path,
    codex_home: &Path,
    tmp: &Path,
) -> Vec<(OsString, OsString)> {
    let mut env: Vec<(OsString, OsString)> = Vec::with_capacity(12);
    let mut push = |key: &str, value: OsString| env.push((OsString::from(key), value));
    push("HOME", home.as_os_str().to_os_string());
    push("USERPROFILE", home.as_os_str().to_os_string());
    push("CODEX_HOME", codex_home.as_os_str().to_os_string());
    push("TEMP", tmp.as_os_str().to_os_string());
    push("TMP", tmp.as_os_str().to_os_string());
    push("TMPDIR", tmp.as_os_str().to_os_string());
    push("NO_COLOR", OsString::from("1"));
    push("TERM", OsString::from("dumb"));
    push("LANG", OsString::from("C"));
    push("LC_ALL", OsString::from("C"));
    #[cfg(target_os = "windows")]
    {
        if let Some(system_root) = std::env::var_os("SystemRoot") {
            push("SystemRoot", system_root.clone());
            push("WINDIR", system_root);
        }
    }
    env
}
