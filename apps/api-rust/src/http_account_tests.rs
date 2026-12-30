//! Perfil, avatar y estadísticas.

use std::{fs, io::Cursor};

use image::{ImageFormat, RgbImage};

use super::*;

const ME: &str = "/api/v1/users/me";
const AVATAR: &str = "/api/v1/users/me/avatar";

fn dicebear(id: Uuid) -> String {
    format!("https://api.dicebear.com/9.x/pixel-art/svg?seed={id}")
}

#[tokio::test]
#[ignore = "Requiere GLYPHLOG_TEST_DATABASE_URL con el esquema migrado"]
async fn the_profile_validates_and_keeps_usernames_unique() {
    let api = Api::start().await;
    let user = api.session().await;
    let other = api.session().await;
    let name = format!("a_b{}", &Uuid::new_v4().simple().to_string()[..12]);
    let third = api.session().await;
    assert_eq!(
        api.patch(ME, &third.token, json!({"username":name.replace('_', "x")}))
            .await
            .0,
        StatusCode::OK
    );

    let (status, profile) = api.get(ME, &user.token).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(profile["avatar_url"], dicebear(user.id));
    assert!(profile["username"].is_null() && profile["bio"].is_null());

    let (status, profile) = api
        .patch(
            ME,
            &user.token,
            json!({"username": name.to_uppercase(), "bio": "  Hola  "}),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{profile}");
    assert_eq!(profile["username"], name);
    assert_eq!(profile["bio"], "Hola");
    // Repetir el nombre propio no es un conflicto y cambiar la bio no toca el nombre.
    let (status, profile) = api.patch(ME, &user.token, json!({"username": name})).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(profile["bio"], "Hola");
    for empty in [json!(""), json!("  "), Value::Null] {
        api.patch(ME, &user.token, json!({"bio":"Texto"})).await;
        let (status, profile) = api.patch(ME, &user.token, json!({"bio":empty})).await;
        assert_eq!(status, StatusCode::OK);
        assert!(profile["bio"].is_null());
        assert!(api.get(ME, &user.token).await.1["bio"].is_null());
    }
    let (_, profile) = api.patch(ME, &user.token, json!({"bio": "Adiós"})).await;
    assert_eq!(profile["username"], name);
    assert_eq!(profile["bio"], "Adiós");

    let (status, body) = api
        .patch(ME, &other.token, json!({"username": name.to_uppercase()}))
        .await;
    assert_eq!(status, StatusCode::CONFLICT);
    assert_eq!(body["detail"], "Este nombre de usuario ya está en uso");
    assert!(api.get(ME, &other.token).await.1["username"].is_null());

    for body in [
        json!({"username": "ab"}),
        json!({"username": "a".repeat(21)}),
        json!({"username": "con espacio"}),
        json!({"username": "ñandú"}),
        json!({"bio": "b".repeat(501)}),
    ] {
        let (status, response) = api.patch(ME, &user.token, body.clone()).await;
        assert_eq!(
            status,
            StatusCode::UNPROCESSABLE_ENTITY,
            "{body:.40} {response}"
        );
    }
    assert_eq!(api.get(ME, &user.token).await.1["username"], name);
}

#[tokio::test]
#[ignore = "Requiere GLYPHLOG_TEST_DATABASE_URL con el esquema migrado"]
async fn an_avatar_is_stored_replaced_and_deleted() {
    let api = Api::start().await;
    let user = api.session().await;
    let png = |shade: u8| {
        let mut bytes = Cursor::new(Vec::new());
        RgbImage::from_pixel(4, 4, image::Rgb([shade; 3]))
            .write_to(&mut bytes, ImageFormat::Png)
            .unwrap();
        bytes.into_inner()
    };
    let upload = |content: Vec<u8>| {
        let api = &api;
        let token = user.token.clone();
        async move { api.upload(AVATAR, &token, &[], "avatar", &content).await }
    };

    // Borrar sin tener avatar no falla.
    let (status, profile) = api.delete(AVATAR, &user.token).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(profile["avatar_url"], dicebear(user.id));

    let (status, body) = upload(b"no es una imagen".to_vec()).await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "{body}");

    let (status, body) = upload(png(0)).await;
    assert_eq!(status, StatusCode::OK, "{body}");
    let url = body["avatar_url"].as_str().unwrap().to_owned();
    assert!(url.starts_with("/uploads/avatars/"), "{url}");
    let file = url.trim_start_matches('/').to_owned();
    let first = fs::read(&file).unwrap();
    assert_eq!(api.get(ME, &user.token).await.1["avatar_url"], url);

    let (status, body) = upload(png(255)).await;
    assert_eq!(status, StatusCode::OK, "{body}");
    let replaced = body["avatar_url"].as_str().unwrap().trim_start_matches('/');
    assert_ne!(fs::read(replaced).unwrap(), first);

    let (status, profile) = api.delete(AVATAR, &user.token).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(profile["avatar_url"], dicebear(user.id));
    assert!(!fs::exists(replaced).unwrap());
}

