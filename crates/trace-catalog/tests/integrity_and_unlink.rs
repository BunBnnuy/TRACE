mod common;

use std::fs;
use std::path::{Path, PathBuf};

use common::{
    export_v02, export_v03, make_png, sha256_hex, snapshot_tree, v02_session, v03_session,
    write_v02_bundle, write_v03_bundle, TempDir,
};
use trace_catalog::{
    Catalog, CatalogError, PackageContract, ProjectInput, ReferenceKind, ReferenceSearch,
    ReferenceState, ReferenceStateFilter, Registration,
};

struct Fixtures {
    v02_bundle: PathBuf,
    v03_bundle: PathBuf,
    v02_export: PathBuf,
    v03_export: PathBuf,
    v02_session_sha: String,
    v02_ref: Registration,
    v03_ref: Registration,
    v02_export_ref: Registration,
    v03_export_ref: Registration,
    project_id: i64,
}

fn setup(temp: &TempDir) -> (Catalog, Fixtures) {
    let mut catalog = Catalog::open_in_memory().expect("catálogo en memoria");
    let project_id = catalog
        .create_project(ProjectInput::new(
            "Integridad",
            "Windows 11 Pro 23H2",
            "4.2.0",
        ))
        .expect("crear proyecto")
        .id;

    let png_a = make_png(4, 3, [10, 20, 30]);
    let png_b = make_png(4, 3, [40, 50, 60]);
    let png_c = make_png(4, 3, [70, 80, 90]);
    let shas = [sha256_hex(&png_a), sha256_hex(&png_b), sha256_hex(&png_c)];
    let session_v02 = v02_session(
        "TRACE-CAT-02",
        "integridad",
        &[&shas[0], &shas[1], &shas[2]],
    );
    let pngs_v02_raw = [png_a, png_b, png_c];
    let pngs_v02: [(&str, &[u8]); 3] = [
        ("screenshots/01-inicial.png", &pngs_v02_raw[0]),
        ("screenshots/02-despues.png", &pngs_v02_raw[1]),
        ("screenshots/03-no-seleccionada.png", &pngs_v02_raw[2]),
    ];
    let v02_bundle = temp.path().join("bundle-v02");
    let v02_session_sha = write_v02_bundle(&v02_bundle, &session_v02, &pngs_v02);
    let v02_export = export_v02(
        temp,
        &session_v02,
        &pngs_v02,
        &["shot-inicial"],
        "Esperado de integridad",
        "Observado de integridad",
        &[(2, 1_000, "Marca de integridad")],
    );

    let png_d = make_png(6, 4, [1, 2, 3]);
    let png_e = make_png(6, 4, [4, 5, 6]);
    let shas_v03 = [sha256_hex(&png_d), sha256_hex(&png_e)];
    let session_v03 = v03_session(
        "TRACE-CAT-03",
        "integridad-uia",
        &[&shas_v03[0], &shas_v03[1]],
    );
    let pngs_v03_raw = [png_d, png_e];
    let pngs_v03: [(&str, &[u8]); 2] = [
        ("capturas/01-antes.png", &pngs_v03_raw[0]),
        ("capturas/02-despues.png", &pngs_v03_raw[1]),
    ];
    let v03_bundle = temp.path().join("bundle-v03");
    write_v03_bundle(&v03_bundle, &session_v03, &pngs_v03);
    let v03_export = export_v03(
        temp,
        &session_v03,
        &pngs_v03,
        &["uia-despues"],
        "Esperado UIA de integridad",
        "Observado UIA de integridad",
        &[(2, 1_000, "Marca UIA de integridad")],
    );

    let v02_ref = catalog
        .register_validated_session_package(project_id, &v02_bundle)
        .expect("registrar v0.2");
    let v03_ref = catalog
        .register_validated_session_package(project_id, &v03_bundle)
        .expect("registrar v0.3");
    let v02_export_ref = catalog
        .register_exported_incident_package(project_id, &v02_export)
        .expect("registrar exportado v0.2");
    let v03_export_ref = catalog
        .register_exported_incident_package(project_id, &v03_export)
        .expect("registrar exportado v0.3");

    (
        catalog,
        Fixtures {
            v02_bundle,
            v03_bundle,
            v02_export,
            v03_export,
            v02_session_sha,
            v02_ref,
            v03_ref,
            v02_export_ref,
            v03_export_ref,
            project_id,
        },
    )
}

