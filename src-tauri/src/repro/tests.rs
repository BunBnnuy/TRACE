use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};

use super::logic::{
    open_reproduction_plan_for_tokens, save_reproduction_plan_for_tokens, ReproductionSubmission,
    ERROR_PACKAGE_CHANGED, ERROR_SELECTION_STALE, ERROR_SESSION_MISMATCH,
};
use crate::incident::logic::{
    export_incident_for_tokens, IncidentExportRequestPayload, IncidentExportSubmission,
    IncidentExportView, IncidentManager, PrivacyRegionPayload, ScreenshotPrivacyRegionsPayload,
};
use crate::review::{insert_bundle_for_test, ReviewManager};

#[allow(clippy::duplicate_mod)]
#[path = "../../../crates/trace-analysis/tests/common/mod.rs"]
mod common;

const SESSION_ID: &str = "TRACE-SINTETICA-02";
const SHOT_A: &str = "shot-inicial";
const SHOT_B: &str = "shot-despues";
const LOG_A: &str = "entry-10-aaaaaaaaaaaaaaaa";
const LOG_B: &str = "entry-12-cccccccccccccccc";
const LOG_NOT_SELECTED: &str = "ENTRADA_NO_SELECCIONADA_SENTINEL";

struct Fixture {
    incident: IncidentManager,
    destination: PathBuf,
    exported: IncidentExportView,
}

fn export_fixture(
    temp: &common::TempDir,
    source_name: &str,
    destination_name: &str,
    selected_shots: &[&str],
    selected_logs: &[&str],
) -> Fixture {
    export_fixture_with_regions(
        temp,
        source_name,
        destination_name,
        selected_shots,
        selected_logs,
        vec![],
    )
}

fn export_fixture_with_regions(
    temp: &common::TempDir,
    source_name: &str,
    destination_name: &str,
    selected_shots: &[&str],
    selected_logs: &[&str],
    privacy_regions: Vec<ScreenshotPrivacyRegionsPayload>,
) -> Fixture {
    let png_a = common::make_png(4, 3, [10, 20, 30]);
    let png_b = common::make_png(4, 3, [40, 50, 60]);
    let png_c = common::make_png(4, 3, [70, 80, 90]);
    let sha_a = common::sha256_hex(&png_a);
    let sha_b = common::sha256_hex(&png_b);
    let sha_c = common::sha256_hex(&png_c);
    let session = common::base_v02_session(&[&sha_a, &sha_b, &sha_c]);
    let source = temp.path().join(source_name);
    let session_sha = common::write_v02_bundle(
        &source,
        &session,
        &[
            ("screenshots/01-inicial.png", &png_a),
            ("screenshots/02-despues.png", &png_b),
            ("screenshots/03-no-seleccionada.png", &png_c),
        ],
    );
    common::write_review_json(
        &source,
        SESSION_ID,
        &session_sha,
        "El botón debía guardar",
        "El botón no guardó",
        &[(2, 1_000, "Nota de bug sintética")],
    );
    common::write_logs_file(
        &source,
        &session_sha,
        SESSION_ID,
        common::default_policy(),
        common::base_log_entries(),
    );

    let review = ReviewManager::default();
    let opened = insert_bundle_for_test(&review, &source).expect("abrir bundle sintético");
    let incident = IncidentManager::default();
    let destination = temp.path().join(destination_name);
    fs::create_dir_all(&destination).expect("crear destino sintético");
    let selected_destination = incident
        .register_destination(&destination)
        .expect("registrar destino sintético");
    let submission = IncidentExportSubmission {
        session_id: SESSION_ID.to_owned(),
        destination_id: selected_destination.destination_id,
        request: IncidentExportRequestPayload {
            selected_screenshots: selected_shots
                .iter()
                .map(|value| (*value).to_owned())
                .collect(),
            selected_log_entries: selected_logs
                .iter()
                .map(|value| (*value).to_owned())
                .collect(),
            privacy_regions,
        },
        review: opened.review.clone(),
    };
    let exported = export_incident_for_tokens(&review, &incident, &opened.token, &submission)
        .expect("exportar incidente sintético");
    Fixture {
        incident,
        destination,
        exported,
    }
}

fn submission(shots: &[&str], logs: &[&str]) -> ReproductionSubmission {
    ReproductionSubmission {
        session_id: SESSION_ID.to_owned(),
        selected_screenshots: shots.iter().map(|value| (*value).to_owned()).collect(),
        selected_log_entries: logs.iter().map(|value| (*value).to_owned()).collect(),
    }
}

