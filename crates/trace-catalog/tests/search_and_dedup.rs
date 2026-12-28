mod common;

use std::fs;

use common::{
    export_v02, export_v03, make_png, sha256_hex, v02_session, v03_session, write_v02_bundle,
    write_v03_bundle, TempDir,
};
use trace_catalog::{
    Catalog, CatalogError, PackageContract, ProjectInput, ProjectSearch, ProjectStatusFilter,
    ReferenceKind, ReferenceSearch, ReferenceState, ReferenceStateFilter,
};

fn project(catalog: &mut Catalog, name: &str, environment: &str, version: &str, desc: &str) -> i64 {
    catalog
        .create_project(ProjectInput::new(name, environment, version).with_description(desc))
        .expect("crear proyecto sintético")
        .id
}

#[test]
fn search_filters_text_and_paginates_deterministically() {
    let mut catalog = Catalog::open_in_memory().expect("catálogo en memoria");
    let compra = project(
        &mut catalog,
        "Compra",
        "Windows 11",
        "2.0.0",
        "Flujo checkout",
    );
    let pagos = project(
        &mut catalog,
        "Pagos",
        "Windows 10",
        "1.5.0",
        "Portal de compras",
    );
    let inventario = project(
        &mut catalog,
        "Inventario",
        "Linux QA",
        "3.1.0",
        "Gestión de stock",
    );
    let literal = project(
        &mut catalog,
        "100% QA_Plan",
        "Windows 11",
        "2.0.0",
        "Cobertura literal",
    );
    catalog.archive_project(inventario).expect("archivar");

    let active = catalog
        .search_projects(&ProjectSearch::default())
        .expect("búsqueda por defecto");
    assert_eq!(active.items.len(), 3);
    assert_eq!(active.total_items, 3);
    assert_eq!(active.total_pages, 1);
    let names: Vec<&str> = active.items.iter().map(|item| item.name.as_str()).collect();
    assert_eq!(names, vec!["100% QA_Plan", "Compra", "Pagos"]);

    let text = catalog
        .search_projects(&ProjectSearch {
            text: Some("  COMPRA ".to_owned()),
            ..ProjectSearch::default()
        })
        .expect("texto sin distinguir mayúsculas");
    assert_eq!(text.total_items, 2);
    assert_eq!(text.items[0].id, compra);
    assert_eq!(text.items[1].id, pagos);

    let by_version = catalog
        .search_projects(&ProjectSearch {
            text: Some("2.0.0".to_owned()),
            ..ProjectSearch::default()
        })
        .expect("buscar por versión");
    assert_eq!(by_version.total_items, 2);

    let by_environment = catalog
        .search_projects(&ProjectSearch {
            text: Some("windows 10".to_owned()),
            ..ProjectSearch::default()
        })
        .expect("buscar por entorno");
    assert_eq!(by_environment.total_items, 1);
    assert_eq!(by_environment.items[0].id, pagos);

    let wildcard_percent = catalog
        .search_projects(&ProjectSearch {
            text: Some("100%".to_owned()),
            ..ProjectSearch::default()
        })
        .expect("porcentaje literal");
    assert_eq!(wildcard_percent.total_items, 1);
    assert_eq!(wildcard_percent.items[0].id, literal);

    let wildcard_underscore = catalog
        .search_projects(&ProjectSearch {
            text: Some("QA_Plan".to_owned()),
            ..ProjectSearch::default()
        })
        .expect("guion bajo literal");
    assert_eq!(wildcard_underscore.total_items, 1);
    assert_eq!(wildcard_underscore.items[0].id, literal);

    let archived = catalog
        .search_projects(&ProjectSearch {
            status: ProjectStatusFilter::Archived,
            ..ProjectSearch::default()
        })
        .expect("solo archivados");
    assert_eq!(archived.total_items, 1);
    assert_eq!(archived.items[0].id, inventario);

    let all = catalog
        .search_projects(&ProjectSearch {
            status: ProjectStatusFilter::All,
            ..ProjectSearch::default()
        })
        .expect("todos");
    assert_eq!(all.total_items, 4);

    for index in 1..=5 {
        project(
            &mut catalog,
            &format!("Alpha {index:02}"),
            "Windows 11",
            "1.0.0",
            "Paginación",
        );
    }
    let page1 = catalog
        .search_projects(&ProjectSearch {
            text: Some("alpha".to_owned()),
            page: 1,
            page_size: 2,
            ..ProjectSearch::default()
        })
        .expect("página 1");
    assert_eq!(page1.total_items, 5);
    assert_eq!(page1.total_pages, 3);
    assert_eq!(page1.page, 1);
    assert_eq!(page1.page_size, 2);
    assert_eq!(
        page1
            .items
            .iter()
            .map(|item| item.name.as_str())
            .collect::<Vec<_>>(),
        vec!["Alpha 01", "Alpha 02"]
    );
    let page2 = catalog
        .search_projects(&ProjectSearch {
            text: Some("alpha".to_owned()),
            page: 2,
            page_size: 2,
            ..ProjectSearch::default()
        })
        .expect("página 2");
    assert_eq!(
        page2
            .items
            .iter()
            .map(|item| item.name.as_str())
            .collect::<Vec<_>>(),
        vec!["Alpha 03", "Alpha 04"]
    );
    let page3 = catalog
        .search_projects(&ProjectSearch {
            text: Some("alpha".to_owned()),
            page: 3,
            page_size: 2,
            ..ProjectSearch::default()
        })
        .expect("página 3");
    assert_eq!(
        page3
            .items
            .iter()
            .map(|item| item.name.as_str())
            .collect::<Vec<_>>(),
        vec!["Alpha 05"]
    );
    let page4 = catalog
        .search_projects(&ProjectSearch {
            text: Some("alpha".to_owned()),
            page: 4,
            page_size: 2,
            ..ProjectSearch::default()
        })
        .expect("página fuera de rango");
    assert!(page4.items.is_empty());
    assert_eq!(page4.total_items, 5);
    assert_eq!(page4.total_pages, 3);

    let invalid = catalog
        .search_projects(&ProjectSearch {
            text: Some("x".repeat(201)),
            ..ProjectSearch::default()
        })
        .expect_err("texto demasiado largo");
    assert_eq!(
        invalid,
        CatalogError::InvalidSearch {
            field: "text",
            reason: "too_long"
        }
    );
}

