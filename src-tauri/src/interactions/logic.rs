//! Lógica pura de la sesión manual de interacción: coordenadas relativas,
//! máquina de estados de capturas posteriores, construcción de evidencia v0.2
//! y exportación local. Sin dependencias de UI ni de hooks de Windows para
//! poder probarla con datos sintéticos.

use std::collections::HashMap;
use std::fmt::Write as _;
use std::fs;
use std::path::Path;

use serde::Serialize;
use trace_evidence::interaction::{
    export_interaction_json, export_interaction_markdown, AfterCaptureInfo, AfterCaptureStatus,
    ClickEvent, ClickHit, InteractionContractVersion, InteractionEventKind, InteractionPolicy,
    InteractionSession, InteractionTimelineEvent, PointerButton,
};
use trace_evidence::{
    CapturePolicy, ContractError, Identifier, MarkerEvent, MarkerKind, RelativePngPath, Screenshot,
    ScreenshotEvent, Sha256Digest, TargetApplication, Timestamp, WindowsEnvironment, MAX_EVENTS,
    MAX_SCREENSHOTS,
};

use crate::capture;

/// Límite operativo de clics por sesión para dejar margen a marcadores y
/// capturas dentro de `MAX_EVENTS`.
pub const MAX_INTERACTION_CLICKS: u32 = 4_000;

/// Rectángulo visible del objetivo en píxeles físicos de pantalla.
///
/// Solo se usa en memoria para calcular y comprobar coordenadas relativas; no
/// se serializa en la evidencia.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ScreenRect {
    pub left: i32,
    pub top: i32,
    pub width: u32,
    pub height: u32,
}

impl ScreenRect {
    /// Convierte un punto de pantalla en coordenadas relativas al rectángulo.
    pub fn relative_point(self, screen_x: i32, screen_y: i32) -> Option<(u32, u32)> {
        if self.width == 0 || self.height == 0 {
            return None;
        }
        let rel_x = i64::from(screen_x) - i64::from(self.left);
        let rel_y = i64::from(screen_y) - i64::from(self.top);
        if rel_x < 0
            || rel_y < 0
            || rel_x >= i64::from(self.width)
            || rel_y >= i64::from(self.height)
        {
            return None;
        }
        Some((rel_x as u32, rel_y as u32))
    }
}

/// Imagen capturada ya codificada como PNG y con su resumen SHA-256.
#[derive(Debug, Clone)]
pub struct FrameImage {
    pub width: u32,
    pub height: u32,
    pub png: Vec<u8>,
    pub sha256: String,
}

/// Clic aceptado por el filtro de origen del hook de ratón.
#[derive(Debug, Clone)]
pub struct AcceptedClick {
    pub at_ms: u64,
    pub epoch: u64,
    pub seq: u64,
    pub button: PointerButton,
    pub x: u32,
    pub y: u32,
    pub width: u32,
    pub height: u32,
    pub hit: ClickHit,
    /// Rectángulo visible absoluto en el instante del clic; solo en memoria.
    pub geometry: ScreenRect,
}

/// Metadatos ya saneados para construir la sesión de evidencia.
#[derive(Debug, Clone)]
pub struct SessionMeta {
    pub session_id: String,
    pub title: String,
    pub captured_at: Timestamp,
    pub environment: WindowsEnvironment,
    pub application: TargetApplication,
}

/// Motivo por el que terminó la observación.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum StopReason {
    User,
    TargetClosed,
    AppClosed,
    LimitReached,
}

impl StopReason {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::User => "user",
            Self::TargetClosed => "target_closed",
            Self::AppClosed => "app_closed",
            Self::LimitReached => "limit_reached",
        }
    }

    fn end_label(self) -> &'static str {
        match self {
            Self::User => "Fin de la sesión manual",
            Self::TargetClosed => "Fin de la sesión manual: objetivo cerrado",
            Self::AppClosed => "Fin de la sesión manual: aplicación cerrada",
            Self::LimitReached => "Fin de la sesión manual: límite de evidencia alcanzado",
        }
    }
}

/// Resultado de intentar capturar el estado posterior a un clic.
#[allow(dead_code)]
#[derive(Debug, Clone)]
pub enum AfterAttempt {
    Captured {
        frame: FrameImage,
        geometry: ScreenRect,
    },
    WindowChanged,
    CaptureFailed,
    TargetClosed,
    Paused,
    Stopped,
    AmbiguousOverlap,
}

