//! Sesión web con cookie de refresco: rotación, reutilización, cierre y origen.
//!
//! Cubre RF-5 y EC-1, EC-2 de SPEC-app-movil.md.

use axum::http::HeaderValue;
use reqwest::{Response, StatusCode};
use serde_json::{Value, json};

use super::Api;

const PASSWORD: &str = "TestPass123!";

/// Devuelve la cabecera `Cookie` completa (`nombre=valor`) de un `Set-Cookie`.
fn refresh_cookie(response: &Response) -> String {
    let header = response
        .headers()
        .get_all(axum::http::header::SET_COOKIE)
        .iter()
        .filter_map(|value| value.to_str().ok())
        .find(|value| value.starts_with("glyphlog_refresh="))
        .expect("la respuesta debería traer la cookie de refresco");
    header.split(';').next().unwrap().to_owned()
}

fn set_cookie(response: &Response) -> String {
    response
        .headers()
        .get_all(axum::http::header::SET_COOKIE)
        .iter()
        .filter_map(|value| value.to_str().ok())
        .find(|value| value.starts_with("glyphlog_refresh="))
        .expect("la respuesta debería traer la cookie de refresco")
        .to_owned()
}

async fn register(api: &Api, email: &str) -> (String, String) {
    let response = api
        .client
        .post(format!("{}/api/v1/auth/register", api.url))
        .json(&json!({ "email": email, "password": PASSWORD }))
        .send()
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::CREATED);
    let cookie = refresh_cookie(&response);
    let body: Value = response.json().await.unwrap();
    let access = body["access_token"].as_str().unwrap().to_owned();
    (cookie, access)
}

async fn refresh(api: &Api, cookie: &str) -> Response {
    api.client
        .post(format!("{}/api/v1/auth/refresh", api.url))
        .header(axum::http::header::COOKIE, cookie)
        .send()
        .await
        .unwrap()
}

async fn refresh_from(api: &Api, cookie: &str, origin: &str) -> Response {
    api.client
        .post(format!("{}/api/v1/auth/refresh", api.url))
        .header(axum::http::header::COOKIE, cookie)
        .header(axum::http::header::ORIGIN, origin)
        .send()
        .await
        .unwrap()
}

async fn logout(api: &Api, cookie: &str) -> Response {
    api.client
        .post(format!("{}/api/v1/auth/logout", api.url))
        .header(axum::http::header::COOKIE, cookie)
        .send()
        .await
        .unwrap()
}

#[tokio::test]
async fn el_registro_deja_una_cookie_que_el_javascript_no_puede_leer() {
    // En desarrollo se sirve por http, así que la cookie no puede llevar Secure.
    let api = Api::with(super::AccountConfig {
        refresh_cookie_secure: false,
        ..super::unlimited()
    })
    .await;
    let response = api
        .client
        .post(format!("{}/api/v1/auth/register", api.url))
        .json(&json!({ "email": format!("{}@example.com", uuid::Uuid::new_v4()), "password": PASSWORD }))
        .send()
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::CREATED);

    let cookie = set_cookie(&response);
    assert!(
        cookie.contains("HttpOnly"),
        "la cookie debe ser HttpOnly: {cookie}"
    );
    assert!(
        cookie.contains("SameSite=Lax"),
        "la cookie debe ser SameSite=Lax: {cookie}"
    );
    assert!(
        cookie.contains("Path=/api/v1/auth"),
        "la cookie debe ir solo a auth: {cookie}"
    );
    // 90 días en segundos.
    assert!(
        cookie.contains("Max-Age=7776000"),
        "la sesión debe durar 90 días: {cookie}"
    );
    assert!(
        !cookie.contains("Secure"),
        "sobre http no debe llevar Secure: {cookie}"
    );
}

#[tokio::test]
async fn en_produccion_la_cookie_viaja_con_secure() {
    // El valor por defecto es el de producción: solo sale por TLS.
    let api = Api::start().await;
    let response = api
        .client
        .post(format!("{}/api/v1/auth/register", api.url))
        .json(&json!({ "email": format!("{}@example.com", uuid::Uuid::new_v4()), "password": PASSWORD }))
        .send()
        .await
        .unwrap();

    let cookie = set_cookie(&response);
    assert!(
        cookie.contains("Secure"),
        "por defecto debe llevar Secure: {cookie}"
    );
}