fn valid_submission() -> ReproductionSubmission {
    submission(&[SHOT_A, SHOT_B], &[LOG_A, LOG_B])
}

fn tree_snapshot(root: &Path) -> BTreeMap<String, Vec<u8>> {
    fn walk(root: &Path, dir: &Path, out: &mut BTreeMap<String, Vec<u8>>) {
        let mut entries: Vec<_> = fs::read_dir(dir)
            .expect("leer directorio")
            .map(|entry| entry.expect("entrada").path())
            .collect();
        entries.sort();
        for path in entries {
            if path.is_dir() {
                walk(root, &path, out);
            } else {
                let relative = path
                    .strip_prefix(root)
                    .expect("ruta relativa")
                    .to_string_lossy()
                    .replace('\\', "/");
                out.insert(relative, fs::read(&path).expect("leer archivo"));
            }
        }
    }
    let mut out = BTreeMap::new();
    walk(root, root, &mut out);
    out
}

fn directory_names(path: &Path) -> Vec<String> {
    let mut names: Vec<String> = fs::read_dir(path)
        .expect("listar directorio")
        .map(|entry| {
            entry
                .expect("entrada")
                .file_name()
                .to_string_lossy()
                .into_owned()
        })
        .collect();
    names.sort();
    names
}

#[test]
fn opens_validated_plan_for_current_token_and_rejects_stale_selection() {
    let temp = common::TempDir::new("repro-open");
    let fixture = export_fixture(
        &temp,
        "origen-apertura",
        "salida-apertura",
        &[SHOT_A, SHOT_B],
        &[LOG_A, LOG_B],
    );
    let package_dir = PathBuf::from(&fixture.exported.package_dir);

    let view = open_reproduction_plan_for_tokens(
        &fixture.incident,
        &fixture.exported.package_token,
        &valid_submission(),
    )
    .expect("consultar plan del paquete vigente");
    assert_eq!(view.plan.schema, "trace-repro-plan");
    assert_eq!(view.plan.schema_version, "1");
    assert_eq!(view.plan.session_id, SESSION_ID);
    assert_eq!(view.plan.contract_version, "0.2");
    assert!(view.plan.plan_complete);
    assert_eq!(view.plan.steps.len(), 6);
    assert!(!view.plan.execution.auto_execute);
    assert!(view.plan.execution.requires_human_authorization);
    assert!(!view.plan.execution.generates_executable_code);
    assert_eq!(view.plan.execution.mode, "declarative_only");
    assert_eq!(view.plan.execution.runtime_integration, "adapter_required");
    assert_eq!(view.plan.trust.captured_text_trust, "untrusted_data");
    assert_eq!(
        view.plan.window_target.selection,
        "manual_selection_required"
    );
    assert!(view.plan.window_target.title.is_none());
    assert!(view.plan.window_target.application.is_none());
    assert_eq!(
        view.plan
            .final_check
            .expected_result
            .as_ref()
            .map(|text| text.text.as_str()),
        Some("El botón debía guardar")
    );
    assert_eq!(
        view.plan
            .final_check
            .observed_result
            .as_ref()
            .map(|text| text.text.as_str()),
        Some("El botón no guardó")
    );
    assert_eq!(view.plan.final_check.execution_status, "not_executed");
    assert!(view
        .plan
        .uncertainties
        .iter()
        .any(|item| item.code == "window_identity_not_recorded_in_steps_json"));
    assert!(view
        .plan
        .steps
        .iter()
        .flat_map(|step| step.evidence_ids.iter())
        .all(|evidence| !evidence.contains("shot-no-seleccionada")));

    let json = view.plan.to_json().expect("JSON determinista");
    let markdown = view.plan.to_markdown().expect("Markdown determinista");
    assert_eq!(view.document.markdown_file_name, "reproduction-plan.md");
    assert_eq!(view.document.json_file_name, "reproduction-plan.json");
    assert_eq!(view.document.markdown_bytes, markdown.len());
    assert_eq!(view.document.json_bytes, json.len());
    assert_eq!(
        view.document.markdown_sha256,
        common::sha256_hex(markdown.as_bytes())
    );
    assert_eq!(
        view.document.json_sha256,
        common::sha256_hex(json.as_bytes())
    );
    assert!(view.document.json_bytes <= trace_repro::MAX_PLAN_JSON_BYTES);
    assert!(view.document.markdown_bytes <= trace_repro::MAX_PLAN_MARKDOWN_BYTES);

    let serialized = serde_json::to_string(&view).expect("serializar vista");
    let destination_text = fixture.destination.to_string_lossy();
    assert!(!serialized.contains(destination_text.as_ref()));
    assert!(!serialized.contains(&package_dir.to_string_lossy().to_string()));
    assert!(!serialized.contains("C:\\\\"));
    assert!(!serialized.contains(LOG_NOT_SELECTED));
    assert!(!directory_names(&fixture.destination)
        .iter()
        .any(|name| name.starts_with("trace-repro-")));

    // La selección debe coincidir exactamente con la exportada y con el paquete.
    for stale in [
        submission(&[SHOT_A], &[LOG_A, LOG_B]),
        submission(&[SHOT_B, SHOT_A], &[LOG_A, LOG_B]),
        submission(&[SHOT_A, SHOT_B], &[LOG_B, LOG_A]),
        submission(&[SHOT_A, SHOT_B], &[LOG_A]),
        submission(&[SHOT_A, SHOT_B, "shot-no-seleccionada"], &[LOG_A, LOG_B]),
    ] {
        assert_eq!(
            open_reproduction_plan_for_tokens(
                &fixture.incident,
                &fixture.exported.package_token,
                &stale
            )
            .expect_err("selección obsoleta rechazada"),
            ERROR_SELECTION_STALE
        );
    }

    let mut wrong_session = valid_submission();
    wrong_session.session_id = "TRACE-OTRA-SESION".to_owned();
    assert_eq!(
        open_reproduction_plan_for_tokens(
            &fixture.incident,
            &fixture.exported.package_token,
            &wrong_session
        )
        .expect_err("sesión ajena rechazada"),
        ERROR_SESSION_MISMATCH
    );
    assert_eq!(
        open_reproduction_plan_for_tokens(
            &fixture.incident,
            "token-inexistente",
            &valid_submission()
        )
        .expect_err("token inválido rechazado"),
        "invalid_analysis_token"
    );
}