fn rewrite_pretty_json(path: &Path, value: &serde_json::Value) {
    let mut bytes = serde_json::to_vec_pretty(value).expect("serializar JSON sintético");
    bytes.push(b'\n');
    fs::write(path, bytes).expect("escribir JSON sintético");
}

#[test]
fn registration_validates_contracts_and_extracts_only_structural_metadata() {
    let temp = TempDir::new("integridad-metadatos");
    let (mut catalog, fixtures) = setup(&temp);

    let v02 = &fixtures.v02_ref.reference;
    assert_eq!(v02.kind, ReferenceKind::ValidatedSessionPackage);
    assert_eq!(v02.contract_version, PackageContract::V0_2);
    assert_eq!(v02.session_id, "TRACE-CAT-02");
    assert_eq!(v02.source_session_sha256, fixtures.v02_session_sha);
    assert_eq!(v02.package_sha256, fixtures.v02_session_sha);
    assert_eq!(v02.manifest_sha256, None);
    assert_eq!(v02.screenshot_count, 3);
    assert_eq!(v02.event_count, Some(6));
    assert_eq!(v02.log_entry_count, 0);
    assert!(!v02.has_filtered_logs);
    assert_eq!(v02.captured_at.as_deref(), Some("2026-12-24T10:15:30.000Z"));
    assert_eq!(v02.state, ReferenceState::Verified);
    assert_eq!(v02.state_reason, None);
    assert!(v02.checked_at.is_some());

    let v03 = &fixtures.v03_ref.reference;
    assert_eq!(v03.kind, ReferenceKind::ValidatedSessionPackage);
    assert_eq!(v03.contract_version, PackageContract::V0_3);
    assert_eq!(v03.session_id, "TRACE-CAT-03");
    assert_eq!(v03.screenshot_count, 2);
    assert_eq!(v03.event_count, Some(8));
    assert_eq!(v03.source_session_sha256, v03.package_sha256);

    let exported_v02 = &fixtures.v02_export_ref.reference;
    assert_eq!(exported_v02.kind, ReferenceKind::ExportedIncidentPackage);
    assert_eq!(exported_v02.contract_version, PackageContract::V0_2);
    assert_eq!(exported_v02.session_id, "TRACE-CAT-02");
    assert_eq!(exported_v02.source_session_sha256, fixtures.v02_session_sha);
    assert_eq!(
        exported_v02.package_sha256,
        exported_v02.manifest_sha256.clone().expect("manifest sha")
    );
    assert_eq!(exported_v02.screenshot_count, 1);
    assert_eq!(exported_v02.event_count, None);
    assert_eq!(exported_v02.captured_at, None);
    assert_eq!(exported_v02.log_entry_count, 0);
    assert!(!exported_v02.has_filtered_logs);

    let exported_v03 = &fixtures.v03_export_ref.reference;
    assert_eq!(exported_v03.kind, ReferenceKind::ExportedIncidentPackage);
    assert_eq!(exported_v03.contract_version, PackageContract::V0_3);
    assert_eq!(exported_v03.session_id, "TRACE-CAT-03");
    assert_eq!(exported_v03.screenshot_count, 1);

    let project = catalog.get_project(fixtures.project_id).expect("proyecto");
    assert_eq!(project.reference_count, 4);

    let verified = catalog
        .verify_project_references(fixtures.project_id)
        .expect("verificar proyecto");
    assert_eq!(verified.len(), 4);
    assert!(verified
        .iter()
        .all(|reference| reference.state == ReferenceState::Verified));
}

