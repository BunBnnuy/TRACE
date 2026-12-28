//! Genera una vista previa sintética por stdout, sin rutas ni datos reales.
//!
//! Los archivos se crean en un directorio temporal propio y se eliminan al
//! terminar. No debe usarse con logs reales en este ejemplo.

use std::fs;
use std::time::{SystemTime, UNIX_EPOCH};

use trace_logs::{
    preview_logs, EvidenceEvent, EvidenceEventKind, LogPreviewRequest, SessionWindow,
};

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let nonce = SystemTime::now().duration_since(UNIX_EPOCH)?.as_nanos();
    let directory = std::env::temp_dir().join(format!(
        "trace-logs-ejemplo-sintetico-{}-{nonce}",
        std::process::id()
    ));
    fs::create_dir_all(&directory)?;
    let log_path = directory.join("sintetico.log");
    fs::write(
        &log_path,
        concat!(
            "2026-12-28T10:00:00Z INFO Inicio de sesion sintetica\r\n",
            "2026-12-28T12:00:01.250+02:00 [WARN] Aviso con password=SINTETICO_EJEMPLO\r\n",
            "2026-12-28T10:00:03Z DEBUG Detalle fuera de nivel\r\n",
        ),
    )?;

    let window = SessionWindow::new("2026-12-28T10:00:00Z", "2026-12-28T10:00:05Z")?;
    let request = LogPreviewRequest::new("sesion-sintetica-ejemplo", window, vec![log_path])
        .with_evidence_events(vec![EvidenceEvent {
            at_ms: 1_250,
            kind: EvidenceEventKind::Action,
            label: Some("Accion sintetica usuario=persona_ficticia".to_owned()),
        }]);

    let result = preview_logs(&request);
    let _ = fs::remove_dir_all(&directory);
    let preview = result?;
    println!("{}", serde_json::to_string_pretty(&preview)?);
    Ok(())
}
