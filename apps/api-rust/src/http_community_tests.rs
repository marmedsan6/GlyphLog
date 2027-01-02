//! Comunidad con cuentas y obras exclusivas de cada prueba, en la misma base que el resto.
use super::*;

const ME: &str = "/api/v1/users/me";
const FRIENDS: &str = "/api/v1/friends";
const REQUEST: &str = "/api/v1/friends/requests";
const INBOX: &str = "/api/v1/inbox";

impl Session {
    fn name(&self) -> String {
        self.id.simple().to_string()[..20].to_string()
    }
    fn profile(&self) -> String {
        format!("/api/v1/users/{}", self.name().to_uppercase())
    }
    fn friend(&self) -> String {
        format!("{FRIENDS}/{}", self.name())
    }
    fn block(&self) -> String {
        format!("/api/v1/blocks/{}", self.name())
    }
}

fn work() -> String {
    (Uuid::new_v4().as_u128() % 10_u128.pow(30)).to_string()
}
fn path(id: Uuid) -> String {
    format!("/api/v1/entries/{id}/comment")
}
fn comments(id: Uuid) -> String {
    format!("{}s", path(id))
}
fn report(comment: &Value) -> String {
    format!(
        "/api/v1/comments/{}/report",
        comment["id"].as_str().unwrap()
    )
}
fn resolve(comment: &Value) -> String {
    format!(
        "{INBOX}/reports/{}/resolve",
        comment["id"].as_str().unwrap()
    )
}
fn write(text: &str) -> Value {
    json!({"text":text,"recommended":true})
}

impl Api {
    async fn member(&self) -> Session {
        let session = self.session().await;
        self.verify_member(&session).await;
        session
    }
    async fn verify_member(&self, session: &Session) {
        sqlx::query("UPDATE users SET username = $2, email_verified = true WHERE id = $1")
            .bind(session.id)
            .bind(session.name())
            .execute(&self.db)
            .await
            .unwrap();
    }
    async fn linked(&self, user: &Session, external: &str) -> Uuid {
        sqlx::query_scalar(
            "INSERT INTO entries(id, user_id, title, type, status, external_source, external_id,
                progress_unit, current_progress, notes, rating, favorited_at)
             VALUES(gen_random_uuid(), $1, $2, 'anime', 'watching', 'anilist', $3, 'episodes',
                 3, 'privado', 9, now()) RETURNING id",
        )
        .bind(user.id)
        .bind(format!("Obra de {}", user.name()))
        .bind(external)
        .fetch_one(&self.db)
        .await
        .unwrap()
    }
    async fn publish(&self, user: &Session, entry: Uuid, text: &str) -> Value {
        let (status, c) = self.put(&path(entry), &user.token, write(text)).await;
        assert_eq!(status, 200, "{c}");
        c
    }
    async fn invite(&self, from: &Session, to: &Session) -> (StatusCode, Value) {
        self.post(
            REQUEST,
            &from.token,
            json!({"username":to.name().to_uppercase()}),
        )
        .await
    }
    /// Resuelve hasta la última denuncia que enseña ahora el buzón.
    async fn settle(&self, admin: &Session, c: &Value, action: &str) -> StatusCode {
        let seen = self
            .pending(admin, c)
            .await
            .map_or(json!("2000-01-01T00:00:00Z"), |r| r["created_at"].clone());
        self.post(
            &resolve(c),
            &admin.token,
            json!({"action":action,"seen_until":seen}),
        )
        .await
        .0
    }
    async fn pending(&self, admin: &Session, c: &Value) -> Option<Value> {
        let (status, body) = self.get(INBOX, &admin.token).await;
        assert_eq!(status, 200, "{body}");
        body["reports"]
            .as_array()
            .unwrap()
            .iter()
            .find(|r| r["id"] == c["id"])
            .cloned()
    }
}