/// Resultado de resolver la captura posterior pendiente.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AfterCaptureOutcome {
    NothingPending,
    StalePending,
    Linked(Identifier),
    Unlinked(AfterCaptureStatus),
}

#[derive(Debug, Clone)]
struct ConfirmedScreenshot {
    id: Identifier,
    width: u32,
    height: u32,
}

#[derive(Debug, Clone)]
struct PendingAfter {
    event_index: usize,
    deadline_ms: u64,
    geometry: ScreenRect,
    click_at_ms: u64,
    seq: u64,
}

#[derive(Debug, Clone)]
struct StoredClick {
    button: PointerButton,
    x: u32,
    y: u32,
    target_width: u32,
    target_height: u32,
    hit: ClickHit,
    before_screenshot_id: Option<Identifier>,
    after_status: Option<AfterCaptureStatus>,
    after_screenshot_id: Option<Identifier>,
    after_captured_at_ms: Option<u64>,
}

#[derive(Debug, Clone)]
enum RecordedEvent {
    Marker {
        at_ms: u64,
        kind: MarkerKind,
        label: String,
    },
    Screenshot {
        at_ms: u64,
        screenshot_id: Identifier,
    },
    Click {
        at_ms: u64,
        click: StoredClick,
    },
}

/// Captura PNG lista para escribirse en el bundle.
#[derive(Debug, Clone)]
pub struct ExportFrame {
    pub screenshot_id: String,
    pub relative_path: String,
    pub png: Vec<u8>,
}

/// Evidencia validada y frames en memoria listos para exportar.
#[derive(Debug, Clone)]
pub struct BuiltInteraction {
    pub session: InteractionSession,
    pub frames: Vec<ExportFrame>,
    pub click_count: u32,
    pub screenshot_count: u32,
}

/// Sesión detenida pendiente de exportación.
#[derive(Debug, Clone)]
pub struct FinishedSession {
    pub built: BuiltInteraction,
    pub duration_ms: u64,
}

/// Resultado de exportar un bundle de sesión manual en local.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct InteractionExportResult {
    pub bundle_directory: String,
    pub session_id: String,
    pub session_json_path: String,
    pub session_markdown_path: String,
    pub screenshot_paths: Vec<String>,
    pub screenshot_count: u32,
    pub click_count: u32,
    pub duration_ms: u64,
    pub captured_at: String,
}

/// Acumulador de eventos, capturas y vínculos de una sesión manual.
pub struct InteractionRecorder {
    session_id: String,
    title: String,
    captured_at: Timestamp,
    environment: WindowsEnvironment,
    application: TargetApplication,
    screenshots: Vec<Screenshot>,
    frames: Vec<ExportFrame>,
    events: Vec<RecordedEvent>,
    next_screenshot_number: u32,
    last_confirmed: Option<ConfirmedScreenshot>,
    pending: Option<PendingAfter>,
    clicks_recorded: u32,
    initial_capture_available: bool,
}

impl InteractionRecorder {
    /// Crea el registro con marcador de inicio y captura inicial opcional.
    pub fn new(meta: SessionMeta, initial: Option<FrameImage>) -> Result<Self, String> {
        let mut recorder = Self {
            session_id: meta.session_id,
            title: meta.title,
            captured_at: meta.captured_at,
            environment: meta.environment,
            application: meta.application,
            screenshots: Vec::new(),
            frames: Vec::new(),
            events: Vec::new(),
            next_screenshot_number: 1,
            last_confirmed: None,
            pending: None,
            clicks_recorded: 0,
            initial_capture_available: false,
        };
        recorder.events.push(RecordedEvent::Marker {
            at_ms: 0,
            kind: MarkerKind::Start,
            label: "Inicio de la sesión manual".to_owned(),
        });
        if let Some(frame) = initial {
            let id = recorder.add_screenshot(0, &frame, "inicial", "Captura inicial")?;
            recorder.last_confirmed = Some(ConfirmedScreenshot {
                id,
                width: frame.width,
                height: frame.height,
            });
            recorder.initial_capture_available = true;
        }
        Ok(recorder)
    }

    pub fn initial_capture_available(&self) -> bool {
        self.initial_capture_available
    }

    pub fn screenshots_recorded(&self) -> u32 {
        self.screenshots.len() as u32
    }

