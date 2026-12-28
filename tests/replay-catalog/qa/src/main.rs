//! Herramienta offline de QA para captura retroactiva y catalogo persistido.
//!
//! Subcomandos:
//! - `verify`: comprueba un bundle retroactivo real y la base SQLite del catalogo.
//! - `emit-fixture`: genera artefactos sinteticos con los contratos reales.
//! - `selftest`: ejecuta casos sinteticos positivos y negativos sobre `verify`.
//!
//! No abre GUI, no usa red, no lee el perfil real de TRACE y no modifica los
//! artefactos verificados (la base SQLite se abre en solo lectura).

mod fixture;
mod selftest;
mod verify;

use std::env;
use std::path::PathBuf;
use std::process::ExitCode;

const PROJECT_NAME: &str = "QA sintetico replay catalogo";

fn usage() -> &'static str {
    "uso:\n  trace-replay-catalog-qa verify --bundle <carpeta> --database <sqlite> [--project-name <nombre>] [--require-contract 0.2|0.3] [--require-synthetic-flow]\n  trace-replay-catalog-qa emit-fixture <carpeta_salida> [--contract 0.2|0.3]\n  trace-replay-catalog-qa selftest"
}

fn parse_flag_value(args: &[String], index: &mut usize, flag: &str) -> Result<String, String> {
    *index += 1;
    args.get(*index)
        .cloned()
        .ok_or_else(|| format!("falta el valor de {flag}"))
}

fn run_verify_cli(args: &[String]) -> Result<ExitCode, String> {
    let mut bundle: Option<PathBuf> = None;
    let mut database: Option<PathBuf> = None;
    let mut project_name = PROJECT_NAME.to_owned();
    let mut require_contract: Option<String> = None;
    let mut require_synthetic_flow = false;

    let mut index = 0;
    while index < args.len() {
        match args[index].as_str() {
            "--bundle" => {
                bundle = Some(PathBuf::from(parse_flag_value(
                    args, &mut index, "--bundle",
                )?));
            }
            "--database" => {
                database = Some(PathBuf::from(parse_flag_value(
                    args,
                    &mut index,
                    "--database",
                )?));
            }
            "--project-name" => {
                project_name = parse_flag_value(args, &mut index, "--project-name")?;
            }
            "--require-contract" => {
                let value = parse_flag_value(args, &mut index, "--require-contract")?;
                if value != "0.2" && value != "0.3" {
                    return Err("--require-contract solo admite 0.2 o 0.3".to_owned());
                }
                require_contract = Some(value);
            }
            "--require-synthetic-flow" => {
                require_synthetic_flow = true;
            }
            "-h" | "--help" => {
                return Err(usage().to_owned());
            }
            other => return Err(format!("argumento desconocido: {other}")),
        }
        index += 1;
    }

    let Some(bundle) = bundle else {
        return Err("falta --bundle".to_owned());
    };
    let Some(database) = database else {
        return Err("falta --database".to_owned());
    };

    let options = verify::VerifyOptions {
        bundle,
        database,
        project_name,
        require_contract,
        require_synthetic_flow,
    };
    let result = verify::verify_artifacts(&options);
    for line in &result.lines {
        println!("{line}");
    }
    match result.status {
        verify::VerifyStatus::Pass => {
            println!(
                "[RESULT] verificacion replay+catalogo: {} superadas, {} fallidas",
                result.passed, result.failed
            );
            Ok(ExitCode::from(0))
        }
        verify::VerifyStatus::Fail => {
            println!(
                "[RESULT] verificacion replay+catalogo: {} superadas, {} fallidas",
                result.passed, result.failed
            );
            Ok(ExitCode::from(1))
        }
        verify::VerifyStatus::Inconclusive => Ok(ExitCode::from(2)),
    }
}

fn run_emit_cli(args: &[String]) -> Result<ExitCode, String> {
    let Some(output) = args.first() else {
        return Err("falta la carpeta de salida".to_owned());
    };
    let mut contract = "0.3".to_owned();
    let mut index = 1;
    while index < args.len() {
        match args[index].as_str() {
            "--contract" => {
                let value = parse_flag_value(args, &mut index, "--contract")?;
                if value != "0.2" && value != "0.3" {
                    return Err("--contract solo admite 0.2 o 0.3".to_owned());
                }
                contract = value;
            }
            other => return Err(format!("argumento desconocido: {other}")),
        }
        index += 1;
    }
    let emitted = fixture::emit_fixture(PathBuf::from(output).as_path(), &contract)?;
    println!(
        "{}",
        serde_json::to_string(&emitted).map_err(|e| e.to_string())?
    );
    Ok(ExitCode::from(0))
}

fn main() -> ExitCode {
    let args: Vec<String> = env::args().skip(1).collect();
    let result = match args.first().map(String::as_str) {
        Some("verify") => run_verify_cli(&args[1..]),
        Some("emit-fixture") => run_emit_cli(&args[1..]),
        Some("selftest") if args.len() == 1 => selftest::run_selftest().map(ExitCode::from),
        Some("-h") | Some("--help") | None => {
            println!("{}", usage());
            return ExitCode::from(0);
        }
        Some(other) => Err(format!("subcomando desconocido: {other}")),
    };
    match result {
        Ok(code) => code,
        Err(message) => {
            eprintln!("{message}");
            eprintln!("{}", usage());
            ExitCode::from(2)
        }
    }
}
