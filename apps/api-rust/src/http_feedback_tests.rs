//! Mensajes, buzón y tipos apagados (hito 1.2.1).

use std::io::Cursor;

use image::{ImageFormat, RgbImage};

use super::*;

const FEEDBACK: &str = "/api/v1/feedback";
const INBOX: &str = "/api/v1/inbox";
const ME: &str = "/api/v1/users/me";

fn png() -> Vec<u8> {
    let mut bytes = Cursor::new(Vec::new());
    RgbImage::from_pixel(8, 4, image::Rgb([200, 30, 30]))
        .write_to(&mut bytes, ImageFormat::Png)
        .unwrap();
    bytes.into_inner()
}

/// API con una cuenta que administra. El id se decide antes de crearla.
async fn with_admin() -> (Api, Session) {
    let db = database().await;
    let id = new_user(&db).await;
    let api = Api::with(AccountConfig {
        admin_user_id: Some(id),
        ..unlimited()
    })
    .await;
    let token = token_for(id);
    (api, Session { id, token })
}

impl Api {
    /// Sin captura.
    async fn feedback(&self, token: &str, fields: &[(&str, &str)]) -> (StatusCode, Value) {
        send(self.request(Method::POST, FEEDBACK, token).form(fields)).await
    }

    /// Los mensajes de una persona en el buzón: la base de datos se comparte entre pruebas.
    async fn inbox_of(&self, admin: &Session, user: &Session) -> Vec<Value> {
        let name: String = sqlx::query_scalar("SELECT username FROM users WHERE id = $1")
            .bind(user.id)
            .fetch_one(&self.db)
            .await
            .unwrap();
        let (status, body) = self.get(INBOX, &admin.token).await;
        assert_eq!(status, StatusCode::OK, "{body}");
        let items = body["items"].as_array().unwrap();
        let own = items.iter().filter(|item| item["username"] == *name);
        own.cloned().collect()
    }

    async fn named(&self) -> Session {
        let user = self.session().await;
        sqlx::query(
            "UPDATE users SET username = left(replace(id::text, '-', ''), 20) WHERE id = $1",
        )
        .bind(user.id)
        .execute(&self.db)
        .await
        .unwrap();
        user
    }
}

#[tokio::test]
#[ignore = "Requiere GLYPHLOG_TEST_DATABASE_URL con el esquema migrado"]
async fn un_fallo_con_captura_llega_al_buzon_y_solo_lo_ve_quien_administra() {
    let (api, admin) = with_admin().await;
    let user = api.named().await;
    let fields = [
        ("kind", "bug"),
        ("message", "El botón no responde"),
        ("contact_allowed", "true"),
        ("page", "/collection"),
        ("app_version", "2027-01-01"),
    ];
    let (status, body) = api
        .upload(FEEDBACK, &user.token, &fields, "screenshot", &png())
        .await;
    assert_eq!(status, StatusCode::NO_CONTENT, "{body}");

    let items = api.inbox_of(&admin, &user).await;
    assert_eq!(items.len(), 1);
    let item = &items[0];
    assert_eq!(item["kind"], "bug");
    assert_eq!(item["message"], "El botón no responde");
    assert_eq!(item["email"], format!("{}@example.com", user.id));
    assert_eq!(item["page"], "/collection");
    assert_eq!(item["app_version"], "2027-01-01");
    assert_eq!(item["has_screenshot"], true);
    let id = item["id"].as_str().unwrap();

    let shot = format!("{INBOX}/{id}/screenshot");
    let response = api
        .request(Method::GET, &shot, &admin.token)
        .send()
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::OK);
    assert_eq!(response.headers()["content-type"], "image/webp");
    assert_eq!(response.headers()["cache-control"], "private, no-store");
    assert_eq!(response.headers()["x-content-type-options"], "nosniff");
    // Se guarda recodificada, no el archivo que llegó.
    assert_eq!(&response.bytes().await.unwrap()[8..12], b"WEBP");

    // Ni siquiera quien lo envió: el buzón y la captura son de quien administra.
    let done = format!("{INBOX}/{id}/done");
    for token in [&user.token, &api.session().await.token] {
        for (method, path) in [
            (Method::GET, INBOX),
            (Method::GET, shot.as_str()),
            (Method::POST, done.as_str()),
        ] {
            let (status, body) = api.probe(&method, path, token).await;
            assert_eq!(status, StatusCode::FORBIDDEN, "{method} {path} {body}");
            assert!(body.get("items").is_none());
        }
    }
    assert_eq!(
        api.probe(&Method::GET, &shot, "").await.0,
        StatusCode::UNAUTHORIZED
    );

    // «Hecho» lo saca del buzón sin borrarlo, y repetirlo no falla.
    for _ in 0..2 {
        let (status, _) = api.post(&done, &admin.token, json!({})).await;
        assert_eq!(status, StatusCode::NO_CONTENT);
    }
    assert!(api.inbox_of(&admin, &user).await.is_empty());
    let unknown = format!("{INBOX}/{SOME_ID}/done");
    let (status, _) = api.post(&unknown, &admin.token, json!({})).await;
    assert_eq!(status, StatusCode::NOT_FOUND);

    let profile = api.get(ME, &admin.token).await.1;
    assert_eq!(profile["is_admin"], true);
    assert_eq!(api.get(ME, &user.token).await.1["is_admin"], false);
}