    pub fn clicks_recorded(&self) -> u32 {
        self.clicks_recorded
    }

    pub fn pending_deadline_ms(&self) -> Option<u64> {
        self.pending.as_ref().map(|pending| pending.deadline_ms)
    }

    pub fn pending_seq(&self) -> Option<u64> {
        self.pending.as_ref().map(|pending| pending.seq)
    }

    pub fn pending_geometry(&self) -> Option<ScreenRect> {
        self.pending.as_ref().map(|pending| pending.geometry)
    }

    /// Registra un clic aceptado y programa su captura posterior.
    pub fn record_click(
        &mut self,
        click: AcceptedClick,
        deadline_ms: u64,
    ) -> Result<(), RecordClickError> {
        if self.clicks_recorded >= MAX_INTERACTION_CLICKS || self.events.len() + 4 > MAX_EVENTS {
            return Err(RecordClickError::LimitReached);
        }
        if self.pending.is_some() {
            self.cancel_pending(AfterCaptureStatus::AmbiguousOverlap);
        }

        let before_screenshot_id = self
            .last_confirmed
            .as_ref()
            .filter(|confirmed| confirmed.width == click.width && confirmed.height == click.height)
            .map(|confirmed| confirmed.id.clone());

        let index = self.events.len();
        self.events.push(RecordedEvent::Click {
            at_ms: click.at_ms,
            click: StoredClick {
                button: click.button,
                x: click.x,
                y: click.y,
                target_width: click.width,
                target_height: click.height,
                hit: click.hit,
                before_screenshot_id,
                after_status: None,
                after_screenshot_id: None,
                after_captured_at_ms: None,
            },
        });
        self.clicks_recorded = self.clicks_recorded.saturating_add(1);
        self.pending = Some(PendingAfter {
            event_index: index,
            deadline_ms,
            geometry: click.geometry,
            click_at_ms: click.at_ms,
            seq: click.seq,
        });
        Ok(())
    }

    /// Cancela la captura posterior pendiente con un estado no ambiguo.
    pub fn cancel_pending(&mut self, status: AfterCaptureStatus) -> bool {
        debug_assert_ne!(status, AfterCaptureStatus::Linked);
        let Some(pending) = self.pending.take() else {
            return false;
        };
        self.resolve_click(pending.event_index, status, None, None);
        true
    }

    /// Completa la captura posterior si sigue correspondiendo al último clic.
    pub fn complete_after_capture(
        &mut self,
        completion_ms: u64,
        seq: u64,
        attempt: AfterAttempt,
    ) -> AfterCaptureOutcome {
        let Some(pending) = self.pending.as_ref() else {
            return AfterCaptureOutcome::NothingPending;
        };
        if pending.seq != seq {
            return AfterCaptureOutcome::StalePending;
        }
        let pending = self.pending.take().expect("pendiente comprobado");
        match attempt {
            AfterAttempt::Captured { frame, geometry } => {
                if geometry != pending.geometry
                    || frame.width != pending.geometry.width
                    || frame.height != pending.geometry.height
                {
                    self.resolve_click(
                        pending.event_index,
                        AfterCaptureStatus::WindowChanged,
                        None,
                        None,
                    );
                    return AfterCaptureOutcome::Unlinked(AfterCaptureStatus::WindowChanged);
                }
                let screenshot_at_ms = completion_ms.max(pending.click_at_ms.saturating_add(1));
                if self.screenshots.len() >= MAX_SCREENSHOTS || self.events.len() + 2 > MAX_EVENTS {
                    self.resolve_click(
                        pending.event_index,
                        AfterCaptureStatus::LimitReached,
                        None,
                        None,
                    );
                    return AfterCaptureOutcome::Unlinked(AfterCaptureStatus::LimitReached);
                }
                match self.add_screenshot(
                    screenshot_at_ms,
                    &frame,
                    "tras-clic",
                    "Captura posterior al clic",
                ) {
                    Ok(id) => {
                        self.resolve_click(
                            pending.event_index,
                            AfterCaptureStatus::Linked,
                            Some(id.clone()),
                            Some(screenshot_at_ms),
                        );
                        self.last_confirmed = Some(ConfirmedScreenshot {
                            id: id.clone(),
                            width: frame.width,
                            height: frame.height,
                        });
                        AfterCaptureOutcome::Linked(id)
                    }
                    Err(_) => {
                        self.resolve_click(
                            pending.event_index,
                            AfterCaptureStatus::CaptureFailed,
                            None,
                            None,
                        );
                        AfterCaptureOutcome::Unlinked(AfterCaptureStatus::CaptureFailed)
                    }
                }
            }
            AfterAttempt::WindowChanged => {
                self.resolve_click(
                    pending.event_index,
                    AfterCaptureStatus::WindowChanged,
                    None,
                    None,
                );
                AfterCaptureOutcome::Unlinked(AfterCaptureStatus::WindowChanged)
            }
            AfterAttempt::CaptureFailed => {
                self.resolve_click(
                    pending.event_index,
                    AfterCaptureStatus::CaptureFailed,
                    None,
                    None,
                );
                AfterCaptureOutcome::Unlinked(AfterCaptureStatus::CaptureFailed)
            }
            AfterAttempt::TargetClosed => {
                self.resolve_click(
                    pending.event_index,
                    AfterCaptureStatus::TargetClosed,
                    None,
                    None,
                );
                AfterCaptureOutcome::Unlinked(AfterCaptureStatus::TargetClosed)
            }
            AfterAttempt::Paused => {
                self.resolve_click(pending.event_index, AfterCaptureStatus::Paused, None, None);
                AfterCaptureOutcome::Unlinked(AfterCaptureStatus::Paused)
            }
            AfterAttempt::Stopped => {
                self.resolve_click(pending.event_index, AfterCaptureStatus::Stopped, None, None);
                AfterCaptureOutcome::Unlinked(AfterCaptureStatus::Stopped)
            }
            AfterAttempt::AmbiguousOverlap => {
                self.resolve_click(
                    pending.event_index,
                    AfterCaptureStatus::AmbiguousOverlap,
                    None,
                    None,
                );
                AfterCaptureOutcome::Unlinked(AfterCaptureStatus::AmbiguousOverlap)
            }
        }
    }

