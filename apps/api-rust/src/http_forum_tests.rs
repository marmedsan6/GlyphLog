//! Foro con cuentas y publicaciones exclusivas de cada prueba, en la misma base que el resto.
//!
//! La portada y la lista cuentan todo el foro, así que cada prueba vacía lo que dejó la anterior
//! y espera su turno: dos a la vez se pisarían.
use super::*;
use sqlx::Executor;

const ME: &str = "/api/v1/users/me";
const POSTS: &str = "/api/v1/forum/posts";
const OVERVIEW: &str = "/api/v1/forum/overview";
const INBOX: &str = "/api/v1/inbox";
const EXPORT: &str = "/api/v1/users/me/export";

static FORUM: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());

fn external() -> String {
    (Uuid::new_v4().as_u128() % 10_u128.pow(30)).to_string()
}

fn write(section: &str, title: &str, text: &str) -> Value {
    json!({"section": section, "title": title, "text": text, "entry_id": null})
}

fn with_work(title: &str, entry: Uuid) -> Value {
    json!({"section": "questions", "title": title, "text": "cuerpo que no debe salir",
        "entry_id": entry})
}

fn reply(text: &str) -> Value {
    json!({"text": text})
}

fn block_path(session: &Session) -> String {
    format!("/api/v1/blocks/{}", name_of(session))
}

fn id_of(value: &Value) -> String {
    value["id"].as_str().unwrap().to_owned()
}

fn post_path(post: &Value) -> String {
    format!("{POSTS}/{}", id_of(post))
}

fn replies_path(post: &Value) -> String {
    format!("{}/replies", post_path(post))
}

fn reply_path(reply: &Value) -> String {
    format!("/api/v1/forum/replies/{}", id_of(reply))
}

fn vote_path(post: &Value) -> String {
    format!("{}/vote", post_path(post))
}

fn report_post_path(post: &Value) -> String {
    format!("{}/report", post_path(post))
}

fn report_reply_path(reply: &Value) -> String {
    format!("{}/report", reply_path(reply))
}

fn resolve_path(target: &Value) -> String {
    format!("{INBOX}/forum-reports/{}/resolve", id_of(target))
}

async fn with_admin() -> (Api, Session) {
    let db = database().await;
    let admin_id = new_user(&db).await;
    let api = Api::with(AccountConfig {
        admin_user_id: Some(admin_id),
        ..unlimited()
    })
    .await;
    let admin = Session {
        id: admin_id,
        token: token_for(admin_id),
    };
    api.forum_confirm(&admin).await;
    (api, admin)
}

fn name_of(session: &Session) -> String {
    session.id.simple().to_string()[..20].to_string()
}

impl Api {
    /// Cuenta con nombre de usuario y correo confirmado: la que ya puede participar.
    async fn forum_member(&self) -> Session {
        let session = self.session().await;
        self.forum_confirm(&session).await;
        session
    }

    async fn forum_confirm(&self, session: &Session) {
        sqlx::query("UPDATE users SET username = $2, email_verified = true WHERE id = $1")
            .bind(session.id)
            .bind(name_of(session))
            .execute(&self.db)
            .await
            .unwrap();
    }

    /// Entrada vinculada al catálogo y con progreso de sobra para comentarla.
    async fn forum_commentable(&self, user: &Session, external: &str) -> Uuid {
        sqlx::query_scalar(
            "INSERT INTO entries(id, user_id, title, type, status, external_source, external_id,
                progress_unit, current_progress)
             VALUES(gen_random_uuid(), $1, $2, 'anime', 'watching', 'anilist', $3, 'episodes', 3)
             RETURNING id",
        )
        .bind(user.id)
        .bind(format!("Obra {external} de {}", name_of(user)))
        .bind(external)
        .fetch_one(&self.db)
        .await
        .unwrap()
    }

    async fn forum_comment(&self, user: &Session, entry: Uuid, text: &str) -> Value {
        let (status, comment) = self
            .put(
                &format!("/api/v1/entries/{entry}/comment"),
                &user.token,
                json!({"text": text, "recommended": true}),
            )
            .await;
        assert_eq!(status, 200, "{comment}");
        comment
    }

    /// El foro entero se cuenta: una prueba por vez y sin restos de la anterior.
    async fn clean_forum(&self) -> tokio::sync::MutexGuard<'static, ()> {
        let guard = FORUM.lock().await;
        self.db
            .execute("DELETE FROM forum_posts; DELETE FROM forum_reports")
            .await
            .unwrap();
        guard
    }

    /// Entrada propia con la obra y la portada que se le digan. Sin vínculo, `external` es `None`.
    async fn forum_entry(
        &self,
        user: &Session,
        external: Option<&str>,
        cover: Option<&str>,
    ) -> Uuid {
        let title = format!("Obra {} de {}", external.unwrap_or("suelta"), name_of(user));
        sqlx::query_scalar(
            "INSERT INTO entries(id, user_id, title, type, status, external_source, external_id,
                cover_image, progress_unit, current_progress)
             VALUES(gen_random_uuid(), $1, $2, 'anime', 'watching', $3, $4, $5, 'episodes', 1)
             RETURNING id",
        )
        .bind(user.id)
        .bind(title)
        .bind(external.map(|_| "anilist"))
        .bind(external)
        .bind(cover)
        .fetch_one(&self.db)
        .await
        .unwrap()
    }

    async fn forum_post(&self, user: &Session, body: Value) -> Value {
        let (status, post) = self.post(POSTS, &user.token, body).await;
        assert_eq!(status, 201, "{post}");
        post
    }

    async fn forum_reply(&self, user: &Session, post: &Value, text: &str) -> Value {
        let (status, reply) = self
            .post(&replies_path(post), &user.token, reply(text))
            .await;
        assert_eq!(status, 201, "{reply}");
        reply
    }

    /// Las denuncias del foro que enseña el buzón ahora.
    async fn forum_pending(&self, admin: &Session) -> Vec<Value> {
        let (status, body) = self.get(INBOX, &admin.token).await;
        assert_eq!(status, 200, "{body}");
        body["forum_reports"].as_array().unwrap().clone()
    }

    async fn forum_report(&self, admin: &Session, target: &Value) -> Value {
        self.forum_pending(admin)
            .await
            .into_iter()
            .find(|report| report["id"] == target["id"])
            .unwrap_or_else(|| panic!("sin denuncias sobre {}", id_of(target)))
    }

    /// Resuelve hasta la última denuncia que enseña ahora el buzón.
    async fn settle_forum(&self, admin: &Session, target: &Value, action: &str) -> StatusCode {
        let seen = self
            .forum_pending(admin)
            .await
            .into_iter()
            .find(|report| report["id"] == target["id"])
            .map_or(json!("2000-01-01T00:00:00Z"), |report| {
                report["created_at"].clone()
            });
        self.post(
            &resolve_path(target),
            &admin.token,
            json!({"action": action, "seen_until": seen}),
        )
        .await
        .0
    }
}