#[tokio::test]
#[ignore = "Requiere GLYPHLOG_TEST_DATABASE_URL con el esquema migrado"]
async fn minimos_exactos_y_edicion_sin_repetir_el_minimo() {
    let api = Api::start().await;
    for (kind, source, unit, total, minimum) in [
        ("anime", "anilist", "episodes", None, Some(3.0)),
        ("series", "trakt", "episodes", Some(2), Some(2.0)),
        ("series", "trakt", "episodes", None, Some(3.0)),
        ("anime", "anilist", "episodes", Some(1), Some(1.0)),
        ("manga", "anilist", "chapters", None, Some(5.0)),
        ("manga", "anilist", "chapters", Some(4), Some(4.0)),
        ("manga", "anilist", "volumes", None, Some(1.0)),
        ("game", "igdb", "hours", None, Some(2.0)),
        ("game", "igdb", "minutes", None, Some(120.0)),
        ("game", "igdb", "percentage", Some(100), None),
        ("movie", "trakt", "views", Some(1), None),
    ] {
        let user = api.member().await;
        let id = api.linked(&user, &work()).await;
        let delta = if unit == "hours" { 0.01 } else { 1.0 };
        let before = minimum.map_or_else(|| f64::from(total.unwrap()), |n| n - delta);
        sqlx::query(
            "UPDATE entries SET type = $2::text::entry_type, external_source = $3,
                progress_unit = $4::text::progress_unit,
                progress_total = $5, current_progress = $6, status = 'plan_to_watch' WHERE id = $1",
        )
        .bind(id)
        .bind(kind)
        .bind(source)
        .bind(unit)
        .bind(total)
        .bind(before)
        .execute(&api.db)
        .await
        .unwrap();
        let (status, page) = api.get(&comments(id), &user.token).await;
        assert_eq!(status, 200, "{kind} {unit} {page}");
        assert_eq!(
            page["blocker"],
            json!({"reason":"progress","minimum":minimum,"missing":minimum.map(|_|delta),"unit":minimum.map(|_|unit)}),
            "{kind} {unit}"
        );
        assert_eq!(api.put(&path(id), &user.token, write("a")).await.0, 403);
        sqlx::query(
            "UPDATE entries SET current_progress = $2, status = CASE WHEN $3 THEN
                'completed'::entry_status ELSE status END WHERE id = $1",
        )
        .bind(id)
        .bind(minimum.unwrap_or(before))
        .bind(minimum.is_none())
        .execute(&api.db)
        .await
        .unwrap();
        let c = api.publish(&user, id, "  texto\r\n||oculto||  ").await;
        assert_eq!(c["progress"], minimum.unwrap_or(before));
        assert_eq!(c["text"], "texto\n||oculto||");
        assert_eq!(c["progress_unit"], unit);
        assert!(c["edited_at"].is_null());
        sqlx::query(
            "UPDATE entries SET current_progress = 0, status = 'plan_to_watch' WHERE id = $1",
        )
        .bind(id)
        .execute(&api.db)
        .await
        .unwrap();
        let page = api.get(&comments(id), &user.token).await.1;
        assert_eq!(page["own"], c);
        assert!(page["blocker"].is_null());
        let edit = api.publish(&user, id, "cambio").await;
        assert_eq!(edit["id"], c["id"]);
        assert_eq!(edit["created_at"], c["created_at"]);
        assert!(edit["edited_at"].is_string());
        // Editar no enseña el progreso de hoy.
        assert_eq!(edit["progress"], c["progress"]);
        assert_eq!(edit["progress_unit"], c["progress_unit"]);
    }
}

