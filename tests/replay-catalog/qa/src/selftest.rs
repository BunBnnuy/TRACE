//! Casos sinteticos positivos y negativos sobre el verificador offline.

use std::fs;
use std::path::{Path, PathBuf};

use rusqlite::Connection;
use sha2::{Digest, Sha256};
use trace_evidence::uia::{
    export_uia_json, export_uia_markdown, UiaCaptureStatus, UiaEventKind, UiaInteractionSession,
};

use crate::fixture::{emit_fixture, EXPECTED_PROJECT_VERSION};
use crate::verify::{verify_artifacts, VerifyOptions, VerifyStatus};
use crate::PROJECT_NAME;

struct TempRoot {
    path: PathBuf,
}

impl TempRoot {
    fn new() -> Result<Self, String> {
        let path = std::env::temp_dir().join(format!(
            "trace-replay-catalog-qa-selftest-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|value| value.as_nanos())
                .unwrap_or(0)
        ));
        fs::create_dir_all(&path).map_err(|error| format!("temp: {error}"))?;
        Ok(Self { path })
    }

    fn child(&self, name: &str) -> PathBuf {
        self.path.join(name)
    }
}

impl Drop for TempRoot {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.path);
    }
}

#[derive(Clone)]
struct Fixture {
    root: PathBuf,
    bundle: PathBuf,
    database: PathBuf,
}

fn copy_dir_all(source: &Path, destination: &Path) -> Result<(), String> {
    fs::create_dir_all(destination).map_err(|error| error.to_string())?;
    for entry in fs::read_dir(source).map_err(|error| error.to_string())? {
        let entry = entry.map_err(|error| error.to_string())?;
        let target = destination.join(entry.file_name());
        if entry
            .file_type()
            .map_err(|error| error.to_string())?
            .is_dir()
        {
            copy_dir_all(&entry.path(), &target)?;
        } else {
            fs::copy(entry.path(), target).map_err(|error| error.to_string())?;
        }
    }
    Ok(())
}

fn fixture_from_output(root: PathBuf, value: &serde_json::Value) -> Result<Fixture, String> {
    let bundle = value
        .get("bundle")
        .and_then(serde_json::Value::as_str)
        .ok_or_else(|| "fixture sin bundle".to_owned())?;
    let database = value
        .get("database")
        .and_then(serde_json::Value::as_str)
        .ok_or_else(|| "fixture sin database".to_owned())?;
    Ok(Fixture {
        root,
        bundle: PathBuf::from(bundle),
        database: PathBuf::from(database),
    })
}

fn emit_fixture_for(temp: &TempRoot, name: &str, contract: &str) -> Result<Fixture, String> {
    let root = temp.child(name);
    let value = emit_fixture(&root, contract)?;
    fixture_from_output(root, &value)
}

fn copy_fixture(temp: &TempRoot, fixture: &Fixture, name: &str) -> Result<Fixture, String> {
    let root = temp.child(name);
    copy_dir_all(&fixture.root, &root)?;
    let bundle_rel = fixture
        .bundle
        .strip_prefix(&fixture.root)
        .map_err(|_| "bundle fuera de fixture".to_owned())?;
    let database_rel = fixture
        .database
        .strip_prefix(&fixture.root)
        .map_err(|_| "database fuera de fixture".to_owned())?;
    Ok(Fixture {
        bundle: root.join(bundle_rel),
        database: root.join(database_rel),
        root,
    })
}

fn options(fixture: &Fixture, contract: &str, synthetic: bool) -> VerifyOptions {
    VerifyOptions {
        bundle: fixture.bundle.clone(),
        database: fixture.database.clone(),
        project_name: PROJECT_NAME.to_owned(),
        require_contract: Some(contract.to_owned()),
        require_synthetic_flow: synthetic,
    }
}

fn sha256_hex(bytes: &[u8]) -> String {
    use std::fmt::Write as _;
    let digest = Sha256::digest(bytes);
    let mut output = String::with_capacity(64);
    for byte in digest {
        let _ = write!(output, "{byte:02x}");
    }
    output
}

fn session_file(fixture: &Fixture) -> PathBuf {
    fixture.bundle.join("session.json")
}

fn shot_files(fixture: &Fixture) -> Vec<PathBuf> {
    let mut files: Vec<PathBuf> = fs::read_dir(fixture.bundle.join("screenshots"))
        .expect("screenshots")
        .map(|entry| entry.expect("entrada").path())
        .collect();
    files.sort();
    files
}

