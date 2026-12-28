//! Vista normalizada e interna de una sesión v0.2/v0.3 para renderizar.

use trace_evidence::interaction::{
    AfterCaptureInfo, AfterCaptureStatus, ClickEvent, ClickHit, InteractionEventKind, PointerButton,
};
use trace_evidence::uia::{
    UiaCaptureStatus, UiaClickEvent, UiaControl, UiaEventKind, UiaObservationEvent,
};
use trace_evidence::{MarkerKind, Screenshot, TargetApplication, WindowsEnvironment};

use crate::session::IncidentSession;

#[derive(Debug, Clone)]
pub(crate) struct SessionFacts {
    pub(crate) contract_version: &'static str,
    pub(crate) session_id: String,
    pub(crate) title: String,
    pub(crate) captured_at: String,
    pub(crate) environment: WindowsEnvironment,
    pub(crate) application: TargetApplication,
    pub(crate) screenshots: Vec<Screenshot>,
    pub(crate) events: Vec<EventFact>,
}

#[derive(Debug, Clone)]
pub(crate) struct EventFact {
    pub(crate) index: usize,
    pub(crate) at_ms: u64,
    pub(crate) event_id: Option<String>,
    pub(crate) payload: EventPayload,
}

#[derive(Debug, Clone)]
pub(crate) enum EventPayload {
    Marker { kind: MarkerKind, label: String },
    Screenshot { screenshot_id: String },
    Click(ClickFact),
    UiaObservation(UiaObservationFact),
}

#[derive(Debug, Clone)]
pub(crate) struct ClickFact {
    pub(crate) button: PointerButton,
    pub(crate) x: u32,
    pub(crate) y: u32,
    pub(crate) target_width: u32,
    pub(crate) target_height: u32,
    pub(crate) hit: ClickHit,
    pub(crate) before_screenshot_id: Option<String>,
    pub(crate) after_capture: AfterCaptureFact,
    pub(crate) uia_observation_id: Option<String>,
}

#[derive(Debug, Clone)]
pub(crate) struct AfterCaptureFact {
    pub(crate) status: AfterCaptureStatus,
    pub(crate) screenshot_id: Option<String>,
    pub(crate) captured_at_ms: Option<u64>,
}

#[derive(Debug, Clone)]
pub(crate) struct UiaObservationFact {
    pub(crate) click_event_id: String,
    pub(crate) status: UiaCaptureStatus,
    pub(crate) control: Option<UiaControl>,
}

impl SessionFacts {
    pub(crate) fn from_session(session: &IncidentSession) -> Self {
        match session {
            IncidentSession::V0_2(session) => Self {
                contract_version: "0.2",
                session_id: session.session_id.as_str().to_owned(),
                title: session.title.clone(),
                captured_at: session.captured_at.as_str().to_owned(),
                environment: session.environment.clone(),
                application: session.application.clone(),
                screenshots: session.screenshots.clone(),
                events: session
                    .events
                    .iter()
                    .enumerate()
                    .map(|(index, event)| EventFact {
                        index,
                        at_ms: event.at_ms,
                        event_id: None,
                        payload: match &event.event {
                            InteractionEventKind::Marker(marker) => EventPayload::Marker {
                                kind: marker.kind,
                                label: marker.label.clone(),
                            },
                            InteractionEventKind::Screenshot(screenshot) => {
                                EventPayload::Screenshot {
                                    screenshot_id: screenshot.screenshot_id.as_str().to_owned(),
                                }
                            }
                            InteractionEventKind::Click(click) => {
                                EventPayload::Click(click_fact(click))
                            }
                        },
                    })
                    .collect(),
            },
            IncidentSession::V0_3(session) => Self {
                contract_version: "0.3",
                session_id: session.session_id.as_str().to_owned(),
                title: session.title.clone(),
                captured_at: session.captured_at.as_str().to_owned(),
                environment: session.environment.clone(),
                application: session.application.clone(),
                screenshots: session.screenshots.clone(),
                events: session
                    .events
                    .iter()
                    .enumerate()
                    .map(|(index, event)| EventFact {
                        index,
                        at_ms: event.at_ms,
                        event_id: Some(event.event_id.as_str().to_owned()),
                        payload: match &event.event {
                            UiaEventKind::Marker(marker) => EventPayload::Marker {
                                kind: marker.kind,
                                label: marker.label.clone(),
                            },
                            UiaEventKind::Screenshot(screenshot) => EventPayload::Screenshot {
                                screenshot_id: screenshot.screenshot_id.as_str().to_owned(),
                            },
                            UiaEventKind::Click(click) => {
                                EventPayload::Click(uia_click_fact(click))
                            }
                            UiaEventKind::UiaObservation(observation) => {
                                EventPayload::UiaObservation(uia_observation_fact(observation))
                            }
                        },
                    })
                    .collect(),
            },
        }
    }
}

fn click_fact(click: &ClickEvent) -> ClickFact {
    ClickFact {
        button: click.button,
        x: click.x,
        y: click.y,
        target_width: click.target_width,
        target_height: click.target_height,
        hit: click.hit,
        before_screenshot_id: click
            .before_screenshot_id
            .as_ref()
            .map(|id| id.as_str().to_owned()),
        after_capture: after_capture_fact(&click.after_capture),
        uia_observation_id: None,
    }
}

fn uia_click_fact(click: &UiaClickEvent) -> ClickFact {
    ClickFact {
        button: click.button,
        x: click.x,
        y: click.y,
        target_width: click.target_width,
        target_height: click.target_height,
        hit: click.hit,
        before_screenshot_id: click
            .before_screenshot_id
            .as_ref()
            .map(|id| id.as_str().to_owned()),
        after_capture: after_capture_fact(&click.after_capture),
        uia_observation_id: click
            .uia_observation_id
            .as_ref()
            .map(|id| id.as_str().to_owned()),
    }
}

fn after_capture_fact(after: &AfterCaptureInfo) -> AfterCaptureFact {
    AfterCaptureFact {
        status: after.status,
        screenshot_id: after
            .screenshot_id
            .as_ref()
            .map(|id| id.as_str().to_owned()),
        captured_at_ms: after.captured_at_ms,
    }
}

fn uia_observation_fact(observation: &UiaObservationEvent) -> UiaObservationFact {
    UiaObservationFact {
        click_event_id: observation.click_event_id.as_str().to_owned(),
        status: observation.status,
        control: observation.control.clone(),
    }
}