/// Las cuatro formas de escribir en el foro, con el estado que devuelve cada una.
async fn attempts_to_write(api: &Api, user: &Session, post: &Value) -> Vec<(StatusCode, Value)> {
    vec![
        api.post(POSTS, &user.token, write("questions", "x", ""))
            .await,
        api.post(&replies_path(post), &user.token, reply("x")).await,
        api.put(&post_path(post), &user.token, write("questions", "x", ""))
            .await,
        api.put(&vote_path(post), &user.token, json!({})).await,
    ]
}

#[tokio::test]
#[ignore = "Requiere GLYPHLOG_TEST_DATABASE_URL con el esquema migrado"]
async fn publicar_editar_y_borrar_lo_propio_y_lo_ajeno() {
    let api = Api::start().await;
    let _only = api.clean_forum().await;
    let a = api.forum_member().await;
    let b = api.forum_member().await;
    // Cada intento inválido gasta un hueco del límite: se hace con una cuenta nueva.
    for invalid in [
        write("general", "Un título", "Un texto"),
        write("questions", "", "Un texto"),
        write("questions", &"ñ".repeat(121), "Un texto"),
        write("questions", "Dos\nlíneas", "Un texto"),
        write("questions", "Un\ttabulador", "Un texto"),
        write("questions", "|| ||", "Un texto"),
        write("questions", "Un título", &"ñ".repeat(4001)),
        write("questions", "Un título", "Un\u{1}control"),
    ] {
        let user = api.forum_member().await;
        let (status, body) = api.post(POSTS, &user.token, invalid.clone()).await;
        assert_eq!(status, 422, "{invalid} {body}");
    }
    let post = api
        .forum_post(
            &a,
            write(
                "questions",
                "  ¿Por dónde empiezo?  ",
                "  Texto\r\ncon salto  ",
            ),
        )
        .await;
    assert_eq!(post["title"], "¿Por dónde empiezo?");
    assert_eq!(post["text"], "Texto\ncon salto");
    assert_eq!(post["section"], "questions");
    assert_eq!(post["own"], true);
    assert_eq!(post["author"]["username"], name_of(&a));
    assert_eq!(post["votes"], 0);
    assert_eq!(post["voted"], false);
    assert_eq!(post["replies"], 0);
    assert!(post["last_reply"].is_null());
    assert!(post["edited_at"].is_null());
    assert!(post["work"].is_null());
    let text = post.to_string();
    for forbidden in ["email", "user_id", &a.id.to_string()] {
        assert!(!text.contains(forbidden), "{forbidden} en {text}");
    }
    // Lo ajeno no se edita ni se borra: responde igual que lo que no existe.
    let path = post_path(&post);
    assert_eq!(
        api.put(&path, &b.token, write("questions", "mío", ""))
            .await
            .0,
        404
    );
    assert_eq!(api.delete(&path, &b.token).await.0, 404);
    let seen_by_b = api.get(&path, &b.token).await.1;
    let mut expected = post.clone();
    expected["own"] = json!(false);
    assert_eq!(seen_by_b, expected);
    let edited = api
        .put(&path, &a.token, write("games", "Otro título", ""))
        .await
        .1;
    assert_eq!(edited["id"], post["id"]);
    assert_eq!(edited["created_at"], post["created_at"]);
    assert_eq!(edited["section"], "games");
    assert_eq!(edited["title"], "Otro título");
    // El texto de una publicación puede ir vacío.
    assert_eq!(edited["text"], "");
    assert!(edited["edited_at"].is_string());
    let mut expected = edited.clone();
    expected["own"] = json!(false);
    assert_eq!(api.get(&path, &b.token).await.1, expected);
    assert_eq!(api.get(&path, &a.token).await.1, edited);
    let unknown = format!("{POSTS}/{}", Uuid::new_v4());
    assert_eq!(api.get(&unknown, &a.token).await.0, 404);
    assert_eq!(
        api.put(&unknown, &a.token, write("questions", "x", ""))
            .await
            .0,
        404
    );
    assert_eq!(api.delete(&unknown, &a.token).await.0, 404);
    assert_eq!(
        api.get(&format!("{POSTS}/no-es-un-id"), &a.token).await.0,
        422
    );
    assert_eq!(api.delete(&path, &a.token).await.0, 204);
    assert_eq!(api.delete(&path, &a.token).await.0, 404);
    assert_eq!(api.get(&path, &a.token).await.0, 404);
}

#[tokio::test]
#[ignore = "Requiere GLYPHLOG_TEST_DATABASE_URL con el esquema migrado"]
async fn la_obra_enlazada_es_propia_vinculada_y_sobrevive_a_la_entrada() {
    let api = Api::start().await;
    let _only = api.clean_forum().await;
    let a = api.forum_member().await;
    let b = api.forum_member().await;
    let work = external();
    let own = api
        .forum_entry(&a, Some(&work), Some("/uploads/covers/a.webp"))
        .await;
    let title = format!("Obra {work} de {}", name_of(&a));
    let post = api.forum_post(&a, with_work("Con obra", own)).await;
    // Una portada subida no se copia: desaparece al borrar la entrada.
    assert_eq!(post["work"]["cover_image"], Value::Null);
    assert_eq!(post["work"]["type"], "anime");
    assert_eq!(post["work"]["external_source"], "anilist");
    assert_eq!(post["work"]["external_id"], work);
    assert_eq!(post["work"]["title"], title);
    assert_eq!(post["work"]["entry_id"], own.to_string());
    // Quien mira ve su entrada para la misma obra, no la de nadie más.
    let theirs = api.forum_entry(&b, Some(&work), None).await;
    let seen = api.get(&post_path(&post), &b.token).await.1;
    assert_eq!(seen["work"]["entry_id"], theirs.to_string());
    assert_eq!(seen["own"], false);
    let stranger = api.forum_member().await;
    assert!(api.get(&post_path(&post), &stranger.token).await.1["work"]["entry_id"].is_null());
    // Solo se enlaza una entrada propia y vinculada al catálogo.
    let borrowed = api.forum_member().await;
    assert_eq!(
        api.post(
            POSTS,
            &borrowed.token,
            json!({"section":"questions","title":"Ajena",
            "text":"","entry_id":theirs})
        )
        .await
        .0,
        404
    );
    let loose = api.forum_entry(&borrowed, None, None).await;
    assert_eq!(
        api.post(
            POSTS,
            &borrowed.token,
            json!({"section":"questions","title":"Suelta",
            "text":"","entry_id":loose})
        )
        .await
        .0,
        422
    );
    // La portada de un catálogo sí se guarda.
    let catalog = api
        .forum_entry(&a, Some(&external()), Some("https://s4.anilist.co/f.jpg"))
        .await;
    let covered = api.forum_post(&a, with_work("Con portada", catalog)).await;
    assert_eq!(
        covered["work"]["cover_image"],
        "https://s4.anilist.co/f.jpg"
    );
    // `keep_work` deja la obra que había y no mira la entrada.
    let kept = api
        .put(
            &post_path(&post),
            &a.token,
            json!({"section":"questions","title":"Editada","text":"más","entry_id":catalog,
                "keep_work": true}),
        )
        .await
        .1;
    assert_eq!(kept["work"], post["work"]);
    let dropped = api
        .put(
            &post_path(&post),
            &a.token,
            json!({"section":"questions","title":"Editada","text":"más","entry_id":null,
                "keep_work": false}),
        )
        .await
        .1;
    assert!(dropped["work"].is_null());
    // En POST no hace nada: sin entrada, la publicación va sin obra.
    let fresh = api
        .forum_post(
            &a,
            json!({"section":"questions","title":"Sin obra aunque diga que sí",
            "text":"","entry_id":null,"keep_work":true}),
        )
        .await;
    assert!(fresh["work"].is_null());
    // Borrar la entrada no toca la publicación.
    sqlx::query("DELETE FROM entries WHERE id = $1")
        .bind(own)
        .execute(&api.db)
        .await
        .unwrap();
    let after = api.get(&post_path(&post), &b.token).await.1;
    assert_eq!(after["title"], "Editada");
    assert!(after["work"].is_null(), "{after}");
    let covered_after = api.get(&post_path(&covered), &a.token).await.1;
    assert_eq!(covered_after["work"]["title"], covered["work"]["title"]);
    assert_eq!(covered_after["work"]["entry_id"], catalog.to_string());
}