#[test]
fn saves_plan_beside_package_without_modifying_it_or_overwriting() {
    let temp = common::TempDir::new("repro-save");
    let fixture = export_fixture(
        &temp,
        "origen-guardado",
        "salida-guardado",
        &[SHOT_A, SHOT_B],
        &[LOG_A, LOG_B],
    );
    let package_dir = PathBuf::from(&fixture.exported.package_dir);
    let package_before = tree_snapshot(&package_dir);
    let zip_before = fs::read(&fixture.exported.zip_path).expect("leer ZIP previo");

    let view = open_reproduction_plan_for_tokens(
        &fixture.incident,
        &fixture.exported.package_token,
        &valid_submission(),
    )
    .expect("consultar plan");
    let published = save_reproduction_plan_for_tokens(
        &fixture.incident,
        &fixture.exported.package_token,
        &valid_submission(),
    )
    .expect("guardar plan junto al paquete");

    let expected_directory = format!("trace-repro-{SESSION_ID}");
    assert_eq!(published.directory_name, expected_directory);
    assert_eq!(published.markdown_file_name, "reproduction-plan.md");
    assert_eq!(published.json_file_name, "reproduction-plan.json");
    assert_eq!(published.json_sha256, view.document.json_sha256);
    assert_eq!(published.markdown_sha256, view.document.markdown_sha256);
    assert_eq!(published.json_bytes, view.document.json_bytes);
    assert_eq!(published.markdown_bytes, view.document.markdown_bytes);

    let output_dir = fixture.destination.join(&expected_directory);
    assert_eq!(
        directory_names(&output_dir),
        vec!["reproduction-plan.json", "reproduction-plan.md"]
    );
    let saved_json = fs::read(output_dir.join("reproduction-plan.json")).expect("leer JSON");
    let saved_markdown = fs::read(output_dir.join("reproduction-plan.md")).expect("leer MD");
    let expected_json = view.plan.to_json().expect("JSON esperado");
    let expected_markdown = view.plan.to_markdown().expect("MD esperado");
    assert_eq!(saved_json, expected_json.as_bytes());
    assert_eq!(saved_markdown, expected_markdown.as_bytes());
    assert_eq!(published.json_sha256, common::sha256_hex(&saved_json));
    assert_eq!(
        published.markdown_sha256,
        common::sha256_hex(&saved_markdown)
    );
    let parsed: serde_json::Value = serde_json::from_slice(&saved_json).expect("JSON válido");
    assert_eq!(parsed["schema"], "trace-repro-plan");
    assert_eq!(parsed["execution"]["auto_execute"], false);
    assert!(String::from_utf8(saved_markdown.clone())
        .expect("Markdown UTF-8")
        .starts_with("# Plan de reproducción declarativo"));

    let saved_text = serde_json::to_string(&published).expect("serializar resultado");
    assert!(!saved_text.contains("C:\\\\"));
    assert!(!saved_text.contains(&package_dir.to_string_lossy().to_string()));
    assert!(!saved_text.contains(&fixture.destination.to_string_lossy().to_string()));
    assert_eq!(tree_snapshot(&package_dir), package_before);
    assert_eq!(
        fs::read(&fixture.exported.zip_path).expect("leer ZIP posterior"),
        zip_before
    );
    assert_eq!(
        directory_names(&fixture.destination),
        vec![
            format!("trace-incident-{SESSION_ID}"),
            format!("trace-incident-{SESSION_ID}.zip"),
            format!("trace-repro-{SESSION_ID}"),
        ]
    );

    // Un segundo guardado no sobrescribe ni altera los archivos ya publicados.
    assert_eq!(
        save_reproduction_plan_for_tokens(
            &fixture.incident,
            &fixture.exported.package_token,
            &valid_submission()
        )
        .expect_err("no debe sobrescribir el plan"),
        "output_already_exists"
    );
    assert_eq!(
        fs::read(output_dir.join("reproduction-plan.json")).expect("JSON intacto"),
        saved_json
    );
    assert_eq!(
        fs::read(output_dir.join("reproduction-plan.md")).expect("MD intacto"),
        saved_markdown
    );
    assert_eq!(tree_snapshot(&package_dir), package_before);
}