#[test]
fn session_package_registration_deduplicates_and_searches_by_session_id() {
    let temp = TempDir::new("dedup-sesiones");
    let mut catalog = Catalog::open_in_memory().expect("catálogo en memoria");
    let project_a = project(&mut catalog, "Proyecto A", "Windows 11", "1.0.0", "");
    let project_b = project(&mut catalog, "Proyecto B", "Windows 11", "1.0.0", "");

    let pngs_raw = [
        make_png(4, 3, [10, 20, 30]),
        make_png(4, 3, [40, 50, 60]),
        make_png(4, 3, [70, 80, 90]),
    ];
    let shas = [
        sha256_hex(&pngs_raw[0]),
        sha256_hex(&pngs_raw[1]),
        sha256_hex(&pngs_raw[2]),
    ];
    let session = v02_session("TRACE-BUSCAR-02", "dedup", &[&shas[0], &shas[1], &shas[2]]);
    let root = temp.path().join("bundle-v02");
    let pngs: [(&str, &[u8]); 3] = [
        ("screenshots/01-inicial.png", &pngs_raw[0]),
        ("screenshots/02-despues.png", &pngs_raw[1]),
        ("screenshots/03-no-seleccionada.png", &pngs_raw[2]),
    ];
    let session_sha = write_v02_bundle(&root, &session, &pngs);

    let first = catalog
        .register_validated_session_package(project_a, &root)
        .expect("registrar sesión");
    assert!(!first.deduplicated);
    assert_eq!(first.reference.kind, ReferenceKind::ValidatedSessionPackage);
    assert_eq!(first.reference.contract_version, PackageContract::V0_2);
    assert_eq!(first.reference.session_id, "TRACE-BUSCAR-02");
    assert_eq!(first.reference.source_session_sha256, session_sha);
    assert_eq!(first.reference.package_sha256, session_sha);
    assert_eq!(first.reference.manifest_sha256, None);
    assert_eq!(first.reference.screenshot_count, 3);
    assert_eq!(first.reference.event_count, Some(6));
    assert_eq!(first.reference.log_entry_count, 0);
    assert!(!first.reference.has_filtered_logs);
    assert_eq!(first.reference.state, ReferenceState::Verified);
    assert!(first.reference.checked_at.is_some());

    let second = catalog
        .register_validated_session_package(project_a, &root)
        .expect("registrar duplicado");
    assert!(second.deduplicated);
    assert_eq!(second.reference.id, first.reference.id);

    let copy_root = temp.path().join("bundle-v02-copia");
    fs::create_dir_all(&copy_root).expect("crear copia");
    fs::copy(root.join("session.json"), copy_root.join("session.json"))
        .expect("copiar session.json");
    let by_copy = catalog
        .register_validated_session_package(project_a, &copy_root)
        .expect("duplicado por artefacto en otra ruta");
    assert!(by_copy.deduplicated);
    assert_eq!(by_copy.reference.id, first.reference.id);
    fs::remove_dir_all(&copy_root).expect("borrar copia temporal");
    let still_ok = catalog
        .verify_reference(first.reference.id)
        .expect("verificar referencia original");
    assert_eq!(still_ok.state, ReferenceState::Verified);

    let in_other_project = catalog
        .register_validated_session_package(project_b, &root)
        .expect("mismo paquete en otro proyecto");
    assert!(!in_other_project.deduplicated);
    assert_ne!(in_other_project.reference.id, first.reference.id);

    let list_a = catalog
        .list_references(&ReferenceSearch::for_project(project_a))
        .expect("listar A");
    assert_eq!(list_a.total_items, 1);
    let list_b = catalog
        .list_references(&ReferenceSearch::for_project(project_b))
        .expect("listar B");
    assert_eq!(list_b.total_items, 1);

    let pngs_v03_raw = [make_png(6, 4, [1, 2, 3]), make_png(6, 4, [4, 5, 6])];
    let shas_v03 = [sha256_hex(&pngs_v03_raw[0]), sha256_hex(&pngs_v03_raw[1])];
    let session_v03 = v03_session("TRACE-BUSCAR-03", "busqueda", &[&shas_v03[0], &shas_v03[1]]);
    let root_v03 = temp.path().join("bundle-v03");
    let pngs_v03: [(&str, &[u8]); 2] = [
        ("capturas/01-antes.png", &pngs_v03_raw[0]),
        ("capturas/02-despues.png", &pngs_v03_raw[1]),
    ];
    let v03 = catalog
        .register_validated_session_package(project_b, &root_v03)
        .expect_err("no existe aún el bundle v0.3");
    assert_eq!(v03, CatalogError::InvalidPackageRoot);
    write_v03_bundle(&root_v03, &session_v03, &pngs_v03);
    let registered_v03 = catalog
        .register_validated_session_package(project_b, &root_v03)
        .expect("registrar v0.3");
    assert_eq!(
        registered_v03.reference.contract_version,
        PackageContract::V0_3
    );
    assert_eq!(registered_v03.reference.screenshot_count, 2);
    assert_eq!(registered_v03.reference.event_count, Some(8));
    assert_eq!(registered_v03.reference.session_id, "TRACE-BUSCAR-03");

    let search_session = catalog
        .search_projects(&ProjectSearch {
            text: Some("buscar-02".to_owned()),
            ..ProjectSearch::default()
        })
        .expect("buscar por session_id");
    assert_eq!(search_session.total_items, 2);
    let matched_a = search_session
        .items
        .iter()
        .find(|item| item.id == project_a)
        .expect("proyecto A coincide por session_id");
    let matched_b = search_session
        .items
        .iter()
        .find(|item| item.id == project_b)
        .expect("proyecto B coincide por session_id");
    assert_eq!(matched_a.reference_count, 1);
    assert_eq!(matched_b.reference_count, 2);

    let search_other_session = catalog
        .search_projects(&ProjectSearch {
            text: Some("buscar-03".to_owned()),
            ..ProjectSearch::default()
        })
        .expect("buscar por session_id v0.3");
    assert_eq!(search_other_session.total_items, 1);
    assert_eq!(search_other_session.items[0].id, project_b);

    let references_b = catalog
        .list_references(&ReferenceSearch::for_project(project_b))
        .expect("referencias de B");
    assert_eq!(references_b.total_items, 2);
    assert_eq!(references_b.items[0].id, in_other_project.reference.id);
    assert_eq!(references_b.items[1].id, registered_v03.reference.id);

    let filtered = catalog
        .list_references(&ReferenceSearch {
            project_id: project_b,
            text: Some("buscar-03".to_owned()),
            state: ReferenceStateFilter::Verified,
            page: 1,
            page_size: 10,
        })
        .expect("filtrar referencias");
    assert_eq!(filtered.total_items, 1);
    assert_eq!(filtered.items[0].contract_version, PackageContract::V0_3);

    let paginated = catalog
        .list_references(&ReferenceSearch {
            project_id: project_b,
            text: None,
            state: ReferenceStateFilter::All,
            page: 2,
            page_size: 1,
        })
        .expect("paginar referencias");
    assert_eq!(paginated.total_items, 2);
    assert_eq!(paginated.total_pages, 2);
    assert_eq!(paginated.items.len(), 1);
    assert_eq!(paginated.items[0].contract_version, PackageContract::V0_3);
}