    pub fn pause(&mut self, at_ms: u64) {
        self.cancel_pending(AfterCaptureStatus::Paused);
        self.push_marker(at_ms, MarkerKind::Checkpoint, "Pausa de observación");
    }

    pub fn resume(&mut self, at_ms: u64) {
        self.push_marker(at_ms, MarkerKind::Checkpoint, "Reanudación de observación");
    }

    pub fn stop(&mut self, at_ms: u64, reason: StopReason) {
        if self.pending.is_some() {
            let status = match reason {
                StopReason::User => AfterCaptureStatus::Stopped,
                StopReason::TargetClosed | StopReason::AppClosed => {
                    AfterCaptureStatus::TargetClosed
                }
                StopReason::LimitReached => AfterCaptureStatus::LimitReached,
            };
            self.cancel_pending(status);
        }
        if self.events.len() < MAX_EVENTS {
            self.events.push(RecordedEvent::Marker {
                at_ms,
                kind: MarkerKind::End,
                label: reason.end_label().to_owned(),
            });
        }
    }

    /// Construye y valida la sesión de interacción y devuelve sus PNG en memoria.
    pub fn build(mut self) -> Result<BuiltInteraction, ContractError> {
        if self.pending.is_some() {
            self.cancel_pending(AfterCaptureStatus::Stopped);
        }
        let click_count = self.clicks_recorded;
        let screenshot_count = self.screenshots.len() as u32;
        let mut records = self.events;
        records.sort_by_key(|event| match event {
            RecordedEvent::Marker { at_ms, .. }
            | RecordedEvent::Screenshot { at_ms, .. }
            | RecordedEvent::Click { at_ms, .. } => *at_ms,
        });
        let mut events = Vec::with_capacity(records.len());
        for record in records {
            match record {
                RecordedEvent::Marker { at_ms, kind, label } => {
                    events.push(InteractionTimelineEvent {
                        at_ms,
                        event: InteractionEventKind::Marker(MarkerEvent { kind, label }),
                    });
                }
                RecordedEvent::Screenshot {
                    at_ms,
                    screenshot_id,
                } => {
                    events.push(InteractionTimelineEvent {
                        at_ms,
                        event: InteractionEventKind::Screenshot(ScreenshotEvent { screenshot_id }),
                    });
                }
                RecordedEvent::Click { at_ms, click } => {
                    let status = click.after_status.unwrap_or(AfterCaptureStatus::Stopped);
                    let after_capture = if status == AfterCaptureStatus::Linked {
                        AfterCaptureInfo {
                            status,
                            screenshot_id: click.after_screenshot_id,
                            captured_at_ms: click.after_captured_at_ms,
                        }
                    } else {
                        AfterCaptureInfo {
                            status,
                            screenshot_id: None,
                            captured_at_ms: None,
                        }
                    };
                    events.push(InteractionTimelineEvent {
                        at_ms,
                        event: InteractionEventKind::Click(ClickEvent {
                            button: click.button,
                            x: click.x,
                            y: click.y,
                            target_width: click.target_width,
                            target_height: click.target_height,
                            hit: click.hit,
                            before_screenshot_id: click.before_screenshot_id,
                            after_capture,
                        }),
                    });
                }
            }
        }

        let session = InteractionSession {
            contract_version: InteractionContractVersion::CURRENT,
            session_id: Identifier::new(self.session_id)?,
            title: self.title,
            captured_at: self.captured_at,
            environment: self.environment,
            application: self.application,
            capture_policy: CapturePolicy::default(),
            interaction_policy: InteractionPolicy::default(),
            screenshots: self.screenshots,
            events,
        };
        let sanitized = session.sanitized();
        sanitized.validate()?;
        Ok(BuiltInteraction {
            session: sanitized,
            frames: self.frames,
            click_count,
            screenshot_count,
        })
    }