#[tokio::test]
#[ignore = "Requiere GLYPHLOG_TEST_DATABASE_URL con el esquema migrado"]
async fn participacion_texto_entrada_ajena_y_vinculo_nuevo() {
    let api = Api::start().await;
    let a = api.session().await;
    let b = api.member().await;
    let external = work();
    let id = api.linked(&a, &external).await;
    let other = api.linked(&b, &external).await;
    assert_eq!(
        api.get(&comments(id), &a.token).await.1["blocker"]["reason"],
        "email"
    );
    assert_eq!(api.invite(&a, &b).await.0, 403);
    sqlx::query("UPDATE users SET email_verified = true WHERE id = $1")
        .bind(a.id)
        .execute(&api.db)
        .await
        .unwrap();
    assert_eq!(
        api.get(&comments(id), &a.token).await.1["blocker"]["reason"],
        "username"
    );
    assert_eq!(api.put(&path(id), &a.token, write("x")).await.0, 403);
    assert_eq!(api.invite(&a, &b).await.0, 403);
    api.verify_member(&a).await;
    let too_long = "ñ".repeat(1001);
    for text in ["", "  ||  || ", "a\tb", "\rabc", "\0", &too_long] {
        assert_eq!(api.put(&path(id), &a.token, write(text)).await.0, 422);
    }
    let c = api.publish(&a, id, &"ñ".repeat(1000)).await;
    assert_eq!(api.get(&comments(id), &b.token).await.0, 404);
    assert_eq!(api.put(&path(id), &b.token, write("x")).await.0, 404);
    assert_eq!(api.delete(&path(id), &b.token).await.0, 404);
    assert_eq!(
        api.post(&report(&c), &a.token, json!({"reason":"spam"}))
            .await
            .0,
        404
    );
    assert_eq!(
        api.get(&comments(other), &b.token).await.1["comments"][0],
        c
    );
    sqlx::query("UPDATE entries SET external_id = $2, current_progress = 1 WHERE id = $1")
        .bind(id)
        .bind(work())
        .execute(&api.db)
        .await
        .unwrap();
    assert_eq!(api.get(&comments(other), &b.token).await.1["total"], 0);
    assert_eq!(
        api.post(&report(&c), &b.token, json!({"reason":"spam"}))
            .await
            .0,
        404
    );
    let page = api.get(&comments(id), &a.token).await.1;
    assert!(page["own"].is_null());
    assert_eq!(page["blocker"]["reason"], "progress");
    assert_eq!(api.put(&path(id), &a.token, write("otra")).await.0, 403);
    sqlx::query("UPDATE entries SET status = 'completed' WHERE id = $1")
        .bind(id)
        .execute(&api.db)
        .await
        .unwrap();
    let new = api.publish(&a, id, "otra").await;
    assert_ne!(new["id"], c["id"]);
    assert!(new["edited_at"].is_null());
    assert_eq!(api.delete(&path(id), &a.token).await.0, 204);
    assert_eq!(api.delete(&path(id), &a.token).await.0, 404);
    sqlx::query("UPDATE entries SET external_id = NULL, external_source = NULL WHERE id = $1")
        .bind(id)
        .execute(&api.db)
        .await
        .unwrap();
    assert_eq!(api.get(&comments(id), &a.token).await.0, 404);
    assert_eq!(api.put(&path(id), &a.token, write("otra")).await.0, 404);
    // Desvinculada la obra, el comentario no se ve, pero su autor lo puede borrar.
    api.publish(&b, other, "me desvinculo").await;
    sqlx::query("UPDATE entries SET external_id = NULL, external_source = NULL WHERE id = $1")
        .bind(other)
        .execute(&api.db)
        .await
        .unwrap();
    assert_eq!(api.delete(&path(other), &b.token).await.0, 204);
}

fn private_fields_absent(value: &Value, other: &Session) {
    let text = value.to_string();
    for forbidden in [
        "email",
        "rating",
        "notes",
        "current_progress",
        "user_id",
        "privado",
        &other.id.to_string(),
    ] {
        assert!(!text.contains(forbidden), "{forbidden} en {text}");
    }
}