/// (título, tipo, estado, nota, unidad, progreso, meses de antigüedad)
type Row = (
    &'static str,
    &'static str,
    &'static str,
    Option<f64>,
    &'static str,
    f64,
    i32,
);

async fn insert(db: &PgPool, user: Uuid, row: Row) -> Uuid {
    let (title, kind, status, rating, unit, progress, months_ago) = row;
    let id = Uuid::new_v4();
    sqlx::query(
        "INSERT INTO entries
             (id, user_id, title, type, status, rating, progress_unit, current_progress, created_at)
         VALUES ($1, $2, $3, $4::entry_type, $5::entry_status, $6, $7::progress_unit, $8,
                 now() - make_interval(months => $9))",
    )
    .bind(id)
    .bind(user)
    .bind(title)
    .bind(kind)
    .bind(status)
    .bind(rating)
    .bind(unit)
    .bind(progress)
    .bind(months_ago)
    .execute(db)
    .await
    .unwrap();
    id
}

async fn event(db: &PgPool, entry: Uuid, days_ago: i32) {
    sqlx::query(
        "INSERT INTO progress_events
             (id, entry_id, current_value, unit, source, event_type, recorded_at)
         VALUES ($1, $2, 1, 'hours', 'web', 'update', now() - make_interval(days => $3))",
    )
    .bind(Uuid::new_v4())
    .bind(entry)
    .bind(days_ago)
    .execute(db)
    .await
    .unwrap();
}

#[tokio::test]
#[ignore = "Requiere GLYPHLOG_TEST_DATABASE_URL con el esquema migrado"]
async fn stats_summarize_only_the_own_collection() {
    let api = Api::start().await;
    let user = api.session().await;
    let path = "/api/v1/stats/overview";

    let (status, empty) = api.get(path, &user.token).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(empty["total_entries"], 0);
    assert_eq!(empty["avg_rating"], 0.0);
    assert_eq!(empty["completion_rate"], 0.0);
    assert_eq!(empty["current_streak_days"], 0);
    assert_eq!(empty["entries_by_month"], json!([]));
    assert_eq!(
        empty["by_type"],
        json!({"anime": 0, "manga": 0, "game": 0, "series": 0, "movie": 0})
    );

    // Datos de otro usuario que no deben contar.
    let other = api.session().await;
    let foreign = insert(
        &api.db,
        other.id,
        ("Ajena", "game", "completed", Some(1.0), "hours", 99.0, 0),
    )
    .await;
    event(&api.db, foreign, 0).await;

    let rows: [Row; 4] = [
        ("A", "anime", "completed", Some(8.0), "episodes", 12.0, 0),
        ("B", "anime", "watching", Some(5.5), "episodes", 3.0, 0),
        ("C", "game", "completed", None, "hours", 10.5, 0),
        (
            "D",
            "manga",
            "plan_to_watch",
            Some(10.0),
            "chapters",
            0.0,
            24,
        ),
    ];
    let mut ids = Vec::new();
    for row in rows {
        ids.push(insert(&api.db, user.id, row).await);
    }
    // Racha: hoy y ayer. El hueco de anteayer la corta.
    for days_ago in [0, 0, 1, 3] {
        event(&api.db, ids[0], days_ago).await;
    }

    let (status, stats) = api.get(path, &user.token).await;
    assert_eq!(status, StatusCode::OK, "{stats}");
    assert_eq!(stats["total_entries"], 4);
    assert_eq!(
        stats["by_type"],
        json!({"anime": 2, "manga": 1, "game": 1, "series": 0, "movie": 0})
    );
    assert_eq!(
        stats["by_status"],
        json!({"watching": 1, "completed": 2, "on_hold": 0, "dropped": 0, "plan_to_watch": 1})
    );
    let average = stats["avg_rating"].as_f64().unwrap();
    assert!((average - 23.5 / 3.0).abs() < 1e-9, "{average}");
    assert_eq!(
        stats["avg_rating_by_type"],
        json!({"anime": 6.75, "manga": 10.0, "game": 0.0, "series": 0.0, "movie": 0.0})
    );
    assert_eq!(stats["completion_rate"], 50.0);
    assert_eq!(
        stats["completion_rate_by_type"],
        json!({"anime": 50.0, "manga": 0.0, "game": 100.0, "series": 0.0, "movie": 0.0})
    );
    // 5,5 redondea a 6 y las diez notas posibles aparecen siempre.
    assert_eq!(
        stats["rating_distribution"],
        json!({"1": 0, "2": 0, "3": 0, "4": 0, "5": 0, "6": 1, "7": 0, "8": 1, "9": 0, "10": 1})
    );
    assert_eq!(
        stats["total_progress"],
        json!({"episodes": 15.0, "hours": 10.5, "chapters": 0.0})
    );
    // Solo el último año, agrupado por mes.
    let month: String = sqlx::query_scalar("SELECT to_char(now(), 'YYYY-MM')")
        .fetch_one(&api.db)
        .await
        .unwrap();
    assert_eq!(stats["entries_by_month"], json!([[month, 3]]));
    assert_eq!(stats["current_streak_days"], 2);
}