    fn add_screenshot(
        &mut self,
        at_ms: u64,
        frame: &FrameImage,
        slug: &str,
        caption: &str,
    ) -> Result<Identifier, String> {
        let number = self.next_screenshot_number;
        self.next_screenshot_number = number.saturating_add(1);
        let id_text = format!("captura-{number:02}");
        let relative_path = format!("screenshots/{number:02}-{slug}.png");
        let id = Identifier::new(id_text).map_err(|_| "identificador de captura inválido")?;
        let path =
            RelativePngPath::new(relative_path.clone()).map_err(|_| "ruta de captura inválida")?;
        let sha256 =
            Sha256Digest::new(frame.sha256.clone()).map_err(|_| "resumen SHA-256 inválido")?;
        if frame.width == 0 || frame.height == 0 {
            return Err("dimensiones de captura inválidas".to_owned());
        }
        self.screenshots.push(Screenshot {
            id: id.clone(),
            path,
            caption: Some(caption.to_owned()),
            width: Some(frame.width),
            height: Some(frame.height),
            sha256: Some(sha256),
        });
        self.frames.push(ExportFrame {
            screenshot_id: id.as_str().to_owned(),
            relative_path,
            png: frame.png.clone(),
        });
        self.events.push(RecordedEvent::Screenshot {
            at_ms,
            screenshot_id: id.clone(),
        });
        Ok(id)
    }

    fn resolve_click(
        &mut self,
        event_index: usize,
        status: AfterCaptureStatus,
        screenshot_id: Option<Identifier>,
        captured_at_ms: Option<u64>,
    ) {
        if let Some(RecordedEvent::Click { click, .. }) = self.events.get_mut(event_index) {
            click.after_status = Some(status);
            click.after_screenshot_id = screenshot_id;
            click.after_captured_at_ms = captured_at_ms;
        }
    }

    fn push_marker(&mut self, at_ms: u64, kind: MarkerKind, label: &str) {
        // Reserva espacio para el marcador de fin.
        if self.events.len() + 2 > MAX_EVENTS {
            return;
        }
        self.events.push(RecordedEvent::Marker {
            at_ms,
            kind,
            label: label.to_owned(),
        });
    }
}

/// Error al intentar registrar un clic por límites de evidencia.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RecordClickError {
    LimitReached,
}

/// Codifica píxeles RGB sintéticos o capturados como PNG y calcula su SHA-256.
pub fn encode_frame(width: u32, height: u32, rgb: &[u8]) -> Result<FrameImage, String> {
    let png = capture::encode_png(width, height, rgb)?;
    let sha256 = capture::sha256_hex(&png);
    Ok(FrameImage {
        width,
        height,
        png,
        sha256,
    })
}