#[tokio::test]
#[ignore = "Requiere GLYPHLOG_TEST_DATABASE_URL con el esquema migrado"]
async fn privacidad_desde_perfil_amistades_y_comentarios() {
    let api = Api::start().await;
    let a = api.member().await;
    let b = api.member().await;
    let external = work();
    let id = api.linked(&a, &external).await;
    let other = api.linked(&b, &external).await;
    let title = format!("Obra de {}", a.name());
    api.publish(&a, id, "opinión").await;
    let profile = api.get(&a.profile(), &b.token).await.1;
    assert_eq!(profile["activity_visibility"], "friends", "{profile}");
    assert_eq!(profile["relation"], "none");
    assert_eq!(profile["activity_visible"], false);
    assert_eq!(profile["favorites"], json!([]));
    assert_eq!(profile["watching"], json!([]));
    assert_eq!(api.invite(&a, &a).await.0, 422);
    assert_eq!(api.invite(&a, &b).await.1["status"], "requested");
    assert_eq!(api.invite(&a, &b).await.0, 409);
    assert_eq!(
        api.get(&a.profile(), &b.token).await.1["relation"],
        "incoming"
    );
    assert_eq!(
        api.get(&b.profile(), &a.token).await.1["relation"],
        "requested"
    );
    let incoming = api.get(FRIENDS, &b.token).await.1;
    assert_eq!(incoming["incoming"][0]["common_works"], 1, "{incoming}");
    // El número no cambia con lo que se añada después: no sirve para sondear otra colección.
    let probe = work();
    api.linked(&a, &probe).await;
    let probed = api.linked(&b, &probe).await;
    assert_eq!(api.get(FRIENDS, &b.token).await.1, incoming);
    sqlx::query("DELETE FROM entries WHERE external_id = $1")
        .bind(&probe)
        .execute(&api.db)
        .await
        .unwrap();
    assert_eq!(api.get(&comments(probed), &b.token).await.0, 404);
    assert_eq!(
        api.get(FRIENDS, &a.token).await.1["outgoing"][0]["username"],
        b.name()
    );
    for data in [
        profile,
        incoming,
        api.get(&a.profile(), &b.token).await.1,
        api.get(&comments(other), &b.token).await.1,
    ] {
        private_fields_absent(&data, &a);
        assert!(!data.to_string().contains(&title));
    }
    assert_eq!(api.put(&a.friend(), &b.token, json!({})).await.0, 204);
    assert_eq!(api.put(&a.friend(), &b.token, json!({})).await.0, 404);
    assert_eq!(api.invite(&b, &a).await.0, 409);
    let profile = api.get(&a.profile(), &b.token).await.1;
    assert_eq!(profile["relation"], "friends");
    assert_eq!(profile["activity_visible"], true);
    let work = json!({"type":"anime","title":title,"cover_image":null});
    assert_eq!(profile["watching"][0], work);
    assert_eq!(profile["favorites"][0], work);
    private_fields_absent(&profile, &a);
    let friends = api.get(FRIENDS, &b.token).await.1;
    assert_eq!(
        friends["friends"][0]["activity"],
        json!({"type":"anime","title":title})
    );
    private_fields_absent(&friends, &a);
    assert_eq!(
        api.patch(ME, &a.token, json!({"activity_visibility":"public"}))
            .await
            .0,
        422
    );
    assert_eq!(
        api.patch(ME, &a.token, json!({"activity_visibility":"nobody"}))
            .await
            .1["activity_visibility"],
        "nobody"
    );
    let mine = api.get(&a.profile(), &a.token).await.1;
    assert_eq!(mine["relation"], "self");
    assert_eq!(mine["favorites"][0], work);
    let profile = api.get(&a.profile(), &b.token).await.1;
    assert_eq!(profile["activity_visible"], false);
    assert_eq!(profile["watching"], json!([]));
    assert_eq!(profile["favorites"], json!([]));
    let friends = api.get(FRIENDS, &b.token).await.1;
    assert!(friends["friends"][0]["activity"].is_null());
    for data in [
        profile,
        friends,
        api.get(&comments(other), &b.token).await.1,
    ] {
        assert!(!data.to_string().contains(&title));
        private_fields_absent(&data, &a);
    }
    assert_eq!(api.delete(&a.friend(), &b.token).await.0, 204);
    assert_eq!(api.delete(&a.friend(), &b.token).await.0, 404);
    assert_eq!(
        api.patch(ME, &a.token, json!({"activity_visibility":"members"}))
            .await
            .0,
        200
    );
    assert_eq!(
        api.get(&a.profile(), &b.token).await.1["favorites"][0],
        work
    );
    assert_eq!(api.invite(&b, &a).await.0, 200);
    assert_eq!(api.invite(&a, &b).await.1["status"], "friends");
}

