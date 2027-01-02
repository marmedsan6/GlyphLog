use super::*;

use crate::support_tests::{SPEND as DATABASE, database, new_user};

#[test]
fn tells_how_many_seconds_to_wait() {
    assert_eq!(
        too_fast(5, 12.2),
        "Vas muy rápido: GlyphAI admite 5 peticiones por minuto. Espera 13 s y vuelve a intentarlo."
    );
    assert!(too_fast(5, 0.0).contains("Espera 1 s"));
}

#[test]
fn tells_when_the_quota_comes_back() {
    assert_eq!(
        exhausted(50, 30.0),
        "Has llegado al límite de 50 peticiones a GlyphAI en 24 horas. Podrás volver a usarlo dentro de 1 min."
    );
    assert!(exhausted(50, 59.0 * 60.0).ends_with("dentro de 59 min."));
    assert!(exhausted(50, 61.0 * 60.0).ends_with("dentro de 2 h."));
    assert!(exhausted(50, 23.5 * 3600.0).ends_with("dentro de 24 h."));
}

#[test]
fn invalid_budget_falls_back_and_zero_pauses() {
    for value in ["", "-1", "NaN", "inf", "invalido"] {
        assert_eq!(monthly_budget(Some(value.into())), Decimal::from(15));
    }
    assert_eq!(monthly_budget(None), Decimal::from(15));
    assert_eq!(monthly_budget(Some("0".into())), Decimal::ZERO);
    assert_eq!(
        amount(Some("0".into()), Decimal::new(110, 2), false),
        Decimal::new(110, 2)
    );
}

#[tokio::test]
async fn pause_has_a_machine_readable_code() {
    use axum::response::IntoResponse;
    let response = ApiError::GlyphAiPaused.into_response();
    assert_eq!(response.status(), StatusCode::SERVICE_UNAVAILABLE);
    let body = axum::body::to_bytes(response.into_body(), 1024)
        .await
        .unwrap();
    assert_eq!(
        serde_json::from_slice::<serde_json::Value>(&body).unwrap(),
        serde_json::json!({"code":"glyphai_paused","detail":PAUSED})
    );
}

