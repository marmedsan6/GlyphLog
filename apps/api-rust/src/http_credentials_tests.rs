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
    assert_eq!(profile["email_verified"], true);
    assert_eq!(
        api.delete("/api/v1/users/me/google", token).await.0,
        StatusCode::CONFLICT
    );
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

#[tokio::test]
#[ignore = "Requiere GLYPHLOG_TEST_DATABASE_URL con el esquema migrado"]
async fn el_acceso_se_frena_por_cuenta_exista_o_no_el_correo() {
    let api = Api::with(AccountConfig {
        rate_limit_login_account: "2/minute".into(),
        ..unlimited()
    })
    .await;
    let (email, _) = api.sign_up().await;
    // Un acierto borra los fallos anteriores.
    for (password, expected) in [
        ("mala", StatusCode::UNAUTHORIZED),
        (PASSWORD, StatusCode::OK),
        ("mala", StatusCode::UNAUTHORIZED),
        ("mala", StatusCode::UNAUTHORIZED),
        (PASSWORD, StatusCode::TOO_MANY_REQUESTS),
    ] {
        assert_eq!(api.login_status(&email, password).await, expected);
    }
    // Las mayúsculas no dan intentos nuevos.
    let shouted = email.to_uppercase();
    assert_eq!(
        api.login_status(&shouted, PASSWORD).await,
        StatusCode::TOO_MANY_REQUESTS
    );
    let unknown = format!("{}@example.com", Uuid::new_v4());
    for expected in [
        StatusCode::UNAUTHORIZED,
        StatusCode::UNAUTHORIZED,
        StatusCode::TOO_MANY_REQUESTS,
    ] {
        assert_eq!(api.login_status(&unknown, "mala").await, expected);
    }
}

/// Espera a que la API se quede esperando a la transacción `pid`.
async fn wait_until_waiting_for(db: &sqlx::PgPool, pid: i32) {
    for _ in 0..200 {
        let blocked: bool = sqlx::query_scalar(
            "SELECT EXISTS(SELECT 1 FROM pg_stat_activity WHERE $1 = ANY(pg_blocking_pids(pid)))",
        )
        .bind(pid)
        .fetch_one(db)
        .await
        .unwrap();
        if blocked {
            return;
        }
        tokio::time::sleep(std::time::Duration::from_millis(20)).await;
    }
    panic!("La petición no llegó a esperar");
}

