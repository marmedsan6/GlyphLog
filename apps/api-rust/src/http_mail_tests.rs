use super::*;
use tokio::{
    io::{AsyncBufReadExt, AsyncWriteExt, BufReader},
    net::TcpListener,
    sync::mpsc,
    time::{Duration, timeout},
};

const ASK: &str = "/api/v1/auth/recover/request";
const RESET: &str = "/api/v1/auth/recover/link";
const VERIFY: &str = "/api/v1/auth/email/confirm";
const SEND: &str = "/api/v1/users/me/email/confirmation";
const GOOGLE: &str = "/api/v1/users/me/google";

async fn smtp() -> (std::sync::Arc<crate::Mailer>, mpsc::Receiver<String>) {
    let socket = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let mailer = crate::Mailer::fake(socket.local_addr().unwrap().port());
    let (sender, receiver) = mpsc::channel(10);
    tokio::spawn(async move {
        while let Ok((mut stream, _)) = socket.accept().await {
            let (read, mut write) = stream.split();
            let mut lines = BufReader::new(read).lines();
            write.write_all(b"220 localhost\r\n").await.unwrap();
            while let Ok(Some(line)) = lines.next_line().await {
                if line == "QUIT" {
                    let _ = write.write_all(b"221 bye\r\n").await;
                    break;
                }
                if line == "DATA" {
                    write.write_all(b"354 go\r\n").await.unwrap();
                    let mut data = String::new();
                    while let Ok(Some(line)) = lines.next_line().await {
                        if line == "." {
                            break;
                        }
                        data.push_str(&line);
                        data.push('\n');
                    }
                    let _ = sender.send(data).await;
                }
                if write.write_all(b"250 localhost\r\n").await.is_err() {
                    break;
                }
            }
        }
    });
    (mailer, receiver)
}

async fn read_link(rx: &mut mpsc::Receiver<String>, path: &str) -> String {
    let data = timeout(Duration::from_secs(5), rx.recv())
        .await
        .unwrap()
        .unwrap();
    assert!(data.contains("text/html") && data.contains("text/plain"));
    let data = data.replace("=\n", "").replace("=3D", "=");
    let prefix = format!("https://example.com/{path}#token=");
    let token = data
        .split(&prefix)
        .nth(1)
        .unwrap()
        .chars()
        .take(64)
        .collect::<String>();
    assert_eq!(hex::decode(&token).unwrap().len(), 32);
    token
}

#[tokio::test]
#[ignore = "Requiere PostgreSQL"]
async fn correo_enlaces_de_un_uso_y_topes() {
    let (mailer, mut rx) = smtp().await;
    let api = Api::with(AccountConfig {
        mailer: Some(mailer),
        ..unlimited()
    })
    .await;
    let (email, browser) = api.sign_up().await;
    read_link(&mut rx, "confirm-email").await;
    let ask = |address: &str| api.post(ASK, "", json!({"email":address}));
    let absent = ask("nobody@example.com").await;
    assert_eq!(absent, (StatusCode::ACCEPTED, Value::Null));
    assert_eq!(ask(&email).await, absent);
    let old = read_link(&mut rx, "recover").await;
    assert_eq!(ask(&email).await, absent);
    let token = read_link(&mut rx, "recover").await;
    let reset = |t: &str| api.post(RESET, "", json!({"token":t,"new_password":NEW_PASSWORD}));
    let invalid = reset(&old).await;
    assert_eq!(invalid.1["code"], "link_invalid");
    assert_eq!(reset("bad").await, invalid);
    let (x, y) = tokio::join!(reset(&token), reset(&token));
    let (ok, bad) = if x.0 == StatusCode::NO_CONTENT {
        (x, y)
    } else {
        (y, x)
    };
    assert_eq!(bad, invalid);
    assert_eq!(ok.0, StatusCode::NO_CONTENT);
    assert_eq!(api.alive(&browser).await, (false, false));
    let new = api.sign_in(&email, NEW_PASSWORD).await;
    assert_eq!(api.get(ME, &new.token).await.1["email_verified"], true);
    assert_eq!(
        api.post(SEND, &new.token, json!({})).await.0,
        StatusCode::CONFLICT
    );
    assert_eq!(ask(&email).await, absent);
    let expired = read_link(&mut rx, "recover").await;
    sqlx::query("UPDATE account_mail_tokens SET expires_at=now() WHERE user_id=(SELECT id FROM users WHERE email=$1)").bind(&email).execute(&api.db).await.unwrap();
    assert_eq!(reset(&expired).await, invalid);
    let id: Uuid = sqlx::query_scalar("SELECT id FROM users WHERE email=$1")
        .bind(&email)
        .fetch_one(&api.db)
        .await
        .unwrap();
    assert!(matches!(
        crate::mail_repository::reserve(&api.db, id, "recover", &[0; 32]).await,
        Err(crate::error::ApiError::RateLimited(_))
    ));
    assert_eq!(ask(&email).await, absent);
}