#[tokio::test]
#[ignore = "Requiere GLYPHLOG_TEST_DATABASE_URL con el esquema migrado"]
async fn bloqueo_bidireccional_en_todas_las_rutas_y_solicitudes_simultaneas() {
    let api = Api::start().await;
    let a = api.member().await;
    let b = api.member().await;
    let external = work();
    let first = api.linked(&a, &external).await;
    let second = api.linked(&b, &external).await;
    let ca = api.publish(&a, first, "uno").await;
    let cb = api.publish(&b, second, "dos").await;
    assert_eq!(api.put(&a.block(), &a.token, json!({})).await.0, 422);
    let (left, right) = tokio::join!(api.invite(&a, &b), api.invite(&b, &a));
    assert_eq!(left.0, 200);
    assert_eq!(right.0, 200);
    assert_ne!(left.1, right.1);
    for _ in 0..2 {
        assert_eq!(api.put(&b.block(), &a.token, json!({})).await.0, 204);
    }
    assert_eq!(api.put(&a.block(), &b.token, json!({})).await.0, 404);
    assert_eq!(api.delete(&a.block(), &b.token).await.0, 404);
    for (me, them, id, own, other) in [(&a, &b, first, &ca, &cb), (&b, &a, second, &cb, &ca)] {
        let unknown = api.get("/api/v1/users/no_existe_124", &me.token).await;
        assert_eq!(unknown.0, 404);
        assert_eq!(api.get(&them.profile(), &me.token).await, unknown);
        assert_eq!(api.invite(me, them).await, unknown);
        assert_eq!(api.put(&them.friend(), &me.token, json!({})).await.0, 404);
        assert_eq!(api.delete(&them.friend(), &me.token).await.0, 404);
        assert_eq!(
            api.post(&report(other), &me.token, json!({"reason":"spam"}))
                .await
                .0,
            404
        );
        let list = api.get(FRIENDS, &me.token).await.1;
        for key in ["friends", "outgoing", "incoming"] {
            assert_eq!(list[key], json!([]));
        }
        assert_eq!(
            list["blocked"].as_array().unwrap().len(),
            usize::from(me.id == a.id)
        );
        let page = api.get(&comments(id), &me.token).await.1;
        assert_eq!(page["total"], 1);
        assert_eq!(page["total_pages"], 0);
        assert_eq!(page["own"], *own);
        assert_eq!(page["comments"], json!([]));
    }
    for accept in [false, true] {
        assert_eq!(api.delete(&b.block(), &a.token).await.0, 204);
        assert_eq!(api.get(&comments(second), &b.token).await.1["total"], 2);
        if accept {
            assert_eq!(api.invite(&a, &b).await.0, 200);
        }
        let block = b.block();
        let (blocked, result) = tokio::join!(api.put(&block, &a.token, json!({})), async {
            if accept {
                api.put(&a.friend(), &b.token, json!({})).await
            } else {
                api.invite(&b, &a).await
            }
        });
        assert_eq!(blocked.0, 204);
        assert!(matches!(result.0.as_u16(), 200 | 204 | 404));
        let list = api.get(FRIENDS, &b.token).await.1;
        assert_eq!(
            list,
            json!({"friends":[],"outgoing":[],"incoming":[],"blocked":[]})
        );
    }
}

