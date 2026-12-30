//! Sesiones abiertas, código de recuperación, cambio de contraseña, descarga y borrado.
//!
//! Cubre SPEC-recuperacion-cuenta.md y los RF-6, RF-7 y RF-9 de SPEC-app-movil.md.

use std::{fs, io::Cursor};

use axum::http::header::{COOKIE, SET_COOKIE, USER_AGENT};
use image::{ImageFormat, RgbImage};

use super::*;

const PASSWORD: &str = "contraseña-de-antes";
const NEW_PASSWORD: &str = "contraseña-de-ahora";
const ME: &str = "/api/v1/users/me";
const SESSIONS: &str = "/api/v1/auth/sessions";
const RECOVER: &str = "/api/v1/auth/recover";

/// Una sesión abierta de verdad: token de acceso y cookie de refresco.
struct Browser {
    token: String,
    cookie: String,
    code: Option<String>,
}

impl Api {
    async fn enter(&self, path: &str, email: &str, password: &str, agent: &str) -> Browser {
        let response = self
            .request(Method::POST, path, "")
            .header(USER_AGENT, agent)
            .json(&json!({"email": email, "password": password}))
            .send()
            .await
            .unwrap();
        assert!(response.status().is_success(), "{}", response.status());
        let cookie = response.headers()[SET_COOKIE].to_str().unwrap();
        let cookie = cookie.split(';').next().unwrap().to_owned();
        let body: Value = response.json().await.unwrap();
        Browser {
            token: body["access_token"].as_str().unwrap().to_owned(),
            cookie,
            code: body["recovery_code"].as_str().map(str::to_owned),
        }
    }

    async fn sign_up(&self) -> (String, Browser) {
        let email = format!("{}@example.com", Uuid::new_v4());
        let browser = self
            .enter("/api/v1/auth/register", &email, PASSWORD, "Movil")
            .await;
        (email, browser)
    }

    async fn sign_in(&self, email: &str, password: &str) -> Browser {
        self.enter("/api/v1/auth/login", email, password, "Portatil")
            .await
    }

    async fn login_status(&self, email: &str, password: &str) -> StatusCode {
        let body = json!({"email": email, "password": password});
        self.post("/api/v1/auth/login", "", body).await.0
    }

    /// (¿sirve el token de acceso?, ¿se puede renovar la sesión?)
    async fn alive(&self, browser: &Browser) -> (bool, bool) {
        let access = self.get(ME, &browser.token).await.0;
        let refresh = self
            .request(Method::POST, "/api/v1/auth/refresh", "")
            .header(COOKIE, &browser.cookie)
            .send()
            .await
            .unwrap()
            .status();
        (access == StatusCode::OK, refresh == StatusCode::OK)
    }

    async fn recover(&self, email: &str, code: &str, password: &str) -> (StatusCode, Value) {
        let body = json!({"email": email, "recovery_code": code, "new_password": password});
        self.post(RECOVER, "", body).await
    }
}

fn wrong_code() -> (StatusCode, Value) {
    (
        StatusCode::BAD_REQUEST,
        json!({"detail": "El correo o el código no son correctos"}),
    )
}