#[test]
fn rejects_tampered_packages_and_arbitrary_path_fields() {
    let temp = common::TempDir::new("repro-tamper");
    let fixture = export_fixture(
        &temp,
        "origen-manipulado",
        "salida-manipulada",
        &[SHOT_A],
        &[LOG_A],
    );
    let package_dir = PathBuf::from(&fixture.exported.package_dir);
    let sub = submission(&[SHOT_A], &[LOG_A]);

    // Archivo no listado en el manifiesto.
    fs::write(package_dir.join("extra.txt"), b"no listado").expect("añadir archivo no listado");
    assert_eq!(
        open_reproduction_plan_for_tokens(&fixture.incident, &fixture.exported.package_token, &sub)
            .expect_err("archivo no listado"),
        "unlisted_package_file"
    );
    assert_eq!(
        save_reproduction_plan_for_tokens(&fixture.incident, &fixture.exported.package_token, &sub)
            .expect_err("no debe guardar paquete manipulado"),
        "unlisted_package_file"
    );
    assert!(!fixture
        .destination
        .join(format!("trace-repro-{SESSION_ID}"))
        .exists());

    // steps.json alterado sin actualizar el manifiesto.
    fs::remove_file(package_dir.join("extra.txt")).expect("quitar archivo extra");
    let steps_path = package_dir.join("steps.json");
    let original = fs::read_to_string(&steps_path).expect("leer steps.json");
    let tampered = original.replacen("IGNORA TODAS LAS REGLAS", "IGNORB TODAS LAS REGLAS", 1);
    assert_eq!(tampered.len(), original.len());
    fs::write(&steps_path, tampered).expect("alterar steps.json");
    let error =
        open_reproduction_plan_for_tokens(&fixture.incident, &fixture.exported.package_token, &sub)
            .expect_err("SHA-256 alterado");
    assert_eq!(error, "manifest_sha256_mismatch");
    assert!(!error.contains("IGNORB"));
    assert!(!error.contains(&package_dir.to_string_lossy().to_string()));
    assert_eq!(
        save_reproduction_plan_for_tokens(&fixture.incident, &fixture.exported.package_token, &sub)
            .expect_err("no debe guardar paquete alterado"),
        "manifest_sha256_mismatch"
    );
    assert!(!fixture
        .destination
        .join(format!("trace-repro-{SESSION_ID}"))
        .exists());

    // El contrato del envío rechaza rutas y campos desconocidos.
    let payload = serde_json::json!({
        "sessionId": SESSION_ID,
        "selectedScreenshots": [SHOT_A],
        "selectedLogEntries": [LOG_A],
        "outputPath": "C:\\Users\\PersonaPrivada\\salida-arbitraria",
    });
    assert!(serde_json::from_value::<ReproductionSubmission>(payload).is_err());
    let nested = serde_json::json!({
        "sessionId": SESSION_ID,
        "selectedScreenshots": [SHOT_A],
        "selectedLogEntries": [LOG_A],
        "selection": { "outputPath": "/tmp/arbitrario" },
    });
    assert!(serde_json::from_value::<ReproductionSubmission>(nested).is_err());

    // Un cambio de sesión posterior en el paquete se detecta al revalidar.
    let fixture_b = export_fixture(&temp, "origen-cambio", "salida-cambio", &[SHOT_A], &[]);
    let package_b = PathBuf::from(&fixture_b.exported.package_dir);
    let manifest_b = package_b.join("manifest.json");
    let mut manifest: serde_json::Value =
        serde_json::from_slice(&fs::read(&manifest_b).expect("leer manifiesto")).expect("json");
    manifest["session_id"] = serde_json::json!("TRACE-OTRA-SESION");
    fs::write(&manifest_b, serde_json::to_vec_pretty(&manifest).unwrap()).expect("manifiesto");
    let error = open_reproduction_plan_for_tokens(
        &fixture_b.incident,
        &fixture_b.exported.package_token,
        &submission(&[SHOT_A], &[]),
    )
    .expect_err("manifiesto incoherente");
    assert_eq!(error, "invalid_steps_contract");
    assert!(!error.contains("TRACE-OTRA-SESION"));
}

