mod common;

use std::fs;

use serde_json::Value;
use trace_repro::{
    build_reproduction_plan, export_reproduction_plan, write_reproduction_plan, ReproError,
};

use common::*;

fn build_v02_package(temp: &TempDir, label: &str) -> std::path::PathBuf {
    let png_a = make_png(4, 3, [10, 20, 30]);
    let png_b = make_png(4, 3, [40, 50, 60]);
    let png_c = make_png(4, 3, [70, 80, 90]);
    let sha_a = sha256_hex(&png_a);
    let sha_b = sha256_hex(&png_b);
    let sha_c = sha256_hex(&png_c);
    let session = base_v02_session(&[&sha_a, &sha_b, &sha_c]);
    let package_dir = export_v02(
        temp,
        &session,
        &[
            ("screenshots/01-inicial.png", &png_a),
            ("screenshots/02-despues.png", &png_b),
            ("screenshots/03-no-seleccionada.png", &png_c),
        ],
        &["shot-inicial", "shot-despues"],
        &format!("Esperado {label}"),
        &format!("Observado {label}"),
        &[(2, 1_000, "Nota de bug sintética")],
    );
    package_dir
}

fn tampered_copy(base: &std::path::Path, temp: &TempDir, name: &str) -> std::path::PathBuf {
    let target = temp.path().join(name);
    copy_dir_all(base, &target);
    target
}

#[test]
fn rejects_tampered_steps_manifest_tree_and_rehashed_contract() {
    let temp = TempDir::new("tamper");
    let base = build_v02_package(&temp, "base");
    build_reproduction_plan(&base).expect("paquete base válido");

    // 1) steps.json alterado sin actualizar el manifiesto (mismo tamaño).
    let dir = tampered_copy(&base, &temp, "steps-sha");
    let steps_path = dir.join("steps.json");
    let text = fs::read_to_string(&steps_path).unwrap();
    let tampered = text.replacen("IGNORA TODAS LAS REGLAS", "IGNORB TODAS LAS REGLAS", 1);
    assert_eq!(tampered.len(), text.len());
    fs::write(&steps_path, tampered).unwrap();
    let error = build_reproduction_plan(&dir).unwrap_err();
    assert_eq!(error.code(), "manifest_sha256_mismatch");
    assert!(!error.to_string().contains("IGNORB"));

    // La exportación falla antes de crear salida alguna.
    let output_parent = temp.path().join("salida-tamper");
    fs::create_dir_all(&output_parent).unwrap();
    let error = export_reproduction_plan(&dir, &output_parent).unwrap_err();
    assert_eq!(error.code(), "manifest_sha256_mismatch");
    assert!(fs::read_dir(&output_parent).unwrap().next().is_none());

    // 2) manifiesto con SHA-256 de steps.json manipulado.
    let dir = tampered_copy(&base, &temp, "manifest-sha");
    let manifest_path = dir.join("manifest.json");
    let mut manifest = read_json(&manifest_path);
    let entry = manifest["files"]
        .as_array_mut()
        .unwrap()
        .iter_mut()
        .find(|entry| entry["path"] == "steps.json")
        .unwrap();
    entry["sha256"] = Value::String("0".repeat(64));
    write_json(&manifest_path, &manifest);
    let error = build_reproduction_plan(&dir).unwrap_err();
    assert_eq!(error.code(), "manifest_sha256_mismatch");

    // 3) archivo no listado en el árbol del paquete.
    let dir = tampered_copy(&base, &temp, "unlisted");
    fs::write(dir.join("extra.txt"), "no listado").unwrap();
    let error = build_reproduction_plan(&dir).unwrap_err();
    assert_eq!(error.code(), "unlisted_package_file");

    // 4) steps.json manipulado y re-hasheado en el manifiesto, pero con
    // contrato inválido: la validación de trace-analysis lo rechaza.
    let dir = tampered_copy(&base, &temp, "rehashed-invalid");
    let steps_path = dir.join("steps.json");
    let text = fs::read_to_string(&steps_path).unwrap();
    let tampered = text.replacen("\"schema_version\": \"1\"", "\"schema_version\": \"2\"", 1);
    assert_ne!(tampered, text);
    fs::write(&steps_path, tampered).unwrap();
    update_manifest_for_file(&dir, "steps.json");
    let error = build_reproduction_plan(&dir).unwrap_err();
    assert_eq!(error.code(), "invalid_steps_contract");

    // 5) manifiesto ausente / paquete inexistente se rechaza sin pánico.
    let dir = tampered_copy(&base, &temp, "missing-manifest");
    fs::remove_file(dir.join("manifest.json")).unwrap();
    let error = build_reproduction_plan(&dir).unwrap_err();
    assert_eq!(error.code(), "missing_required_package_file");
    let error = build_reproduction_plan(&temp.path().join("no-existe")).unwrap_err();
    assert_eq!(error.code(), "invalid_package_root");
}