#[tokio::test]
#[ignore = "Requiere GLYPHLOG_TEST_DATABASE_URL con el esquema migrado"]
async fn respuestas_de_la_mas_antigua_a_la_mas_nueva_y_su_autor() {
    let api = Api::start().await;
    let _only = api.clean_forum().await;
    let author = api.forum_member().await;
    let b = api.forum_member().await;
    let post = api
        .forum_post(&author, write("questions", "Un hilo", ""))
        .await;
    let first = api.forum_reply(&b, &post, "  Primera\r\nrespuesta ").await;
    assert_eq!(first["text"], "Primera\nrespuesta");
    assert_eq!(first["by_post_author"], false);
    assert!(first["edited_at"].is_null());
    let second = api.forum_reply(&author, &post, "Segunda").await;
    assert_eq!(second["by_post_author"], true);
    let page = api.get(&replies_path(&post), &b.token).await.1;
    assert_eq!(page["total"], 2);
    assert_eq!(page["total_pages"], 1);
    assert_eq!(page["page"], 1);
    assert_eq!(page["limit"], 50);
    assert_eq!(page["replies"][0]["id"], first["id"]);
    assert_eq!(page["replies"][1]["id"], second["id"]);
    // «own» lo decide quien mira.
    assert_eq!(page["replies"][0]["own"], true);
    assert_eq!(page["replies"][1]["own"], false);
    // El recuento y la última respuesta van en la publicación.
    let seen = api.get(&post_path(&post), &b.token).await.1;
    assert_eq!(seen["replies"], 2);
    assert_eq!(seen["last_reply"]["username"], name_of(&author));
    assert_eq!(seen["last_reply"]["created_at"], second["created_at"]);
    let first_page = api
        .get(&format!("{}?limit=1&page=1", replies_path(&post)), &b.token)
        .await
        .1;
    let last_page = api
        .get(&format!("{}?limit=1&page=2", replies_path(&post)), &b.token)
        .await
        .1;
    let empty_page = api
        .get(&format!("{}?limit=1&page=3", replies_path(&post)), &b.token)
        .await
        .1;
    assert_eq!(first_page["total_pages"], 2);
    assert_eq!(first_page["replies"][0]["id"], first["id"]);
    assert_eq!(last_page["replies"][0]["id"], second["id"]);
    assert_eq!(empty_page["replies"], json!([]));
    assert_eq!(empty_page["total"], 2);
    for invalid in ["", "   ", "|| ||", &"ñ".repeat(1001), "a\u{0}b"] {
        let (status, body) = api
            .post(&replies_path(&post), &b.token, reply(invalid))
            .await;
        assert_eq!(status, 422, "{invalid:?} {body}");
    }
    assert_eq!(
        api.get(&format!("{}?limit=101", replies_path(&post)), &b.token)
            .await
            .0,
        422
    );
    assert_eq!(
        api.get(&format!("{}?page=0", replies_path(&post)), &b.token)
            .await
            .0,
        422
    );
    // Editar y borrar lo propio; lo ajeno, no.
    assert_eq!(
        api.put(&reply_path(&first), &author.token, reply("x"))
            .await
            .0,
        404
    );
    assert_eq!(api.delete(&reply_path(&first), &author.token).await.0, 404);
    let edited = api
        .put(&reply_path(&first), &b.token, reply("Primera, ampliada"))
        .await
        .1;
    assert_eq!(edited["id"], first["id"]);
    assert_eq!(edited["created_at"], first["created_at"]);
    assert!(edited["edited_at"].is_string());
    assert_eq!(edited["text"], "Primera, ampliada");
    assert_eq!(api.delete(&reply_path(&first), &b.token).await.0, 204);
    assert_eq!(api.delete(&reply_path(&first), &b.token).await.0, 404);
    assert_eq!(api.get(&replies_path(&post), &b.token).await.1["total"], 1);
    // Borrar la publicación se lleva sus respuestas.
    assert_eq!(api.delete(&post_path(&post), &author.token).await.0, 204);
    let left: i64 = sqlx::query_scalar("SELECT count(*) FROM forum_replies WHERE post_id = $1")
        .bind(id_of(&post).parse::<Uuid>().unwrap())
        .fetch_one(&api.db)
        .await
        .unwrap();
    assert_eq!(left, 0);
    assert_eq!(api.get(&replies_path(&post), &b.token).await.0, 404);
}

#[tokio::test]
#[ignore = "Requiere GLYPHLOG_TEST_DATABASE_URL con el esquema migrado"]
async fn votos_uno_por_persona_solo_positivos_y_no_a_lo_propio() {
    let api = Api::start().await;
    let _only = api.clean_forum().await;
    let author = api.forum_member().await;
    let b = api.forum_member().await;
    let c = api.forum_member().await;
    let post = api
        .forum_post(&author, write("questions", "Danos tu voto", ""))
        .await;
    assert_eq!(
        api.put(&vote_path(&post), &author.token, json!({})).await.0,
        403
    );
    assert_eq!(api.delete(&vote_path(&post), &author.token).await.0, 403);
    // Repetible sin error: uno por persona.
    for _ in 0..2 {
        assert_eq!(api.put(&vote_path(&post), &b.token, json!({})).await.0, 204);
    }
    let seen = api.get(&post_path(&post), &b.token).await.1;
    assert_eq!(seen["votes"], 1);
    assert_eq!(seen["voted"], true);
    let other = api.get(&post_path(&post), &c.token).await.1;
    assert_eq!(other["votes"], 1);
    assert_eq!(other["voted"], false);
    for _ in 0..2 {
        assert_eq!(api.delete(&vote_path(&post), &b.token).await.0, 204);
    }
    assert_eq!(api.get(&post_path(&post), &b.token).await.1["votes"], 0);
    // Lo que no cuenta como voto no se vota.
    let unknown = format!("{POSTS}/{}", Uuid::new_v4());
    assert_eq!(
        api.put(&format!("{unknown}/vote"), &b.token, json!({}))
            .await
            .0,
        404
    );
    assert_eq!(
        api.delete(&format!("{unknown}/vote"), &b.token).await.0,
        404
    );
    // Los votos de una cuenta suspendida no cuentan, y esa cuenta ya no vota.
    assert_eq!(api.put(&vote_path(&post), &c.token, json!({})).await.0, 204);
    assert_eq!(api.get(&post_path(&post), &b.token).await.1["votes"], 1);
    sqlx::query("UPDATE users SET suspended_at = now() WHERE id = $1")
        .bind(c.id)
        .execute(&api.db)
        .await
        .unwrap();
    assert_eq!(api.get(&post_path(&post), &b.token).await.1["votes"], 0);
    let (status, body) = api.put(&vote_path(&post), &c.token, json!({})).await;
    assert_eq!(status, 403);
    assert_eq!(body["detail"], "Tu cuenta está suspendida.");
}