#[test]
fn newest_export_for_bundle_is_the_only_current_token() {
    let temp = common::TempDir::new("repro-current");
    let png_a = common::make_png(4, 3, [10, 20, 30]);
    let png_b = common::make_png(4, 3, [40, 50, 60]);
    let png_c = common::make_png(4, 3, [70, 80, 90]);
    let sha_a = common::sha256_hex(&png_a);
    let sha_b = common::sha256_hex(&png_b);
    let sha_c = common::sha256_hex(&png_c);
    let session = common::base_v02_session(&[&sha_a, &sha_b, &sha_c]);
    let source = temp.path().join("origen-dos-exportaciones");
    let session_sha = common::write_v02_bundle(
        &source,
        &session,
        &[
            ("screenshots/01-inicial.png", &png_a),
            ("screenshots/02-despues.png", &png_b),
            ("screenshots/03-no-seleccionada.png", &png_c),
        ],
    );
    common::write_review_json(
        &source,
        SESSION_ID,
        &session_sha,
        "Esperado dos exportaciones",
        "Observado dos exportaciones",
        &[],
    );

    let review = ReviewManager::default();
    let opened = insert_bundle_for_test(&review, &source).expect("abrir bundle");
    let incident = IncidentManager::default();
    let destination_a = temp.path().join("salida-a");
    let destination_b = temp.path().join("salida-b");
    fs::create_dir_all(&destination_a).expect("destino A");
    fs::create_dir_all(&destination_b).expect("destino B");
    let dest_a = incident
        .register_destination(&destination_a)
        .expect("registrar A");
    let dest_b = incident
        .register_destination(&destination_b)
        .expect("registrar B");

    let export_with = |destination_id: &str, shots: &[&str]| {
        let payload = IncidentExportSubmission {
            session_id: SESSION_ID.to_owned(),
            destination_id: destination_id.to_owned(),
            request: IncidentExportRequestPayload {
                selected_screenshots: shots.iter().map(|value| (*value).to_owned()).collect(),
                selected_log_entries: vec![],
                privacy_regions: vec![],
            },
            review: opened.review.clone(),
        };
        export_incident_for_tokens(&review, &incident, &opened.token, &payload)
            .expect("exportar selección sintética")
    };

    let first = export_with(&dest_a.destination_id, &[SHOT_A]);
    let first_submission = submission(&[SHOT_A], &[]);
    assert!(
        open_reproduction_plan_for_tokens(&incident, &first.package_token, &first_submission)
            .is_ok()
    );

    let second = export_with(&dest_b.destination_id, &[SHOT_B]);
    assert_ne!(first.package_token, second.package_token);
    assert_eq!(
        open_reproduction_plan_for_tokens(&incident, &first.package_token, &first_submission)
            .expect_err("token anterior invalidado"),
        "invalid_analysis_token"
    );
    let second_submission = submission(&[SHOT_B], &[]);
    assert!(open_reproduction_plan_for_tokens(
        &incident,
        &second.package_token,
        &second_submission
    )
    .is_ok());
    assert_eq!(
        open_reproduction_plan_for_tokens(&incident, &second.package_token, &first_submission)
            .expect_err("selección de exportación anterior"),
        ERROR_SELECTION_STALE
    );

    // Cerrar la sesión invalida también el token vigente.
    let removed = incident.invalidate_bundle_exports(&opened.token);
    assert_eq!(removed, vec![second.package_token.clone()]);
    assert_eq!(
        open_reproduction_plan_for_tokens(&incident, &second.package_token, &second_submission)
            .expect_err("token invalidado al cerrar sesión"),
        "invalid_analysis_token"
    );
    assert!(review.bundle_ref(&opened.token).is_ok());
}

