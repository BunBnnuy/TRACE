#![allow(dead_code)]

use trace_evidence::interaction::ClickHit;
use trace_evidence::uia::{UiaCaptureStatus, UiaControl, UiaControlRect, UiaNameOmission};
use trace_evidence::{Identifier, TargetApplication, Timestamp, UiaState, WindowsEnvironment};
use trace_replay_buffer::{
    CaptureTarget, ClickInput, EnableOptions, ReplayBuffer, ReplayConfig, ScreenshotInput,
    ScreenshotToken, SimulatedClock, UiaObservationInput,
};

pub const T0: &str = "2026-12-28T10:00:00.000Z";

pub fn id(value: &str) -> Identifier {
    Identifier::new(value).expect("identificador sintético válido")
}

pub fn ts(value: &str) -> Timestamp {
    Timestamp::new(value).expect("timestamp sintético válido")
}

pub fn target_with(target_id: &str, app_name: &str) -> CaptureTarget {
    CaptureTarget::new(
        id(target_id),
        TargetApplication {
            name: app_name.to_owned(),
            version: Some("1.0".to_owned()),
            executable: Some("app-sintetica.exe".to_owned()),
        },
        WindowsEnvironment {
            os_version: "Windows 11 Pro 23H2".to_owned(),
            os_build: Some("22631".to_owned()),
            locale: Some("es-ES".to_owned()),
            display_scale_percent: Some(100),
        },
    )
}

pub fn target() -> CaptureTarget {
    target_with("objetivo-uno", "Aplicación sintética")
}

pub fn clock_at(start_ms: u64) -> SimulatedClock {
    SimulatedClock::new(start_ms)
}

pub fn inactive_buffer(config: ReplayConfig, clock: &SimulatedClock) -> ReplayBuffer {
    ReplayBuffer::with_config_and_clock(config, Box::new(clock.clone()))
        .expect("configuración sintética válida")
}

pub fn enabled_buffer(clock: &SimulatedClock, config: ReplayConfig) -> ReplayBuffer {
    let mut buffer = inactive_buffer(config, clock);
    buffer
        .enable(EnableOptions::new(target(), ts(T0)))
        .expect("habilitar búfer sintético");
    buffer
}

pub fn default_enabled_buffer(clock: &SimulatedClock) -> ReplayBuffer {
    enabled_buffer(clock, ReplayConfig::default())
}

/// PNG RGB determinista con ruido pseudoaleatorio para que el tamaño importe.
pub fn png_bytes(width: u32, height: u32, seed: u32) -> Vec<u8> {
    let mut output = Vec::new();
    {
        let mut encoder = png::Encoder::new(&mut output, width, height);
        encoder.set_color(png::ColorType::Rgb);
        encoder.set_depth(png::BitDepth::Eight);
        let mut writer = encoder.write_header().expect("cabecera PNG sintética");
        let mut state = seed.wrapping_mul(2_654_435_761).wrapping_add(1) | 1;
        let mut pixels = Vec::with_capacity((width * height * 3) as usize);
        for _ in 0..width * height * 3 {
            state ^= state << 13;
            state ^= state >> 17;
            state ^= state << 5;
            pixels.push((state >> 8) as u8);
        }
        writer
            .write_image_data(&pixels)
            .expect("datos PNG sintéticos");
    }
    output
}

pub fn screenshot(width: u32, height: u32, seed: u32) -> ScreenshotInput {
    ScreenshotInput::new(png_bytes(width, height, seed))
}

pub fn click_after(before_screenshot: Option<ScreenshotToken>) -> ClickInput {
    ClickInput {
        button: trace_evidence::interaction::PointerButton::Left,
        x: 20,
        y: 15,
        target_width: 200,
        target_height: 120,
        hit: ClickHit::Child,
        before_screenshot,
    }
}

pub fn control_button() -> UiaControl {
    UiaControl {
        automation_id: Some("btnGuardar".to_owned()),
        control_type: "Button".to_owned(),
        name: Some("Guardar cambios".to_owned()),
        name_omitted: None,
        state: UiaState {
            enabled: true,
            ..UiaState::default()
        },
        rect: UiaControlRect {
            x: 20,
            y: 10,
            width: 80,
            height: 30,
        },
    }
}

pub fn edit_control_without_name(omission: UiaNameOmission) -> UiaControl {
    UiaControl {
        automation_id: Some("txtClave".to_owned()),
        control_type: "Edit".to_owned(),
        name: None,
        name_omitted: Some(omission),
        state: UiaState {
            enabled: true,
            ..UiaState::default()
        },
        rect: UiaControlRect {
            x: 20,
            y: 10,
            width: 80,
            height: 30,
        },
    }
}

pub fn uia_captured(control: UiaControl) -> UiaObservationInput {
    UiaObservationInput {
        status: UiaCaptureStatus::Captured,
        control: Some(control),
    }
}

pub fn uia_degraded(status: UiaCaptureStatus) -> UiaObservationInput {
    UiaObservationInput {
        status,
        control: None,
    }
}
