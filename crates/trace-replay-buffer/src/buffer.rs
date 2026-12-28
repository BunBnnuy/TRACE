//! Búfer circular temporal en memoria y construcción de instantáneas coherentes.

use std::collections::{BTreeMap, HashMap, HashSet, VecDeque};
use std::sync::Arc;

use trace_evidence::interaction::{
    AfterCaptureInfo, AfterCaptureStatus, ClickEvent, ClickHit, InteractionContractVersion,
    InteractionEventKind, InteractionPolicy, InteractionSession, InteractionTimelineEvent,
    PointerButton,
};
use trace_evidence::uia::{
    UiaCaptureStatus, UiaClickEvent, UiaContractVersion, UiaEventKind, UiaInteractionSession,
    UiaObservationEvent, UiaPolicy, UiaTimelineEvent,
};
use trace_evidence::{
    filter_text, CapturePolicy, Identifier, MarkerEvent, MarkerKind, RelativePngPath, Screenshot,
    ScreenshotEvent, Sha256Digest, Timestamp, MAX_IMAGE_DIMENSION, MAX_LABEL_CHARS,
    MAX_TITLE_CHARS,
};

use crate::clock::{ReplayClock, SystemClock};
use crate::error::ReplayError;
use crate::model::{
    BufferStats, CaptureTarget, ClickInput, ClickToken, EnableOptions, MarkRequest, MarkerReceipt,
    PendingMarkerInfo, ReplayConfig, ReplayState, ScreenshotInput, ScreenshotToken,
    UiaObservationInput,
};
use crate::sanitize::{
    clean_optional, clean_required, sanitize_target, sanitize_uia_control, sha256_digest,
    validate_png, validate_uia_control,
};
use crate::snapshot::{
    ReplayScreenshot, ReplaySnapshot, ReplaySnapshotVersion, SnapshotEvidence, SnapshotMarker,
    SnapshotRange,
};

const START_LABEL: &str = "Inicio de captura retroactiva";
const END_LABEL: &str = "Fin de captura retroactiva";

/// [Usage] interna para límites; el nombre evita ruido en la API pública.
#[derive(Debug, Clone, Copy, Default)]
struct Usage {
    events: usize,
    screenshots: usize,
    bytes: usize,
}

impl Usage {
    fn of_item(item: &StoredItem) -> Self {
        match &item.kind {
            InternalItem::Marker(_) => Self {
                events: 1,
                screenshots: 0,
                bytes: 0,
            },
            InternalItem::Screenshot(data) => Self {
                events: 1,
                screenshots: 1,
                bytes: data.png.len(),
            },
            InternalItem::Click(click) => Self {
                events: 1 + usize::from(click.uia.is_some()),
                screenshots: 0,
                bytes: 0,
            },
        }
    }