#[tokio::test]
#[ignore = "Requiere GLYPHLOG_TEST_DATABASE_URL con el esquema migrado"]
async fn se_ven_las_sesiones_abiertas_y_cerrar_una_corta_el_acceso_al_momento() {
    let api = Api::start().await;
    let (email, phone) = api.sign_up().await;
    let laptop = api.sign_in(&email, PASSWORD).await;
    // Renovar no crea otra sesión en la lista.
    assert_eq!(api.alive(&laptop).await, (true, true));

    let (status, body) = api.get(SESSIONS, &phone.token).await;
    assert_eq!(status, StatusCode::OK, "{body}");
    let sessions = body["sessions"].as_array().unwrap();
    assert_eq!(sessions.len(), 2, "{body}");
    let find = |current: bool| sessions.iter().find(|s| s["current"] == current).unwrap();
    assert_eq!(find(true)["user_agent"], "Movil");
    let other = format!("{SESSIONS}/{}", find(false)["id"].as_str().unwrap());

    // Otra persona no puede cerrarla ni saber que existe.
    let (_, stranger) = api.sign_up().await;
    assert_eq!(
        api.delete(&other, &stranger.token).await.0,
        StatusCode::NOT_FOUND
    );
    assert_eq!(api.get(ME, &laptop.token).await.0, StatusCode::OK);

    assert_eq!(
        api.delete(&other, &phone.token).await.0,
        StatusCode::NO_CONTENT
    );
    assert_eq!(api.alive(&laptop).await, (false, false));
    assert_eq!(api.alive(&phone).await, (true, true));
    assert_eq!(
        api.delete(&other, &phone.token).await.0,
        StatusCode::NOT_FOUND
    );
    let (_, body) = api.get(SESSIONS, &phone.token).await;
    assert_eq!(body["sessions"].as_array().unwrap().len(), 1);
}

#[tokio::test]
#[ignore = "Requiere GLYPHLOG_TEST_DATABASE_URL con el esquema migrado"]
async fn cerrar_sesion_invalida_tambien_el_token_de_acceso() {
    let api = Api::start().await;
    let (_, browser) = api.sign_up().await;
    api.request(Method::POST, "/api/v1/auth/logout", "")
        .header(COOKIE, &browser.cookie)
        .send()
        .await
        .unwrap();
    assert_eq!(api.alive(&browser).await, (false, false));
}

#[tokio::test]
#[ignore = "Requiere GLYPHLOG_TEST_DATABASE_URL con el esquema migrado"]
async fn el_codigo_recupera_la_cuenta_una_sola_vez_y_echa_a_los_demas() {
    let api = Api::start().await;
    let (email, browser) = api.sign_up().await;
    let code = browser.code.clone().unwrap();
    let (_, device) = api
        .companion(&Session {
            id: Uuid::nil(),
            token: browser.token.clone(),
        })
        .await;
    assert_eq!(
        api.get(ME, &browser.token).await.1["has_recovery_code"],
        true
    );

    // Una contraseña que no vale no gasta el código.
    let (status, _) = api.recover(&email, &code, "corta").await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);

    let typed = code.to_lowercase().replace('-', " ");
    let (status, body) = api
        .recover(&email.to_uppercase(), &typed, NEW_PASSWORD)
        .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    let next = body["recovery_code"].as_str().unwrap();
    assert_ne!(next, code);

    assert_eq!(api.alive(&browser).await, (false, false));
    assert_eq!(
        api.get("/api/v1/entries/", &device).await.0,
        StatusCode::UNAUTHORIZED
    );
    assert_eq!(
        api.login_status(&email, PASSWORD).await,
        StatusCode::UNAUTHORIZED
    );
    assert_eq!(api.login_status(&email, NEW_PASSWORD).await, StatusCode::OK);

    // El usado, uno inventado y un correo sin cuenta reciben la misma respuesta.
    assert_eq!(api.recover(&email, &code, PASSWORD).await, wrong_code());
    let invented = "0".repeat(28);
    assert_eq!(api.recover(&email, &invented, PASSWORD).await, wrong_code());
    assert_eq!(api.recover(&email, "nada", PASSWORD).await, wrong_code());
    assert_eq!(
        api.recover("nadie@example.com", next, PASSWORD).await,
        wrong_code()
    );
    assert_eq!(
        api.recover("sin-arroba", next, PASSWORD).await,
        wrong_code()
    );
    assert_eq!(api.recover(&email, next, PASSWORD).await.0, StatusCode::OK);
}