#[tokio::test]
#[ignore = "Requiere GLYPHLOG_TEST_DATABASE_URL con el esquema migrado"]
async fn secciones_mine_los_dos_ordenes_y_la_paginacion() {
    let api = Api::start().await;
    let _only = api.clean_forum().await;
    let a = api.forum_member().await;
    let b = api.forum_member().await;
    let first = api.forum_post(&a, write("questions", "Uno", "")).await;
    let second = api.forum_post(&a, write("questions", "Dos", "")).await;
    let third = api.forum_post(&a, write("games", "Tres", "")).await;
    let theirs = api.forum_post(&b, write("questions", "De b", "")).await;
    // Lo recién publicado va delante.
    let recent = api.get(&format!("{POSTS}?sort=recent"), &a.token).await.1;
    assert_eq!(recent["total"], 4);
    assert_eq!(recent["total_pages"], 1);
    assert_eq!(recent["posts"][0]["id"], theirs["id"]);
    assert_eq!(recent["posts"][3]["id"], first["id"]);
    // Populares: un voto pesa más que la antigüedad, y a igualdad manda lo nuevo.
    assert_eq!(
        api.put(&vote_path(&third), &b.token, json!({})).await.0,
        204
    );
    let popular = api.get(&format!("{POSTS}?sort=popular"), &a.token).await.1;
    assert_eq!(popular["posts"][0]["id"], third["id"]);
    assert_eq!(popular["posts"][1]["id"], theirs["id"]);
    assert_eq!(popular["posts"][2]["id"], second["id"]);
    assert_eq!(popular["total"], 4);
    let default = api.get(POSTS, &a.token).await.1;
    assert_eq!(default, popular);
    // Mis publicaciones y la sección.
    let mine = api.get(&format!("{POSTS}?mine=true"), &a.token).await.1;
    assert_eq!(mine["total"], 3);
    assert!(
        mine["posts"]
            .as_array()
            .unwrap()
            .iter()
            .all(|post| post["own"] == true)
    );
    let section = api
        .get(&format!("{POSTS}?section=questions&mine=true"), &a.token)
        .await
        .1;
    assert_eq!(section["total"], 2);
    assert_eq!(
        section["posts"]
            .as_array()
            .unwrap()
            .iter()
            .map(|p| p["id"].clone())
            .collect::<Vec<_>>(),
        vec![second["id"].clone(), first["id"].clone()]
    );
    let empty = api
        .get(&format!("{POSTS}?section=series_movies"), &a.token)
        .await
        .1;
    assert_eq!(empty["total"], 0);
    assert_eq!(empty["posts"], json!([]));
    assert_eq!(empty["total_pages"], 0);
    // Paginación estable.
    let page = api
        .get(&format!("{POSTS}?sort=recent&limit=2&page=2"), &a.token)
        .await
        .1;
    assert_eq!(page["limit"], 2);
    assert_eq!(page["page"], 2);
    assert_eq!(page["total_pages"], 2);
    assert_eq!(page["total"], 4);
    assert_eq!(page["posts"][0]["id"], second["id"]);
    assert_eq!(page["posts"][1]["id"], first["id"]);
    let beyond = api
        .get(&format!("{POSTS}?sort=recent&limit=2&page=9"), &a.token)
        .await
        .1;
    assert_eq!(beyond["posts"], json!([]));
    // Filtros que no valen.
    for invalid in [
        "section=general",
        "sort=nuevas",
        "mine=sí",
        "limit=51",
        "limit=0",
        "page=0",
    ] {
        assert_eq!(
            api.get(&format!("{POSTS}?{invalid}"), &a.token).await.0,
            422,
            "{invalid}"
        );
    }
    // La portada cuenta lo mismo que la lista.
    let overview = api.get(OVERVIEW, &a.token).await.1;
    assert_eq!(overview["total"], 4);
    assert_eq!(overview["mine"], 3);
    let sections = overview["sections"].as_array().unwrap();
    let expected: Vec<&str> = vec![
        "questions",
        "recommendations",
        "anime_manga",
        "games",
        "series_movies",
        "glyphlog",
    ];
    assert_eq!(
        sections
            .iter()
            .map(|s| s["section"].as_str().unwrap())
            .collect::<Vec<_>>(),
        expected
    );
    assert_eq!(sections[0]["count"], 3);
    assert_eq!(sections[3]["count"], 1);
    assert_eq!(sections[1]["count"], 0);
    assert_eq!(overview["works"], json!([]));
}

#[tokio::test]
#[ignore = "Requiere GLYPHLOG_TEST_DATABASE_URL con el esquema migrado"]
async fn se_habla_de_las_obras_de_lo_que_se_ve_sin_repetir() {
    let api = Api::start().await;
    let _only = api.clean_forum().await;
    let a = api.forum_member().await;
    let b = api.forum_member().await;
    let work = external();
    let mut posts = Vec::new();
    // a publica la misma obra dos veces y tres más; b, dos más.
    for index in 0..7 {
        let user = if index < 5 { &a } else { &b };
        let entry = if index == 1 {
            api.forum_entry(&a, Some(&work), None).await
        } else {
            api.forum_entry(user, Some(&external()), None).await
        };
        posts.push(
            api.forum_post(user, with_work(&format!("Obra {index}"), entry))
                .await,
        );
    }
    let overview = api.get(OVERVIEW, &a.token).await.1;
    let shown = overview["works"].as_array().unwrap();
    assert_eq!(shown.len(), 6, "{overview}");
    // Primero la publicación más reciente, y la obra repetida solo una vez.
    assert_eq!(shown[0]["post_id"], posts[6]["id"]);
    // La obra repetida se enseña una vez, con la publicación más reciente que la tiene.
    assert!(
        !shown.iter().any(|work| work["post_id"] == posts[0]["id"]),
        "{overview}"
    );
    assert!(
        shown.iter().any(|work| work["post_id"] == posts[1]["id"]),
        "{overview}"
    );
    assert_eq!(shown[0]["work"]["title"], posts[6]["work"]["title"]);
    // Cada obra lleva la entrada de quien mira, si la tiene.
    let own = api.get(&post_path(&posts[0]), &a.token).await.1;
    assert_eq!(own["work"]["entry_id"], posts[0]["work"]["entry_id"]);
    assert!(!own["work"]["entry_id"].is_null());
    // b todavía no tiene esa obra: la ve sin entrada propia.
    let stranger = api.get(&post_path(&posts[0]), &b.token).await.1;
    assert!(stranger["work"]["entry_id"].is_null());
    // En cuanto la añade a su colección, la lista y el detalle le dan su entrada.
    let first_work = posts[0]["work"]["external_id"].as_str().unwrap().to_owned();
    let their_entry = api.forum_entry(&b, Some(&first_work), None).await;
    let listed = api
        .get(&format!("{POSTS}?section=questions"), &b.token)
        .await
        .1;
    let from_list = listed["posts"]
        .as_array()
        .unwrap()
        .iter()
        .find(|post| post["id"] == posts[0]["id"])
        .cloned()
        .unwrap();
    assert_eq!(from_list["work"]["entry_id"], their_entry.to_string());
    let mine = api.get(&post_path(&posts[0]), &a.token).await.1;
    assert_eq!(mine["work"]["entry_id"], posts[0]["work"]["entry_id"]);
    assert_ne!(mine["work"]["entry_id"], their_entry.to_string());
}