#[tokio::test]
#[ignore = "Requiere GLYPHLOG_TEST_DATABASE_URL con el esquema migrado"]
async fn agrupar_reabrir_y_resolver_incluso_si_se_borra_el_comentario() {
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
    api.verify_member(&admin).await;
    let a = api.member().await;
    let b = api.member().await;
    let d = api.member().await;
    let external = work();
    let id = api.linked(&a, &external).await;
    let admin_entry = api.linked(&admin, &external).await;
    let c = api.publish(&a, id, "primero").await;
    let spam = json!({"reason":"spam"});
    for reporter in [&b, &b, &d] {
        let reason = if reporter.id == b.id {
            "spam"
        } else {
            "spoiler"
        };
        let r = api
            .post(&report(&c), &reporter.token, json!({"reason":reason}))
            .await;
        assert_eq!(r.0, 204, "{}", r.1);
    }
    let pending = api.pending(&admin, &c).await.unwrap();
    assert_eq!(pending["reporters"], 2);
    assert_eq!(pending["reasons"], json!(["spam", "spoiler"]));
    assert_eq!(pending["entry_id"], admin_entry.to_string());
    assert_eq!(pending["comment_exists"], true);
    assert_eq!(pending["work_type"], "anime");
    assert_eq!(pending["author"]["username"], a.name());
    assert_eq!(pending["texts"], json!(["primero"]));
    let dismiss = json!({"action":"dismiss","seen_until":pending["created_at"]});
    let restore = format!("{INBOX}/suspended/{}", a.id);
    assert_eq!(api.get(INBOX, &a.token).await.0, 403);
    assert_eq!(
        api.post(&resolve(&c), &a.token, dismiss.clone()).await.0,
        403
    );
    assert_eq!(api.delete(&restore, &a.token).await.0, 403);
    assert_eq!(api.settle(&admin, &c, "dismiss").await, 204);
    assert_eq!(api.post(&report(&c), &b.token, spam.clone()).await.0, 204);
    assert!(api.pending(&admin, &c).await.is_none());
    api.publish(&a, id, "segundo").await;
    assert_eq!(api.post(&report(&c), &b.token, spam.clone()).await.0, 204);
    // Editarlo no esconde lo que ya se denunció, aunque lo vuelvan a denunciar.
    let seen = api.pending(&admin, &c).await.unwrap()["created_at"].clone();
    api.publish(&a, id, "inocente").await;
    for reporter in [&b, &d] {
        assert_eq!(
            api.post(&report(&c), &reporter.token, spam.clone()).await.0,
            204
        );
    }
    let pending = api.pending(&admin, &c).await.unwrap();
    assert_eq!(pending["texts"], json!(["inocente", "segundo"]));
    assert_eq!(pending["reporters"], 2);
    // Lo que llegó después de abrir el buzón sigue pendiente.
    let old = json!({"action":"dismiss","seen_until":seen});
    assert_eq!(api.post(&resolve(&c), &admin.token, old).await.0, 204);
    assert_eq!(
        api.pending(&admin, &c).await.unwrap()["texts"],
        json!(["inocente"])
    );
    assert_eq!(api.delete(&path(id), &a.token).await.0, 204);
    let pending = api.pending(&admin, &c).await.unwrap();
    assert_eq!(pending["comment_exists"], false);
    assert_eq!(pending["texts"], json!(["inocente"]));
    let new = api.publish(&a, id, "tercero").await;
    assert_eq!(api.settle(&admin, &c, "delete_comment").await, 204);
    assert!(api.pending(&admin, &c).await.is_none());
    assert_eq!(api.get(&comments(id), &a.token).await.1["own"], new);

    let another = work();
    let other = api.linked(&a, &another).await;
    let viewer = api.linked(&b, &another).await;
    let visible = api.publish(&a, other, "se recupera").await;
    for target in [&new, &visible] {
        assert_eq!(
            api.post(&report(target), &b.token, spam.clone()).await.0,
            204
        );
    }
    assert_eq!(api.invite(&b, &a).await.0, 200);
    assert_eq!(api.settle(&admin, &new, "suspend").await, 204);
    // Suspender decide sobre ese comentario, no sobre los demás denunciados.
    assert!(api.pending(&admin, &new).await.is_none());
    assert!(api.pending(&admin, &visible).await.is_some());
    let inbox = api.get(INBOX, &admin.token).await.1;
    assert!(
        inbox["suspended"]
            .as_array()
            .unwrap()
            .iter()
            .any(|u| u["user_id"] == a.id.to_string())
    );
    assert_eq!(api.get(ME, &a.token).await.1["suspended"], true);
    let page = api.get(&comments(other), &a.token).await.1;
    assert_eq!(page["own"], visible);
    assert_eq!(page["blocker"]["reason"], "suspended");
    assert!(api.get(&comments(id), &a.token).await.1["own"].is_null());
    assert_eq!(api.get(&comments(viewer), &b.token).await.1["total"], 0);
    assert_eq!(
        api.put(&path(other), &a.token, write("cambio")).await.0,
        403
    );
    assert_eq!(
        api.post(&report(&visible), &b.token, spam.clone()).await.0,
        404
    );
    assert_eq!(api.invite(&a, &d).await.0, 403);
    assert_eq!(api.put(&b.friend(), &a.token, json!({})).await.0, 403);
    assert_eq!(api.delete(&b.friend(), &a.token).await.0, 204);
    assert_eq!(api.put(&d.block(), &a.token, json!({})).await.0, 204);
    assert_eq!(api.delete(&restore, &admin.token).await.0, 204);
    assert_eq!(api.get(ME, &a.token).await.1["suspended"], false);
    assert_eq!(
        api.get(&comments(viewer), &b.token).await.1["comments"][0],
        visible
    );
    let protected = api.publish(&admin, admin_entry, "admin").await;
    assert_eq!(api.post(&report(&protected), &b.token, spam).await.0, 204);
    assert_eq!(api.settle(&admin, &protected, "suspend").await, 403);
    assert_eq!(api.get(ME, &admin.token).await.1["suspended"], false);
}