#[tokio::test]
#[ignore = "Requiere GLYPHLOG_TEST_DATABASE_URL con el esquema migrado"]
async fn lo_revocado_mientras_la_peticion_espera_ya_no_vale() {
    let api = Api::start().await;
    let (email, browser) = api.sign_up().await;
    let (status, device) = api
        .post(
            "/api/v1/devices/assistant",
            &browser.token,
            json!({"device_name": "Asistente"}),
        )
        .await;
    assert_eq!(status, StatusCode::CREATED, "{device}");
    let device = device["device_token"].as_str().unwrap();
    let user: Uuid = sqlx::query_scalar("SELECT id FROM users WHERE email = $1")
        .bind(&email)
        .fetch_one(&api.db)
        .await
        .unwrap();

    for (table, column, method, path, token) in [
        (
            "device_tokens",
            "is_revoked = true",
            Method::GET,
            "/api/v1/entries/",
            device,
        ),
        (
            "auth_sessions",
            "revoked_at = now()",
            Method::POST,
            "/api/v1/devices/pair",
            browser.token.as_str(),
        ),
    ] {
        // Lo mismo que hacen la recuperación y el cierre: bloquear la cuenta y revocar.
        let mut revocation = api.db.begin().await.unwrap();
        crate::auth_repository::lock_user(&mut revocation, user)
            .await
            .unwrap();
        sqlx::query(&format!("UPDATE {table} SET {column} WHERE user_id = $1"))
            .bind(user)
            .execute(&mut *revocation)
            .await
            .unwrap();
        let pid: i32 = sqlx::query_scalar("SELECT pg_backend_pid()")
            .fetch_one(&mut *revocation)
            .await
            .unwrap();
        let request = api.request(method, path, token);
        let response = tokio::spawn(async move { request.send().await.unwrap().status() });
        wait_until_waiting_for(&api.db, pid).await;
        revocation.commit().await.unwrap();
        assert_eq!(response.await.unwrap(), StatusCode::UNAUTHORIZED, "{path}");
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
    assert_eq!(data["complete"], true);
    for secret in ["hash", "$2b$", "password"] {
        assert!(!text.contains(secret), "{secret}");
    }
}

#[tokio::test]
#[ignore = "Requiere GLYPHLOG_TEST_DATABASE_URL con el esquema migrado"]
async fn una_cuenta_de_mas_de_60_mb_se_descarga_entera_y_en_orden() {
    let api = Api::start().await;
    let (email, browser) = api.sign_up().await;
    let user: Uuid = sqlx::query_scalar("SELECT id FROM users WHERE email = $1")
        .bind(&email)
        .fetch_one(&api.db)
        .await
        .unwrap();
    // Más entradas de las que caben en una consulta; la última, sin avances.
    sqlx::query(
        "WITH e AS (
            INSERT INTO entries (id, user_id, title, type, status, created_at)
            SELECT gen_random_uuid(), $1, 'Obra ' || g, 'game', 'watching',
                now() + g * interval '1 second' FROM generate_series(0, 200) g
            RETURNING id, title, created_at)
         INSERT INTO progress_events
            (id, entry_id, user_id, current_value, unit, source, event_type, recorded_at)
         SELECT gen_random_uuid(), e.id, $1, n, 'hours', 'web', 'update',
            now() + n * interval '1 second'
         FROM e, generate_series(1, 3) n WHERE e.title <> 'Obra 200'",
    )
    .bind(user)
    .execute(&api.db)
    .await
    .unwrap();
    sqlx::query(
        "WITH c AS (
            INSERT INTO conversations (id, user_id, title, created_at)
            SELECT gen_random_uuid(), $1, 'Charla ' || g, now() + g * interval '1 second'
            FROM generate_series(0, 2) g RETURNING id, title)
         INSERT INTO chat_messages (id, conversation_id, role, content, created_at)
         SELECT gen_random_uuid(), c.id, 'user', n || repeat('n', 100000),
            now() + n * interval '1 second'
         FROM c, generate_series(0, 349) n WHERE c.title <> 'Charla 1'",
    )
    .bind(user)
    .execute(&api.db)
    .await
    .unwrap();

    let response = api
        .request(Method::GET, "/api/v1/users/me/export", &browser.token)
        .send()
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::OK);
    let body = response.bytes().await.unwrap();
    assert!(body.len() > 70_000_000, "{}", body.len());
    let data: Value = serde_json::from_slice(&body).unwrap();

    let entries = data["entries"].as_array().unwrap();
    assert_eq!(entries.len(), 201);
    for (index, entry) in entries.iter().enumerate() {
        assert_eq!(entry["title"], format!("Obra {index}"));
        let steps: Vec<_> = entry["history"]
            .as_array()
            .unwrap()
            .iter()
            .map(|event| event["current_value"].as_f64().unwrap())
            .collect();
        let expected: &[f64] = if index == 200 { &[] } else { &[1.0, 2.0, 3.0] };
        assert_eq!(steps, expected, "{index}");
    }
    for (index, count) in [350, 0, 350].into_iter().enumerate() {
        let conversation = &data["conversations"][index];
        assert_eq!(conversation["title"], format!("Charla {index}"));
        let messages = conversation["messages"].as_array().unwrap();
        assert_eq!(messages.len(), count);
        for (position, message) in messages.iter().enumerate() {
            let content = message["content"].as_str().unwrap();
            assert_eq!(content.trim_end_matches('n'), position.to_string());
        }
    }
    assert_eq!(data["complete"], true);
}

#[tokio::test]
#[ignore = "Requiere GLYPHLOG_TEST_DATABASE_URL con el esquema migrado"]
async fn cortar_una_descarga_devuelve_su_turno() {
    let api = Api::start().await;
    let (email, browser) = api.sign_up().await;
    sqlx::query(
        "WITH c AS (INSERT INTO conversations (id, user_id, title)
                    SELECT gen_random_uuid(), id, 'Larga' FROM users WHERE email = $1 RETURNING id)
         INSERT INTO chat_messages (id, conversation_id, role, content)
         SELECT gen_random_uuid(), id, 'user', repeat('n', 100000) FROM c, generate_series(1, 300)",
    )
    .bind(&email)
    .execute(&api.db)
    .await
    .unwrap();
    let export = || {
        api.request(Method::GET, "/api/v1/users/me/export", &browser.token)
            .send()
    };
    // Más cortes que turnos (2): si alguno no volviera, la última esperaría 30 s y daría 503.
    for _ in 0..4 {
        let mut response = export().await.unwrap();
        assert_eq!(response.status(), StatusCode::OK);
        assert!(response.chunk().await.unwrap().is_some());
    }
    let response = export().await.unwrap();
    assert_eq!(response.status(), StatusCode::OK);
    let data: Value = serde_json::from_slice(&response.bytes().await.unwrap()).unwrap();
    assert_eq!(data["complete"], true);
}