fn first_session_event_mutator(
    fixture: &Fixture,
    mutate: impl FnOnce(&mut serde_json::Value),
) -> Result<(), String> {
    let path = session_file(fixture);
    let bytes = fs::read(&path).map_err(|error| error.to_string())?;
    let mut value: serde_json::Value =
        serde_json::from_slice(&bytes).map_err(|error| error.to_string())?;
    mutate(&mut value);
    let mut output = serde_json::to_vec_pretty(&value).map_err(|error| error.to_string())?;
    output.push(b'\n');
    fs::write(path, output).map_err(|error| error.to_string())
}

fn expect_case(
    passed: &mut usize,
    failed: &mut usize,
    name: &str,
    verification: &crate::verify::Verification,
    status: VerifyStatus,
    failure_fragment: Option<&str>,
) {
    let mut problems = Vec::new();
    if verification.status != status {
        problems.push(format!(
            "estado esperado {:?}, recibido {:?}",
            status, verification.status
        ));
    }
    if let Some(fragment) = failure_fragment {
        let found = verification
            .lines
            .iter()
            .any(|line| line.starts_with("[FAIL]") && line.contains(fragment));
        if !found {
            problems.push(format!("no se encontro fallo con fragmento {fragment:?}"));
        }
    }
    if problems.is_empty() {
        *passed += 1;
        println!("[PASS] selftest: {name}");
    } else {
        *failed += 1;
        println!("[FAIL] selftest: {name} :: {}", problems.join("; "));
        for line in &verification.lines {
            println!("    {line}");
        }
    }
}

fn update_db(fixture: &Fixture, sql: &str) -> Result<(), String> {
    let connection = Connection::open(&fixture.database).map_err(|error| error.to_string())?;
    connection
        .execute_batch(sql)
        .map_err(|error| error.to_string())
}