#[tokio::test]
#[ignore = "Requiere PostgreSQL"]
async fn correo_confirmacion_concurrente_y_cuota_global() {
    let (mailer, mut rx) = smtp().await;
    let api = Api::with(AccountConfig {
        mailer: Some(mailer),
        ..unlimited()
    })
    .await;
    let (_, browser) = api.sign_up().await;
    // El primero llega solo al registrarse; al pedir otro deja de valer.
    let first = read_link(&mut rx, "confirm-email").await;
    assert_eq!(api.get(ME, &browser.token).await.1["email_verified"], false);
    assert_eq!(
        api.post(SEND, &browser.token, json!({})).await.0,
        StatusCode::ACCEPTED
    );
    let token = read_link(&mut rx, "confirm-email").await;
    let replaced = api.post(VERIFY, "", json!({"token": first})).await;
    assert_eq!(replaced.1["code"], "link_invalid");
    let confirm = || api.post(VERIFY, "", json!({"token":token}));
    let (a, b) = tokio::join!(confirm(), confirm());
    let (ok, bad) = if a.0 == StatusCode::NO_CONTENT {
        (a, b)
    } else {
        (b, a)
    };
    assert_eq!(ok.0, StatusCode::NO_CONTENT);
    assert_eq!(bad.1["code"], "link_invalid");
    assert_eq!(api.get(ME, &browser.token).await.1["email_verified"], true);
    // El historial temporal evita agotar la cuota de otras pruebas en paralelo.
    let pool = sqlx::postgres::PgPoolOptions::new()
        .max_connections(1)
        .connect(&std::env::var("GLYPHLOG_TEST_DATABASE_URL").unwrap())
        .await
        .unwrap();
    let user = new_user(&pool).await;
    sqlx::raw_sql(
        "CREATE TEMP TABLE account_mail_sends (LIKE public.account_mail_sends INCLUDING DEFAULTS);
        INSERT INTO account_mail_sends(purpose) SELECT 'confirm' FROM generate_series(1,300)",
    )
    .execute(&pool)
    .await
    .unwrap();
    sqlx::query("UPDATE users SET hashed_password = 'x' WHERE id = $1")
        .bind(user)
        .execute(&pool)
        .await
        .unwrap();
    // Las confirmaciones no gastan lo reservado para recuperar la cuenta.
    crate::mail_repository::reserve(&pool, user, "recover", Uuid::new_v4().as_bytes())
        .await
        .unwrap();
    assert!(matches!(
        crate::mail_repository::reserve(&pool, user, "confirm", &[1; 32]).await,
        Err(crate::error::ApiError::RateLimited(_))
    ));

    // Cada tope por separado: cuántos correos hay ya, de quién, y si cabe otro.
    for (purpose, whose, sent, fits) in [
        ("recover", None, 399, true),
        ("recover", None, 400, false),
        ("confirm", Some(user), 4, true),
        ("confirm", Some(user), 5, false),
        ("recover", Some(user), 9, true),
        ("recover", Some(user), 10, false),
    ] {
        sqlx::query("TRUNCATE pg_temp.account_mail_sends")
            .execute(&pool)
            .await
            .unwrap();
        // De hace dos horas: el tope por hora no interviene.
        sqlx::query(
            "INSERT INTO account_mail_sends(user_id, purpose, sent_at)
             SELECT $1, $2, now() - interval '2 hours' FROM generate_series(1, $3)",
        )
        .bind(whose)
        .bind(purpose)
        .bind(sent)
        .execute(&pool)
        .await
        .unwrap();
        let hash = Uuid::new_v4();
        let sent_one = crate::mail_repository::reserve(&pool, user, purpose, hash.as_bytes());
        assert_eq!(sent_one.await.is_ok(), fits, "{purpose}: {sent}");
    }
}