#[tokio::test]
#[ignore = "Requiere GLYPHLOG_TEST_DATABASE_URL con el esquema migrado"]
async fn un_bloqueo_esconde_a_los_dos_en_lista_detalle_respuestas_y_recuentos() {
    let api = Api::start().await;
    let _only = api.clean_forum().await;
    let a = api.forum_member().await;
    let b = api.forum_member().await;
    let c = api.forum_member().await;
    let work = external();
    let a_entry = api
        .forum_entry(&a, Some(&work), Some("https://images.igdb.com/a.jpg"))
        .await;
    let a_title = format!("Obra {work} de {}", name_of(&a));
    let post_a = api.forum_post(&a, with_work("De a", a_entry)).await;
    let post_b = api.forum_post(&b, write("questions", "De b", "")).await;
    let post_c = api.forum_post(&c, write("questions", "De c", "")).await;
    let reply_a = api.forum_reply(&a, &post_c, "responde a c").await;
    let reply_b = api.forum_reply(&b, &post_c, "también responde a c").await;
    // Antes del bloqueo, c lo ve todo.
    let page = api.get(POSTS, &c.token).await.1;
    assert_eq!(page["total"], 3);
    assert_eq!(page["posts"][0]["replies"], 2);
    assert_eq!(page["posts"][0]["last_reply"]["username"], name_of(&b));
    let overview = api.get(OVERVIEW, &c.token).await.1;
    assert_eq!(overview["works"].as_array().unwrap().len(), 1);
    assert_eq!(overview["works"][0]["work"]["title"], a_title);
    assert_eq!(api.put(&block_path(&a), &b.token, json!({})).await.0, 204);
    // b no ve a a, ni a ve a b: en cualquier sentido.
    for (me, hidden_post, hidden_reply) in [(&b, &post_a, &reply_a), (&a, &post_b, &reply_b)] {
        assert_eq!(api.get(OVERVIEW, &me.token).await.1["total"], 2);
        let page = api.get(POSTS, &me.token).await.1;
        assert_eq!(page["total"], 2);
        assert!(!page.to_string().contains(&id_of(hidden_post)));
        assert_eq!(api.get(&post_path(hidden_post), &me.token).await.0, 404);
        assert_eq!(api.get(&replies_path(hidden_post), &me.token).await.0, 404);
        assert_eq!(
            api.put(&vote_path(hidden_post), &me.token, json!({}))
                .await
                .0,
            404
        );
        assert_eq!(
            api.post(
                &report_post_path(hidden_post),
                &me.token,
                json!({"reason":"spam"})
            )
            .await
            .0,
            404
        );
        assert_eq!(
            api.post(&replies_path(hidden_post), &me.token, reply("no"))
                .await
                .0,
            404
        );
        assert_eq!(
            api.post(
                &report_reply_path(hidden_reply),
                &me.token,
                json!({"reason":"spam"})
            )
            .await
            .0,
            404
        );
        assert_eq!(
            api.put(&reply_path(hidden_reply), &me.token, reply("no"))
                .await
                .0,
            404
        );
        // El hilo de c pierde la respuesta de la otra persona.
        let thread = api.get(&replies_path(&post_c), &me.token).await.1;
        assert_eq!(thread["total"], 1);
        assert!(!thread.to_string().contains(&id_of(hidden_reply)));
        assert_eq!(
            api.get(&post_path(&post_c), &me.token).await.1["replies"],
            1
        );
        // La obra de a solo sigue en «Se habla de» para su propio autor.
        let works = api.get(OVERVIEW, &me.token).await.1;
        if me.id == b.id {
            assert_eq!(works["works"], json!([]));
            assert!(!works.to_string().contains(&a_title));
        } else {
            assert_eq!(works["works"][0]["work"]["title"], a_title);
        }
        // Lo propio sigue viéndose.
        let own = if me.id == a.id { &post_a } else { &post_b };
        assert_eq!(api.get(&post_path(own), &me.token).await.0, 200);
    }
    // c no bloqueó a nadie y nadie lo bloqueó: sigue viéndolo todo.
    assert_eq!(api.get(POSTS, &c.token).await.1["total"], 3);
    assert_eq!(
        api.get(OVERVIEW, &c.token).await.1["works"]
            .as_array()
            .unwrap()
            .len(),
        1
    );
    assert_eq!(api.get(&post_path(&post_c), &c.token).await.1["replies"], 2);
    // Al desbloquear vuelve todo, menos lo borrado.
    assert_eq!(api.delete(&block_path(&a), &b.token).await.0, 204);
    assert_eq!(api.get(POSTS, &c.token).await.1["total"], 3);
    assert_eq!(api.get(&post_path(&post_c), &c.token).await.1["replies"], 2);
    assert_eq!(api.get(&post_path(&post_a), &b.token).await.0, 200);
}