fn plain_png(width: u32, height: u32) -> Vec<u8> {
    let mut bytes = Cursor::new(Vec::new());
    RgbImage::from_pixel(width, height, image::Rgb([7; 3]))
        .write_to(&mut bytes, ImageFormat::Png)
        .unwrap();
    bytes.into_inner()
}

#[tokio::test]
#[ignore = "Requiere GLYPHLOG_TEST_DATABASE_URL con el esquema migrado"]
async fn un_avatar_con_demasiados_pixeles_se_rechaza_sin_decodificarlo() {
    let api = Api::start().await;
    let user = api.session().await;
    for (width, height) in [(4097, 1), (1, 4097), (6000, 6000)] {
        let (status, body) = api
            .upload(
                AVATAR,
                &user.token,
                &[],
                "avatar",
                &plain_png(width, height),
            )
            .await;
        assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "{body}");
        assert!(
            body["detail"]
                .as_str()
                .unwrap()
                .contains("demasiado grande"),
            "{body}"
        );
    }
    // El límite justo y una foto de móvil de 12 MP entran.
    for (width, height) in [(4096, 8), (4032, 3024)] {
        let (status, body) = api
            .upload(
                AVATAR,
                &user.token,
                &[],
                "avatar",
                &plain_png(width, height),
            )
            .await;
        assert_eq!(status, StatusCode::OK, "{body}");
    }
    api.delete(AVATAR, &user.token).await;
}

#[tokio::test]
#[ignore = "Requiere GLYPHLOG_TEST_DATABASE_URL con el esquema migrado"]
async fn codificar_un_avatar_espera_turno_sin_bloquear_la_cuenta() {
    let api = Api::start().await;
    let user = api.session().await;
    let turns = crate::image_upload::ENCODERS.acquire_many(2).await.unwrap();
    let image = plain_png(4, 4);
    let upload = api.upload(AVATAR, &user.token, &[], "avatar", &image);
    let meanwhile = async {
        tokio::time::sleep(std::time::Duration::from_millis(500)).await;
        // Mientras espera turno no hay transacción abierta: la fila sigue libre.
        sqlx::query("SELECT id FROM users WHERE id = $1 FOR UPDATE NOWAIT")
            .bind(user.id)
            .execute(&api.db)
            .await
            .unwrap();
        assert!(api.get(ME, &user.token).await.1["avatar_url"] == dicebear(user.id));
        drop(turns);
    };
    let ((status, body), ()) = tokio::join!(upload, meanwhile);
    assert_eq!(status, StatusCode::OK, "{body}");
    api.delete(AVATAR, &user.token).await;
}

#[tokio::test]
#[ignore = "Requiere GLYPHLOG_TEST_DATABASE_URL con el esquema migrado"]
async fn las_subidas_de_imagenes_tienen_limite_por_cuenta() {
    let api = Api::start().await;
    let user = api.session().await;
    let other = api.session().await;
    let image = plain_png(4, 4);
    for _ in 0..20 {
        let (status, body) = api.upload(AVATAR, &user.token, &[], "avatar", &image).await;
        assert_eq!(status, StatusCode::OK, "{body}");
    }
    let (status, _) = api.upload(AVATAR, &user.token, &[], "avatar", &image).await;
    assert_eq!(status, StatusCode::TOO_MANY_REQUESTS);
    let (status, body) = api
        .upload(AVATAR, &other.token, &[], "avatar", &image)
        .await;
    assert_eq!(status, StatusCode::OK, "{body}");

    // Las portadas llevan su propia cuenta, al subirlas sueltas o con la entrada.
    let fields = [
        ("title", "Límite"),
        ("type", "game"),
        ("status", "watching"),
    ];
    let (status, entry) = api
        .upload(
            "/api/v1/entries/",
            &user.token,
            &fields,
            "cover_image",
            &image,
        )
        .await;
    assert_eq!(status, StatusCode::CREATED, "{entry}");
    let cover = format!("/api/v1/entries/{}/cover", entry["id"].as_str().unwrap());
    for _ in 0..19 {
        let (status, body) = api
            .upload(&cover, &user.token, &[], "cover_image", &image)
            .await;
        assert_eq!(status, StatusCode::OK, "{body}");
    }
    let (status, _) = api
        .upload(&cover, &user.token, &[], "cover_image", &image)
        .await;
    assert_eq!(status, StatusCode::TOO_MANY_REQUESTS);
    api.delete(AVATAR, &user.token).await;
    api.delete(AVATAR, &other.token).await;
}