#[tokio::test]
#[ignore = "Requiere GLYPHLOG_TEST_DATABASE_URL con el esquema migrado"]
async fn monthly_budget_is_global_and_atomic() {
    let _guard = DATABASE.lock().await;
    use crate::chat_bedrock::StreamUsage;
    use serde_json::json;
    let db = PgPool::connect(&env::var("GLYPHLOG_TEST_DATABASE_URL").unwrap())
        .await
        .unwrap();
    let user = Uuid::new_v4();
    let other = Uuid::new_v4();
    for id in [user, other] {
        sqlx::query("INSERT INTO users (id,email) VALUES ($1,$2)")
            .bind(id)
            .bind(format!("{id}@example.invalid"))
            .execute(&db)
            .await
            .unwrap();
    }
    let current = spent(&mut db.acquire().await.unwrap(), chrono::Utc::now())
        .await
        .unwrap();
    let prices = Prices {
        input: Decimal::new(110, 2),
        output: Decimal::new(550, 2),
    };
    let bound = prices.cost(100, 10);
    let request = |user| RequestBudget {
        cap: current + bound,
        prices,
        ..RequestBudget::new(&db, user, CHAT)
    };
    let mut a = request(user);
    let mut b = request(other);
    b.cap = Decimal::ZERO;
    assert!(matches!(
        b.reserve("test", 100, 10).await,
        Err(ApiError::GlyphAiPaused)
    ));
    b.cap = a.cap;
    let (left, right) = tokio::join!(a.reserve("test", 100, 10), b.reserve("test", 100, 10));
    let (winner, loser, reservation) = match (left, right) {
        (Ok(r), Err(ApiError::GlyphAiPaused)) => (&mut a, &mut b, r),
        (Err(ApiError::GlyphAiPaused), Ok(r)) => (&mut b, &mut a, r),
        _ => panic!("Solo cabe una llamada"),
    };
    let count = |id| {
        sqlx::query_scalar::<_, i64>("SELECT count(*) FROM ai_usage WHERE user_id=$1")
            .bind(id)
            .fetch_one(&db)
    };
    assert_eq!(count(loser.user).await.unwrap(), 0);
    assert!(matches!(
        winner.reserve("test", 1, 1).await,
        Err(ApiError::GlyphAiPaused)
    ));
    let first = reservation.id;
    let start =
        json!({"type":"message_start","message":{"usage":{"input_tokens":10,"output_tokens":1}}});
    let mut stream = StreamUsage::new(reservation);
    stream.record(&start).await;
    stream
        .record(&json!({"type":"message_delta","usage":{"output_tokens":2}}))
        .await;
    let row = |id| {
        sqlx::query_as::<_, (i64, i64, Decimal)>(
            "SELECT input_tokens,output_tokens,cost_usd FROM ai_calls WHERE id=$1",
        )
        .bind(id)
        .fetch_one(&db)
    };
    assert_eq!(row(first).await.unwrap(), (10, 2, Decimal::new(22, 6)));
    let next = winner.reserve("test", 80, 8).await.unwrap();
    let second = next.id;
    let mut cut = StreamUsage::new(next);
    cut.record(&start).await;
    drop(cut);
    assert_eq!(row(second).await.unwrap(), (80, 8, prices.cost(80, 8)));
    assert_eq!(count(winner.user).await.unwrap(), 1);
    sqlx::query("DELETE FROM users WHERE id=$1")
        .bind(winner.user)
        .execute(&db)
        .await
        .unwrap();
    assert!(matches!(
        loser.reserve("test", 100, 10).await,
        Err(ApiError::GlyphAiPaused)
    ));
    assert_eq!(count(loser.user).await.unwrap(), 0);
    let mut tx = db.begin().await.unwrap();
    let before = "2035-06-30T21:59:59Z".parse().unwrap();
    let after = "2035-06-30T22:00:00Z".parse().unwrap();
    for (id, time) in [(first, before), (second, after)] {
        assert_eq!(
            sqlx::query("UPDATE ai_calls SET created_at=$2 WHERE id=$1 AND user_id IS NULL")
                .bind(id)
                .bind(time)
                .execute(&mut *tx)
                .await
                .unwrap()
                .rows_affected(),
            1
        );
    }
    assert_eq!(spent(&mut tx, before).await.unwrap(), prices.cost(10, 2));
    assert_eq!(spent(&mut tx, after).await.unwrap(), prices.cost(80, 8));
    tx.rollback().await.unwrap();
    sqlx::query("DELETE FROM ai_calls WHERE id IN ($1,$2)")
        .bind(first)
        .bind(second)
        .execute(&db)
        .await
        .unwrap();
    sqlx::query("DELETE FROM users WHERE id=$1")
        .bind(loser.user)
        .execute(&db)
        .await
        .unwrap();
}