#[tokio::test]
async fn renovar_devuelve_otro_token_y_otra_cookie() {
    let api = Api::start().await;
    let (cookie, _) = register(&api, &format!("{}@example.com", uuid::Uuid::new_v4())).await;

    let response = refresh(&api, &cookie).await;
    assert_eq!(response.status(), StatusCode::OK);

    let renewed = refresh_cookie(&response);
    assert_ne!(
        renewed, cookie,
        "el token de refresco debe cambiar en cada uso"
    );
    assert_eq!(
        response
            .headers()
            .get(axum::http::header::CACHE_CONTROL)
            .and_then(|value| value.to_str().ok()),
        Some("no-store"),
        "una respuesta con token no se cachea"
    );

    let body: Value = response.json().await.unwrap();
    let access = body["access_token"].as_str().unwrap();
    // El token de acceso sirve de verdad contra una ruta protegida.
    let (status, _) = api.get("/api/v1/users/me", access).await;
    assert_eq!(status, StatusCode::OK);
}

#[tokio::test]
async fn un_token_caducado_no_tumba_la_sesion_buena_de_su_familia() {
    use sha2::{Digest, Sha256};

    let api = Api::start().await;
    let (cookie, _) = register(&api, &format!("{}@example.com", uuid::Uuid::new_v4())).await;
    let renewed = refresh(&api, &cookie).await;
    assert_eq!(renewed.status(), StatusCode::OK);

    // El token que se presentó queda atrás, rotado, y se le pone la caducidad en
    // el pasado: es lo que le pasa a la pestaña que lleva días congelada.
    let presented = cookie.trim_start_matches("glyphlog_refresh=");
    let hash = Sha256::digest(presented.as_bytes()).to_vec();
    sqlx::query(
        "UPDATE auth_sessions SET expires_at = now() - interval '1 day' WHERE token_hash = $1",
    )
    .bind(&hash)
    .execute(&api.db)
    .await
    .unwrap();

    // Caducar no es robar: dice que no, pero no cierra la sesión de nadie.
    assert_eq!(
        refresh(&api, &cookie).await.status(),
        StatusCode::UNAUTHORIZED
    );
    assert_eq!(
        refresh(&api, &refresh_cookie(&renewed)).await.status(),
        StatusCode::OK,
        "la sesión buena de la familia debe seguir viva"
    );
}

#[tokio::test]
async fn sin_cookie_no_hay_nada_que_renovar() {
    let api = Api::start().await;
    let response = api
        .client
        .post(format!("{}/api/v1/auth/refresh", api.url))
        .send()
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::UNAUTHORIZED);

    // Una cookie enorme no puede ser nuestra: se descarta antes de hashearla.
    let absurd = format!("glyphlog_refresh=rt_{}", "a".repeat(4096));
    assert_eq!(
        refresh(&api, &absurd).await.status(),
        StatusCode::UNAUTHORIZED
    );
}

#[tokio::test]
async fn reutilizar_un_token_viejo_cierra_la_sesion_entera() {
    // Sin gracia: el segundo uso del mismo token es un robo declarado (EC-1).
    let api = Api::with(super::AccountConfig {
        refresh_reuse_grace_seconds: 0,
        ..super::unlimited()
    })
    .await;
    let (cookie, _) = register(&api, &format!("{}@example.com", uuid::Uuid::new_v4())).await;

    let first = refresh(&api, &cookie).await;
    assert_eq!(first.status(), StatusCode::OK);
    let renewed = refresh_cookie(&first);

    // El token viejo ya no vale.
    let replay = refresh(&api, &cookie).await;
    assert_eq!(replay.status(), StatusCode::UNAUTHORIZED);

    // Y el que sí era válido también se ha cerrado: la familia entera cae.
    let after = refresh(&api, &renewed).await;
    assert_eq!(after.status(), StatusCode::UNAUTHORIZED);
}