#[tokio::test]
#[ignore = "Requiere GLYPHLOG_TEST_DATABASE_URL con el esquema migrado"]
async fn descarga_y_baja_solo_incluyen_relaciones_y_denuncias_propias() {
    let api = Api::start().await;
    let a = api.member().await;
    let b = api.member().await;
    let d = api.member().await;
    let e = api.member().await;
    let external = work();
    let first = api.linked(&a, &external).await;
    let second = api.linked(&b, &external).await;
    let ca = api.publish(&a, first, "mío").await;
    let cb = api.publish(&b, second, "ajeno").await;
    assert_eq!(api.invite(&a, &b).await.0, 200);
    assert_eq!(api.invite(&b, &a).await.0, 200);
    assert_eq!(api.put(&d.block(), &a.token, json!({})).await.0, 204);
    assert_eq!(api.put(&a.block(), &e.token, json!({})).await.0, 204);
    assert_eq!(
        api.post(&report(&cb), &a.token, json!({"reason":"other"}))
            .await
            .0,
        204
    );
    assert_eq!(
        api.post(&report(&ca), &e.token, json!({"reason":"insults"}))
            .await
            .0,
        404
    );
    assert_eq!(
        api.post(&report(&ca), &b.token, json!({"reason":"insults"}))
            .await
            .0,
        204
    );
    let data = api.get("/api/v1/users/me/export", &a.token).await.1;
    assert_eq!(data["complete"], true, "{data}");
    assert_eq!(data["account"]["activity_visibility"], "friends");
    assert_eq!(data["account"]["suspended_at"], Value::Null);
    assert_eq!(data["friends"][0]["username"], b.name());
    assert_eq!(data["friends"][0]["status"], "friends");
    assert!(data["friends"][0]["accepted_at"].is_string());
    assert_eq!(data["blocks"], json!([{"username":d.name()}]));
    assert_eq!(data["reports"].as_array().unwrap().len(), 1);
    assert_eq!(data["reports"][0]["target_id"], cb["id"]);
    assert_eq!(data["comments"][0]["text"], "mío");
    for word in [e.name(), b.id.to_string(), "insults".into(), "ajeno".into()] {
        assert!(!data.to_string().contains(&word));
    }
    let request = api
        .request(Method::DELETE, ME, &a.token)
        .json(&json!({"confirmation":"BORRAR"}));
    assert_eq!(send(request).await.0, 204);
    let left: i64 = sqlx::query_scalar(
        "SELECT (SELECT count(*) FROM friendships WHERE $1 IN(requester_id, addressee_id))
         +(SELECT count(*) FROM blocks WHERE $1 IN(blocked_id, blocker_id))
         +(SELECT count(*) FROM comment_reports WHERE $1 IN(reporter_id, author_id))
         +(SELECT count(*) FROM comments WHERE user_id = $1)",
    )
    .bind(a.id)
    .fetch_one(&api.db)
    .await
    .unwrap();
    assert_eq!(left, 0);
    assert_eq!(api.get(&comments(second), &b.token).await.1["own"], cb);
}

#[tokio::test]
#[ignore = "Requiere GLYPHLOG_TEST_DATABASE_URL con el esquema migrado"]
async fn cuotas_independientes_y_paginacion_estable() {
    let api = Api::start().await;
    let a = api.member().await;
    let b = api.member().await;
    let d = api.member().await;
    let external = work();
    let first = api.linked(&a, &external).await;
    let second = api.linked(&b, &external).await;
    let third = api.linked(&d, &external).await;
    let cb = api.publish(&b, second, "segundo").await;
    let cd = api.publish(&d, third, "tercero").await;
    for _ in 0..19 {
        api.publish(&a, first, "a").await;
        assert_eq!(api.delete(&path(first), &a.token).await.0, 204);
    }
    let own = api.publish(&a, first, "último").await;
    for (page, expected) in [(1, cd), (2, cb.clone()), (3, Value::Null)] {
        let data = api
            .get(
                &format!("{}?limit=1&page={page}", comments(first)),
                &a.token,
            )
            .await
            .1;
        assert_eq!(data["own"], own);
        assert_eq!(data["total"], 3);
        assert_eq!(data["total_pages"], 2);
        assert_eq!(data["comments"][0], expected);
    }
    assert_eq!(api.put(&path(first), &a.token, write("fuera")).await.0, 429);
    for _ in 0..20 {
        assert_eq!(api.invite(&a, &b).await.0, 200);
        assert_eq!(api.delete(&b.friend(), &a.token).await.0, 204);
        assert_eq!(
            api.post(&report(&cb), &a.token, json!({"reason":"spam"}))
                .await
                .0,
            204
        );
    }
    assert_eq!(api.invite(&a, &b).await.0, 429);
    assert_eq!(
        api.post(&report(&cb), &a.token, json!({"reason":"spam"}))
            .await
            .0,
        429
    );
}