#[test]
fn exported_incident_packages_register_deduplicate_and_search() {
    let temp = TempDir::new("dedup-exportados");
    let mut catalog = Catalog::open_in_memory().expect("catálogo en memoria");
    let project_id = project(&mut catalog, "Incidentes", "Windows 11", "3.0.0", "");

    let png_a = make_png(4, 3, [11, 22, 33]);
    let png_b = make_png(4, 3, [44, 55, 66]);
    let png_c = make_png(4, 3, [77, 88, 99]);
    let shas = [sha256_hex(&png_a), sha256_hex(&png_b), sha256_hex(&png_c)];
    let session = v02_session("TRACE-EXPORT-02", "export", &[&shas[0], &shas[1], &shas[2]]);
    let pngs_raw = [png_a, png_b, png_c];
    let pngs: [(&str, &[u8]); 3] = [
        ("screenshots/01-inicial.png", &pngs_raw[0]),
        ("screenshots/02-despues.png", &pngs_raw[1]),
        ("screenshots/03-no-seleccionada.png", &pngs_raw[2]),
    ];
    let session_root = temp.path().join("sesion-export");
    let session_sha = write_v02_bundle(&session_root, &session, &pngs);

    let first_package = export_v02(
        &temp,
        &session,
        &pngs,
        &["shot-inicial"],
        "Esperado sintético",
        "Observado sintético",
        &[(2, 1_000, "Nota sintética")],
    );
    let first = catalog
        .register_exported_incident_package(project_id, &first_package)
        .expect("registrar exportado");
    assert!(!first.deduplicated);
    assert_eq!(first.reference.kind, ReferenceKind::ExportedIncidentPackage);
    assert_eq!(first.reference.contract_version, PackageContract::V0_2);
    assert_eq!(first.reference.session_id, "TRACE-EXPORT-02");
    assert_eq!(first.reference.source_session_sha256, session_sha);
    assert_eq!(
        first.reference.package_sha256,
        first.reference.manifest_sha256.clone().expect("manifiesto")
    );
    assert_eq!(first.reference.screenshot_count, 1);
    assert_eq!(first.reference.event_count, None);
    assert_eq!(first.reference.captured_at, None);
    assert_eq!(first.reference.log_entry_count, 0);
    assert!(!first.reference.has_filtered_logs);

    let repeated = catalog
        .register_exported_incident_package(project_id, &first_package)
        .expect("duplicado exportado");
    assert!(repeated.deduplicated);
    assert_eq!(repeated.reference.id, first.reference.id);

    let second_package = export_v02(
        &temp,
        &session,
        &pngs,
        &["shot-despues"],
        "Esperado sintético 2",
        "Observado sintético 2",
        &[],
    );
    let second = catalog
        .register_exported_incident_package(project_id, &second_package)
        .expect("segundo exportado distinto");
    assert!(!second.deduplicated);
    assert_ne!(second.reference.id, first.reference.id);
    assert_ne!(
        second.reference.package_sha256,
        first.reference.package_sha256
    );
    assert_eq!(second.reference.source_session_sha256, session_sha);

    let v03_pngs_raw = [make_png(6, 4, [5, 6, 7]), make_png(6, 4, [8, 9, 10])];
    let v03_shas = [sha256_hex(&v03_pngs_raw[0]), sha256_hex(&v03_pngs_raw[1])];
    let session_v03 = v03_session(
        "TRACE-EXPORT-03",
        "export-uia",
        &[&v03_shas[0], &v03_shas[1]],
    );
    let v03_pngs: [(&str, &[u8]); 2] = [
        ("capturas/01-antes.png", &v03_pngs_raw[0]),
        ("capturas/02-despues.png", &v03_pngs_raw[1]),
    ];
    let v03_package = export_v03(
        &temp,
        &session_v03,
        &v03_pngs,
        &["uia-despues"],
        "Esperado UIA",
        "Observado UIA",
        &[(2, 1_000, "Nota UIA")],
    );
    let exported_v03 = catalog
        .register_exported_incident_package(project_id, &v03_package)
        .expect("registrar exportado v0.3");
    assert_eq!(
        exported_v03.reference.contract_version,
        PackageContract::V0_3
    );
    assert_eq!(exported_v03.reference.session_id, "TRACE-EXPORT-03");
    assert_eq!(exported_v03.reference.screenshot_count, 1);

    let list = catalog
        .list_references(&ReferenceSearch::for_project(project_id))
        .expect("listar exportados");
    assert_eq!(list.total_items, 3);
    assert_eq!(list.total_pages, 1);
}

