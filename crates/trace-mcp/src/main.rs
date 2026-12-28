//! Ejecutable `trace-mcp`: arranque, validación y bucle MCP stdio.

use std::ffi::OsString;
use std::process::ExitCode;

use trace_mcp::{parse_args, version_line, CliAction, TraceMcpServer, HELP_TEXT, SERVER_NAME};

fn main() -> ExitCode {
    let args: Vec<OsString> = std::env::args_os().skip(1).collect();
    let action = match parse_args(args) {
        Ok(action) => action,
        Err(error) => {
            eprintln!("{SERVER_NAME}: {}: {error}", error.code());
            return ExitCode::from(2);
        }
    };

    match action {
        CliAction::Help => {
            print!("{HELP_TEXT}");
            ExitCode::SUCCESS
        }
        CliAction::Version => {
            println!("{}", version_line());
            ExitCode::SUCCESS
        }
        CliAction::Run(config) => {
            let server = match TraceMcpServer::open(config) {
                Ok(server) => server,
                Err(error) => {
                    eprintln!("{SERVER_NAME}: {}: {error}", error.code());
                    return ExitCode::from(1);
                }
            };
            let runtime = match tokio::runtime::Builder::new_multi_thread()
                .enable_all()
                .build()
            {
                Ok(runtime) => runtime,
                Err(_) => {
                    eprintln!(
                        "{SERVER_NAME}: runtime_error: no se pudo iniciar el entorno de ejecución"
                    );
                    return ExitCode::from(1);
                }
            };
            match runtime.block_on(server.serve_stdio()) {
                Ok(()) => ExitCode::SUCCESS,
                Err(error) => {
                    eprintln!("{SERVER_NAME}: {}: {error}", error.code());
                    ExitCode::from(1)
                }
            }
        }
    }
}