    fn add(&mut self, other: Self) {
        self.events = self.events.saturating_add(other.events);
        self.screenshots = self.screenshots.saturating_add(other.screenshots);
        self.bytes = self.bytes.saturating_add(other.bytes);
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct MarkerData {
    kind: MarkerKind,
    label: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct ScreenshotData {
    png: Arc<[u8]>,
    width: u32,
    height: u32,
    caption: Option<String>,
    sha256: Sha256Digest,
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct StoredUiaObservation {
    recorded_at_clock_ms: u64,
    status: UiaCaptureStatus,
    control: Option<trace_evidence::UiaControl>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
enum ClickAfter {
    Pending,
    Linked { screenshot: u64 },
    Unlinked(AfterCaptureStatus),
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct ClickData {
    button: PointerButton,
    x: u32,
    y: u32,
    target_width: u32,
    target_height: u32,
    hit: ClickHit,
    before_screenshot: Option<u64>,
    after: ClickAfter,
    uia: Option<StoredUiaObservation>,
}

#[derive(Debug, Clone)]
enum InternalItem {
    Marker(MarkerData),
    Screenshot(Arc<ScreenshotData>),
    Click(ClickData),
}

#[derive(Debug, Clone)]
struct StoredItem {
    seq: u64,
    at_clock_ms: u64,
    kind: InternalItem,
}

#[derive(Debug, Clone)]
struct PendingCapture {
    snapshot_id: Identifier,
    session_id: Identifier,
    target: CaptureTarget,
    captured_at: Timestamp,
    origin_clock_ms: u64,
    marker_label: String,
    marker_at_clock_ms: u64,
    requested_post_context_ms: u64,
    deadline_clock_ms: Option<u64>,
    open: bool,
    end_clock_ms: Option<u64>,
    captured_post_context_ms: Option<u64>,
    items: BTreeMap<u64, StoredItem>,
}

#[derive(Debug, Clone)]
struct ActiveBinding {
    target: CaptureTarget,
    captured_at: Timestamp,
    origin_clock_ms: u64,
}

/// Búfer circular temporal en memoria para captura retroactiva opt-in.
///
/// ## Estados
///
/// - [`ReplayState::Disabled`]: estado inicial por defecto. No retiene datos,
///   no acepta capturas y no exporta nada. Solo [`ReplayBuffer::enable`] lo
///   activa explícitamente.
/// - [`ReplayState::Active`]: graba en un anillo temporal acotado para un único
///   objetivo.
/// - [`ReplayState::Paused`]: deja de grabar y vacía el anillo activo. La
///   captura marcada pendiente, si existe, queda congelada y puede exportarse o
///   descartarse; al reanudar se abre una época nueva y vacía, sin mezclar
///   datos anteriores.
///
/// ## Límites
///
/// La retención se aplica sobre la unión única del anillo activo y la captura
/// pendiente: eventos (cada observación UIA cuenta como evento adicional),
/// capturas y bytes PNG. Al añadir una entrada se evictan primero las entradas
/// vivas más antiguas no fijadas por una captura pendiente; si aun así no cabe,
/// la operación falla de forma atómica con [`ReplayError::CapacityExceeded`].
/// La coherencia de referencias se resuelve al construir la instantánea: una
/// captura previa ausente deja de referenciarse, una captura posterior ausente
/// se degrada a `stopped` y las observaciones UIA faltantes se sintetizan como
/// degradadas `stopped` cuando la instantánea usa v0.3.
pub struct ReplayBuffer {
    clock: Box<dyn ReplayClock>,
    config: ReplayConfig,
    phase: ReplayState,
    binding: Option<ActiveBinding>,
    epoch: u64,
    last_clock_ms: Option<u64>,
    next_seq: u64,
    next_snapshot_seq: u64,
    live: VecDeque<u64>,
    store: HashMap<u64, StoredItem>,
    pending: Option<PendingCapture>,
    used_session_ids: HashSet<String>,
}

impl std::fmt::Debug for ReplayBuffer {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("ReplayBuffer")
            .field("config", &self.config)
            .field("phase", &self.phase)
            .field("epoch", &self.epoch)
            .field("live_items", &self.live.len())
            .field("has_pending", &self.pending.is_some())
            .finish_non_exhaustive()
    }
}

impl Default for ReplayBuffer {
    fn default() -> Self {
        Self::new()
    }
}

impl ReplayBuffer {
    /// Crea un búfer inactivo por defecto con reloj monotónico del sistema.
    pub fn new() -> Self {
        Self::with_clock(Box::new(SystemClock::new()))
    }

    /// Crea un búfer inactivo por defecto con un reloj inyectado.
    pub fn with_clock(clock: Box<dyn ReplayClock>) -> Self {
        Self {
            clock,
            config: ReplayConfig::default(),
            phase: ReplayState::Disabled,
            binding: None,
            epoch: 0,
            last_clock_ms: None,
            next_seq: 1,
            next_snapshot_seq: 1,
            live: VecDeque::new(),
            store: HashMap::new(),
            pending: None,
            used_session_ids: HashSet::new(),
        }
    }

    /// Crea un búfer inactivo con la configuración indicada y reloj del sistema.
    pub fn with_config(config: ReplayConfig) -> Result<Self, ReplayError> {
        Self::with_config_and_clock(config, Box::new(SystemClock::new()))
    }

    /// Crea un búfer inactivo con configuración y reloj inyectados.
    pub fn with_config_and_clock(
        config: ReplayConfig,
        clock: Box<dyn ReplayClock>,
    ) -> Result<Self, ReplayError> {
        config.validate()?;
        let mut buffer = Self::with_clock(clock);
        buffer.config = config;
        Ok(buffer)
    }

    /// Configuración vigente.
    pub fn config(&self) -> &ReplayConfig {
        &self.config
    }

    /// Estado actual del búfer.
    pub fn state(&self) -> ReplayState {
        self.phase
    }

    /// Indica si el búfer fue habilitado explícitamente (activo o en pausa).
    pub fn is_enabled(&self) -> bool {
        self.phase != ReplayState::Disabled
    }

    /// Indica si está grabando en este momento.
    pub fn is_recording(&self) -> bool {
        self.phase == ReplayState::Active
    }

    /// Objetivo saneado al que está vinculado el búfer, si está habilitado.
    pub fn target(&self) -> Option<&CaptureTarget> {
        self.binding.as_ref().map(|binding| &binding.target)
    }

    /// Información de la captura marcada pendiente, si existe.
    pub fn pending_marker(&self) -> Option<PendingMarkerInfo> {
        let pending = self.pending.as_ref()?;
        let now = self
            .clock
            .now_ms()
            .max(self.last_clock_ms.unwrap_or(0))
            .max(pending.marker_at_clock_ms);
        let captured_post_context_ms = if pending.open {
            let end = pending
                .deadline_clock_ms
                .map_or(pending.marker_at_clock_ms, |deadline| {
                    now.min(deadline).max(pending.marker_at_clock_ms)
                });
            Some(end.saturating_sub(pending.marker_at_clock_ms))
        } else {
            pending.captured_post_context_ms.or_else(|| {
                pending
                    .end_clock_ms
                    .map(|end| end.saturating_sub(pending.marker_at_clock_ms))
            })
        };
        Some(PendingMarkerInfo {
            snapshot_id: pending.snapshot_id.clone(),
            session_id: pending.session_id.clone(),
            target_id: pending.target.target_id.clone(),
            marked_at_ms: pending
                .marker_at_clock_ms
                .saturating_sub(pending.origin_clock_ms),
            post_context_ms: pending.requested_post_context_ms,
            deadline_at_ms: pending
                .deadline_clock_ms
                .map(|deadline| deadline.saturating_sub(pending.origin_clock_ms)),
            context_open: pending.open,
            captured_post_context_ms,
        })
    }

    /// Estadísticas de retención actuales.
    pub fn stats(&self) -> BufferStats {
        let live = usage_of_items(self.store.values());
        let pending = self
            .pending
            .as_ref()
            .map(|pending| usage_of_items(pending.items.values()))
            .unwrap_or_default();
        let retained = self.unique_usage();
        BufferStats {
            state: self.phase,
            live_events: live.events,
            live_screenshots: live.screenshots,
            live_png_bytes: live.bytes,
            pending_events: pending.events,
            pending_screenshots: pending.screenshots,
            pending_png_bytes: pending.bytes,
            retained_events: retained.events,
            retained_screenshots: retained.screenshots,
            retained_png_bytes: retained.bytes,
        }
    }

    /// Aplica la eviction temporal y sella el contexto posterior vencido
    /// usando el reloj monotónico actual.
    ///
    /// Los anfitriones con captura continua pueden llamar a este método
    /// periódicamente para que los límites de retención se cumplan aunque no
    /// lleguen nuevas entradas y para cerrar el contexto posterior en plazo.
    pub fn poll(&mut self) -> Result<(), ReplayError> {
        let now = self.observe_now()?;
        self.tick(now);
        Ok(())
    }

    /// Cambia la configuración solo mientras el búfer está inactivo.
    pub fn set_config(&mut self, config: ReplayConfig) -> Result<(), ReplayError> {
        if self.phase != ReplayState::Disabled {
            return Err(ReplayError::InvalidState {
                operation: "set_config",
            });
        }
        config.validate()?;
        self.config = config;
        Ok(())
    }

    /// Habilita explícitamente el búfer para un único objetivo.
    ///
    /// No se graba nada hasta invocar este método. Los metadatos del objetivo
    /// se sanean antes de retenerse.
    pub fn enable(&mut self, options: EnableOptions) -> Result<(), ReplayError> {
        if self.phase != ReplayState::Disabled {
            return Err(ReplayError::AlreadyEnabled);
        }
        let target = sanitize_target(&options.target)?;
        let now = self.observe_now()?;
        let epoch = self.next_epoch()?;
        self.reset_retention();
        self.binding = Some(ActiveBinding {
            target,
            captured_at: options.captured_at,
            origin_clock_ms: now,
        });
        self.epoch = epoch;
        self.phase = ReplayState::Active;
        Ok(())
    }

    /// Pausa la grabación: sella la captura pendiente y vacía el anillo activo.
    ///
    /// Es idempotente en pausa. Una captura pendiente ya sellada se conserva
    /// congelada para exportación o descarte explícitos, pero no recibe más
    /// entradas. Las épocas aumentan, de modo que los tokens anteriores dejan
    /// de ser válidos.
    pub fn pause(&mut self) -> Result<(), ReplayError> {
        match self.phase {
            ReplayState::Disabled => Err(ReplayError::NotEnabled),
            ReplayState::Paused => Ok(()),
            ReplayState::Active => {
                // La pausa debe ser segura incluso si el reloj retrocedió: se
                // usa el último instante monotónico conocido como cota inferior.
                let current = self.clock.now_ms();
                let now = current.max(self.last_clock_ms.unwrap_or(0));
                self.last_clock_ms = Some(now);
                let epoch = self.next_epoch()?;
                self.tick(now);
                self.seal_pending(now);
                self.live.clear();
                self.store.clear();
                self.phase = ReplayState::Paused;
                self.epoch = epoch;
                Ok(())
            }
        }
    }

    /// Reanuda la grabación en una época nueva y vacía.
    ///
    /// `captured_at` es el instante UTC del nuevo origen `at_ms = 0`. No se
    /// recuperan entradas anteriores a la pausa. Una captura pendiente sellada
    /// antes de la pausa sigue siendo independiente y no se mezcla con el
    /// anillo reanudado.
    pub fn resume(&mut self, captured_at: Timestamp) -> Result<(), ReplayError> {
        if self.phase != ReplayState::Paused {
            return Err(ReplayError::InvalidState {
                operation: "resume",
            });
        }
        let now = self.observe_now()?;
        let epoch = self.next_epoch()?;
        let Some(binding) = self.binding.as_mut() else {
            return Err(ReplayError::NotEnabled);
        };
        binding.captured_at = captured_at;
        binding.origin_clock_ms = now;
        self.epoch = epoch;
        self.phase = ReplayState::Active;
        Ok(())
    }

    /// Cambia de objetivo y descarta por completo el anillo y la captura pendiente.
    ///
    /// El cambio es atómico: no queda ninguna entrada, captura ni referencia del
    /// objetivo anterior. Si estaba activo, sigue activo con el nuevo objetivo;
    /// si estaba en pausa, permanece en pausa y el próximo `resume` fijará el
    /// origen temporal del nuevo segmento.
    pub fn change_target(
        &mut self,
        target: CaptureTarget,
        captured_at: Timestamp,
    ) -> Result<(), ReplayError> {
        if self.phase == ReplayState::Disabled {
            return Err(ReplayError::NotEnabled);
        }
        let target = sanitize_target(&target)?;
        let now = self.observe_now()?;
        let epoch = self.next_epoch()?;
        let phase = self.phase;
        self.reset_retention();
        self.binding = Some(ActiveBinding {
            target,
            captured_at,
            origin_clock_ms: now,
        });
        self.epoch = epoch;
        self.phase = phase;
        Ok(())
    }

    /// Descarta todas las entradas retenidas y la captura pendiente sin salir
    /// del estado actual ni cambiar de objetivo.
    ///
    /// Los tokens anteriores dejan de ser válidos. Si está activo, sigue
    /// grabando desde un anillo vacío; el origen temporal del segmento se
    /// conserva para que los offsets sigan siendo crecientes.
    pub fn discard(&mut self) -> Result<(), ReplayError> {
        if self.phase == ReplayState::Disabled {
            return Ok(());
        }
        let epoch = self.next_epoch()?;
        self.reset_retention();
        self.epoch = epoch;
        Ok(())
    }

    /// Descarta solo la captura pendiente; el anillo activo y sus tokens quedan intactos.
    pub fn discard_pending(&mut self) -> bool {
        self.pending.take().is_some()
    }

    /// Deshabilita el búfer, descarta todo y vuelve al estado inactivo.
    ///
    /// La configuración se conserva; se borra el objetivo, las capturas, los
    /// tokens y la línea base del reloj.
    pub fn disable(&mut self) {
        if self.phase == ReplayState::Disabled {
            return;
        }
        self.epoch = self.epoch.saturating_add(1);
        self.reset_retention();
        self.binding = None;
        self.phase = ReplayState::Disabled;
        self.last_clock_ms = None;
    }

    /// Crea un marcador de bug y abre una captura pendiente con contexto
    /// posterior opcional.
    ///
    /// La porción previa (`duration_ms`) se congela en la captura pendiente y
    /// el anillo activo continúa grabando. Si `post_context_ms > 0`, las
    /// entradas registradas hasta el plazo (inclusive) se añaden también a la
    /// captura pendiente. Al exportar o pausar antes del plazo se incluye el
    /// contexto transcurrido y se informa de ello en la instantánea.
    pub fn mark(&mut self, request: MarkRequest) -> Result<MarkerReceipt, ReplayError> {
        self.require_recording()?;
        let now = self.observe_now()?;
        if self.pending.is_some() {
            return Err(ReplayError::MarkerAlreadyPending);
        }
        self.tick(now);
        if self.pending.is_some() {
            return Err(ReplayError::MarkerAlreadyPending);
        }
        if request.post_context_ms > self.config.max_post_context_ms {
            return Err(ReplayError::InvalidPostContext {
                max_ms: self.config.max_post_context_ms,
            });
        }
        let Some(label) = clean_required(&request.label, MAX_LABEL_CHARS) else {
            return Err(ReplayError::InvalidMarker {
                reason: "la etiqueta no puede estar vacía",
            });
        };
        let deadline = if request.post_context_ms == 0 {
            None
        } else {
            Some(
                now.checked_add(request.post_context_ms)
                    .ok_or(ReplayError::TimeOverflow)?,
            )
        };
        let (snapshot_seq, snapshot_id, session_id) =
            self.plan_snapshot_ids(request.session_id.as_ref())?;
        let next_snapshot_seq = snapshot_seq
            .checked_add(1)
            .ok_or(ReplayError::CounterOverflow)?;
        let next_seq = self.next_seq;
        let following_seq = next_seq
            .checked_add(1)
            .ok_or(ReplayError::CounterOverflow)?;

        let plan = self.eviction_plan(
            Usage {
                events: 1,
                screenshots: 0,
                bytes: 0,
            },
            &[],
        )?;
        let Some(binding) = self.binding.as_ref() else {
            return Err(ReplayError::NotEnabled);
        };
        let origin = binding.origin_clock_ms;
        let captured_at = binding.captured_at.clone();
        let target = binding.target.clone();

        self.apply_eviction(&plan);
        self.next_seq = following_seq;
        let marker_item = StoredItem {
            seq: next_seq,
            at_clock_ms: now,
            kind: InternalItem::Marker(MarkerData {
                kind: MarkerKind::Anomaly,
                label: label.clone(),
            }),
        };
        self.insert_new_item(marker_item);

        let mut items = BTreeMap::new();
        for &seq in &self.live {
            if let Some(item) = self.store.get(&seq) {
                items.insert(seq, item.clone());
            }
        }
        let context_open = request.post_context_ms > 0;
        let (end_clock_ms, captured_post_context_ms) = if context_open {
            (None, None)
        } else {
            (Some(now), Some(0))
        };
        self.pending = Some(PendingCapture {
            snapshot_id: snapshot_id.clone(),
            session_id: session_id.clone(),
            target,
            captured_at,
            origin_clock_ms: origin,
            marker_label: label,
            marker_at_clock_ms: now,
            requested_post_context_ms: request.post_context_ms,
            deadline_clock_ms: deadline,
            open: context_open,
            end_clock_ms,
            captured_post_context_ms,
            items,
        });
        self.used_session_ids.insert(session_id.as_str().to_owned());
        self.next_snapshot_seq = next_snapshot_seq;

        Ok(MarkerReceipt {
            snapshot_id,
            session_id,
            marked_at_ms: now.saturating_sub(origin),
            post_context_ms: request.post_context_ms,
            context_open,
            deadline_at_ms: deadline.map(|value| value.saturating_sub(origin)),
        })
    }

    /// Captura una imagen PNG en memoria si el búfer está grabando.
    ///
    /// Valida el PNG completo y su tamaño; si excede algún límite, la operación
    /// falla sin añadir la captura. Puede evictar entradas antiguas para hacer
    /// sitio dentro de los presupuestos estrictos.
    pub fn capture_screenshot(
        &mut self,
        input: ScreenshotInput,
    ) -> Result<ScreenshotToken, ReplayError> {
        self.require_recording()?;
        let now = self.observe_now()?;
        self.tick(now);

        let byte_len = input.png.len();
        if byte_len > self.config.max_screenshot_bytes {
            return Err(ReplayError::ScreenshotTooLarge {
                bytes: byte_len,
                max: self.config.max_screenshot_bytes,
            });
        }
        if byte_len > self.config.max_bytes {
            return Err(ReplayError::CapacityExceeded {
                resource: "bytes",
                limit: self.config.max_bytes,
            });
        }
        let (width, height) = validate_png(&input.png)?;
        let caption = clean_optional(&input.caption, MAX_LABEL_CHARS);
        let sha256 = sha256_digest(&input.png);

        let added = Usage {
            events: 1,
            screenshots: 1,
            bytes: byte_len,
        };
        let plan = self.eviction_plan(added, &[])?;
        let seq = self.next_seq;
        let following_seq = seq.checked_add(1).ok_or(ReplayError::CounterOverflow)?;
        self.apply_eviction(&plan);
        self.next_seq = following_seq;

        let data = ScreenshotData {
            png: Arc::from(input.png.into_boxed_slice()),
            width,
            height,
            caption,
            sha256,
        };
        self.insert_new_item(StoredItem {
            seq,
            at_clock_ms: now,
            kind: InternalItem::Screenshot(Arc::new(data)),
        });
        Ok(ScreenshotToken {
            epoch: self.epoch,
            seq,
        })
    }

    /// Registra un clic relativo al objetivo actual.
    ///
    /// La captura previa, si se indica, debe ser un token vivo de este anillo.
    /// El clic nace con captura posterior pendiente; puede resolverse con
    /// [`ReplayBuffer::link_after_capture`] o
    /// [`ReplayBuffer::resolve_after_capture_unlinked`].
    pub fn record_click(&mut self, input: ClickInput) -> Result<ClickToken, ReplayError> {
        self.require_recording()?;
        let now = self.observe_now()?;
        self.tick(now);
        validate_click_input(&input)?;

        let before_seq = match input.before_screenshot {
            Some(token) => Some(self.require_live_screenshot(token)?),
            None => None,
        };
        let protected: Vec<u64> = before_seq.into_iter().collect();
        let plan = self.eviction_plan(
            Usage {
                events: 1,
                screenshots: 0,
                bytes: 0,
            },
            &protected,
        )?;
        let seq = self.next_seq;
        let following_seq = seq.checked_add(1).ok_or(ReplayError::CounterOverflow)?;
        self.apply_eviction(&plan);
        self.next_seq = following_seq;

        let click = ClickData {
            button: input.button,
            x: input.x,
            y: input.y,
            target_width: input.target_width,
            target_height: input.target_height,
            hit: input.hit,
            before_screenshot: before_seq,
            after: ClickAfter::Pending,
            uia: None,
        };
        self.insert_new_item(StoredItem {
            seq,
            at_clock_ms: now,
            kind: InternalItem::Click(click),
        });
        Ok(ClickToken {
            epoch: self.epoch,
            seq,
        })
    }

    /// Asocia una observación UIA a un clic vivo.
    ///
    /// La observación se sanea en origen (nombres sensibles, campos editables,
    /// AutomationId y texto de una línea) y se valida contra el contrato v0.3.
    /// Al ser una sola observación por clic y almacenarse junto a él, la
    /// evicción del clic elimina también su UIA sin dejar referencias huérfanas.
    pub fn record_uia_observation(
        &mut self,
        click: ClickToken,
        input: UiaObservationInput,
    ) -> Result<(), ReplayError> {
        self.require_recording()?;
        let now = self.observe_now()?;
        self.tick(now);
        let click_seq = self.require_live_click(click)?;
        let click_item = self
            .store
            .get(&click_seq)
            .cloned()
            .ok_or(ReplayError::InvalidReference { kind: "click" })?;
        let InternalItem::Click(click_data) = &click_item.kind else {
            return Err(ReplayError::InvalidReference { kind: "click" });
        };
        if click_data.uia.is_some() {
            return Err(ReplayError::DuplicateObservation);
        }

        let observation = sanitize_and_validate_uia(click_data, &input, now)?;
        let plan = self.eviction_plan(
            Usage {
                events: 1,
                screenshots: 0,
                bytes: 0,
            },
            &[click_seq],
        )?;
        self.apply_eviction(&plan);
        let mut updated = click_data.clone();
        updated.uia = Some(observation);
        self.update_click(click_seq, click_item.at_clock_ms, updated);
        Ok(())
    }

    /// Vincula una captura posterior viva a un clic vivo.
    ///
    /// Exige que la captura sea estrictamente posterior al clic y que sus
    /// dimensiones coincidan con el objetivo del clic. Funciona también con
    /// clics del contexto posterior abierto, que se actualizan en la captura
    /// pendiente; tras sellar la captura pendiente, solo afecta al anillo vivo.
    pub fn link_after_capture(
        &mut self,
        click: ClickToken,
        screenshot: ScreenshotToken,
    ) -> Result<(), ReplayError> {
        self.require_recording()?;
        let now = self.observe_now()?;
        self.tick(now);
        let click_seq = self.require_live_click(click)?;
        let shot_seq = self.require_live_screenshot(screenshot)?;

        let click_item = self
            .store
            .get(&click_seq)
            .cloned()
            .ok_or(ReplayError::InvalidReference { kind: "click" })?;
        let shot_item =
            self.store
                .get(&shot_seq)
                .cloned()
                .ok_or(ReplayError::InvalidReference {
                    kind: "after_screenshot",
                })?;
        let (InternalItem::Click(click_data), InternalItem::Screenshot(shot_data)) =
            (&click_item.kind, &shot_item.kind)
        else {
            return Err(ReplayError::InvalidReference {
                kind: "after_screenshot",
            });
        };
        if !matches!(click_data.after, ClickAfter::Pending) {
            return Err(ReplayError::AfterAlreadyResolved);
        }
        if shot_item.at_clock_ms <= click_item.at_clock_ms {
            return Err(ReplayError::AfterNotLater);
        }
        if shot_data.width != click_data.target_width
            || shot_data.height != click_data.target_height
        {
            return Err(ReplayError::AfterDimensionsMismatch);
        }
        let mut updated = click_data.clone();
        updated.after = ClickAfter::Linked {
            screenshot: shot_seq,
        };
        self.update_click(click_seq, click_item.at_clock_ms, updated);
        Ok(())
    }

    /// Resuelve la captura posterior de un clic como no vinculada.
    ///
    /// Se admite cualquier estado distinto de `linked`; el clic debe seguir
    /// pendiente. Si la captura pendiente está abierta, la actualización se
    /// refleja también en ella.
    pub fn resolve_after_capture_unlinked(
        &mut self,
        click: ClickToken,
        status: AfterCaptureStatus,
    ) -> Result<(), ReplayError> {
        self.require_recording()?;
        let now = self.observe_now()?;
        self.tick(now);
        if status == AfterCaptureStatus::Linked {
            return Err(ReplayError::InvalidAfterStatus);
        }
        let click_seq = self.require_live_click(click)?;
        let click_item = self
            .store
            .get(&click_seq)
            .cloned()
            .ok_or(ReplayError::InvalidReference { kind: "click" })?;
        let InternalItem::Click(click_data) = &click_item.kind else {
            return Err(ReplayError::InvalidReference { kind: "click" });
        };
        if !matches!(click_data.after, ClickAfter::Pending) {
            return Err(ReplayError::AfterAlreadyResolved);
        }
        let mut updated = click_data.clone();
        updated.after = ClickAfter::Unlinked(status);
        self.update_click(click_seq, click_item.at_clock_ms, updated);
        Ok(())
    }

    /// Exporta voluntariamente la instantánea coherente de la captura pendiente.
    ///
    /// Cierra el contexto posterior si seguía abierto (incluyendo solo lo
    /// transcurrido hasta ahora), construye y valida la sesión real v0.2 o
    /// v0.3, y solo entonces consume la captura pendiente. Ante cualquier error
    /// la captura pendiente permanece disponible. El anillo activo no se toca.
    pub fn export_snapshot(&mut self) -> Result<ReplaySnapshot, ReplayError> {
        let now = self.observe_now()?;
        self.tick(now);
        if self.pending.is_none() {
            return Err(ReplayError::NoPendingMarker);
        }
        self.seal_pending(now);
        let pending = self
            .pending
            .as_ref()
            .cloned()
            .ok_or(ReplayError::NoPendingMarker)?;
        let snapshot = build_snapshot(&pending)?;
        self.pending = None;
        Ok(snapshot)
    }

    fn require_recording(&self) -> Result<(), ReplayError> {
        match self.phase {
            ReplayState::Disabled => Err(ReplayError::NotEnabled),
            ReplayState::Paused => Err(ReplayError::Paused),
            ReplayState::Active => Ok(()),
        }
    }

    fn next_epoch(&self) -> Result<u64, ReplayError> {
        self.epoch
            .checked_add(1)
            .ok_or(ReplayError::CounterOverflow)
    }

    fn reset_retention(&mut self) {
        self.live.clear();
        self.store.clear();
        self.pending = None;
    }

    fn observe_now(&mut self) -> Result<u64, ReplayError> {
        let now = self.clock.now_ms();
        if let Some(last) = self.last_clock_ms {
            if now < last {
                return Err(ReplayError::ClockRegressed {
                    last_ms: last,
                    now_ms: now,
                });
            }
        }
        self.last_clock_ms = Some(now);
        Ok(now)
    }

    fn tick(&mut self, now: u64) {
        while let Some(&seq) = self.live.front() {
            let Some(item) = self.store.get(&seq) else {
                self.live.pop_front();
                continue;
            };
            if now.saturating_sub(item.at_clock_ms) > self.config.duration_ms {
                self.live.pop_front();
                self.store.remove(&seq);
            } else {
                break;
            }
        }
        let seal_deadline = match &self.pending {
            Some(pending) if pending.open => {
                pending.deadline_clock_ms.filter(|deadline| now > *deadline)
            }
            _ => None,
        };
        if let Some(deadline) = seal_deadline {
            self.seal_pending(deadline);
        }
    }

    fn seal_pending(&mut self, seal_clock_ms: u64) {
        let Some(pending) = self.pending.as_mut() else {
            return;
        };
        if !pending.open {
            return;
        }
        let end = pending
            .deadline_clock_ms
            .map_or(pending.marker_at_clock_ms, |deadline| {
                seal_clock_ms
                    .clamp(pending.marker_at_clock_ms, deadline)
                    .min(deadline)
                    .max(pending.marker_at_clock_ms)
            });
        pending.open = false;
        pending.end_clock_ms = Some(end);
        pending.captured_post_context_ms = Some(end.saturating_sub(pending.marker_at_clock_ms));
    }

    fn insert_new_item(&mut self, item: StoredItem) {
        let seq = item.seq;
        self.live.push_back(seq);
        self.store.insert(seq, item.clone());
        if let Some(pending) = self.pending.as_mut() {
            if pending.open {
                pending.items.insert(seq, item);
            }
        }
    }

    fn update_click(&mut self, seq: u64, at_clock_ms: u64, click: ClickData) {
        self.store.insert(
            seq,
            StoredItem {
                seq,
                at_clock_ms,
                kind: InternalItem::Click(click.clone()),
            },
        );
        if let Some(pending) = self.pending.as_mut() {
            if pending.open {
                if let Some(item) = pending.items.get_mut(&seq) {
                    item.kind = InternalItem::Click(click);
                }
            }
        }
    }

    fn require_live_screenshot(&self, token: ScreenshotToken) -> Result<u64, ReplayError> {
        if token.epoch != self.epoch {
            return Err(ReplayError::InvalidReference { kind: "screenshot" });
        }
        match self.store.get(&token.seq) {
            Some(item) if matches!(item.kind, InternalItem::Screenshot(_)) => Ok(token.seq),
            _ => Err(ReplayError::InvalidReference { kind: "screenshot" }),
        }
    }

    fn require_live_click(&self, token: ClickToken) -> Result<u64, ReplayError> {
        if token.epoch != self.epoch {
            return Err(ReplayError::InvalidReference { kind: "click" });
        }
        match self.store.get(&token.seq) {
            Some(item) if matches!(item.kind, InternalItem::Click(_)) => Ok(token.seq),
            _ => Err(ReplayError::InvalidReference { kind: "click" }),
        }
    }

    fn unique_usage(&self) -> Usage {
        let mut usage = usage_of_items(self.store.values());
        if let Some(pending) = &self.pending {
            let pending_only = pending
                .items
                .iter()
                .filter(|(seq, _)| !self.store.contains_key(seq))
                .map(|(_, item)| item);
            usage.add(usage_of_items(pending_only));
        }
        usage
    }

    fn eviction_plan(&self, added: Usage, protected: &[u64]) -> Result<Vec<u64>, ReplayError> {
        let usage = self.unique_usage();
        let mut need_events = usage
            .events
            .saturating_add(added.events)
            .saturating_sub(self.config.max_events);
        let mut need_screenshots = usage
            .screenshots
            .saturating_add(added.screenshots)
            .saturating_sub(self.config.max_screenshots);
        let mut need_bytes = usage
            .bytes
            .saturating_add(added.bytes)
            .saturating_sub(self.config.max_bytes);
        if need_events == 0 && need_screenshots == 0 && need_bytes == 0 {
            return Ok(Vec::new());
        }

        let pinned = self.pending.as_ref().map(|pending| &pending.items);
        let mut plan = Vec::new();
        for &seq in &self.live {
            if need_events == 0 && need_screenshots == 0 && need_bytes == 0 {
                break;
            }
            if protected.contains(&seq) {
                continue;
            }
            if pinned.is_some_and(|items| items.contains_key(&seq)) {
                continue;
            }
            let Some(item) = self.store.get(&seq) else {
                continue;
            };
            let item_usage = Usage::of_item(item);
            plan.push(seq);
            need_events = need_events.saturating_sub(item_usage.events);
            need_screenshots = need_screenshots.saturating_sub(item_usage.screenshots);
            need_bytes = need_bytes.saturating_sub(item_usage.bytes);
        }

        if need_events > 0 {
            return Err(ReplayError::CapacityExceeded {
                resource: "events",
                limit: self.config.max_events,
            });
        }
        if need_screenshots > 0 {
            return Err(ReplayError::CapacityExceeded {
                resource: "screenshots",
                limit: self.config.max_screenshots,
            });
        }
        if need_bytes > 0 {
            return Err(ReplayError::CapacityExceeded {
                resource: "bytes",
                limit: self.config.max_bytes,
            });
        }
        Ok(plan)
    }

    fn apply_eviction(&mut self, plan: &[u64]) {
        if plan.is_empty() {
            return;
        }
        let removing: HashSet<u64> = plan.iter().copied().collect();
        self.live.retain(|seq| !removing.contains(seq));
        for seq in plan {
            self.store.remove(seq);
        }
    }

    fn plan_snapshot_ids(
        &self,
        requested_session_id: Option<&Identifier>,
    ) -> Result<(u64, Identifier, Identifier), ReplayError> {
        let mut number = self.next_snapshot_seq;
        let make_snapshot_id = |n: u64| {
            Identifier::new(format!("snapshot-{n:06}")).map_err(|_| ReplayError::CounterOverflow)
        };
        if let Some(session_id) = requested_session_id {
            if self.used_session_ids.contains(session_id.as_str()) {
                return Err(ReplayError::InvalidMarker {
                    reason: "session_id duplicado",
                });
            }
            let snapshot_id = make_snapshot_id(number)?;
            number.checked_add(1).ok_or(ReplayError::CounterOverflow)?;
            return Ok((number, snapshot_id, session_id.clone()));
        }
        loop {
            let candidate = format!("replay-{number:06}");
            if !self.used_session_ids.contains(&candidate) {
                let snapshot_id = make_snapshot_id(number)?;
                let session_id =
                    Identifier::new(candidate).map_err(|_| ReplayError::CounterOverflow)?;
                number.checked_add(1).ok_or(ReplayError::CounterOverflow)?;
                return Ok((number, snapshot_id, session_id));
            }
            number = number.checked_add(1).ok_or(ReplayError::CounterOverflow)?;
        }
    }
}

fn usage_of_items<'a>(items: impl Iterator<Item = &'a StoredItem>) -> Usage {
    let mut usage = Usage::default();
    for item in items {
        usage.add(Usage::of_item(item));
    }
    usage
}

fn validate_click_input(input: &ClickInput) -> Result<(), ReplayError> {
    if input.target_width == 0
        || input.target_height == 0
        || input.target_width > MAX_IMAGE_DIMENSION
        || input.target_height > MAX_IMAGE_DIMENSION
    {
        return Err(ReplayError::InvalidClick {
            field: "click.target",
            reason: "dimensiones del objetivo fuera de rango",
        });
    }
    if input.x >= input.target_width || input.y >= input.target_height {
        return Err(ReplayError::InvalidClick {
            field: "click.point",
            reason: "coordenada relativa fuera del objetivo",
        });
    }
    Ok(())
}

fn sanitize_and_validate_uia(
    click: &ClickData,
    input: &UiaObservationInput,
    now: u64,
) -> Result<StoredUiaObservation, ReplayError> {
    match (input.status, &input.control) {
        (UiaCaptureStatus::Captured, Some(control)) => {
            let clean = sanitize_uia_control(control);
            validate_uia_control(&clean, click.target_width, click.target_height)?;
            Ok(StoredUiaObservation {
                recorded_at_clock_ms: now,
                status: UiaCaptureStatus::Captured,
                control: Some(clean),
            })
        }
        (UiaCaptureStatus::Captured, None) => Err(ReplayError::InvalidUia {
            field: "uia_observation.control",
            reason: "una observación capturada requiere control",
        }),
        (_, Some(_)) => Err(ReplayError::InvalidUia {
            field: "uia_observation.control",
            reason: "una observación degradada no puede incluir control",
        }),
        (status, None) => Ok(StoredUiaObservation {
            recorded_at_clock_ms: now,
            status,
            control: None,
        }),
    }
}

#[derive(Debug, Clone)]
struct IncludedShot {
    id: Identifier,
    at_clock_ms: u64,
    at_ms: u64,
    width: u32,
    height: u32,
}

#[derive(Debug, Clone)]
enum RawKind {
    Marker {
        kind: MarkerKind,
        label: String,
    },
    Screenshot {
        id: Identifier,
    },
    Click {
        click: ClickEvent,
    },
    Observation {
        click_event_id: Identifier,
        status: UiaCaptureStatus,
        control: Option<trace_evidence::UiaControl>,
    },
}

#[derive(Debug, Clone)]
struct RawEvent {
    at_clock_ms: u64,
    key_seq: u64,
    sub: u8,
    event_id: Identifier,
    kind: RawKind,
}

fn build_snapshot(pending: &PendingCapture) -> Result<ReplaySnapshot, ReplayError> {
    let origin = pending.origin_clock_ms;
    let marker_clock = pending.marker_at_clock_ms;
    let max_end = if pending.requested_post_context_ms == 0 {
        marker_clock
    } else {
        marker_clock
            .checked_add(pending.requested_post_context_ms)
            .ok_or(ReplayError::TimeOverflow)?
    };
    let end_clock = pending
        .end_clock_ms
        .unwrap_or(marker_clock)
        .clamp(marker_clock, max_end);
    let marked_at_ms = marker_clock
        .checked_sub(origin)
        .ok_or_else(|| inconsistent("range", "el marcador es anterior al origen"))?;
    let ended_at_ms = end_clock
        .checked_sub(origin)
        .ok_or_else(|| inconsistent("range", "el cierre es anterior al origen"))?;

    let mut catalog = Vec::new();
    let mut images = Vec::new();
    let mut lookup: HashMap<u64, IncludedShot> = HashMap::new();
    for (&seq, item) in &pending.items {
        let at_ms = item
            .at_clock_ms
            .checked_sub(origin)
            .ok_or_else(|| inconsistent("range", "entrada anterior al origen"))?;
        if at_ms > ended_at_ms {
            return Err(inconsistent(
                "range",
                "hay una entrada retenida posterior al cierre",
            ));
        }
        let InternalItem::Screenshot(data) = &item.kind else {
            continue;
        };
        let screenshot_id = prefixed_id("shot", seq, "screenshots.id")?;
        let path_text = format!("screenshots/shot-{seq:06}.png");
        let path = RelativePngPath::new(path_text)
            .map_err(|_| inconsistent("screenshots.path", "ruta PNG generada inválida"))?;
        catalog.push(Screenshot {
            id: screenshot_id.clone(),
            path: path.clone(),
            caption: data.caption.clone(),
            width: Some(data.width),
            height: Some(data.height),
            sha256: Some(data.sha256.clone()),
        });
        images.push(ReplayScreenshot {
            screenshot_id: screenshot_id.clone(),
            path,
            width: data.width,
            height: data.height,
            caption: data.caption.clone(),
            sha256: data.sha256.clone(),
            png: data.png.to_vec(),
        });
        lookup.insert(
            seq,
            IncludedShot {
                id: screenshot_id,
                at_clock_ms: item.at_clock_ms,
                at_ms,
                width: data.width,
                height: data.height,
            },
        );
    }

    let use_uia = pending
        .items
        .values()
        .any(|item| matches!(&item.kind, InternalItem::Click(click) if click.uia.is_some()));
    let mut raw = Vec::new();
    raw.push(RawEvent {
        at_clock_ms: origin,
        key_seq: 0,
        sub: 0,
        event_id: fixed_id("evt-start", "events.start")?,
        kind: RawKind::Marker {
            kind: MarkerKind::Start,
            label: START_LABEL.to_owned(),
        },
    });

    for (&seq, item) in &pending.items {
        match &item.kind {
            InternalItem::Marker(marker) => {
                raw.push(RawEvent {
                    at_clock_ms: item.at_clock_ms,
                    key_seq: seq,
                    sub: 0,
                    event_id: prefixed_id("evt", seq, "events.id")?,
                    kind: RawKind::Marker {
                        kind: marker.kind,
                        label: marker.label.clone(),
                    },
                });
            }
            InternalItem::Screenshot(_) => {
                let shot = lookup
                    .get(&seq)
                    .ok_or_else(|| inconsistent("events.screenshot", "captura ausente"))?;
                raw.push(RawEvent {
                    at_clock_ms: item.at_clock_ms,
                    key_seq: seq,
                    sub: 0,
                    event_id: prefixed_id("evt", seq, "events.id")?,
                    kind: RawKind::Screenshot {
                        id: shot.id.clone(),
                    },
                });
            }
            InternalItem::Click(click) => {
                let before_screenshot_id = click
                    .before_screenshot
                    .and_then(|shot_seq| lookup.get(&shot_seq))
                    .filter(|shot| shot.at_clock_ms <= item.at_clock_ms)
                    .map(|shot| shot.id.clone());
                let after_capture = resolve_after_capture(click, item.at_clock_ms, &lookup);
                let event_id = prefixed_id("evt", seq, "events.id")?;
                raw.push(RawEvent {
                    at_clock_ms: item.at_clock_ms,
                    key_seq: seq,
                    sub: 0,
                    event_id: event_id.clone(),
                    kind: RawKind::Click {
                        click: ClickEvent {
                            button: click.button,
                            x: click.x,
                            y: click.y,
                            target_width: click.target_width,
                            target_height: click.target_height,
                            hit: click.hit,
                            before_screenshot_id,
                            after_capture,
                        },
                    },
                });
                if use_uia {
                    let (obs_clock_ms, status, control) = match &click.uia {
                        Some(observation) => (
                            observation.recorded_at_clock_ms,
                            observation.status,
                            observation.control.clone(),
                        ),
                        None => (item.at_clock_ms, UiaCaptureStatus::Stopped, None),
                    };
                    let obs_at_ms = obs_clock_ms.checked_sub(origin).ok_or_else(|| {
                        inconsistent("uia_observation.at_ms", "observación anterior al origen")
                    })?;
                    if obs_clock_ms < item.at_clock_ms || obs_at_ms > ended_at_ms {
                        return Err(inconsistent(
                            "uia_observation.at_ms",
                            "observación fuera del intervalo del clic o de la captura",
                        ));
                    }
                    raw.push(RawEvent {
                        at_clock_ms: obs_clock_ms,
                        key_seq: seq,
                        sub: 1,
                        event_id: prefixed_id("uia", seq, "uia_observation.event_id")?,
                        kind: RawKind::Observation {
                            click_event_id: event_id,
                            status,
                            control,
                        },
                    });
                }
            }
        }
    }

    raw.push(RawEvent {
        at_clock_ms: end_clock,
        key_seq: u64::MAX,
        sub: 1,
        event_id: fixed_id("evt-end", "events.end")?,
        kind: RawKind::Marker {
            kind: MarkerKind::End,
            label: END_LABEL.to_owned(),
        },
    });
    raw.sort_by_key(|event| (event.at_clock_ms, event.key_seq, event.sub));

    let captured_post_context_ms = end_clock
        .saturating_sub(marker_clock)
        .min(pending.requested_post_context_ms);
    let marker = SnapshotMarker {
        kind: MarkerKind::Anomaly,
        label: pending.marker_label.clone(),
        marked_at_ms,
        post_context_requested_ms: pending.requested_post_context_ms,
        post_context_captured_ms: captured_post_context_ms,
    };
    let range = SnapshotRange {
        started_at_ms: 0,
        marked_at_ms,
        ended_at_ms,
    };
    let title = retro_title(&pending.marker_label);

    let evidence = if use_uia {
        let events = build_events_v03(&raw, origin, ended_at_ms)?;
        SnapshotEvidence::V0_3(Box::new(UiaInteractionSession {
            contract_version: UiaContractVersion::V0_3,
            session_id: pending.session_id.clone(),
            title,
            captured_at: pending.captured_at.clone(),
            environment: pending.target.environment.clone(),
            application: pending.target.application.clone(),
            capture_policy: CapturePolicy::default(),
            interaction_policy: InteractionPolicy::default(),
            uia_policy: UiaPolicy::default(),
            screenshots: catalog,
            events,
        }))
    } else {
        let events = build_events_v02(&raw, origin, ended_at_ms)?;
        SnapshotEvidence::V0_2(Box::new(InteractionSession {
            contract_version: InteractionContractVersion::V0_2,
            session_id: pending.session_id.clone(),
            title,
            captured_at: pending.captured_at.clone(),
            environment: pending.target.environment.clone(),
            application: pending.target.application.clone(),
            capture_policy: CapturePolicy::default(),
            interaction_policy: InteractionPolicy::default(),
            screenshots: catalog,
            events,
        }))
    };

    let snapshot = ReplaySnapshot {
        snapshot_version: ReplaySnapshotVersion::V1,
        snapshot_id: pending.snapshot_id.clone(),
        session_id: pending.session_id.clone(),
        target_id: pending.target.target_id.clone(),
        captured_at: pending.captured_at.clone(),
        range,
        marker,
        evidence,
        screenshots: images,
    };
    snapshot.validate()?;
    Ok(snapshot)
}

fn resolve_after_capture(
    click: &ClickData,
    click_clock_ms: u64,
    lookup: &HashMap<u64, IncludedShot>,
) -> AfterCaptureInfo {
    let unlinked = |status| AfterCaptureInfo {
        status,
        screenshot_id: None,
        captured_at_ms: None,
    };
    match &click.after {
        ClickAfter::Pending => unlinked(AfterCaptureStatus::Stopped),
        ClickAfter::Unlinked(status) if *status != AfterCaptureStatus::Linked => unlinked(*status),
        ClickAfter::Linked { screenshot } => {
            if let Some(shot) = lookup.get(screenshot) {
                if shot.at_clock_ms > click_clock_ms
                    && shot.width == click.target_width
                    && shot.height == click.target_height
                {
                    return AfterCaptureInfo {
                        status: AfterCaptureStatus::Linked,
                        screenshot_id: Some(shot.id.clone()),
                        captured_at_ms: Some(shot.at_ms),
                    };
                }
            }
            unlinked(AfterCaptureStatus::Stopped)
        }
        _ => unlinked(AfterCaptureStatus::Stopped),
    }
}

fn build_events_v02(
    raw: &[RawEvent],
    origin: u64,
    ended_at_ms: u64,
) -> Result<Vec<InteractionTimelineEvent>, ReplayError> {
    let mut events = Vec::with_capacity(raw.len());
    for raw_event in raw {
        let at_ms = raw_event
            .at_clock_ms
            .checked_sub(origin)
            .ok_or_else(|| inconsistent("events.at_ms", "evento anterior al origen"))?;
        if at_ms > ended_at_ms {
            return Err(inconsistent(
                "events.at_ms",
                "evento posterior al cierre de la captura",
            ));
        }
        let event = match &raw_event.kind {
            RawKind::Marker { kind, label } => InteractionEventKind::Marker(MarkerEvent {
                kind: *kind,
                label: label.clone(),
            }),
            RawKind::Screenshot { id } => InteractionEventKind::Screenshot(ScreenshotEvent {
                screenshot_id: id.clone(),
            }),
            RawKind::Click { click } => InteractionEventKind::Click(click.clone()),
            RawKind::Observation { .. } => {
                return Err(inconsistent(
                    "events",
                    "observación UIA inesperada en sesión v0.2",
                ));
            }
        };
        events.push(InteractionTimelineEvent { at_ms, event });
    }
    Ok(events)
}

fn build_events_v03(
    raw: &[RawEvent],
    origin: u64,
    ended_at_ms: u64,
) -> Result<Vec<UiaTimelineEvent>, ReplayError> {
    let mut events = Vec::with_capacity(raw.len());
    for raw_event in raw {
        let at_ms = raw_event
            .at_clock_ms
            .checked_sub(origin)
            .ok_or_else(|| inconsistent("events.at_ms", "evento anterior al origen"))?;
        if at_ms > ended_at_ms {
            return Err(inconsistent(
                "events.at_ms",
                "evento posterior al cierre de la captura",
            ));
        }
        let event = match &raw_event.kind {
            RawKind::Marker { kind, label } => UiaEventKind::Marker(MarkerEvent {
                kind: *kind,
                label: label.clone(),
            }),
            RawKind::Screenshot { id } => UiaEventKind::Screenshot(ScreenshotEvent {
                screenshot_id: id.clone(),
            }),
            RawKind::Click { click } => UiaEventKind::Click(UiaClickEvent {
                button: click.button,
                x: click.x,
                y: click.y,
                target_width: click.target_width,
                target_height: click.target_height,
                hit: click.hit,
                before_screenshot_id: click.before_screenshot_id.clone(),
                after_capture: click.after_capture.clone(),
                uia_observation_id: Some(prefixed_id(
                    "uia",
                    raw_event.key_seq,
                    "uia_observation.event_id",
                )?),
            }),
            RawKind::Observation {
                click_event_id,
                status,
                control,
            } => UiaEventKind::UiaObservation(UiaObservationEvent {
                click_event_id: click_event_id.clone(),
                status: *status,
                control: control.clone(),
            }),
        };
        events.push(UiaTimelineEvent {
            event_id: raw_event.event_id.clone(),
            at_ms,
            event,
        });
    }
    Ok(events)
}

fn retro_title(label: &str) -> String {
    let title = filter_text(&format!("Captura retroactiva · {label}"), MAX_TITLE_CHARS);
    if title.trim().is_empty() {
        "Captura retroactiva".to_owned()
    } else {
        title
    }
}

fn fixed_id(value: &str, field: &'static str) -> Result<Identifier, ReplayError> {
    Identifier::new(value).map_err(|_| inconsistent(field, "identificador generado inválido"))
}

fn prefixed_id(prefix: &str, seq: u64, field: &'static str) -> Result<Identifier, ReplayError> {
    Identifier::new(format!("{prefix}-{seq:06}"))
        .map_err(|_| inconsistent(field, "identificador generado inválido"))
}

fn inconsistent(field: &'static str, reason: &'static str) -> ReplayError {
    ReplayError::InvalidSnapshot { field, reason }
}