#[tokio::test]
#[ignore = "Requiere GLYPHLOG_TEST_DATABASE_URL con el esquema migrado"]
async fn paused_routes_preserve_quota_and_history() {
    use jsonwebtoken::{Algorithm, EncodingKey, Header, encode};
    use serde_json::{Value, json};
    let _guard = DATABASE.lock().await;
    let db = PgPool::connect(&env::var("GLYPHLOG_TEST_DATABASE_URL").unwrap())
        .await
        .unwrap();
    let user = Uuid::new_v4();
    sqlx::query("INSERT INTO users (id,email) VALUES ($1,$2)")
        .bind(user)
        .bind(format!("{user}@example.invalid"))
        .execute(&db)
        .await
        .unwrap();
    let call = Uuid::new_v4();
    sqlx::query(
        "INSERT INTO ai_calls(id,kind,model,input_tokens,output_tokens,cost_usd)
         VALUES ($1,'chat','test',1,1,$2)",
    )
    .bind(call)
    .bind(budget())
    .execute(&db)
    .await
    .unwrap();
    let id = crate::conversation_repository::create(&db, user, "Anterior")
        .await
        .unwrap();
    crate::conversation_repository::add_message(&db, id, "user", "Hola", None)
        .await
        .unwrap();
    let key = Uuid::new_v4().to_string();
    let token = encode(
        &Header::default(),
        &json!({"sub":user}),
        &EncodingKey::from_secret(key.as_bytes()),
    )
    .unwrap();
    let app = crate::router(db.clone(), &key, Algorithm::HS256, vec![]);
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let url = format!("http://{}/api/v1", listener.local_addr().unwrap());
    tokio::spawn(async move { axum::serve(listener, app).await.unwrap() });
    let client = reqwest::Client::new();
    for path in [
        "ai/chat",
        "ai/recommendations",
        "ai/youtube",
        "import/parse",
        "recommendations/generate",
        "discover/youtube/analyze",
    ] {
        let response = client
            .post(format!("{url}/{path}"))
            .bearer_auth(&token)
            .json(&json!({"messages":[{"role":"user","content":"Hola"}],
                           "source":"text","content":"Death Note - 9/10"}))
            .send()
            .await
            .unwrap();
        assert_eq!(response.status(), StatusCode::SERVICE_UNAVAILABLE, "{path}");
        assert_eq!(
            response.json::<Value>().await.unwrap(),
            json!({"detail":PAUSED,"code":"glyphai_paused"})
        );
    }
    let counts: (i64, i64, i64) = sqlx::query_as(
        "SELECT (SELECT count(*) FROM ai_usage WHERE user_id=$1),
        (SELECT count(*) FROM conversations WHERE user_id=$1),
        (SELECT count(*) FROM chat_messages WHERE conversation_id=$2)",
    )
    .bind(user)
    .bind(id)
    .fetch_one(&db)
    .await
    .unwrap();
    assert_eq!(counts, (0, 1, 1));
    let detail = format!("{url}/ai/conversations/{id}");
    assert!(
        client
            .get(&detail)
            .bearer_auth(&token)
            .send()
            .await
            .unwrap()
            .status()
            .is_success()
    );
    assert!(
        client
            .delete(&detail)
            .bearer_auth(&token)
            .send()
            .await
            .unwrap()
            .status()
            .is_success()
    );
    sqlx::query("DELETE FROM ai_calls WHERE id=$1")
        .bind(call)
        .execute(&db)
        .await
        .unwrap();
    sqlx::query("DELETE FROM users WHERE id=$1")
        .bind(user)
        .execute(&db)
        .await
        .unwrap();
}

#[tokio::test]
#[ignore = "Requiere GLYPHLOG_TEST_DATABASE_URL con el esquema migrado"]
async fn provider_usage_survives_invalid_generated_json() {
    let _guard = DATABASE.lock().await;
    let db = PgPool::connect(&env::var("GLYPHLOG_TEST_DATABASE_URL").unwrap())
        .await
        .unwrap();
    let user = Uuid::new_v4();
    sqlx::query("INSERT INTO users (id,email) VALUES ($1,$2)")
        .bind(user)
        .bind(format!("{user}@example.invalid"))
        .execute(&db)
        .await
        .unwrap();
    let mut request = RequestBudget::new(&db, user, IMPORT);
    let clients = crate::llm::tests::local_clients().await;
    for client in &clients {
        let result = client
            .invoke_json(&mut request, "invalid JSON", 0.3, None)
            .await;
        assert!(matches!(result, Err(crate::llm::LlmError::InvalidJson(_))));
    }
    // Una clave caducada no puede agotar el presupuesto sin haber gastado nada.
    let rejected = clients[0]
        .invoke_json(&mut request, "rejected", 0.3, None)
        .await;
    assert!(matches!(
        rejected,
        Err(crate::llm::LlmError::BedrockService(_))
    ));
    let rows: Vec<(i64, i64)> = sqlx::query_as(
        "SELECT input_tokens,output_tokens FROM ai_calls WHERE user_id=$1 ORDER BY input_tokens",
    )
    .bind(user)
    .fetch_all(&db)
    .await
    .unwrap();
    assert_eq!(rows, [(0, 0), (11, 4), (12, 5)]);
    sqlx::query("DELETE FROM ai_calls WHERE user_id=$1")
        .bind(user)
        .execute(&db)
        .await
        .unwrap();
    sqlx::query("DELETE FROM users WHERE id=$1")
        .bind(user)
        .execute(&db)
        .await
        .unwrap();
}