#[tokio::test]
async fn dos_pestanas_que_renovan_a_la_vez_no_echan_a_nadie() {
    // Con la gracia por defecto, dos pestañas no son un ataque (EC-2).
    let api = Api::start().await;
    let (cookie, _) = register(&api, &format!("{}@example.com", uuid::Uuid::new_v4())).await;

    let one = refresh(&api, &cookie).await;
    let two = refresh(&api, &cookie).await;
    assert_eq!(one.status(), StatusCode::OK);
    assert_eq!(two.status(), StatusCode::OK);

    // Las dos cookies nuevas siguen sirviendo.
    for response in [one, two] {
        let renewed = refresh_cookie(&response);
        assert_eq!(refresh(&api, &renewed).await.status(), StatusCode::OK);
    }
}

#[tokio::test]
async fn dos_renovaciones_a_la_vez_con_el_mismo_token_tampoco_rompen() {
    // La de verdad: las dos peticiones salen a la vez. Solo una puede marcar la
    // rotación; la otra entra por la ventana de gracia. Si las dos se quedaran
    // con el relevo, la familia tendría dos cadenas vivas.
    let api = Api::start().await;
    let (cookie, _) = register(&api, &format!("{}@example.com", uuid::Uuid::new_v4())).await;

    let (one, two) = tokio::join!(refresh(&api, &cookie), refresh(&api, &cookie));
    assert_eq!(one.status(), StatusCode::OK);
    assert_eq!(two.status(), StatusCode::OK);

    for response in [one, two] {
        let renewed = refresh_cookie(&response);
        assert_eq!(refresh(&api, &renewed).await.status(), StatusCode::OK);
    }
}

#[tokio::test]
async fn cerrar_sesion_borra_la_cookie_y_deja_de_renovar() {
    let api = Api::start().await;
    let (cookie, _) = register(&api, &format!("{}@example.com", uuid::Uuid::new_v4())).await;

    let response = logout(&api, &cookie).await;
    assert_eq!(response.status(), StatusCode::NO_CONTENT);
    let cleared = set_cookie(&response);
    assert!(
        cleared.contains("Max-Age=0"),
        "la cookie debe quedar borrada: {cleared}"
    );

    assert_eq!(
        refresh(&api, &cookie).await.status(),
        StatusCode::UNAUTHORIZED,
        "una sesión cerrada no puede renovarse"
    );

    // Repetir el cierre no da error.
    assert_eq!(logout(&api, &cookie).await.status(), StatusCode::NO_CONTENT);
}

#[tokio::test]
async fn un_origen_ajeno_no_puede_renovar_ni_cerrar() {
    // El router de pruebas no declara orígenes permitidos, así que cualquiera
    // que mande `Origin` se queda fuera: es la segunda cerradura contra CSRF.
    let api = Api::start().await;
    let (cookie, _) = register(&api, &format!("{}@example.com", uuid::Uuid::new_v4())).await;

    let response = refresh_from(&api, &cookie, "https://mal.example").await;
    assert_eq!(response.status(), StatusCode::FORBIDDEN);

    let response = api
        .client
        .post(format!("{}/api/v1/auth/logout", api.url))
        .header(axum::http::header::COOKIE, cookie.as_str())
        .header(axum::http::header::ORIGIN, "https://mal.example")
        .send()
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::FORBIDDEN);
}

#[tokio::test]
async fn un_origen_permitido_si_puede_renovar() {
    let api = Api::with_origins(
        super::unlimited(),
        vec![HeaderValue::from_static("https://glyphlog.qzz.io")],
    )
    .await;
    let (cookie, _) = register(&api, &format!("{}@example.com", uuid::Uuid::new_v4())).await;

    let response = refresh_from(&api, &cookie, "https://glyphlog.qzz.io").await;
    assert_eq!(response.status(), StatusCode::OK);
}

#[tokio::test]
async fn el_token_de_la_cookie_no_sirve_como_bearer() {
    // Lo que viaja en la cookie no es un JWT: no puede usarse para autenticar.
    let api = Api::start().await;
    let (cookie, _) = register(&api, &format!("{}@example.com", uuid::Uuid::new_v4())).await;
    let token = cookie.trim_start_matches("glyphlog_refresh=").to_owned();

    let (status, _) = api.get("/api/v1/users/me", &token).await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);
}

#[tokio::test]
async fn el_logout_acepta_la_peticion_sin_cookie() {
    let api = Api::start().await;
    let response = api
        .client
        .post(format!("{}/api/v1/auth/logout", api.url))
        .send()
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::NO_CONTENT);
}