#[tokio::test]
#[ignore = "Requiere GLYPHLOG_TEST_DATABASE_URL con el esquema migrado"]
async fn una_suspension_esconde_el_foro_sin_borrarlo_y_lo_propio_sigue_ahi() {
    let api = Api::start().await;
    let _only = api.clean_forum().await;
    let author = api.forum_member().await;
    let b = api.forum_member().await;
    let work = external();
    let entry = api.forum_entry(&author, Some(&work), None).await;
    let post = api
        .forum_post(&author, with_work("Publicación", entry))
        .await;
    let second = api
        .forum_post(&author, write("questions", "Otra", ""))
        .await;
    api.forum_reply(&author, &second, "responde a lo suyo")
        .await;
    let support = api.forum_post(&b, write("questions", "De b", "")).await;
    sqlx::query("UPDATE users SET suspended_at = now() WHERE id = $1")
        .bind(author.id)
        .execute(&api.db)
        .await
        .unwrap();
    // Para los demás, lo suyo desaparece de todas partes.
    assert_eq!(api.get(POSTS, &b.token).await.1["total"], 1);
    assert_eq!(api.get(&post_path(&post), &b.token).await.0, 404);
    assert_eq!(api.get(&replies_path(&second), &b.token).await.0, 404);
    assert_eq!(api.get(OVERVIEW, &b.token).await.1["works"], json!([]));
    assert_eq!(api.get(OVERVIEW, &b.token).await.1["total"], 1);
    assert_eq!(
        api.get(OVERVIEW, &b.token).await.1["sections"]
            .as_array()
            .unwrap()[0]["count"],
        1
    );
    // Su autor sigue viendo lo suyo, y lo de los demás, y puede borrarlo.
    let mine = api.get(POSTS, &author.token).await.1;
    assert_eq!(mine["total"], 3);
    let own_posts = mine["posts"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|post| post["own"] == true)
        .count();
    assert_eq!(own_posts, 2);
    assert_eq!(api.get(&post_path(&post), &author.token).await.0, 200);
    assert_eq!(
        api.get(&replies_path(&second), &author.token).await.1["total"],
        1
    );
    // Y no puede publicar, responder ni votar.
    for (status, body) in [
        api.post(POSTS, &author.token, write("questions", "x", ""))
            .await,
        api.post(&replies_path(&support), &author.token, reply("x"))
            .await,
        api.put(&vote_path(&support), &author.token, json!({}))
            .await,
        api.put(
            &post_path(&post),
            &author.token,
            write("questions", "x", ""),
        )
        .await,
    ] {
        assert_eq!(status, 403);
        assert_eq!(body["detail"], "Tu cuenta está suspendida.");
    }
    // Al quitar la suspensión vuelve todo, menos lo borrado.
    assert_eq!(api.delete(&post_path(&post), &author.token).await.0, 204);
    sqlx::query("UPDATE users SET suspended_at = NULL WHERE id = $1")
        .bind(author.id)
        .execute(&api.db)
        .await
        .unwrap();
    assert_eq!(api.get(POSTS, &b.token).await.1["total"], 2);
    assert_eq!(api.get(&post_path(&post), &b.token).await.0, 404);
    assert_eq!(api.get(&post_path(&second), &b.token).await.0, 200);
    assert_eq!(api.get(&post_path(&second), &b.token).await.1["replies"], 1);
}

#[tokio::test]
#[ignore = "Requiere GLYPHLOG_TEST_DATABASE_URL con el esquema migrado"]
async fn sin_correo_confirmado_o_sin_nombre_se_lee_pero_no_se_escribe() {
    let api = Api::start().await;
    let _only = api.clean_forum().await;
    let author = api.forum_member().await;
    let post = api
        .forum_post(&author, write("questions", "Se lee", ""))
        .await;
    let reply_value = api.forum_reply(&author, &post, "respuesta").await;
    let raw = api.session().await;
    // Leer sí se puede.
    for path in [POSTS, OVERVIEW] {
        assert_eq!(api.get(path, &raw.token).await.0, 200);
    }
    assert_eq!(api.get(&post_path(&post), &raw.token).await.0, 200);
    assert_eq!(api.get(&replies_path(&post), &raw.token).await.0, 200);
    for (status, body) in attempts_to_write(&api, &raw, &post).await {
        assert_eq!(status, 403);
        assert_eq!(body["detail"], "Confirma tu correo para participar.");
    }
    // Denunciar solo pide sesión, como en los comentarios.
    assert_eq!(
        api.post(
            &report_post_path(&post),
            &raw.token,
            json!({"reason":"spam"})
        )
        .await
        .0,
        204
    );
    assert_eq!(
        api.post(
            &report_reply_path(&reply_value),
            &raw.token,
            json!({"reason":"spam"})
        )
        .await
        .0,
        204
    );
    sqlx::query("UPDATE users SET email_verified = true WHERE id = $1")
        .bind(raw.id)
        .execute(&api.db)
        .await
        .unwrap();
    for (status, body) in attempts_to_write(&api, &raw, &post).await {
        assert_eq!(status, 403);
        assert_eq!(
            body["detail"],
            "Elige un nombre de usuario para participar."
        );
    }
    // El permiso manda sobre la validación del texto.
    assert_eq!(
        api.post(POSTS, &raw.token, write("questions", "", ""))
            .await
            .0,
        403
    );
    // Con nombre y correo, ya participa.
    api.forum_confirm(&raw).await;
    assert_eq!(api.forum_reply(&raw, &post, "ahora sí").await["own"], true);
}

#[tokio::test]
#[ignore = "Requiere GLYPHLOG_TEST_DATABASE_URL con el esquema migrado"]
async fn cada_limite_frena_su_racha() {
    let api = Api::start().await;
    let _only = api.clean_forum().await;
    let a = api.forum_member().await;
    let b = api.forum_member().await;
    let c = api.forum_member().await;
    let d = api.forum_member().await;
    let mut posts = Vec::new();
    for _ in 0..5 {
        posts.push(api.forum_post(&a, write("questions", "Una más", "")).await);
    }
    assert_eq!(
        api.post(POSTS, &a.token, write("questions", "La sexta", ""))
            .await
            .0,
        429
    );
    // 20 respuestas por hora y cuenta.
    for _ in 0..20 {
        api.forum_reply(&b, &posts[0], "una respuesta").await;
    }
    assert_eq!(
        api.post(
            &replies_path(&posts[0]),
            &b.token,
            reply("la vigésima primera")
        )
        .await
        .0,
        429
    );
    // 20 ediciones, compartidas entre publicaciones y respuestas.
    let own = api.forum_post(&c, write("questions", "Mía", "")).await;
    let edited = api.forum_reply(&c, &own, "mía también").await;
    for _ in 0..10 {
        assert_eq!(
            api.put(
                &post_path(&own),
                &c.token,
                write("questions", "editada", "")
            )
            .await
            .0,
            200
        );
        assert_eq!(
            api.put(&reply_path(&edited), &c.token, reply("editada"))
                .await
                .0,
            200
        );
    }
    assert_eq!(
        api.put(&post_path(&own), &c.token, write("questions", "otra", ""))
            .await
            .0,
        429
    );
    assert_eq!(
        api.put(&reply_path(&edited), &c.token, reply("otra"))
            .await
            .0,
        429
    );
    // 120 votos: poner y quitar cuentan lo mismo.
    for index in 0..120 {
        let status = if index % 2 == 0 {
            api.put(&vote_path(&posts[0]), &d.token, json!({})).await.0
        } else {
            api.delete(&vote_path(&posts[0]), &d.token).await.0
        };
        assert_eq!(status, 204, "voto {index}");
    }
    assert_eq!(
        api.put(&vote_path(&posts[0]), &d.token, json!({})).await.0,
        429
    );
    assert_eq!(api.delete(&vote_path(&posts[0]), &d.token).await.0, 429);
    // Las 20 denuncias son las mismas que las de los comentarios.
    let reporter = api.forum_member().await;
    for _ in 0..20 {
        assert_eq!(
            api.post(
                &report_post_path(&posts[2]),
                &reporter.token,
                json!({"reason":"spam"})
            )
            .await
            .0,
            204
        );
    }
    assert_eq!(
        api.post(
            &report_post_path(&posts[3]),
            &reporter.token,
            json!({"reason":"spam"})
        )
        .await
        .0,
        429
    );
    let work = external();
    let entry = api.forum_commentable(&b, &work).await;
    let comment = api.forum_comment(&b, entry, "un comentario").await;
    assert_eq!(
        api.post(
            &format!("/api/v1/comments/{}/report", id_of(&comment)),
            &reporter.token,
            json!({"reason":"spam"})
        )
        .await
        .0,
        429
    );
}