#[tokio::test]
#[ignore = "Requiere GLYPHLOG_TEST_DATABASE_URL con el esquema migrado"]
async fn dos_peticiones_a_la_vez_con_el_mismo_codigo_no_lo_gastan_dos_veces() {
    let api = Api::start().await;
    let (email, browser) = api.sign_up().await;
    let code = browser.code.unwrap();
    let (one, two) = tokio::join!(
        api.recover(&email, &code, "primera-contraseña"),
        api.recover(&email, &code, "segunda-contraseña"),
    );
    let mut statuses = [one.0, two.0];
    statuses.sort();
    assert_eq!(statuses, [StatusCode::OK, StatusCode::BAD_REQUEST]);
}

/// Entrar o renovar justo mientras se recupera la cuenta no deja una sesión viva: ni con
/// la contraseña vieja ni con la cookie de antes.
#[tokio::test]
#[ignore = "Requiere GLYPHLOG_TEST_DATABASE_URL con el esquema migrado"]
async fn recuperar_la_cuenta_no_deja_colarse_a_nadie_a_la_vez() {
    let api = Api::start().await;
    for _ in 0..5 {
        let (email, browser) = api.sign_up().await;
        let code = browser.code.clone().unwrap();
        let old = json!({"email": email, "password": PASSWORD});
        let renew = async {
            for _ in 0..40 {
                api.alive(&browser).await;
            }
        };
        let login = async {
            for _ in 0..3 {
                api.post("/api/v1/auth/login", "", old.clone()).await;
            }
        };
        let (recovered, (), ()) =
            tokio::join!(api.recover(&email, &code, NEW_PASSWORD), renew, login);
        assert_eq!(recovered.0, StatusCode::OK, "{}", recovered.1);
        let open: i64 = sqlx::query_scalar(
            "SELECT count(*) FROM auth_sessions s JOIN users u ON u.id = s.user_id
             WHERE u.email = $1 AND s.revoked_at IS NULL",
        )
        .bind(&email)
        .fetch_one(&api.db)
        .await
        .unwrap();
        assert_eq!(open, 0);
    }
}

#[tokio::test]
#[ignore = "Requiere GLYPHLOG_TEST_DATABASE_URL con el esquema migrado"]
async fn cambiar_la_contrasena_conserva_solo_esta_sesion_y_anula_el_codigo() {
    let api = Api::start().await;
    let path = "/api/v1/users/me/password";
    let (email, here) = api.sign_up().await;
    let there = api.sign_in(&email, PASSWORD).await;
    let change = |current: &str, new: &str| {
        let body = json!({"current_password": current, "new_password": new});
        api.put(path, &here.token, body)
    };

    let (status, body) = change("no-es-esta", NEW_PASSWORD).await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    assert_eq!(body["detail"], "La contraseña actual no es correcta");
    assert_eq!(
        change(PASSWORD, "corta").await.0,
        StatusCode::UNPROCESSABLE_ENTITY
    );
    assert_eq!(api.get(ME, &there.token).await.0, StatusCode::OK);

    let (status, body) = change(PASSWORD, NEW_PASSWORD).await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(api.alive(&here).await, (true, true));
    assert_eq!(api.alive(&there).await, (false, false));
    assert_eq!(
        api.login_status(&email, PASSWORD).await,
        StatusCode::UNAUTHORIZED
    );
    assert_eq!(api.login_status(&email, NEW_PASSWORD).await, StatusCode::OK);

    // El código de antes ya no vale; el que se acaba de entregar, sí.
    let old = here.code.as_deref().unwrap();
    assert_eq!(api.recover(&email, old, PASSWORD).await, wrong_code());
    let new = body["recovery_code"].as_str().unwrap();
    assert_eq!(api.recover(&email, new, PASSWORD).await.0, StatusCode::OK);
}