#[tokio::test]
#[ignore = "Requiere PostgreSQL"]
async fn correo_desactivado_y_desvinculacion() {
    let api = google_api().await;
    let (email, browser) = api.sign_up().await;
    for (path, bearer) in [(ASK, ""), (VERIFY, ""), (RESET, ""), (SEND, &browser.token)] {
        assert_eq!(
            api.post(path, bearer, json!({})).await.0,
            StatusCode::SERVICE_UNAVAILABLE
        );
    }
    let identity = google_token(&email, &Uuid::new_v4().to_string(), true);
    assert_eq!(
        api.post(GOOGLE, &browser.token, identity.clone()).await.0,
        StatusCode::NO_CONTENT
    );
    assert_eq!(api.get(ME, &browser.token).await.1["email_verified"], true);
    assert_eq!(
        api.delete(GOOGLE, &browser.token).await.0,
        StatusCode::NO_CONTENT
    );
    assert_eq!(
        api.post("/api/v1/auth/google", "", identity).await.0,
        StatusCode::CONFLICT
    );
    assert_eq!(api.login_status(&email, PASSWORD).await, StatusCode::OK);
}

#[tokio::test]
#[ignore = "Requiere PostgreSQL"]
async fn captcha_al_tercer_fallo_y_reinicio() {
    let fake = Router::new().route(
        "/",
        axum::routing::post(|body: String| async move {
            let action = body.split("response=").nth(1).unwrap_or_default();
            Json(json!({"success":true,"hostname":"glyphlog.qzz.io","action":action}))
        }),
    );
    let (mailer, mut rx) = smtp().await;
    let api = Api::with(AccountConfig {
        mailer: Some(mailer),
        turnstile_url: serve(fake).await,
        turnstile_secret: "test".into(),
        ..unlimited()
    })
    .await;
    let (email, _) = Api::start().await.sign_up().await;
    for address in [&email[..], "missing@example.com"] {
        let login = |pwd: &str, token: &str| {
            api.post(
                "/api/v1/auth/login",
                "",
                json!({"email":address,"password":pwd,"captcha_token":token}),
            )
        };
        for _ in 0..2 {
            assert_eq!(login("bad", "").await.0, StatusCode::UNAUTHORIZED);
        }
        for (pwd, token) in [("bad", ""), (PASSWORD, ""), (PASSWORD, "register")] {
            assert_eq!(login(pwd, token).await.1["code"], "captcha_required");
        }
        if address == email {
            // Recuperar la cuenta también pone a cero los fallos.
            api.post(
                ASK,
                "",
                json!({"email": address, "captcha_token": "recover"}),
            )
            .await;
            let token = read_link(&mut rx, "recover").await;
            let reset = json!({"token": token, "new_password": PASSWORD});
            assert_eq!(api.post(RESET, "", reset).await.0, StatusCode::NO_CONTENT);
            assert_eq!(login(PASSWORD, "").await.0, StatusCode::OK);
            for _ in 0..3 {
                login("bad", "").await;
            }
            assert_eq!(login(PASSWORD, "login").await.0, StatusCode::OK);
            assert_eq!(login(PASSWORD, "").await.0, StatusCode::OK);
        }
    }
    let ask = |token: &str| {
        api.post(
            ASK,
            "",
            json!({"email":"missing@example.com","captcha_token":token}),
        )
    };
    assert_eq!(ask("login").await.0, StatusCode::BAD_REQUEST);
    assert_eq!(ask("recover").await.0, StatusCode::ACCEPTED);
}

#[tokio::test]
#[ignore = "Requiere PostgreSQL"]
async fn correo_limite_ip_y_cuentas_sin_password() {
    let (mailer, mut rx) = smtp().await;
    let api = Api::with(AccountConfig {
        mailer: Some(mailer),
        rate_limit_login: "2/minute".into(),
        ..unlimited()
    })
    .await;
    let email = format!("{}@example.com", Uuid::new_v4());
    sqlx::query("INSERT INTO users (id,email,provider,provider_id,email_verified) VALUES ($1,$2,'google',$3,true)")
      .bind(Uuid::new_v4()).bind(&email).bind(Uuid::new_v4().to_string()).execute(&api.db).await.unwrap();
    let (local, _) = api.sign_up().await;
    read_link(&mut rx, "confirm-email").await;
    let ask = |address: &str| api.post(ASK, "", json!({"email":address}));
    assert_eq!(ask(&email).await, ask(&local).await);
    assert_eq!(ask(&email).await.0, StatusCode::TOO_MANY_REQUESTS);
    let _ = read_link(&mut rx, "recover").await;
    // El segundo correo demuestra que la tarea de la cuenta de Google, anterior, ya acabó.
    tokio::time::sleep(Duration::from_millis(300)).await;
    let count:i64=sqlx::query_scalar("SELECT count(*) FROM account_mail_tokens WHERE user_id=(SELECT id FROM users WHERE email=$1)").bind(email).fetch_one(&api.db).await.unwrap();
    assert_eq!(count, 0);
}