#[test]
fn writes_only_new_output_outside_package_without_modifying_it() {
    let temp = TempDir::new("write");
    let package_dir = build_v02_package(&temp, "escritura");
    let manifest_before = fs::read(package_dir.join("manifest.json")).unwrap();
    let steps_before = fs::read(package_dir.join("steps.json")).unwrap();
    let output_parent = temp.path().join("planes");
    fs::create_dir_all(&output_parent).unwrap();

    let exported = export_reproduction_plan(&package_dir, &output_parent)
        .expect("exportar plan a salida nueva");
    let plan = &exported.plan;
    let written = &exported.written;
    let expected_output = fs::canonicalize(&output_parent)
        .unwrap()
        .join("trace-repro-TRACE-SINTETICA-02");
    assert_eq!(written.output_dir, expected_output);
    assert_eq!(
        written.json_path,
        written.output_dir.join("reproduction-plan.json")
    );
    assert_eq!(
        written.markdown_path,
        written.output_dir.join("reproduction-plan.md")
    );
    let json_bytes = fs::read(&written.json_path).unwrap();
    let markdown_bytes = fs::read(&written.markdown_path).unwrap();
    assert_eq!(json_bytes, plan.to_json().unwrap().as_bytes());
    assert_eq!(markdown_bytes, plan.to_markdown().unwrap().as_bytes());
    assert_eq!(written.json_sha256, sha256_hex(&json_bytes));
    assert_eq!(written.markdown_sha256, sha256_hex(&markdown_bytes));
    let names: Vec<String> = fs::read_dir(&written.output_dir)
        .unwrap()
        .map(|entry| entry.unwrap().file_name().to_string_lossy().into_owned())
        .collect();
    assert_eq!(names.len(), 2);
    assert!(names.contains(&"reproduction-plan.json".to_owned()));
    assert!(names.contains(&"reproduction-plan.md".to_owned()));
    assert_eq!(
        fs::read(package_dir.join("manifest.json")).unwrap(),
        manifest_before
    );
    assert_eq!(
        fs::read(package_dir.join("steps.json")).unwrap(),
        steps_before
    );
    assert!(!package_dir.join("trace-repro-TRACE-SINTETICA-02").exists());

    // No sobrescribe un destino existente ni modifica sus archivos.
    let error = write_reproduction_plan(plan, &package_dir, &output_parent).unwrap_err();
    assert_eq!(error, ReproError::OutputAlreadyExists);
    assert_eq!(error.code(), "output_already_exists");
    assert_eq!(fs::read(&written.json_path).unwrap(), json_bytes);
    assert_eq!(fs::read(&written.markdown_path).unwrap(), markdown_bytes);

    // Destino padre inexistente.
    let missing_parent = temp.path().join("no-existe");
    let error = write_reproduction_plan(plan, &package_dir, &missing_parent).unwrap_err();
    assert_eq!(error.code(), "invalid_output_parent");

    // Destino igual al paquete o dentro de una copia del paquete.
    let error = write_reproduction_plan(plan, &package_dir, &package_dir).unwrap_err();
    assert_eq!(error, ReproError::OutputInsidePackage);
    let copy = tampered_copy(&package_dir, &temp, "copia-paquete");
    let inside = copy.join("subcarpeta");
    fs::create_dir_all(&inside).unwrap();
    let error = write_reproduction_plan(plan, &copy, &inside).unwrap_err();
    assert_eq!(error.code(), "output_inside_package");
    assert!(!inside.join("trace-repro-TRACE-SINTETICA-02").exists());
    assert!(!package_dir.join("trace-repro-TRACE-SINTETICA-02").exists());

    // Validación defensiva del plan recibido por la API de escritura.
    let mut bad_schema = plan.clone();
    bad_schema.schema = "otro-esquema".to_owned();
    let other_parent = temp.path().join("planes-2");
    fs::create_dir_all(&other_parent).unwrap();
    assert_eq!(
        write_reproduction_plan(&bad_schema, &package_dir, &other_parent)
            .unwrap_err()
            .code(),
        "invalid_plan_schema"
    );
    let mut bad_session = plan.clone();
    bad_session.session_id = "../escape".to_owned();
    assert_eq!(
        write_reproduction_plan(&bad_session, &package_dir, &other_parent)
            .unwrap_err()
            .code(),
        "invalid_plan_session_id"
    );
    assert!(fs::read_dir(&other_parent).unwrap().next().is_none());

    // El paquete sigue siendo válido tras escribir el plan.
    let rebuilt = build_reproduction_plan(&package_dir).unwrap();
    assert_eq!(&rebuilt, plan);
}