#[test]
fn invalid_packages_are_rejected_with_static_errors() {
    let temp = TempDir::new("paquetes-invalidos");
    let mut catalog = Catalog::open_in_memory().expect("catálogo en memoria");
    let project_id = catalog
        .create_project(ProjectInput::new("Inválidos", "Windows 11", "1.0.0"))
        .expect("proyecto")
        .id;

    let file_root = temp.path().join("archivo.txt");
    fs::write(&file_root, b"no es carpeta").expect("archivo sintético");
    assert_eq!(
        catalog
            .register_validated_session_package(project_id, &file_root)
            .expect_err("raíz archivo"),
        CatalogError::InvalidPackageRoot
    );
    assert_eq!(
        catalog
            .register_exported_incident_package(project_id, &file_root)
            .expect_err("raíz archivo exportado"),
        CatalogError::InvalidPackageRoot
    );
    assert_eq!(
        catalog
            .register_exported_incident_package(project_id, &temp.path().join("no-existe"))
            .expect_err("raíz ausente exportado"),
        CatalogError::InvalidPackageRoot
    );

    let bad_json = temp.path().join("bad-json");
    fs::create_dir_all(&bad_json).expect("dir bad-json");
    fs::write(bad_json.join("session.json"), b"{no es json").expect("json roto");
    let error = catalog
        .register_validated_session_package(project_id, &bad_json)
        .expect_err("json inválido");
    assert_eq!(
        error,
        CatalogError::InvalidSessionPackage {
            reason: "invalid_session_json"
        }
    );
    assert!(!error
        .to_string()
        .contains(&temp.path().to_string_lossy().to_string()));

    let v01 = temp.path().join("v01");
    fs::create_dir_all(&v01).expect("dir v01");
    fs::write(v01.join("session.json"), br#"{"contract_version":"0.1"}"#).expect("v0.1");
    let error = catalog
        .register_validated_session_package(project_id, &v01)
        .expect_err("v0.1 rechazado");
    assert_eq!(
        error,
        CatalogError::InvalidSessionPackage {
            reason: "unsupported_session_contract"
        }
    );

    let far = temp.path().join("v-futura");
    fs::create_dir_all(&far).expect("dir futura");
    fs::write(far.join("session.json"), br#"{"contract_version":"9.9"}"#).expect("futura");
    let error = catalog
        .register_validated_session_package(project_id, &far)
        .expect_err("versión futura rechazada");
    assert_eq!(
        error,
        CatalogError::InvalidSessionPackage {
            reason: "unsupported_session_contract"
        }
    );

    let bad_manifest = temp.path().join("bad-manifest");
    fs::create_dir_all(&bad_manifest).expect("dir manifest");
    fs::write(bad_manifest.join("manifest.json"), br#"{}"#).expect("manifest roto");
    let error = catalog
        .register_exported_incident_package(project_id, &bad_manifest)
        .expect_err("manifiesto inválido");
    assert_eq!(
        error,
        CatalogError::InvalidIncidentPackage {
            reason: "invalid_manifest_json"
        }
    );

    let empty_package = temp.path().join("sin-manifiesto");
    fs::create_dir_all(&empty_package).expect("dir vacío");
    let error = catalog
        .register_exported_incident_package(project_id, &empty_package)
        .expect_err("sin manifiesto");
    assert_eq!(
        error,
        CatalogError::InvalidIncidentPackage {
            reason: "missing_manifest"
        }
    );

    let project = catalog.get_project(project_id).expect("proyecto");
    assert_eq!(project.reference_count, 0);
}

#[test]
fn detects_missing_and_modified_packages_and_restores_verification() {
    let temp = TempDir::new("integridad-deteccion");
    let (mut catalog, fixtures) = setup(&temp);

    // Raíz ausente y restaurada.
    let moved_v02 = temp.path().join("bundle-v02-movido");
    fs::rename(&fixtures.v02_bundle, &moved_v02).expect("mover bundle v0.2");
    let missing = catalog
        .verify_reference(fixtures.v02_ref.reference.id)
        .expect("detectar raíz ausente");
    assert_eq!(missing.state, ReferenceState::Missing);
    assert_eq!(missing.state_reason.as_deref(), Some("missing_root"));
    assert_eq!(
        catalog
            .get_reference(fixtures.v02_ref.reference.id)
            .expect("estado persistido")
            .state,
        ReferenceState::Missing
    );
    fs::rename(&moved_v02, &fixtures.v02_bundle).expect("restaurar bundle v0.2");
    let restored = catalog
        .verify_reference(fixtures.v02_ref.reference.id)
        .expect("verificar restaurado");
    assert_eq!(restored.state, ReferenceState::Verified);
    assert_eq!(restored.state_reason, None);

    // Falta session.json en v0.3.
    let session_v03_path = fixtures.v03_bundle.join("session.json");
    let saved_session_v03 = fs::read(&session_v03_path).expect("leer session v0.3");
    fs::remove_file(&session_v03_path).expect("quitar session v0.3");
    let missing = catalog
        .verify_reference(fixtures.v03_ref.reference.id)
        .expect("detectar session.json ausente");
    assert_eq!(missing.state, ReferenceState::Missing);
    assert_eq!(
        missing.state_reason.as_deref(),
        Some("missing_session_json")
    );
    fs::write(&session_v03_path, &saved_session_v03).expect("restaurar session v0.3");
    assert_eq!(
        catalog
            .verify_reference(fixtures.v03_ref.reference.id)
            .expect("verificar restaurado")
            .state,
        ReferenceState::Verified
    );

    // Falta manifest.json en exportado v0.2.
    let manifest_v02_path = fixtures.v02_export.join("manifest.json");
    let saved_manifest_v02 = fs::read(&manifest_v02_path).expect("leer manifest v0.2");
    fs::remove_file(&manifest_v02_path).expect("quitar manifest v0.2");
    let missing = catalog
        .verify_reference(fixtures.v02_export_ref.reference.id)
        .expect("detectar manifest ausente");
    assert_eq!(missing.state, ReferenceState::Missing);
    assert_eq!(missing.state_reason.as_deref(), Some("missing_manifest"));
    fs::write(&manifest_v02_path, &saved_manifest_v02).expect("restaurar manifest v0.2");
    assert_eq!(
        catalog
            .verify_reference(fixtures.v02_export_ref.reference.id)
            .expect("verificar restaurado")
            .state,
        ReferenceState::Verified
    );

    // Contenido de session.json modificado pero todavía válido.
    let session_v02_path = fixtures.v02_bundle.join("session.json");
    let saved_session_v02 = fs::read(&session_v02_path).expect("leer session v0.2");
    let mut value: serde_json::Value =
        serde_json::from_slice(&saved_session_v02).expect("parsear session v0.2");
    value["title"] = serde_json::Value::String("Sesión sintética cambiada".to_owned());
    rewrite_pretty_json(&session_v02_path, &value);
    let modified = catalog
        .verify_reference(fixtures.v02_ref.reference.id)
        .expect("detectar modificación");
    assert_eq!(modified.state, ReferenceState::Modified);
    assert_eq!(
        modified.state_reason.as_deref(),
        Some("package_digest_mismatch")
    );
    assert_eq!(
        modified.package_sha256,
        fixtures.v02_ref.reference.package_sha256
    );
    assert_eq!(
        modified.source_session_sha256,
        fixtures.v02_ref.reference.source_session_sha256
    );

    // Identidad de sesión distinta mantenida como modificación.
    value["session_id"] = serde_json::Value::String("TRACE-CAT-OTRA-02".to_owned());
    rewrite_pretty_json(&session_v02_path, &value);
    let modified = catalog
        .verify_reference(fixtures.v02_ref.reference.id)
        .expect("detectar identidad distinta");
    assert_eq!(modified.state, ReferenceState::Modified);
    assert_eq!(
        modified.state_reason.as_deref(),
        Some("session_identity_mismatch")
    );
    assert_eq!(modified.session_id, "TRACE-CAT-02");
    fs::write(&session_v02_path, &saved_session_v02).expect("restaurar session v0.2");
    assert_eq!(
        catalog
            .verify_reference(fixtures.v02_ref.reference.id)
            .expect("verificar restaurado")
            .state,
        ReferenceState::Verified
    );

    // PNG manipulado en paquete exportado (mismo tamaño, SHA distinto).
    let png_v03_export = fixtures.v03_export.join("capturas/02-despues.png");
    let saved_png = fs::read(&png_v03_export).expect("leer PNG exportado");
    let mut altered_png = saved_png.clone();
    let last = altered_png.len() - 1;
    altered_png[last] ^= 0xFF;
    fs::write(&png_v03_export, &altered_png).expect("alterar PNG exportado");
    let modified = catalog
        .verify_reference(fixtures.v03_export_ref.reference.id)
        .expect("detectar PNG modificado");
    assert_eq!(modified.state, ReferenceState::Modified);
    assert_eq!(
        modified.state_reason.as_deref(),
        Some("manifest_sha256_mismatch")
    );
    fs::write(&png_v03_export, &saved_png).expect("restaurar PNG exportado");

    // Manifiesto inválido en exportado v0.2.
    fs::write(&manifest_v02_path, b"manifest roto").expect("romper manifest");
    let modified = catalog
        .verify_reference(fixtures.v02_export_ref.reference.id)
        .expect("detectar manifiesto inválido");
    assert_eq!(modified.state, ReferenceState::Modified);
    assert_eq!(
        modified.state_reason.as_deref(),
        Some("invalid_manifest_json")
    );
    fs::write(&manifest_v02_path, &saved_manifest_v02).expect("restaurar manifest");

    // Lote explícito sobre todas las referencias.
    let checked_all = catalog.verify_all_references().expect("verificar todo");
    assert_eq!(checked_all.len(), 4);
    assert!(checked_all
        .iter()
        .all(|reference| reference.state == ReferenceState::Verified));

    // Filtro de estado persistido.
    fs::remove_file(&session_v02_path).expect("quitar session v0.2");
    catalog
        .verify_reference(fixtures.v02_ref.reference.id)
        .expect("marcar ausente");
    let missing_list = catalog
        .list_references(&ReferenceSearch {
            state: ReferenceStateFilter::Missing,
            ..ReferenceSearch::for_project(fixtures.project_id)
        })
        .expect("listar ausentes");
    assert_eq!(missing_list.total_items, 1);
    assert_eq!(missing_list.items[0].id, fixtures.v02_ref.reference.id);
    fs::write(&session_v02_path, &saved_session_v02).expect("restaurar final");
    assert_eq!(
        catalog
            .verify_reference(fixtures.v02_ref.reference.id)
            .expect("verificar final")
            .state,
        ReferenceState::Verified
    );
}

#[test]
fn unlink_removes_catalog_row_without_touching_originals() {
    let temp = TempDir::new("desvincular");
    let (mut catalog, fixtures) = setup(&temp);
    let snapshots = [
        snapshot_tree(&fixtures.v02_bundle),
        snapshot_tree(&fixtures.v03_bundle),
        snapshot_tree(&fixtures.v02_export),
        snapshot_tree(&fixtures.v03_export),
    ];

    let receipt = catalog
        .unlink_reference(fixtures.v02_ref.reference.id)
        .expect("desvincular v0.2");
    assert_eq!(receipt.reference_id, fixtures.v02_ref.reference.id);
    assert_eq!(receipt.project_id, fixtures.project_id);
    assert_eq!(receipt.kind, ReferenceKind::ValidatedSessionPackage);
    assert_eq!(receipt.session_id, "TRACE-CAT-02");
    assert!(receipt.originals_preserved);
    assert_eq!(
        catalog
            .get_reference(fixtures.v02_ref.reference.id)
            .expect_err("ya no está en catálogo"),
        CatalogError::ReferenceNotFound
    );
    assert_eq!(
        catalog
            .unlink_reference(fixtures.v02_ref.reference.id)
            .expect_err("segunda desvinculación"),
        CatalogError::ReferenceNotFound
    );
    assert_eq!(
        catalog
            .verify_reference(fixtures.v02_ref.reference.id)
            .expect_err("no verificable tras desvincular"),
        CatalogError::ReferenceNotFound
    );
    assert_eq!(snapshot_tree(&fixtures.v02_bundle), snapshots[0]);
    assert_eq!(
        catalog
            .get_project(fixtures.project_id)
            .expect("proyecto")
            .reference_count,
        3
    );

    // Desvincular una referencia ausente tampoco toca el directorio movido.
    let moved_export = temp.path().join("export-v02-movido");
    fs::rename(&fixtures.v02_export, &moved_export).expect("mover exportado");
    let missing = catalog
        .verify_reference(fixtures.v02_export_ref.reference.id)
        .expect("marcar ausente");
    assert_eq!(missing.state, ReferenceState::Missing);
    let snapshot_moved = snapshot_tree(&moved_export);
    let receipt = catalog
        .unlink_reference(fixtures.v02_export_ref.reference.id)
        .expect("desvincular ausente");
    assert!(receipt.originals_preserved);
    assert_eq!(receipt.kind, ReferenceKind::ExportedIncidentPackage);
    assert_eq!(snapshot_tree(&moved_export), snapshot_moved);
    assert!(!fixtures.v02_export.exists());
    fs::rename(&moved_export, &fixtures.v02_export).expect("restaurar ubicación");
    assert_eq!(snapshot_tree(&fixtures.v02_export), snapshots[2]);

    // Las demás referencias y originales permanecen intactos.
    let remaining = catalog
        .verify_project_references(fixtures.project_id)
        .expect("verificar restantes");
    assert_eq!(remaining.len(), 2);
    assert_eq!(snapshot_tree(&fixtures.v03_bundle), snapshots[1]);
    assert_eq!(snapshot_tree(&fixtures.v03_export), snapshots[3]);

    // Se puede volver a registrar el mismo paquete tras desvincular.
    let again = catalog
        .register_validated_session_package(fixtures.project_id, &fixtures.v02_bundle)
        .expect("volver a registrar");
    assert!(!again.deduplicated);
    assert_ne!(again.reference.id, fixtures.v02_ref.reference.id);
    assert_eq!(snapshot_tree(&fixtures.v02_bundle), snapshots[0]);
}

#[test]
fn archived_projects_reject_edits_and_new_links_but_allow_housekeeping() {
    let temp = TempDir::new("archivado-integridad");
    let mut catalog = Catalog::open_in_memory().expect("catálogo en memoria");
    let project_id = catalog
        .create_project(ProjectInput::new("Archivado", "Windows 11", "1.0.0"))
        .expect("proyecto")
        .id;

    let png_a = make_png(4, 3, [10, 20, 30]);
    let png_b = make_png(4, 3, [40, 50, 60]);
    let png_c = make_png(4, 3, [70, 80, 90]);
    let shas = [sha256_hex(&png_a), sha256_hex(&png_b), sha256_hex(&png_c)];
    let session = v02_session(
        "TRACE-ARCH-02",
        "archivado",
        &[&shas[0], &shas[1], &shas[2]],
    );
    let pngs_raw = [png_a, png_b, png_c];
    let pngs: [(&str, &[u8]); 3] = [
        ("screenshots/01-inicial.png", &pngs_raw[0]),
        ("screenshots/02-despues.png", &pngs_raw[1]),
        ("screenshots/03-no-seleccionada.png", &pngs_raw[2]),
    ];
    let root = temp.path().join("bundle-archivado");
    write_v02_bundle(&root, &session, &pngs);
    let registered = catalog
        .register_validated_session_package(project_id, &root)
        .expect("registrar antes de archivar");
    let snapshot = snapshot_tree(&root);

    catalog.archive_project(project_id).expect("archivar");
    assert_eq!(
        catalog
            .update_project(
                project_id,
                ProjectInput::new("Cambio", "Windows 11", "2.0.0")
            )
            .expect_err("editar archivado"),
        CatalogError::ProjectArchived
    );
    assert_eq!(
        catalog
            .register_validated_session_package(project_id, &root)
            .expect_err("registrar en archivado"),
        CatalogError::ProjectArchived
    );
    let verified = catalog
        .verify_reference(registered.reference.id)
        .expect("verificar en archivado");
    assert_eq!(verified.state, ReferenceState::Verified);
    let receipt = catalog
        .unlink_reference(registered.reference.id)
        .expect("desvincular en archivado");
    assert!(receipt.originals_preserved);
    assert_eq!(snapshot_tree(&root), snapshot);

    catalog.unarchive_project(project_id).expect("desarchivar");
    let re_registered = catalog
        .register_validated_session_package(project_id, &root)
        .expect("registrar tras desarchivar");
    assert!(!re_registered.deduplicated);
}