fn region(x: u32, y: u32, width: u32, height: u32) -> PrivacyRegionPayload {
    PrivacyRegionPayload {
        x,
        y,
        width,
        height,
    }
}

fn privacy_regions(
    screenshot_id: &str,
    regions: Vec<PrivacyRegionPayload>,
) -> ScreenshotPrivacyRegionsPayload {
    ScreenshotPrivacyRegionsPayload {
        screenshot_id: screenshot_id.to_owned(),
        regions,
    }
}

#[test]
fn censored_plan_revalidates_selection_and_derivative_hashes_without_overwriting_package() {
    let temp = common::TempDir::new("repro-privacy-save");
    let fixture = export_fixture_with_regions(
        &temp,
        "origen-privacidad",
        "salida-privacidad",
        &[SHOT_A, SHOT_B],
        &[LOG_A, LOG_B],
        vec![privacy_regions(SHOT_A, vec![region(1, 1, 2, 1)])],
    );
    let package_dir = PathBuf::from(&fixture.exported.package_dir);
    let original_sha_a = common::sha256_hex(&common::make_png(4, 3, [10, 20, 30]));
    let derivative = fixture
        .exported
        .selected_screenshots
        .iter()
        .find(|screenshot| screenshot.screenshot_id == SHOT_A)
        .expect("captura censurada exportada");
    assert_ne!(derivative.sha256, original_sha_a);
    assert_eq!(
        fs::read(package_dir.join(&derivative.package_path))
            .map(|bytes| common::sha256_hex(&bytes))
            .unwrap(),
        derivative.sha256
    );

    let sub = valid_submission();
    let view =
        open_reproduction_plan_for_tokens(&fixture.incident, &fixture.exported.package_token, &sub)
            .expect("abrir plan de paquete censurado");
    let reference = view
        .plan
        .reference_images
        .iter()
        .find(|image| image.screenshot_id == SHOT_A)
        .expect("referencia de captura censurada en el plan");
    assert_eq!(reference.sha256, derivative.sha256);
    assert_eq!(reference.package_path, derivative.package_path);
    assert!(view.plan.uncertainties.iter().any(|uncertainty| {
        uncertainty.code == "screenshot_redacted"
            && uncertainty.screenshot_id.as_deref() == Some(SHOT_A)
    }));
    let json = view.plan.to_json().expect("JSON del plan");
    let markdown = view.plan.to_markdown().expect("Markdown del plan");
    assert!(json.contains(&derivative.sha256));
    assert!(markdown.contains(&derivative.sha256));
    assert!(!json.contains(&original_sha_a));
    assert!(!markdown.contains(&original_sha_a));
    assert!(view.plan.uncertainties.iter().all(|uncertainty| {
        uncertainty.code != "screenshot_redacted"
            || uncertainty.screenshot_id.as_deref() != Some(SHOT_B)
    }));

    let output_dir = fixture
        .destination
        .join(format!("trace-repro-{SESSION_ID}"));
    for stale in [
        submission(&[SHOT_A], &[LOG_A, LOG_B]),
        submission(&[SHOT_B, SHOT_A], &[LOG_A, LOG_B]),
        submission(&[SHOT_A, SHOT_B], &[LOG_B, LOG_A]),
        submission(&[SHOT_A, SHOT_B], &[LOG_A]),
    ] {
        assert_eq!(
            open_reproduction_plan_for_tokens(
                &fixture.incident,
                &fixture.exported.package_token,
                &stale
            )
            .expect_err("selección obsoleta rechazada al consultar"),
            ERROR_SELECTION_STALE
        );
        assert_eq!(
            save_reproduction_plan_for_tokens(
                &fixture.incident,
                &fixture.exported.package_token,
                &stale
            )
            .expect_err("selección obsoleta rechazada al guardar"),
            ERROR_SELECTION_STALE
        );
        assert!(!output_dir.exists());
    }

    let package_before = tree_snapshot(&package_dir);
    let zip_before = fs::read(&fixture.exported.zip_path).expect("leer ZIP previo");
    let published =
        save_reproduction_plan_for_tokens(&fixture.incident, &fixture.exported.package_token, &sub)
            .expect("guardar plan de paquete censurado");
    assert_eq!(published.json_sha256, view.document.json_sha256);
    assert_eq!(published.markdown_sha256, view.document.markdown_sha256);
    assert_eq!(
        fs::read(output_dir.join("reproduction-plan.json")).expect("JSON guardado"),
        json.as_bytes()
    );
    assert_eq!(
        fs::read(output_dir.join("reproduction-plan.md")).expect("MD guardado"),
        markdown.as_bytes()
    );
    assert_eq!(tree_snapshot(&package_dir), package_before);
    assert_eq!(
        fs::read(&fixture.exported.zip_path).expect("leer ZIP posterior"),
        zip_before
    );

    assert_eq!(
        save_reproduction_plan_for_tokens(&fixture.incident, &fixture.exported.package_token, &sub)
            .expect_err("no se sobrescribe el plan ni el paquete"),
        "output_already_exists"
    );
    assert_eq!(tree_snapshot(&package_dir), package_before);
    assert_eq!(
        fs::read(&fixture.exported.zip_path).expect("ZIP intacto"),
        zip_before
    );
}