#[tokio::test]
#[ignore = "Requiere GLYPHLOG_TEST_DATABASE_URL con el esquema migrado"]
async fn las_portadas_se_vuelven_a_codificar_y_solo_admiten_imagenes() {
    let api = Api::start().await;
    let (_, browser) = api.sign_up().await;
    let token = &browser.token;
    let id = api.game(token, "Hades").await;
    let path = format!("/api/v1/entries/{id}/cover");
    let fields = [("title", "Otro"), ("type", "game"), ("status", "watching")];
    let mut fake = b"\x89PNG\r\n\x1a\n".to_vec();
    fake.extend_from_slice(b"<html><script>alert(1)</script></html>");
    for (path, fields) in [(path.as_str(), &[][..]), ("/api/v1/entries/", &fields)] {
        let (status, body) = api.upload(path, token, fields, "cover_image", &fake).await;
        assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "{body}");
    }
    assert_eq!(api.get("/api/v1/entries/", token).await.1["total"], 1);

    // Lo que va detrás de la imagen tampoco se publica.
    let mut image = png();
    image.extend_from_slice(b"TESTIGO");
    let (status, entry) = api.upload(&path, token, &[], "cover_image", &image).await;
    assert_eq!(status, StatusCode::OK, "{entry}");
    let url = entry["cover_image"].as_str().unwrap();
    assert!(url.ends_with(".webp"), "{url}");
    let published = fs::read(url.trim_start_matches('/')).unwrap();
    assert!(!published.windows(7).any(|part| part == b"TESTIGO"));
    assert!(image::load_from_memory_with_format(&published, ImageFormat::WebP).is_ok());
    let (status, _) = api
        .upload(&path, "dt_inventado", &[], "cover_image", &image)
        .await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);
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
    let borrowed = api.game(&stranger.token, "Prestada").await;
    borrow_cover(&api, &borrowed, &shared).await;
    let borrowed = format!("/api/v1/entries/{borrowed}");
    for (path, token, remains) in [(&entry, token, true), (&borrowed, &stranger.token, false)] {
        let response = api.request(Method::DELETE, path, token).send().await;
        assert_eq!(response.unwrap().status(), StatusCode::NO_CONTENT);
        assert_eq!(exists(&shared), remains);
    }
}