pub(crate) fn run_selftest() -> Result<u8, String> {
    let temp = TempRoot::new()?;
    let mut passed = 0usize;
    let mut failed = 0usize;

    let pos_v03 = emit_fixture_for(&temp, "positivo-v03", "0.3")?;
    let pos_v02 = emit_fixture_for(&temp, "positivo-v02", "0.2")?;

    // Positivos.
    let result = verify_artifacts(&options(&pos_v03, "0.3", true));
    expect_case(
        &mut passed,
        &mut failed,
        "positivo v0.3 con 4 clics/UIA y catalogo verificado",
        &result,
        VerifyStatus::Pass,
        None,
    );
    let result = verify_artifacts(&options(&pos_v02, "0.2", false));
    expect_case(
        &mut passed,
        &mut failed,
        "positivo v0.2 sin UIA y catalogo verificado",
        &result,
        VerifyStatus::Pass,
        None,
    );

    // Contrato requerido distinto.
    let result = verify_artifacts(&options(&pos_v03, "0.2", false));
    expect_case(
        &mut passed,
        &mut failed,
        "negativo contrato requerido no coincide",
        &result,
        VerifyStatus::Fail,
        Some("contrato requerido 0.2"),
    );

    // Artefactos ausentes: inconcluso (2), no fallo de contrato.
    let missing_bundle = VerifyOptions {
        bundle: temp.child("no-existe-bundle"),
        database: pos_v03.database.clone(),
        ..options(&pos_v03, "0.3", false)
    };
    let result = verify_artifacts(&missing_bundle);
    expect_case(
        &mut passed,
        &mut failed,
        "inconcluso bundle ausente",
        &result,
        VerifyStatus::Inconclusive,
        None,
    );
    let missing_db = VerifyOptions {
        bundle: pos_v03.bundle.clone(),
        database: temp.child("no-existe.sqlite3"),
        ..options(&pos_v03, "0.3", false)
    };
    let result = verify_artifacts(&missing_db);
    expect_case(
        &mut passed,
        &mut failed,
        "inconcluso base de catalogo ausente",
        &result,
        VerifyStatus::Inconclusive,
        None,
    );

    // Captura faltante.
    let missing_shot = copy_fixture(&temp, &pos_v03, "negativo-shot-ausente")?;
    let shots = shot_files(&missing_shot);
    fs::remove_file(&shots[0]).map_err(|error| error.to_string())?;
    let result = verify_artifacts(&options(&missing_shot, "0.3", false));
    expect_case(
        &mut passed,
        &mut failed,
        "negativo captura PNG ausente",
        &result,
        VerifyStatus::Fail,
        Some("capturas PNG"),
    );

    // PNG alterado.
    let tampered_png = copy_fixture(&temp, &pos_v03, "negativo-png-alterado")?;
    let shots = shot_files(&tampered_png);
    fs::write(&shots[0], b"PNG alterado sinteticamente").map_err(|error| error.to_string())?;
    let result = verify_artifacts(&options(&tampered_png, "0.3", false));
    expect_case(
        &mut passed,
        &mut failed,
        "negativo PNG alterado",
        &result,
        VerifyStatus::Fail,
        Some("capturas PNG"),
    );

    // Captura extra no referenciada.
    let extra_shot = copy_fixture(&temp, &pos_v03, "negativo-shot-extra")?;
    fs::write(
        extra_shot
            .bundle
            .join("screenshots")
            .join("shot-999999.png"),
        b"extra",
    )
    .map_err(|error| error.to_string())?;
    let result = verify_artifacts(&options(&extra_shot, "0.3", false));
    expect_case(
        &mut passed,
        &mut failed,
        "negativo captura extra en screenshots",
        &result,
        VerifyStatus::Fail,
        Some("capturas PNG"),
    );

    // session.json alterado (espacio extra): rompe exportacion canonica y digest.
    let tampered_session = copy_fixture(&temp, &pos_v03, "negativo-session-alterada")?;
    let path = session_file(&tampered_session);
    let mut bytes = fs::read(&path).map_err(|error| error.to_string())?;
    bytes.push(b'\n');
    fs::write(&path, bytes).map_err(|error| error.to_string())?;
    let result = verify_artifacts(&options(&tampered_session, "0.3", false));
    expect_case(
        &mut passed,
        &mut failed,
        "negativo session.json alterado",
        &result,
        VerifyStatus::Fail,
        Some("session.json coincide con exportacion canonica"),
    );

    // Marcador anomaly retirado.
    let no_anomaly = copy_fixture(&temp, &pos_v03, "negativo-sin-anomaly")?;
    first_session_event_mutator(&no_anomaly, |value| {
        let events = value
            .get_mut("events")
            .and_then(serde_json::Value::as_array_mut)
            .expect("events");
        events.retain(|event| {
            event
                .get("event")
                .and_then(|event| event.get("kind"))
                .and_then(serde_json::Value::as_str)
                != Some("anomaly")
        });
    })?;
    let result = verify_artifacts(&options(&no_anomaly, "0.3", false));
    expect_case(
        &mut passed,
        &mut failed,
        "negativo marcador anomaly ausente",
        &result,
        VerifyStatus::Fail,
        Some("marcadores retroactivos exactos"),
    );

    // Catalogo marcado modified.
    let modified_state = copy_fixture(&temp, &pos_v03, "negativo-catalogo-modified")?;
    update_db(
        &modified_state,
        "UPDATE project_references SET state = 'modified', state_reason = 'package_digest_mismatch';",
    )?;
    let result = verify_artifacts(&options(&modified_state, "0.3", false));
    expect_case(
        &mut passed,
        &mut failed,
        "negativo catalogo en estado modified",
        &result,
        VerifyStatus::Fail,
        Some("catalogo: integridad verificada explicitamente"),
    );

    // Digest del catalogo distinto al de session.json.
    let bad_digest = copy_fixture(&temp, &pos_v03, "negativo-catalogo-digest")?;
    update_db(
        &bad_digest,
        "UPDATE project_references SET package_sha256 = '0000000000000000000000000000000000000000000000000000000000000000';",
    )?;
    let result = verify_artifacts(&options(&bad_digest, "0.3", false));
    expect_case(
        &mut passed,
        &mut failed,
        "negativo catalogo con package_sha256 distinto",
        &result,
        VerifyStatus::Fail,
        Some("source_session_sha256 y package_sha256"),
    );

    // Recuento de eventos incorrecto.
    let bad_counts = copy_fixture(&temp, &pos_v03, "negativo-catalogo-recuentos")?;
    update_db(
        &bad_counts,
        "UPDATE project_references SET event_count = event_count + 1;",
    )?;
    let result = verify_artifacts(&options(&bad_counts, "0.3", false));
    expect_case(
        &mut passed,
        &mut failed,
        "negativo catalogo con event_count incorrecto",
        &result,
        VerifyStatus::Fail,
        Some("recuentos de capturas y eventos"),
    );

    // private_root ajeno.
    let bad_root = copy_fixture(&temp, &pos_v03, "negativo-catalogo-root")?;
    update_db(
        &bad_root,
        "UPDATE project_references SET private_root = 'C:\\otro-perfil\\falso';",
    )?;
    let result = verify_artifacts(&options(&bad_root, "0.3", false));
    expect_case(
        &mut passed,
        &mut failed,
        "negativo catalogo con private_root ajeno",
        &result,
        VerifyStatus::Fail,
        Some("private_root coincide"),
    );

    // Version de esquema futura.
    let future_schema = copy_fixture(&temp, &pos_v03, "negativo-catalogo-esquema")?;
    update_db(&future_schema, "PRAGMA user_version = 99;")?;
    let result = verify_artifacts(&options(&future_schema, "0.3", false));
    expect_case(
        &mut passed,
        &mut failed,
        "negativo catalogo con esquema futuro",
        &result,
        VerifyStatus::Fail,
        Some("user_version = 2"),
    );

    // Referencia eliminada de la base.
    let no_reference = copy_fixture(&temp, &pos_v03, "negativo-catalogo-sin-referencia")?;
    update_db(&no_reference, "DELETE FROM project_references;")?;
    let result = verify_artifacts(&options(&no_reference, "0.3", false));
    expect_case(
        &mut passed,
        &mut failed,
        "negativo catalogo sin referencia persistida",
        &result,
        VerifyStatus::Fail,
        Some("unica referencia"),
    );

    // Proyecto renombrado.
    let wrong_project = copy_fixture(&temp, &pos_v03, "negativo-catalogo-proyecto")?;
    update_db(
        &wrong_project,
        "UPDATE projects SET name = 'Otro proyecto sintetico';",
    )?;
    let result = verify_artifacts(&options(&wrong_project, "0.3", false));
    expect_case(
        &mut passed,
        &mut failed,
        "negativo catalogo con proyecto inesperado",
        &result,
        VerifyStatus::Fail,
        Some("nombre esperado"),
    );

    // Flujo sintetico con una observacion UIA degradada (re-exportado y con
    // hashes del catalogo actualizados para aislar la comprobacion de flujo).
    let degraded_uia = copy_fixture(&temp, &pos_v03, "negativo-uia-degradada")?;
    let session_path = session_file(&degraded_uia);
    let bytes = fs::read(&session_path).map_err(|error| error.to_string())?;
    let mut parsed: UiaInteractionSession =
        serde_json::from_slice(&bytes).map_err(|error| error.to_string())?;
    let observation_id = parsed
        .events
        .iter()
        .find_map(|event| match &event.event {
            UiaEventKind::Click(click) => click.uia_observation_id.clone(),
            _ => None,
        })
        .ok_or_else(|| "fixture sin observacion UIA".to_owned())?;
    for event in &mut parsed.events {
        if event.event_id == observation_id {
            if let UiaEventKind::UiaObservation(observation) = &mut event.event {
                observation.status = UiaCaptureStatus::Timeout;
                observation.control = None;
            }
        }
    }
    let new_json = export_uia_json(&parsed).map_err(|error| format!("{error:?}"))?;
    let new_md = export_uia_markdown(&parsed).map_err(|error| format!("{error:?}"))?;
    fs::write(&session_path, new_json.as_bytes()).map_err(|error| error.to_string())?;
    fs::write(degraded_uia.bundle.join("session.md"), new_md.as_bytes())
        .map_err(|error| error.to_string())?;
    let digest = sha256_hex(new_json.as_bytes());
    let connection = Connection::open(&degraded_uia.database).map_err(|error| error.to_string())?;
    connection
        .execute(
            "UPDATE project_references SET source_session_sha256 = ?1, package_sha256 = ?1",
            rusqlite::params![digest],
        )
        .map_err(|error| error.to_string())?;
    drop(connection);
    let result = verify_artifacts(&options(&degraded_uia, "0.3", true));
    expect_case(
        &mut passed,
        &mut failed,
        "negativo flujo sintetico con UIA degradada",
        &result,
        VerifyStatus::Fail,
        Some("flujo sintetico: 4 clics"),
    );

    println!(
        "[RESULT] selftest replay+catalogo: {passed} superadas, {failed} fallidas (proyecto fixture {EXPECTED_PROJECT_VERSION})"
    );
    if failed > 0 {
        Ok(1)
    } else {
        Ok(0)
    }
}
