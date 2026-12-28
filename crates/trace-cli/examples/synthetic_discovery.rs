//! Ejemplo sintético que imprime un informe JSON sin rutas privadas.

use std::ffi::OsString;
use std::fs;

use trace_cli::{discover_report, DiscoveryRequest};

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let root = std::env::temp_dir().join(format!(
        "trace-cli-ejemplo-sintetico-{}",
        std::process::id()
    ));
    let bin = root.join("Program Files").join("Codex CLI");
    fs::create_dir_all(&bin)?;
    fs::write(bin.join("codex.cmd"), b"shim sintetico que no se lee")?;
    fs::write(bin.join("codex.exe"), b"ejecutable sintetico que no se lee")?;

    let path_env = OsString::from(bin.to_string_lossy().into_owned());
    let request = DiscoveryRequest::new(Some(path_env))
        .with_explicit_location(root.join("ubicacion-sintetica-ausente"));
    let report = discover_report(&request)?;

    println!("{}", serde_json::to_string_pretty(&report)?);

    let _ = fs::remove_dir_all(&root);
    Ok(())
}