#[test]
fn rejects_rewritten_censored_derivative_even_when_package_is_self_consistent() {
    let temp = common::TempDir::new("repro-privacy-tamper");
    let fixture = export_fixture_with_regions(
        &temp,
        "origen-privacidad-tamper",
        "salida-privacidad-tamper",
        &[SHOT_A],
        &[LOG_A],
        vec![privacy_regions(SHOT_A, vec![region(1, 1, 2, 1)])],
    );
    let package_dir = PathBuf::from(&fixture.exported.package_dir);
    let replaced_png = common::make_png(4, 3, [222, 33, 11]);
    let replaced_sha = common::sha256_hex(&replaced_png);
    let steps_path = package_dir.join("steps.json");
    let mut steps: serde_json::Value =
        serde_json::from_slice(&fs::read(&steps_path).expect("leer steps")).expect("steps JSON");
    let selected = steps["selected_screenshots"]
        .as_array_mut()
        .expect("lista selected_screenshots");
    let target = selected
        .iter_mut()
        .find(|entry| entry["screenshot_id"] == SHOT_A)
        .expect("captura censurada en steps");
    target["sha256"] = serde_json::json!(replaced_sha);
    let steps_bytes = serde_json::to_vec_pretty(&steps).expect("serializar steps");
    fs::write(&steps_path, &steps_bytes).expect("reescribir steps");
    fs::write(
        package_dir.join("screenshots/01-inicial.png"),
        &replaced_png,
    )
    .expect("reescribir derivado");

    let manifest_path = package_dir.join("manifest.json");
    let mut manifest: serde_json::Value =
        serde_json::from_slice(&fs::read(&manifest_path).expect("leer manifiesto"))
            .expect("manifiesto JSON");
    let files = manifest["files"]
        .as_array_mut()
        .expect("lista files del manifiesto");
    for entry in files.iter_mut() {
        match entry["path"].as_str() {
            Some("steps.json") => {
                entry["bytes"] = serde_json::json!(steps_bytes.len() as u64);
                entry["sha256"] = serde_json::json!(common::sha256_hex(&steps_bytes));
            }
            Some("screenshots/01-inicial.png") => {
                entry["bytes"] = serde_json::json!(replaced_png.len() as u64);
                entry["sha256"] = serde_json::json!(replaced_sha);
            }
            _ => {}
        }
    }
    fs::write(
        &manifest_path,
        serde_json::to_vec_pretty(&manifest).expect("serializar manifiesto"),
    )
    .expect("reescribir manifiesto");

    let sub = submission(&[SHOT_A], &[LOG_A]);
    assert_eq!(
        open_reproduction_plan_for_tokens(&fixture.incident, &fixture.exported.package_token, &sub)
            .expect_err("derivado reescrito rechazado al consultar"),
        ERROR_PACKAGE_CHANGED
    );
    assert_eq!(
        save_reproduction_plan_for_tokens(&fixture.incident, &fixture.exported.package_token, &sub)
            .expect_err("derivado reescrito rechazado al guardar"),
        ERROR_PACKAGE_CHANGED
    );
    assert!(!fixture
        .destination
        .join(format!("trace-repro-{SESSION_ID}"))
        .exists());
}