/// Una entrada con la portada de otro, como las que pudieron crearse antes de rechazarlo.
async fn borrow_cover(api: &Api, entry: &str, url: &str) {
    sqlx::query("UPDATE entries SET cover_image = $2 WHERE id = $1")
        .bind(entry.parse::<Uuid>().unwrap())
        .bind(url)
        .execute(&api.db)
        .await
        .unwrap();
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
        let id = api.game(token, title).await;
        borrow_cover(&api, &id, url).await;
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
        StatusCode::UNAUTHORIZED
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

#[tokio::test]
#[ignore = "Requiere GLYPHLOG_TEST_DATABASE_URL con el esquema migrado"]
async fn vincular_google_es_exclusivo_y_conserva_las_credenciales() {
    let api = google_api().await;
    let (a, first) = api.sign_up().await;
    let (b, second) = api.sign_up().await;
    let sub = Uuid::new_v4().to_string();
    let path = "/api/v1/users/me/google";
    let link = |session: &Browser, email: &str| {
        let request = api
            .request(Method::POST, path, &session.token)
            .json(&google_token(email, &sub, true));
        send(request)
    };
    assert_eq!(link(&first, &b).await.0, StatusCode::CONFLICT);
    let (left, right) = tokio::join!(link(&first, &a), link(&second, &b));
    let (email, winner, other, loser, conflict) = if left.0 == StatusCode::NO_CONTENT {
        (a, first, b, second, right)
    } else {
        assert_eq!(right.0, StatusCode::NO_CONTENT);
        (b, second, a, first, left)
    };
    assert_eq!(conflict.0, StatusCode::CONFLICT);
    assert!(
        conflict.1["detail"]
            .as_str()
            .unwrap()
            .contains("otra cuenta")
    );
    assert_eq!(link(&loser, &other).await.0, StatusCode::CONFLICT);
    assert_eq!(api.get(ME, &loser.token).await.1["google_linked"], false);
    assert_eq!(api.get(ME, &winner.token).await.1["google_linked"], true);
    assert_eq!(api.login_status(&email, PASSWORD).await, StatusCode::OK);
    let google = || api.post("/api/v1/auth/google", "", google_token(&email, &sub, true));
    assert_eq!(google().await.1["user"]["email"], email);
    assert_eq!(
        api.recover(&email, winner.code.as_deref().unwrap(), NEW_PASSWORD)
            .await
            .0,
        StatusCode::OK
    );
    assert_eq!(api.login_status(&email, NEW_PASSWORD).await, StatusCode::OK);
    assert_eq!(google().await.0, StatusCode::CONFLICT);
    let restored = api.sign_in(&email, NEW_PASSWORD).await;
    assert_eq!(api.get(ME, &restored.token).await.1["google_linked"], false);
}

#[tokio::test]
#[ignore = "Requiere GLYPHLOG_TEST_DATABASE_URL con el esquema migrado"]
async fn cambiar_la_contrasena_desde_el_perfil_conserva_google() {
    let api = google_api().await;
    let (email, browser) = api.sign_up().await;
    let identity = google_token(&email, &Uuid::new_v4().to_string(), true);
    let link = api
        .post("/api/v1/users/me/google", &browser.token, identity.clone())
        .await;
    assert_eq!(link.0, StatusCode::NO_CONTENT);
    let change = json!({"current_password": PASSWORD, "new_password": NEW_PASSWORD});
    assert_eq!(
        api.put("/api/v1/users/me/password", &browser.token, change)
            .await
            .0,
        StatusCode::OK
    );
    let google = api.post("/api/v1/auth/google", "", identity).await;
    assert_eq!(google.1["user"]["email"], email);
}

#[tokio::test]
#[ignore = "Requiere GLYPHLOG_TEST_DATABASE_URL con el esquema migrado"]
async fn registro_exige_una_prueba_valida_de_un_solo_uso() {
    use std::sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    };
    let used = Arc::new(AtomicBool::new(false));
    let fake = Router::new().route(
        "/",
        axum::routing::post(move |body: String| async move {
            let mut result =
                json!({"success":true,"hostname":"glyphlog.qzz.io","action":"register"});
            match body.as_str() {
                "secret=test&response=ok" if !used.swap(true, Ordering::SeqCst) => (),
                "secret=test&response=host" => result["hostname"] = json!("otro.example"),
                "secret=test&response=action" => result["action"] = json!("login"),
                "secret=test&response=down" => return (StatusCode::BAD_GATEWAY, Json(result)),
                _ => result = json!({"success":false,"error-codes":["timeout-or-duplicate"]}),
            }
            (StatusCode::OK, Json(result))
        }),
    );
    let api = Api::with(AccountConfig {
        turnstile_url: serve(fake).await,
        turnstile_secret: "test".into(),
        ..unlimited()
    })
    .await;
    let register = |token: Option<&str>| {
        let mut input =
            json!({"email":format!("{}@example.com", Uuid::new_v4()),"password":PASSWORD});
        if let Some(value) = token {
            input["captcha_token"] = json!(value);
        }
        api.post("/api/v1/auth/register", "", input)
    };
    for token in [None, Some("bad"), Some("host"), Some("action")] {
        assert_eq!(register(token).await.0, StatusCode::BAD_REQUEST);
    }
    assert_eq!(
        register(Some("down")).await.0,
        StatusCode::SERVICE_UNAVAILABLE
    );
    assert_eq!(register(Some("ok")).await.0, StatusCode::CREATED);
    assert_eq!(register(Some("ok")).await.0, StatusCode::BAD_REQUEST);
}

#[path = "http_mail_tests.rs"]
mod mail;