#[tokio::test]
#[ignore = "Requiere GLYPHLOG_TEST_DATABASE_URL con el esquema migrado"]
async fn sin_cuenta_configurada_nadie_ve_el_buzon() {
    let api = Api::start().await;
    let user = api.session().await;
    assert_eq!(api.get(INBOX, &user.token).await.0, StatusCode::FORBIDDEN);
    assert_eq!(api.get(ME, &user.token).await.1["is_admin"], false);
}

#[tokio::test]
#[ignore = "Requiere GLYPHLOG_TEST_DATABASE_URL con el esquema migrado"]
async fn el_correo_solo_sale_con_permiso_y_lo_que_no_vale_se_rechaza() {
    let (api, admin) = with_admin().await;
    let user = api.named().await;
    let (status, _) = api
        .feedback(
            &user.token,
            &[
                ("kind", "missing"),
                ("message", "Letterboxd"),
                ("page", "/"),
            ],
        )
        .await;
    assert_eq!(status, StatusCode::NO_CONTENT);
    let items = api.inbox_of(&admin, &user).await;
    assert!(items[0]["email"].is_null());
    assert!(items[0]["page"].is_null() && items[0]["user_agent"].is_null());
    assert_eq!(items[0]["has_screenshot"], false);
    let shot = format!("{INBOX}/{}/screenshot", items[0]["id"].as_str().unwrap());
    let (status, _) = api.get(&shot, &admin.token).await;
    assert_eq!(status, StatusCode::NOT_FOUND);

    let bug = [("kind", "bug"), ("message", "Falla")];
    let svg = b"<svg xmlns='http://www.w3.org/2000/svg' onload='alert(1)'/>".to_vec();
    let mut huge = png();
    huge.resize(5 * 1024 * 1024 + 1, 0);
    for content in [svg, b"\x89PNG\r\n\x1a\n<script>".to_vec(), huge] {
        let (status, body) = api
            .upload(FEEDBACK, &user.token, &bug, "screenshot", &content)
            .await;
        assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "{body}");
    }
    let other = [("kind", "other"), ("message", "Hola")];
    let (status, _) = api
        .upload(FEEDBACK, &user.token, &other, "screenshot", &png())
        .await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
    assert_eq!(api.inbox_of(&admin, &user).await.len(), 1);
}

