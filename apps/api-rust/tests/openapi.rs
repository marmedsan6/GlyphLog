use std::{fs, path::Path, process::Command};

#[test]
fn web_contract_matches_the_standalone_command() {
    let output = Command::new(env!("CARGO_BIN_EXE_glyphlog-api-rust"))
        .env_clear()
        .arg("--openapi")
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("../web/openapi.json");
    assert!(
        fs::read(path).is_ok_and(|committed| committed == output.stdout),
        "El contrato de la web está desactualizado. Ejecuta pnpm --filter web generate-types"
    );
}

// OpenApiRouter también expone los métodos de Axum sin documentación. Las únicas
// excepciones son las redirecciones, los alias de DELETE y los ficheros estáticos.
#[test]
fn api_handlers_must_use_routes() {
    let source: String = include_str!("../src/http.rs").split_whitespace().collect();
    let registration =
        regex::Regex::new(r"\.(?:route|route_service|nest|nest_service|merge)\(").unwrap();
    let exceptions = [
        r#".route("/api/v1/devices",get(devices_redirect))"#,
        r#".route("/api/v1/entries",get(collection_redirect).post(collection_redirect),)"#,
        r#".nest_service("/uploads/covers","#,
        r#".nest("/uploads/avatars","#,
    ];
    for call in registration.find_iter(&source) {
        let route = &source[call.start()..];
        assert!(
            exceptions.iter().any(|allowed| route.starts_with(allowed)),
            "Registra el handler con .routes(routes!(...)) para incluirlo en OpenAPI"
        );
    }
}