#[tokio::test]
#[ignore = "Requiere GLYPHLOG_TEST_DATABASE_URL con el esquema migrado"]
async fn youtube_counts_once_even_without_reaching_the_model() {
    let _guard = DATABASE.lock().await;
    let db = PgPool::connect(&env::var("GLYPHLOG_TEST_DATABASE_URL").unwrap())
        .await
        .unwrap();
    let user = Uuid::new_v4();
    sqlx::query("INSERT INTO users (id,email) VALUES ($1,$2)")
        .bind(user)
        .bind(format!("{user}@example.invalid"))
        .execute(&db)
        .await
        .unwrap();
    let count = || {
        sqlx::query_scalar::<_, i64>("SELECT count(*) FROM ai_usage WHERE user_id=$1")
            .bind(user)
            .fetch_one(&db)
    };
    count_youtube(&db, user).await.unwrap();
    let reservation = RequestBudget::new(&db, user, YOUTUBE)
        .already_counted()
        .reserve("test", 1, 1)
        .await
        .unwrap();
    assert_eq!(count().await.unwrap(), 1);
    sqlx::query("DELETE FROM ai_calls WHERE id=$1")
        .bind(reservation.id)
        .execute(&db)
        .await
        .unwrap();
    sqlx::query("DELETE FROM users WHERE id=$1")
        .bind(user)
        .execute(&db)
        .await
        .unwrap();
}

#[tokio::test]
#[ignore = "Requiere GLYPHLOG_TEST_DATABASE_URL con el esquema migrado"]
async fn an_import_paused_halfway_returns_what_was_already_paid() {
    use crate::{import_input::ParseRequest, import_service};
    let _guard = DATABASE.lock().await;
    let db = PgPool::connect(&env::var("GLYPHLOG_TEST_DATABASE_URL").unwrap())
        .await
        .unwrap();
    let user = Uuid::new_v4();
    sqlx::query("INSERT INTO users (id,email) VALUES ($1,$2)")
        .bind(user)
        .bind(format!("{user}@example.invalid"))
        .execute(&db)
        .await
        .unwrap();
    // Cabe un bloque (unos 0,025 de reserva), pero no dos.
    let spend = Uuid::new_v4();
    sqlx::query(
        "INSERT INTO ai_calls(id,user_id,kind,model,input_tokens,output_tokens,cost_usd)
         VALUES ($1,$2,'import','test',1,1,$3)",
    )
    .bind(spend)
    .bind(user)
    .bind(DailyCaps::load().user - Decimal::new(37, 3))
    .execute(&db)
    .await
    .unwrap();
    let lines: Vec<_> = (0..60).map(|n| format!("Título {n}")).collect();
    let request =
        ParseRequest::parse(serde_json::json!({"source":"text","content":lines.join("\n")}))
            .unwrap();
    let [bedrock, _] = crate::llm::tests::local_clients().await;

    let response = import_service::parse(&db, &bedrock, user, request)
        .await
        .unwrap_or_else(|error| panic!("{error:?}"));

    // El segundo aviso es por lo que el modelo de prueba devuelve, que no son obras.
    assert_eq!(response.warnings.len(), 2, "{:?}", response.warnings);
    assert!(response.warnings[0].contains("bloques 2 a 2"));
    sqlx::query("DELETE FROM ai_calls WHERE id=$1 OR user_id=$2")
        .bind(spend)
        .bind(user)
        .execute(&db)
        .await
        .unwrap();
    sqlx::query("DELETE FROM users WHERE id=$1")
        .bind(user)
        .execute(&db)
        .await
        .unwrap();
}