#[tokio::test]
#[ignore = "Requiere GLYPHLOG_TEST_DATABASE_URL con el esquema migrado"]
async fn cada_persona_tiene_un_limite_de_envios_aunque_lleguen_a_la_vez() {
    let api = Api::start().await;
    let user = api.session().await;
    let fields = [("kind", "other"), ("message", "Hola")];
    let sends = (0..14).map(|_| api.feedback(&user.token, &fields));
    let results = futures_util::future::join_all(sends).await;
    let accepted = results
        .iter()
        .filter(|(status, _)| *status == StatusCode::NO_CONTENT)
        .count();
    assert_eq!(accepted, 10);
    let (status, body) = api.feedback(&user.token, &fields).await;
    assert_eq!(status, StatusCode::TOO_MANY_REQUESTS);
    assert!(body["detail"].as_str().unwrap().contains("10 mensajes"));
    // El límite es de cada cual.
    let other = api.session().await;
    let (status, _) = api.feedback(&other.token, &fields).await;
    assert_eq!(status, StatusCode::NO_CONTENT);
}

#[tokio::test]
#[ignore = "Requiere GLYPHLOG_TEST_DATABASE_URL con el esquema migrado"]
async fn los_tipos_apagados_se_guardan_y_siempre_queda_uno() {
    let api = Api::start().await;
    let user = api.session().await;
    assert_eq!(api.get(ME, &user.token).await.1["hidden_types"], json!([]));
    let hide = async |types: Value| {
        api.patch(ME, &user.token, json!({"hidden_types": types}))
            .await
    };
    let (status, profile) = hide(json!(["anime", "movie", "anime"])).await;
    assert_eq!(status, StatusCode::OK, "{profile}");
    assert_eq!(profile["hidden_types"], json!(["anime", "movie"]));
    for bad in [
        json!(["anime", "manga", "game", "series", "movie"]),
        json!(["novela"]),
        json!("anime"),
        json!([1]),
    ] {
        let (status, body) = hide(bad).await;
        assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "{body}");
    }
    // Cambiar otra cosa del perfil no los toca.
    let (_, profile) = api.patch(ME, &user.token, json!({"bio": "Hola"})).await;
    assert_eq!(profile["hidden_types"], json!(["anime", "movie"]));
    let (_, profile) = hide(json!([])).await;
    assert_eq!(profile["hidden_types"], json!([]));
    assert_eq!(profile["bio"], "Hola");
}

#[tokio::test]
#[ignore = "Requiere GLYPHLOG_TEST_DATABASE_URL con el esquema migrado"]
async fn los_mensajes_y_los_tipos_van_en_la_descarga_y_se_borran_con_la_cuenta() {
    let api = Api::start().await;
    let user = api.session().await;
    api.patch(ME, &user.token, json!({"hidden_types": ["game"]}))
        .await;
    let fields = [("kind", "bug"), ("message", "Falla"), ("page", "/chat")];
    let (status, _) = api
        .upload(FEEDBACK, &user.token, &fields, "screenshot", &png())
        .await;
    assert_eq!(status, StatusCode::NO_CONTENT);
    let (_, data) = api.get("/api/v1/users/me/export", &user.token).await;
    assert_eq!(data["account"]["hidden_types"], json!(["game"]));
    assert_eq!(data["feedback"][0]["message"], "Falla");
    assert_eq!(data["feedback"][0]["page"], "/chat");
    let image = data["feedback"][0]["screenshot"].as_str().unwrap();
    let image = image.strip_prefix("data:image/webp;base64,").unwrap();
    assert_eq!(&STANDARD.decode(image).unwrap()[8..12], b"WEBP");

    let (status, body) = send(
        api.request(Method::DELETE, ME, &user.token)
            .json(&json!({"confirmation": "BORRAR"})),
    )
    .await;
    assert_eq!(status, StatusCode::NO_CONTENT, "{body}");
    let left: i64 = sqlx::query_scalar("SELECT count(*) FROM feedback WHERE user_id = $1")
        .bind(user.id)
        .fetch_one(&api.db)
        .await
        .unwrap();
    assert_eq!(left, 0);
}