#[tokio::test]
#[ignore = "Requiere PostgreSQL"]
async fn recuperar_por_enlace_limpia_el_acceso_y_no_mezcla_tipos() {
    let (mailer, mut rx) = smtp().await;
    let api = Api::with(AccountConfig {
        mailer: Some(mailer),
        rate_limit_login_account: "3/15 minutes".into(),
        ..unlimited()
    })
    .await;
    let (email, browser) = api.sign_up().await;
    read_link(&mut rx, "confirm-email").await;
    sqlx::query("UPDATE users SET provider_id = $2 WHERE email = $1")
        .bind(&email)
        .bind(Uuid::new_v4().to_string())
        .execute(&api.db)
        .await
        .unwrap();
    let ask = || api.post(ASK, "", json!({"email": email}));
    let reset = |t: &str| api.post(RESET, "", json!({"token": t, "new_password": NEW_PASSWORD}));

    // Cada enlace sirve solo para lo suyo.
    api.post(SEND, &browser.token, json!({})).await;
    let confirm = read_link(&mut rx, "confirm-email").await;
    ask().await;
    let recover = read_link(&mut rx, "recover").await;
    assert_eq!(reset(&confirm).await.1["code"], "link_invalid");
    let crossed = api.post(VERIFY, "", json!({"token": recover})).await;
    assert_eq!(crossed.1["code"], "link_invalid");

    // Cambiar la contraseña anula el enlace pendiente.
    let change = json!({"current_password": PASSWORD, "new_password": "Otra-clave-77"});
    let changed = api.put("/api/v1/users/me/password", &browser.token, change);
    assert_eq!(changed.await.0, StatusCode::NO_CONTENT);
    assert_eq!(reset(&recover).await.1["code"], "link_invalid");

    // Con el acceso frenado por los fallos, el enlace deja entrar enseguida.
    for _ in 0..3 {
        api.login_status(&email, "mala-clave").await;
    }
    let blocked = api.login_status(&email, "Otra-clave-77").await;
    assert_eq!(blocked, StatusCode::TOO_MANY_REQUESTS);
    ask().await;
    let recovered = reset(&read_link(&mut rx, "recover").await).await;
    assert_eq!(recovered.0, StatusCode::NO_CONTENT);
    assert_eq!(api.login_status(&email, NEW_PASSWORD).await, StatusCode::OK);
    let google: Option<String> =
        sqlx::query_scalar("SELECT provider_id FROM users WHERE email = $1")
            .bind(&email)
            .fetch_one(&api.db)
            .await
            .unwrap();
    assert_eq!(google, None);
}

/// Entrar o renovar justo mientras se recupera la cuenta no deja una sesión viva: ni con
/// la contraseña vieja ni con la cookie de antes.
#[tokio::test]
#[ignore = "Requiere PostgreSQL"]
async fn recuperar_la_cuenta_no_deja_colarse_a_nadie_a_la_vez() {
    let (mailer, mut rx) = smtp().await;
    let api = Api::with(AccountConfig {
        mailer: Some(mailer),
        ..unlimited()
    })
    .await;
    for _ in 0..5 {
        let (email, browser) = api.sign_up().await;
        read_link(&mut rx, "confirm-email").await;
        let (_, device) = api
            .companion(&Session {
                id: Uuid::nil(),
                token: browser.token.clone(),
            })
            .await;
        api.post(ASK, "", json!({"email": email})).await;
        let token = read_link(&mut rx, "recover").await;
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
        let reset = json!({"token": token, "new_password": NEW_PASSWORD});
        let (recovered, (), ()) = tokio::join!(api.post(RESET, "", reset), renew, login);
        assert_eq!(recovered.0, StatusCode::NO_CONTENT, "{}", recovered.1);
        let open: i64 = sqlx::query_scalar(
            "SELECT count(*) FROM auth_sessions s JOIN users u ON u.id = s.user_id
             WHERE u.email = $1 AND s.revoked_at IS NULL",
        )
        .bind(&email)
        .fetch_one(&api.db)
        .await
        .unwrap();
        assert_eq!(open, 0);
        let entries = api.get("/api/v1/entries/", &device).await.0;
        assert_eq!(entries, StatusCode::UNAUTHORIZED);
    }
}

#[tokio::test]
#[ignore = "Requiere PostgreSQL"]
async fn la_cuenta_se_crea_aunque_falle_el_correo() {
    // Nadie escucha en ese puerto.
    let api = Api::with(AccountConfig {
        mailer: Some(crate::Mailer::fake(1)),
        ..unlimited()
    })
    .await;
    let (email, browser) = api.sign_up().await;
    assert_eq!(api.alive(&browser).await, (true, true));
    assert_eq!(api.login_status(&email, PASSWORD).await, StatusCode::OK);
}