#[tokio::test]
#[ignore = "Requiere GLYPHLOG_TEST_DATABASE_URL con el esquema migrado"]
async fn generar_otro_codigo_pide_la_contrasena_y_anula_el_anterior() {
    let api = Api::start().await;
    let path = "/api/v1/users/me/recovery-code";
    let (email, browser) = api.sign_up().await;
    let old = browser.code.unwrap();
    let ask =
        |password: &str| api.post(path, &browser.token, json!({"current_password": password}));

    assert_eq!(ask("no-es-esta").await.0, StatusCode::BAD_REQUEST);
    let (status, body) = ask(PASSWORD).await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(api.recover(&email, &old, NEW_PASSWORD).await, wrong_code());
    let new = body["recovery_code"].as_str().unwrap();
    assert_eq!(
        api.recover(&email, new, NEW_PASSWORD).await.0,
        StatusCode::OK
    );
}

#[tokio::test]
#[ignore = "Requiere GLYPHLOG_TEST_DATABASE_URL con el esquema migrado"]
async fn una_cuenta_de_google_no_tiene_contrasena_ni_codigo() {
    let api = google_api().await;
    let name = Uuid::new_v4().simple().to_string();
    let email = format!("{name}@example.com");
    let (_, created) = api
        .post("/api/v1/auth/google", "", google_token(&email, &name, true))
        .await;
    assert!(created.get("recovery_code").is_none(), "{created}");
    let token = created["access_token"].as_str().unwrap();
    let (_, profile) = api.get(ME, token).await;
    assert_eq!(profile["has_password"], false);
    assert_eq!(profile["has_recovery_code"], false);

    let body = json!({"current_password": "", "new_password": NEW_PASSWORD});
    let (status, _) = api
        .put("/api/v1/users/me/password", token, body.clone())
        .await;
    assert_eq!(status, StatusCode::CONFLICT);
    let (status, _) = api
        .post("/api/v1/users/me/recovery-code", token, body)
        .await;
    assert_eq!(status, StatusCode::CONFLICT);
    assert_eq!(
        api.recover(&email, &"0".repeat(28), NEW_PASSWORD).await,
        wrong_code()
    );
}

#[tokio::test]
#[ignore = "Requiere GLYPHLOG_TEST_DATABASE_URL con el esquema migrado"]
async fn recuperar_tiene_el_mismo_limite_de_intentos_que_entrar() {
    let api = Api::with(AccountConfig {
        rate_limit_login: "2/minute".into(),
        ..unlimited()
    })
    .await;
    for expected in [
        StatusCode::BAD_REQUEST,
        StatusCode::BAD_REQUEST,
        StatusCode::TOO_MANY_REQUESTS,
    ] {
        let (status, _) = api.recover("a@example.com", "x", NEW_PASSWORD).await;
        assert_eq!(status, expected);
    }
}

fn png() -> Vec<u8> {
    let mut bytes = Cursor::new(Vec::new());
    RgbImage::from_pixel(4, 4, image::Rgb([90; 3]))
        .write_to(&mut bytes, ImageFormat::Png)
        .unwrap();
    bytes.into_inner()
}

#[tokio::test]
#[ignore = "Requiere GLYPHLOG_TEST_DATABASE_URL con el esquema migrado"]
async fn la_descarga_lleva_los_datos_propios_y_ningun_secreto() {
    let api = Api::start().await;
    let (email, browser) = api.sign_up().await;
    let (_, stranger) = api.sign_up().await;
    api.game(&stranger.token, "Ajeno").await;
    let id = api.game(&browser.token, "Hades").await;
    let progress = json!({"new_value": 2.5, "note": "Primera huida"});
    let (status, _) = api
        .post(
            &format!("/api/v1/entries/{id}/progress"),
            &browser.token,
            progress,
        )
        .await;
    assert_eq!(status, StatusCode::OK);
    sqlx::query(
        "WITH c AS (INSERT INTO conversations (id, user_id, title)
                    SELECT gen_random_uuid(), id, 'Charla' FROM users WHERE email = $1 RETURNING id)
         INSERT INTO chat_messages (id, conversation_id, role, content)
         SELECT gen_random_uuid(), id, 'user', 'Hola' FROM c",
    )
    .bind(&email)
    .execute(&api.db)
    .await
    .unwrap();

    let response = api
        .request(Method::GET, "/api/v1/users/me/export", &browser.token)
        .send()
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::OK);
    assert_eq!(response.headers()["cache-control"], "no-store");
    let text = response.text().await.unwrap();
    let data: Value = serde_json::from_str(&text).unwrap();
    assert_eq!(data["account"]["email"], email);
    assert_eq!(data["entries"].as_array().unwrap().len(), 1);
    assert_eq!(data["entries"][0]["title"], "Hades");
    assert_eq!(data["entries"][0]["history"][0]["current_value"], 2.5);
    assert_eq!(data["conversations"][0]["messages"][0]["content"], "Hola");
    assert_eq!(data["sessions"].as_array().unwrap().len(), 1);
    assert_eq!(data["devices"], json!([]));
    for secret in ["hash", "$2b$", "password"] {
        assert!(!text.contains(secret), "{secret}");
    }
}