#[tokio::test]
#[ignore = "Requiere GLYPHLOG_TEST_DATABASE_URL con el esquema migrado"]
async fn daily_budgets_cap_each_user_and_the_whole_app_atomically() {
    let _guard = DATABASE.lock().await;
    let db = database().await;
    let user = new_user(&db).await;
    let other = new_user(&db).await;
    let prices = Prices::load();
    let bound = prices.cost(100, 10);
    let request = |user, caps| RequestBudget {
        daily: caps,
        ..RequestBudget::new(&db, user, CHAT)
    };
    let roomy = Decimal::from(1_000);

    // Del usuario: dos peticiones suyas a la vez y sitio para una.
    let caps = DailyCaps {
        total: roomy,
        user: bound,
    };
    let (mut a, mut b) = (request(user, caps), request(user, caps));
    let (left, right) = tokio::join!(a.reserve("test", 100, 10), b.reserve("test", 100, 10));
    assert!(matches!(
        (left, right),
        (Ok(_), Err(ApiError::GlyphAiDailyCap)) | (Err(ApiError::GlyphAiDailyCap), Ok(_))
    ));
    // La rechazada tampoco gasta cupo de peticiones.
    let used: i64 = sqlx::query_scalar("SELECT count(*) FROM ai_usage WHERE user_id = $1")
        .bind(user)
        .fetch_one(&db)
        .await
        .unwrap();
    assert_eq!(used, 1);

    // De toda la aplicación: dos usuarios a la vez y sitio para uno.
    let (total, _) = spent_last_day(&mut db.acquire().await.unwrap(), user)
        .await
        .unwrap();
    let caps = DailyCaps {
        total: total + bound,
        user: roomy,
    };
    let (mut a, mut b) = (request(user, caps), request(other, caps));
    let (left, right) = tokio::join!(a.reserve("test", 100, 10), b.reserve("test", 100, 10));
    assert!(matches!(
        (left, right),
        (Ok(_), Err(ApiError::GlyphAiDailyCap)) | (Err(ApiError::GlyphAiDailyCap), Ok(_))
    ));

    // Con los topes por defecto, quien ya gastó 1 USD hoy no sigue; a las 24 horas, sí.
    let spender = new_user(&db).await;
    let call = Uuid::new_v4();
    sqlx::query(
        "INSERT INTO ai_calls(id,user_id,kind,model,input_tokens,output_tokens,cost_usd)
         VALUES ($1,$2,'chat','test',1,1,1)",
    )
    .bind(call)
    .bind(spender)
    .execute(&db)
    .await
    .unwrap();
    let mut spent_today = RequestBudget::new(&db, spender, CHAT);
    assert!(matches!(
        spent_today.reserve("test", 100, 10).await,
        Err(ApiError::GlyphAiDailyCap)
    ));
    assert!(matches!(
        check_budget(&db, spender).await,
        Err(ApiError::GlyphAiDailyCap)
    ));
    sqlx::query("UPDATE ai_calls SET created_at = now() - interval '25 hours' WHERE id = $1")
        .bind(call)
        .execute(&db)
        .await
        .unwrap();
    assert!(check_budget(&db, spender).await.is_ok());
    assert!(spent_today.reserve("test", 100, 10).await.is_ok());

    sqlx::query("DELETE FROM ai_calls WHERE user_id = ANY($1)")
        .bind([user, other, spender])
        .execute(&db)
        .await
        .unwrap();
    sqlx::query("DELETE FROM users WHERE id = ANY($1)")
        .bind([user, other, spender])
        .execute(&db)
        .await
        .unwrap();
}

#[tokio::test]
#[ignore = "Requiere GLYPHLOG_TEST_DATABASE_URL con el esquema migrado"]
async fn youtube_analyses_have_their_own_daily_quota() {
    let _guard = DATABASE.lock().await;
    let db = database().await;
    let user = new_user(&db).await;
    let add = |kind: &'static str, hours: i32| {
        sqlx::query(
            "INSERT INTO ai_usage (id, user_id, kind, created_at)
             VALUES ($1, $2, $3, now() - make_interval(hours => $4))",
        )
        .bind(Uuid::new_v4())
        .bind(user)
        .bind(kind)
        .bind(hours)
        .execute(&db)
    };
    // Ni las de otro tipo ni las de anteayer cuentan.
    add(CHAT, 1).await.unwrap();
    add(YOUTUBE, 25).await.unwrap();
    for _ in 0..4 {
        add(YOUTUBE, 1).await.unwrap();
    }
    count_youtube(&db, user).await.unwrap();

    let sixth = count_youtube(&db, user).await;

    assert!(matches!(
        sixth,
        Err(ApiError::Provider(StatusCode::TOO_MANY_REQUESTS, detail))
            if detail.contains("5 análisis de YouTube")
    ));
    sqlx::query("DELETE FROM users WHERE id = $1")
        .bind(user)
        .execute(&db)
        .await
        .unwrap();
}
