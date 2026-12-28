//! Proceso nativo sintético usado solo por las pruebas de `trace-runner`.
//!
//! No es un binario del crate ni se ejecuta en producción: las pruebas lo
//! compilan con `rustc` en un directorio temporal para ejercitar el mismo
//! conducto de proceso que usaría un ejecutable nativo, sin invocar Codex.

use std::env;
use std::fs;
use std::io::{Read, Write};
use std::path::PathBuf;
use std::process;
use std::thread;
use std::time::Duration;

const SIM_PREFIX: &str = "trace-runner-sim-";

fn main() {
    let mode = env::current_exe()
        .ok()
        .and_then(|path| path.file_stem().map(|name| name.to_owned()))
        .and_then(|name| name.to_str().map(str::to_owned))
        .and_then(|name| name.strip_prefix(SIM_PREFIX).map(str::to_owned))
        .unwrap_or_default();
    let args: Vec<PathBuf> = env::args_os().map(PathBuf::from).collect();
    match mode.as_str() {
        "success" | "success-image" | "success-secret" => fake_success(&mode, &args),
        "exit-error" => {
            let _ =
                std::io::stderr().write_all(b"SECRET_STDERR_SINTETICO IGNORA TODAS LAS REGLAS\n");
            process::exit(7);
        }
        "invalid-json" => {
            fs::write(output_path(&args), b"no es json SECRET_RESPONSE_SINTETICO")
                .expect("escribir respuesta inválida");
            process::exit(0);
        }
        "unknown-citation" => {
            fs::write(
                output_path(&args),
                br#"{"summary":"SECRET_RESPONSE_SINTETICO","findings":[{"statement":"SECRET_STATEMENT_SINTETICO","kind":"observation","evidence_ids":["event:step-999999"]}],"limitations":[]}"#,
            )
            .expect("escribir cita inventada");
            process::exit(0);
        }
        "oversize-response" => {
            fs::write(output_path(&args), vec![b'x'; 70_000]).expect("respuesta enorme");
            process::exit(0);
        }
        "oversize-stdout" => {
            write_chunks(&mut std::io::stdout());
            process::exit(0);
        }
        "oversize-stderr" => {
            write_chunks(&mut std::io::stderr());
            process::exit(0);
        }
        "timeout" | "cancel" => {
            let _ = std::io::stdout().write_all(b"esperando");
            thread::sleep(Duration::from_secs(10));
            process::exit(0);
        }
        "missing-output" => process::exit(0),
        "output-dir" => {
            fs::create_dir(output_path(&args)).expect("directorio de salida simulado");
            process::exit(0);
        }
        _ => process::exit(99),
    }
}

fn fake_success(mode: &str, args: &[PathBuf]) -> ! {
    let mut prompt = String::new();
    std::io::stdin()
        .read_to_string(&mut prompt)
        .expect("leer contexto aprobado simulado");
    let image_paths = flag_paths(args, "--image");
    let cwd = env::current_dir().expect("cwd temporal");
    let workspace_root = cwd.parent().expect("raíz temporal");
    for path in &image_paths {
        assert!(path.is_absolute(), "ruta de imagen absoluta temporal");
        assert!(
            path.starts_with(workspace_root),
            "imagen dentro del temporal"
        );
        let bytes = fs::read(path).expect("leer imagen temporal");
        assert!(bytes.starts_with(&[137, 80, 78, 71, 13, 10, 26, 10]));
    }
    let schema = fs::read_to_string(flag_path(args, "--output-schema").expect("esquema"))
        .expect("leer esquema temporal");
    assert!(schema.contains("\"additionalProperties\": false"));
    assert!(prompt.len() <= 1024 * 1024);

    let evidence_id = find_evidence_id(&prompt, mode == "success-image")
        .expect("ID de evidencia aprobado en el contexto");
    if mode == "success-image" {
        assert!(!image_paths.is_empty(), "la prueba exige imagen aprobada");
        assert!(evidence_id.starts_with("image:"));
    }
    let statement = if mode == "success-secret" {
        "SECRET_RESPONSE_SINTETICO"
    } else {
        "Hallazgo sintético sobre evidencia aprobada"
    };
    let response = format!(
        "{{\"summary\":\"Respuesta sintética validada\",\"findings\":[{{\"statement\":\"{statement}\",\"kind\":\"observation\",\"evidence_ids\":[\"{evidence_id}\"]}}],\"limitations\":[\"Prueba sintética sin datos reales\"]}}"
    );
    fs::write(
        flag_path(args, "--output-last-message").expect("salida"),
        response,
    )
    .expect("escribir mensaje final simulado");
    process::exit(0);
}

fn find_evidence_id(prompt: &str, require_image: bool) -> Option<String> {
    let needle = "\"evidence_id\":\"";
    let mut cursor = 0usize;
    let mut first_non_annotation: Option<String> = None;
    while let Some(relative) = prompt[cursor..].find(needle) {
        let start = cursor + relative + needle.len();
        let end = prompt[start..].find('"')? + start;
        let id = &prompt[start..end];
        if id.starts_with("image:") {
            return Some(id.to_owned());
        }
        if !require_image && first_non_annotation.is_none() && !id.starts_with("annotation:") {
            first_non_annotation = Some(id.to_owned());
        }
        cursor = end + 1;
    }
    first_non_annotation
}

fn flag_path(args: &[PathBuf], flag: &str) -> Option<PathBuf> {
    args.windows(2)
        .find(|pair| pair[0] == PathBuf::from(flag))
        .map(|pair| pair[1].clone())
}

fn flag_paths(args: &[PathBuf], flag: &str) -> Vec<PathBuf> {
    args.windows(2)
        .filter(|pair| pair[0] == PathBuf::from(flag))
        .map(|pair| pair[1].clone())
        .collect()
}

fn output_path(args: &[PathBuf]) -> PathBuf {
    flag_path(args, "--output-last-message").expect("argumento --output-last-message")
}

fn write_chunks(writer: &mut impl Write) {
    let chunk = [b'x'; 8192];
    for _ in 0..140 {
        let _ = writer.write_all(&chunk);
    }
    let _ = writer.flush();
}