#[tokio::test]
#[ignore = "Requiere GLYPHLOG_TEST_DATABASE_URL con el esquema migrado"]
async fn una_portada_que_ya_nadie_usa_no_se_queda_en_el_disco() {
    let api = Api::start().await;
    let (_, browser) = api.sign_up().await;
    let token = &browser.token;
    let id = api.game(token, "Hades").await;
    let entry = format!("/api/v1/entries/{id}");
    let upload = async || {
        let path = format!("{entry}/cover");
        let (status, body) = api.upload(&path, token, &[], "cover_image", &png()).await;
        assert_eq!(status, StatusCode::OK, "{body}");
        body["cover_image"].as_str().unwrap().to_owned()
    };
    let set_cover = async |cover: Value| {
        let request = api.request(Method::PUT, &entry, token);
        let (status, body) = send(request.json(&json!({"cover_image": cover}))).await;
        assert_eq!(status, StatusCode::OK, "{body}");
    };
    let exists = |url: &str| fs::exists(url.trim_start_matches('/')).unwrap();

    // Al subir otra.
    let first = upload().await;
    let second = upload().await;
    assert!(!exists(&first) && exists(&second));
    // Guardar la misma no la borra; quitarla, sí.
    set_cover(json!(second)).await;
    assert!(exists(&second));
    set_cover(Value::Null).await;
    assert!(!exists(&second));

    // Al borrar la entrada, salvo que otra persona también la use.
    let shared = upload().await;
    let (_, stranger) = api.sign_up().await;
    let fields = [
        ("title", "Prestada"),
        ("type", "game"),
        ("status", "watching"),
        ("cover_image_url", shared.as_str()),
    ];
    let (status, borrowed) = api.create(&stranger.token, &fields).await;
    assert_eq!(status, StatusCode::CREATED, "{borrowed}");
    let borrowed = format!("/api/v1/entries/{}", borrowed["id"].as_str().unwrap());
    for (path, token, remains) in [(&entry, token, true), (&borrowed, &stranger.token, false)] {
        let response = api.request(Method::DELETE, path, token).send().await;
        assert_eq!(response.unwrap().status(), StatusCode::NO_CONTENT);
        assert_eq!(exists(&shared), remains);
    }
}