#[tokio::test]
#[ignore = "Requiere GLYPHLOG_TEST_DATABASE_URL con el esquema migrado"]
async fn las_denuncias_del_foro_llegan_al_buzon_con_su_copia() {
    let (api, admin) = with_admin().await;
    let _only = api.clean_forum().await;
    let author = api.forum_member().await;
    let b = api.forum_member().await;
    let c = api.forum_member().await;
    let d = api.forum_member().await;
    let post = api
        .forum_post(&author, write("questions", "El título", "El cuerpo"))
        .await;
    let reply_value = api.forum_reply(&author, &post, "una respuesta").await;
    // Lo propio no se denuncia.
    assert_eq!(
        api.post(
            &report_post_path(&post),
            &author.token,
            json!({"reason":"spam"})
        )
        .await
        .0,
        404
    );
    assert_eq!(
        api.post(
            &report_reply_path(&reply_value),
            &author.token,
            json!({"reason":"spam"})
        )
        .await
        .0,
        404
    );
    for (reporter, reason) in [(&b, "spam"), (&c, "insults")] {
        let (status, body) = api
            .post(
                &report_post_path(&post),
                &reporter.token,
                json!({"reason":reason}),
            )
            .await;
        assert_eq!(status, 204, "{body}");
    }
    let report = api.forum_report(&admin, &post).await;
    assert_eq!(report["kind"], "post");
    assert_eq!(report["author"]["username"], name_of(&author));
    assert_eq!(report["texts"], json!(["El título\n\nEl cuerpo"]));
    assert_eq!(report["reasons"], json!(["insults", "spam"]));
    assert_eq!(report["reporters"], 2);
    assert_eq!(report["post_id"], post["id"]);
    assert_eq!(report["post_title"], "El título");
    assert_eq!(report["exists"], true);
    assert_eq!(report["post_exists"], true);
    assert_eq!(report["replies"], 1);
    assert!(!report.to_string().contains(&author.id.to_string()));
    // Lo que el buzón enseña ahora, para resolver solo eso después.
    let seen = report["created_at"].clone();
    // Denunciar la respuesta es otra cosa, en la misma publicación.
    assert_eq!(
        api.post(
            &report_reply_path(&reply_value),
            &b.token,
            json!({"reason":"spoiler"})
        )
        .await
        .0,
        204
    );
    let report = api.forum_report(&admin, &reply_value).await;
    assert_eq!(report["kind"], "reply");
    assert_eq!(report["texts"], json!(["una respuesta"]));
    assert_eq!(report["reasons"], json!(["spoiler"]));
    assert_eq!(report["reporters"], 1);
    assert_eq!(report["post_id"], post["id"]);
    assert_eq!(report["post_title"], "El título");
    assert_eq!(report["exists"], true);
    assert_eq!(report["replies"], 1);
    // Solo quien administra abre el buzón.
    assert_eq!(api.get(INBOX, &author.token).await.0, 403);
    assert_eq!(
        api.post(
            &resolve_path(&post),
            &author.token,
            json!({"action":"dismiss","seen_until":report["created_at"]})
        )
        .await
        .0,
        403
    );
    // Una copia por versión: editar no cambia la prueba anterior.
    api.put(
        &post_path(&post),
        &author.token,
        write("questions", "El título nuevo", "El cuerpo nuevo"),
    )
    .await;
    for reporter in [&b, &c] {
        assert_eq!(
            api.post(
                &report_post_path(&post),
                &reporter.token,
                json!({"reason":"spam"})
            )
            .await
            .0,
            204
        );
    }
    let report = api.forum_report(&admin, &post).await;
    assert_eq!(
        report["texts"],
        json!([
            "El título nuevo\n\nEl cuerpo nuevo",
            "El título\n\nEl cuerpo"
        ])
    );
    // Resolver solo se lleva lo que ya se había leído.
    assert_eq!(
        api.post(
            &resolve_path(&post),
            &admin.token,
            json!({"action":"dismiss","seen_until":seen})
        )
        .await
        .0,
        204
    );
    let pending = api.forum_report(&admin, &post).await;
    assert_eq!(
        pending["texts"],
        json!(["El título nuevo\n\nEl cuerpo nuevo"])
    );
    assert_eq!(pending["reporters"], 2);
    // Descartar no borra nada.
    assert_eq!(api.settle_forum(&admin, &post, "dismiss").await, 204);
    assert_eq!(api.get(&post_path(&post), &author.token).await.0, 200);
    assert!(
        !api.forum_pending(&admin)
            .await
            .iter()
            .any(|report| report["id"] == post["id"])
    );
    // Lo que llega después sigue pendiente. Repetir la misma versión no añade copia, así que
    // lo hace otra persona.
    assert_eq!(
        api.post(
            &report_post_path(&post),
            &d.token,
            json!({"reason":"other"})
        )
        .await
        .0,
        204
    );
    assert_eq!(
        api.forum_report(&admin, &post).await["texts"]
            .as_array()
            .unwrap()
            .len(),
        1
    );
    // Borrar lo denunciado deja la denuncia sin objetivo, pero la prueba sigue.
    assert_eq!(api.delete(&post_path(&post), &author.token).await.0, 204);
    let report = api.forum_report(&admin, &post).await;
    assert_eq!(report["exists"], false);
    assert_eq!(report["post_exists"], false);
    assert_eq!(report["replies"], 0);
    assert_eq!(
        report["texts"],
        json!(["El título nuevo\n\nEl cuerpo nuevo"])
    );
    assert_eq!(api.settle_forum(&admin, &post, "delete").await, 204);
    assert!(
        !api.forum_pending(&admin)
            .await
            .iter()
            .any(|report| report["id"] == post["id"])
    );
    // La denuncia de la respuesta sigue esperando: resolver una no toca la otra.
    assert!(
        api.forum_pending(&admin)
            .await
            .iter()
            .any(|report| report["id"] == reply_value["id"])
    );
}