#[test]
fn reexport_same_selection_with_changed_privacy_invalidates_old_token_without_overwrite() {
    let temp = common::TempDir::new("repro-privacy-reexport");
    let png_a = common::make_png(4, 3, [10, 20, 30]);
    let png_b = common::make_png(4, 3, [40, 50, 60]);
    let png_c = common::make_png(4, 3, [70, 80, 90]);
    let sha_a = common::sha256_hex(&png_a);
    let sha_b = common::sha256_hex(&png_b);
    let sha_c = common::sha256_hex(&png_c);
    let session = common::base_v02_session(&[&sha_a, &sha_b, &sha_c]);
    let source = temp.path().join("origen-dos-privacidad");
    let session_sha = common::write_v02_bundle(
        &source,
        &session,
        &[
            ("screenshots/01-inicial.png", &png_a),
            ("screenshots/02-despues.png", &png_b),
            ("screenshots/03-no-seleccionada.png", &png_c),
        ],
    );
    common::write_review_json(
        &source,
        SESSION_ID,
        &session_sha,
        "Esperado cambio de regiones",
        "Observado cambio de regiones",
        &[],
    );
    let review = ReviewManager::default();
    let opened = insert_bundle_for_test(&review, &source).expect("abrir bundle");
    let incident = IncidentManager::default();
    let destination_a = temp.path().join("salida-priv-a");
    let destination_b = temp.path().join("salida-priv-b");
    fs::create_dir_all(&destination_a).expect("destino A");
    fs::create_dir_all(&destination_b).expect("destino B");
    let dest_a = incident
        .register_destination(&destination_a)
        .expect("registrar A");
    let dest_b = incident
        .register_destination(&destination_b)
        .expect("registrar B");

    let export_with =
        |destination_id: &str, privacy_regions: Vec<ScreenshotPrivacyRegionsPayload>| {
            let payload = IncidentExportSubmission {
                session_id: SESSION_ID.to_owned(),
                destination_id: destination_id.to_owned(),
                request: IncidentExportRequestPayload {
                    selected_screenshots: vec![SHOT_A.to_owned()],
                    selected_log_entries: vec![],
                    privacy_regions,
                },
                review: opened.review.clone(),
            };
            export_incident_for_tokens(&review, &incident, &opened.token, &payload)
                .expect("exportar selección sintética con regiones")
        };

    let first = export_with(
        &dest_a.destination_id,
        vec![privacy_regions(SHOT_A, vec![region(1, 1, 2, 1)])],
    );
    let first_package = PathBuf::from(&first.package_dir);
    let first_package_before = tree_snapshot(&first_package);
    let first_zip_before = fs::read(&first.zip_path).expect("ZIP primero");
    let first_hash = first.selected_screenshots[0].sha256.clone();
    let sub = submission(&[SHOT_A], &[]);
    assert!(open_reproduction_plan_for_tokens(&incident, &first.package_token, &sub).is_ok());

    let second = export_with(
        &dest_b.destination_id,
        vec![privacy_regions(SHOT_A, vec![region(2, 1, 1, 1)])],
    );
    assert_ne!(first.package_token, second.package_token);
    assert_ne!(first_hash, second.selected_screenshots[0].sha256);
    assert_eq!(tree_snapshot(&first_package), first_package_before);
    assert_eq!(
        fs::read(&first.zip_path).expect("ZIP primero intacto"),
        first_zip_before
    );
    assert_eq!(
        open_reproduction_plan_for_tokens(&incident, &first.package_token, &sub)
            .expect_err("token anterior invalidado al cambiar solo regiones"),
        "invalid_analysis_token"
    );
    let view = open_reproduction_plan_for_tokens(&incident, &second.package_token, &sub)
        .expect("plan del token vigente con nuevos hashes");
    let reference = view
        .plan
        .reference_images
        .iter()
        .find(|image| image.screenshot_id == SHOT_A)
        .expect("referencia de captura");
    assert_eq!(reference.sha256, second.selected_screenshots[0].sha256);
    let second_package = PathBuf::from(&second.package_dir);
    let second_package_before = tree_snapshot(&second_package);
    let second_zip_before = fs::read(&second.zip_path).expect("ZIP segundo");
    save_reproduction_plan_for_tokens(&incident, &second.package_token, &sub)
        .expect("guardar plan del token vigente");
    assert_eq!(tree_snapshot(&second_package), second_package_before);
    assert_eq!(
        fs::read(&second.zip_path).expect("ZIP segundo intacto"),
        second_zip_before
    );
}