#[test]
fn modified_same_path_registration_is_rejected_until_unlinked() {
    let temp = TempDir::new("ruta-duplicada");
    let mut catalog = Catalog::open_in_memory().expect("catálogo en memoria");
    let project_id = project(&mut catalog, "Rutas", "Windows 11", "1.0.0", "");
    let pngs_raw = [
        make_png(4, 3, [1, 2, 3]),
        make_png(4, 3, [4, 5, 6]),
        make_png(4, 3, [7, 8, 9]),
    ];
    let shas = [
        sha256_hex(&pngs_raw[0]),
        sha256_hex(&pngs_raw[1]),
        sha256_hex(&pngs_raw[2]),
    ];
    let session = v02_session("TRACE-RUTA-02", "ruta", &[&shas[0], &shas[1], &shas[2]]);
    let root = temp.path().join("bundle");
    let pngs: [(&str, &[u8]); 3] = [
        ("screenshots/01-inicial.png", &pngs_raw[0]),
        ("screenshots/02-despues.png", &pngs_raw[1]),
        ("screenshots/03-no-seleccionada.png", &pngs_raw[2]),
    ];
    write_v02_bundle(&root, &session, &pngs);
    let registered = catalog
        .register_validated_session_package(project_id, &root)
        .expect("registrar");

    let mut other = session.clone();
    other.title = "Sesión sintética modificada".to_owned();
    write_v02_bundle(&root, &other, &pngs);
    let error = catalog
        .register_validated_session_package(project_id, &root)
        .expect_err("misma ruta con otro contenido");
    assert_eq!(error, CatalogError::PathAlreadyLinked);

    let original = catalog
        .get_reference(registered.reference.id)
        .expect("referencia intacta");
    assert_eq!(original.package_sha256, registered.reference.package_sha256);
    assert_eq!(original.state, ReferenceState::Verified);

    let checked = catalog
        .verify_reference(registered.reference.id)
        .expect("verificar modificado");
    assert_eq!(checked.state, ReferenceState::Modified);
    assert_eq!(
        checked.state_reason.as_deref(),
        Some("package_digest_mismatch")
    );
    assert_eq!(checked.package_sha256, registered.reference.package_sha256);

    let missing_filter = catalog
        .list_references(&ReferenceSearch {
            state: ReferenceStateFilter::Missing,
            ..ReferenceSearch::for_project(project_id)
        })
        .expect("filtrar ausentes");
    assert_eq!(missing_filter.total_items, 0);
    let modified_filter = catalog
        .list_references(&ReferenceSearch {
            state: ReferenceStateFilter::Modified,
            ..ReferenceSearch::for_project(project_id)
        })
        .expect("filtrar modificados");
    assert_eq!(modified_filter.total_items, 1);
}