#[tokio::test]
#[ignore = "Requiere GLYPHLOG_TEST_DATABASE_URL con el esquema migrado"]
async fn resolver_una_denuncia_borra_o_suspende_lo_denunciado() {
    let (api, admin) = with_admin().await;
    let _only = api.clean_forum().await;
    let author = api.forum_member().await;
    let b = api.forum_member().await;
    let report = json!({"reason":"spam"});
    let post = api
        .forum_post(&author, write("questions", "Para borrar", "cuerpo"))
        .await;
    let survivor = api
        .forum_post(&author, write("questions", "Se queda", ""))
        .await;
    api.forum_reply(&b, &post, "una respuesta").await;
    assert_eq!(
        api.post(&report_post_path(&post), &b.token, report.clone())
            .await
            .0,
        204
    );
    assert_eq!(api.settle_forum(&admin, &post, "delete").await, 204);
    // Borrar se lleva la publicación y sus respuestas, no las demás.
    assert_eq!(api.get(&post_path(&post), &author.token).await.0, 404);
    let left: i64 = sqlx::query_scalar("SELECT count(*) FROM forum_replies WHERE post_id = $1")
        .bind(id_of(&post).parse::<Uuid>().unwrap())
        .fetch_one(&api.db)
        .await
        .unwrap();
    assert_eq!(left, 0);
    assert_eq!(api.get(&post_path(&survivor), &author.token).await.0, 200);
    // Lo mismo con una respuesta suelta.
    let thread = api
        .forum_post(&author, write("questions", "Hilo", ""))
        .await;
    let reply_value = api.forum_reply(&b, &thread, "sobra").await;
    assert_eq!(
        api.post(
            &report_reply_path(&reply_value),
            &author.token,
            report.clone()
        )
        .await
        .0,
        204
    );
    assert_eq!(api.settle_forum(&admin, &reply_value, "delete").await, 204);
    assert_eq!(
        api.get(&replies_path(&thread), &author.token).await.1["total"],
        0
    );
    assert_eq!(api.get(&post_path(&thread), &author.token).await.0, 200);
    // Suspender borra lo denunciado y esconde lo demás.
    assert_eq!(
        api.post(&report_post_path(&survivor), &b.token, report.clone())
            .await
            .0,
        204
    );
    assert_eq!(api.settle_forum(&admin, &survivor, "suspend").await, 204);
    assert_eq!(api.get(&post_path(&survivor), &b.token).await.0, 404);
    assert_eq!(api.get(ME, &author.token).await.1["suspended"], true);
    assert_eq!(api.get(&post_path(&thread), &b.token).await.0, 404);
    // Y no se puede suspender a quien administra.
    let protected = api
        .forum_post(&admin, write("questions", "De admin", ""))
        .await;
    assert_eq!(
        api.post(&report_post_path(&protected), &b.token, report)
            .await
            .0,
        204
    );
    assert_eq!(api.settle_forum(&admin, &protected, "suspend").await, 403);
    assert_eq!(api.get(ME, &admin.token).await.1["suspended"], false);
    assert_eq!(api.get(&post_path(&protected), &b.token).await.0, 200);
}

#[tokio::test]
#[ignore = "Requiere GLYPHLOG_TEST_DATABASE_URL con el esquema migrado"]
async fn un_token_de_dispositivo_no_abre_el_foro() {
    let api = Api::start().await;
    let _only = api.clean_forum().await;
    let owner = api.forum_member().await;
    let post = api
        .forum_post(&owner, write("questions", "Con sesión web", ""))
        .await;
    let (_, companion) = api.companion(&owner).await;
    assert_eq!(api.get(POSTS, &companion).await.0, 401);
    assert_eq!(api.get(OVERVIEW, &companion).await.0, 401);
    assert_eq!(api.get(&post_path(&post), &companion).await.0, 401);
    assert_eq!(
        api.post(POSTS, &companion, write("questions", "x", ""))
            .await
            .0,
        401
    );
    assert_eq!(
        api.put(&vote_path(&post), &companion, json!({})).await.0,
        401
    );
}

#[tokio::test]
#[ignore = "Requiere GLYPHLOG_TEST_DATABASE_URL con el esquema migrado"]
async fn la_descarga_incluye_el_foro_y_la_baja_se_lo_lleva() {
    let api = Api::start().await;
    let _only = api.clean_forum().await;
    let a = api.forum_member().await;
    let b = api.forum_member().await;
    let work = external();
    let entry = api.forum_entry(&a, Some(&work), None).await;
    let post = api
        .forum_post(&a, write("questions", "Mía", "texto mío"))
        .await;
    let with_work = api.forum_post(&a, with_work("Con obra", entry)).await;
    let reply_value = api.forum_reply(&b, &post, "respuesta de b").await;
    assert_eq!(api.put(&vote_path(&post), &b.token, json!({})).await.0, 204);
    assert_eq!(
        api.post(
            &report_post_path(&with_work),
            &b.token,
            json!({"reason":"other"})
        )
        .await
        .0,
        204
    );
    let data = api.get(EXPORT, &a.token).await.1;
    assert_eq!(data["complete"], true);
    assert_eq!(data["forum_posts"].as_array().unwrap().len(), 2);
    assert_eq!(data["forum_posts"][0]["title"], "Mía");
    assert_eq!(data["forum_posts"][0]["text"], "texto mío");
    assert_eq!(
        data["forum_posts"][1]["work_title"],
        with_work["work"]["title"]
    );
    assert_eq!(data["forum_replies"], json!([]));
    assert_eq!(data["forum_votes"], json!([]));
    assert_eq!(data["forum_reports"], json!([]));
    let theirs = api.get(EXPORT, &b.token).await.1;
    assert_eq!(theirs["forum_replies"][0]["text"], "respuesta de b");
    assert_eq!(theirs["forum_replies"][0]["post_id"], post["id"]);
    assert_eq!(theirs["forum_votes"][0]["post_id"], post["id"]);
    assert_eq!(theirs["forum_reports"][0]["target_id"], with_work["id"]);
    assert_eq!(theirs["forum_reports"][0]["kind"], "post");
    // La copia del texto ajeno no viaja en la descarga de quien denunció.
    let report = theirs["forum_reports"][0].to_string();
    assert!(!report.contains("text"), "{report}");
    assert!(!report.contains("title"), "{report}");
    assert!(!report.contains("cuerpo que no debe salir"), "{report}");
    // Borrar la cuenta se lleva lo suyo y las respuestas de otros a sus publicaciones.
    let request = api
        .request(Method::DELETE, ME, &a.token)
        .json(&json!({"confirmation":"BORRAR"}));
    assert_eq!(send(request).await.0, 204);
    let left: i64 = sqlx::query_scalar(
        "SELECT (SELECT count(*) FROM forum_posts) + (SELECT count(*) FROM forum_replies)
            + (SELECT count(*) FROM forum_votes) + (SELECT count(*) FROM forum_reports)",
    )
    .fetch_one(&api.db)
    .await
    .unwrap();
    assert_eq!(left, 0);
    // La respuesta de b estaba en una publicación de a: se va con ella.
    assert_eq!(
        api.get(EXPORT, &b.token).await.1["forum_replies"],
        json!([])
    );
    assert_eq!(theirs["forum_replies"][0]["id"], reply_value["id"]);
}