#[tokio::test]
#[ignore = "Requiere GLYPHLOG_TEST_DATABASE_URL con el esquema migrado"]
async fn borrar_la_cuenta_no_deja_filas_ni_archivos_y_respeta_los_ajenos() {
    let api = Api::start().await;
    let (email, browser) = api.sign_up().await;
    let token = &browser.token;
    let user: Uuid = sqlx::query_scalar("SELECT id FROM users WHERE email = $1")
        .bind(&email)
        .fetch_one(&api.db)
        .await
        .unwrap();
    let cover_of = async |token: &str, title: &str| {
        let id = api.game(token, title).await;
        let path = format!("/api/v1/entries/{id}/cover");
        let (status, entry) = api.upload(&path, token, &[], "cover_image", &png()).await;
        assert_eq!(status, StatusCode::OK, "{entry}");
        entry["cover_image"].as_str().unwrap().to_owned()
    };
    let file = |url: &str| url.trim_start_matches('/').to_owned();

    let own_cover = cover_of(token, "Hades").await;
    let (_, avatar) = api
        .upload("/api/v1/users/me/avatar", token, &[], "avatar", &png())
        .await;
    let avatar = file(avatar["avatar_url"].as_str().unwrap());
    // Apunta a propósito a la portada de otra persona y a una ruta fuera de la carpeta.
    let (_, stranger) = api.sign_up().await;
    let foreign = cover_of(&stranger.token, "Celeste").await;
    for (title, url) in [
        ("Trampa", foreign.as_str()),
        ("Escape", "/uploads/covers/../../Cargo.toml"),
    ] {
        let fields = [
            ("title", title),
            ("type", "game"),
            ("status", "watching"),
            ("cover_image_url", url),
        ];
        assert_eq!(api.create(token, &fields).await.0, StatusCode::CREATED);
    }
    sqlx::query(
        "INSERT INTO ai_calls (id, user_id, kind, model, input_tokens, output_tokens, cost_usd)
         VALUES ($1, $1, 'chat', 'prueba', 1, 1, 0)",
    )
    .bind(user)
    .execute(&api.db)
    .await
    .unwrap();

    for body in [json!({}), json!({"confirmation": "borrar"})] {
        let request = api.request(Method::DELETE, ME, token).json(&body);
        assert_eq!(send(request).await.0, StatusCode::UNPROCESSABLE_ENTITY);
    }
    // Sin sesión no se admite un cuerpo enorme: la confirmación ocupa unos bytes.
    let huge = api
        .request(Method::DELETE, ME, "")
        .body(vec![b' '; 3 * 1024 * 1024]);
    assert_eq!(
        huge.send().await.unwrap().status(),
        StatusCode::PAYLOAD_TOO_LARGE
    );
    assert!(fs::exists(file(&own_cover)).unwrap() && fs::exists(&avatar).unwrap());

    let response = api
        .request(Method::DELETE, ME, token)
        .json(&json!({"confirmation": "BORRAR"}))
        .send()
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::NO_CONTENT);
    let cookie = response.headers()[SET_COOKIE].to_str().unwrap();
    assert!(cookie.contains("Max-Age=0"), "{cookie}");

    assert!(!fs::exists(file(&own_cover)).unwrap());
    assert!(!fs::exists(&avatar).unwrap());
    assert!(fs::exists(file(&foreign)).unwrap());
    assert!(fs::exists("Cargo.toml").unwrap());
    assert_eq!(api.alive(&browser).await, (false, false));
    assert_eq!(
        api.login_status(&email, PASSWORD).await,
        StatusCode::UNAUTHORIZED
    );

    // Cualquier tabla con user_id, también las que se añadan más adelante.
    let tables: Vec<String> = sqlx::query_scalar(
        "SELECT table_name::text FROM information_schema.columns
         WHERE table_schema = 'public' AND column_name = 'user_id'",
    )
    .fetch_all(&api.db)
    .await
    .unwrap();
    assert!(tables.len() >= 8, "{tables:?}");
    for table in tables {
        let left: i64 =
            sqlx::query_scalar(&format!("SELECT count(*) FROM {table} WHERE user_id = $1"))
                .bind(user)
                .fetch_one(&api.db)
                .await
                .unwrap();
        assert_eq!(left, 0, "{table}");
    }
    // El gasto de la app se conserva, ya sin nadie detrás.
    let spend: Option<Uuid> = sqlx::query_scalar("SELECT user_id FROM ai_calls WHERE id = $1")
        .bind(user)
        .fetch_one(&api.db)
        .await
        .unwrap();
    assert_eq!(spend, None);
}