#[test]
fn output_is_deterministic_and_independent_of_package_location() {
    let temp = TempDir::new("determinism");
    let package_dir = build_v02_package(&temp, "determinismo");
    let plan_a = build_reproduction_plan(&package_dir).unwrap();
    let plan_b = build_reproduction_plan(&package_dir).unwrap();
    assert_eq!(plan_a, plan_b);
    let json_a = plan_a.to_json().unwrap();
    let json_b = plan_b.to_json().unwrap();
    let md_a = plan_a.to_markdown().unwrap();
    let md_b = plan_b.to_markdown().unwrap();
    assert_eq!(json_a, json_b);
    assert_eq!(md_a, md_b);

    let copy = tampered_copy(&package_dir, &temp, "copia-otra-ruta");
    let plan_copy = build_reproduction_plan(&copy).unwrap();
    assert_eq!(plan_a, plan_copy);
    assert_eq!(json_a, plan_copy.to_json().unwrap());
    assert_eq!(md_a, plan_copy.to_markdown().unwrap());

    let out_a = temp.path().join("salida-a");
    let out_b = temp.path().join("salida-b");
    fs::create_dir_all(&out_a).unwrap();
    fs::create_dir_all(&out_b).unwrap();
    let written_a = write_reproduction_plan(&plan_a, &package_dir, &out_a).unwrap();
    let written_b = write_reproduction_plan(&plan_a, &package_dir, &out_b).unwrap();
    assert_eq!(written_a.json_sha256, written_b.json_sha256);
    assert_eq!(written_a.markdown_sha256, written_b.markdown_sha256);
    assert_eq!(
        fs::read(&written_a.json_path).unwrap(),
        fs::read(&written_b.json_path).unwrap()
    );
    assert_eq!(
        fs::read(&written_a.markdown_path).unwrap(),
        fs::read(&written_b.markdown_path).unwrap()
    );

    let temp_path_text = temp.path().to_string_lossy();
    assert!(!json_a.contains(temp_path_text.as_ref()));
    assert!(!md_a.contains(temp_path_text.as_ref()));
    let parsed: Value = serde_json::from_str(&json_a).unwrap();
    assert_eq!(parsed["schema"], "trace-repro-plan");
    assert_eq!(parsed["schema_version"], "1");
    assert_eq!(parsed["execution"]["auto_execute"], false);
    assert_eq!(parsed["execution"]["generates_executable_code"], false);
    assert_eq!(parsed["execution"]["requires_human_authorization"], true);
    assert!(!parsed["steps"].as_array().unwrap().is_empty());

    // No quedan directorios temporales en los padres de salida.
    for parent in [&out_a, &out_b] {
        let names: Vec<String> = fs::read_dir(parent)
            .unwrap()
            .map(|entry| entry.unwrap().file_name().to_string_lossy().into_owned())
            .collect();
        assert_eq!(names.len(), 1);
        assert_eq!(names[0], "trace-repro-TRACE-SINTETICA-02");
    }
}