/// Exporta la sesión detenida a una carpeta nueva del destino local.
pub fn export_bundle(
    destination: &Path,
    finished: &FinishedSession,
) -> Result<InteractionExportResult, String> {
    let mut session = finished.built.session.clone();
    let stamp = capture::stamp_from_timestamp(&session.captured_at)?;
    let (bundle_dir, bundle_name, mut partial) = capture::reserve_bundle_dir(destination, &stamp)?;

    let write_result = (|| -> Result<InteractionExportResult, String> {
        session.session_id = Identifier::new(bundle_name.clone()).map_err(|_| {
            "No se pudo generar un identificador de sesión válido. No se guardó ningún archivo."
                .to_owned()
        })?;
        session
            .validate()
            .map_err(|error| format!("La evidencia no cumple el contrato v0.2 ({error})."))?;

        let frames_by_id: HashMap<&str, &ExportFrame> = finished
            .built
            .frames
            .iter()
            .map(|frame| (frame.screenshot_id.as_str(), frame))
            .collect();
        let mut ordered_frames: Vec<&ExportFrame> = Vec::with_capacity(session.screenshots.len());
        for screenshot in &session.screenshots {
            let Some(frame) = frames_by_id.get(screenshot.id.as_str()) else {
                return Err(
                    "Falta una imagen de la evidencia en memoria. No se guardó ningún archivo."
                        .to_owned(),
                );
            };
            if frame.relative_path != screenshot.path.as_str() {
                return Err(
                    "La ruta de una imagen no coincide con el catálogo. No se guardó ningún archivo."
                        .to_owned(),
                );
            }
            ordered_frames.push(*frame);
        }
        if frames_by_id.len() != session.screenshots.len() {
            return Err(
                "La evidencia contiene imágenes no referenciadas. No se guardó ningún archivo."
                    .to_owned(),
            );
        }

        let session_json = export_interaction_json(&session).map_err(|error| {
            format!("No se pudo exportar session.json según el contrato v0.2 ({error}).")
        })?;
        let session_markdown = export_interaction_markdown(&session).map_err(|error| {
            format!("No se pudo exportar session.md según el contrato v0.2 ({error}).")
        })?;

        let screenshots_dir = bundle_dir.join("screenshots");
        if !ordered_frames.is_empty() {
            fs::create_dir(&screenshots_dir).map_err(|_| write_failure_message())?;
        }
        let mut screenshot_paths = Vec::with_capacity(ordered_frames.len());
        for frame in &ordered_frames {
            let target = frame
                .relative_path
                .split('/')
                .fold(bundle_dir.clone(), |path, segment| path.join(segment));
            if let Some(parent) = target.parent() {
                if parent != bundle_dir && !parent.exists() {
                    fs::create_dir_all(parent).map_err(|_| write_failure_message())?;
                }
            }
            capture::write_new_file(&target, &frame.png).map_err(|_| write_failure_message())?;
            screenshot_paths.push(capture::path_to_string(&target));
        }

        let json_path = bundle_dir.join("session.json");
        let markdown_path = bundle_dir.join("session.md");
        capture::write_new_file(&json_path, session_json.as_bytes())
            .map_err(|_| write_failure_message())?;
        capture::write_new_file(&markdown_path, session_markdown.as_bytes())
            .map_err(|_| write_failure_message())?;

        Ok(InteractionExportResult {
            bundle_directory: capture::path_to_string(&bundle_dir),
            session_id: bundle_name.clone(),
            session_json_path: capture::path_to_string(&json_path),
            session_markdown_path: capture::path_to_string(&markdown_path),
            screenshot_paths,
            screenshot_count: finished.built.screenshot_count,
            click_count: finished.built.click_count,
            duration_ms: finished.duration_ms,
            captured_at: session.captured_at.to_string(),
        })
    })();

    match write_result {
        Ok(result) => {
            partial.disarm();
            Ok(result)
        }
        Err(message) => Err(capture::abort_and_cleanup(&mut partial, message)),
    }
}

fn write_failure_message() -> String {
    "No se pudieron escribir los archivos de evidencia. Comprueba los permisos y el espacio libre."
        .to_owned()
}

/// Ayuda de pruebas y diagnóstico: formato estable de duración monotónica.
#[allow(dead_code)]
pub fn format_duration_ms(ms: u64) -> String {
    let millis = ms % 1_000;
    let seconds = (ms / 1_000) % 60;
    let minutes = (ms / 60_000) % 60;
    let hours = ms / 3_600_000;
    let mut out = String::new();
    let _ = write!(out, "{hours:02}:{minutes:02}:{seconds:02}.{millis:03}");
    out
}
