//! Favoritas y «Mis listas»: pertenencia, filtros, borrados, límites y exportación.

use super::*;

const LISTS: &str = "/api/v1/lists";
const EVERY_TYPE: [(&str, &str); 5] = [
    ("anime", "Frieren"),
    ("manga", "Berserk"),
    ("game", "Hades"),
    ("series", "Severance"),
    ("movie", "Vidas pasadas"),
];

/// Entrada escrita en la base de datos: el alta por la API buscaría la obra en los catálogos.
async fn entry(db: &PgPool, user: Uuid, kind: &str, title: &str) -> String {
    let id = Uuid::new_v4();
    sqlx::query(
        "INSERT INTO entries (id, user_id, title, type, status, genres)
         VALUES ($1, $2, $3, $4::entry_type, 'plan_to_watch', '[\"Drama\"]')",
    )
    .bind(id)
    .bind(user)
    .bind(title)
    .bind(kind)
    .execute(db)
    .await
    .unwrap();
    id.to_string()
}

impl Api {
    async fn new_list(&self, token: &str, body: Value) -> String {
        let (status, list) = self.post(LISTS, token, body).await;
        assert_eq!(status, StatusCode::CREATED, "{list}");
        list["id"].as_str().unwrap().to_owned()
    }

    /// Títulos de una lista, en orden.
    async fn titles(&self, token: &str, list: &str) -> Vec<String> {
        let (status, page) = self.get(&format!("{LISTS}/{list}?limit=100"), token).await;
        assert_eq!(status, StatusCode::OK, "{page}");
        let titles: Vec<_> = page["entries"]
            .as_array()
            .unwrap()
            .iter()
            .map(|entry| entry["title"].as_str().unwrap().to_owned())
            .collect();
        assert_eq!(page["list"]["total"], titles.len());
        titles
    }
}

fn member(list: &str, entry: &str) -> String {
    format!("{LISTS}/{list}/entries/{entry}")
}

#[tokio::test]
#[ignore = "Requiere GLYPHLOG_TEST_DATABASE_URL con el esquema migrado"]
async fn a_work_of_every_type_enters_favorites_and_an_own_list() {
    let api = Api::start().await;
    let user = api.session().await;
    let token = &user.token;
    // Una cuenta que nunca ha tocado las listas ya tiene Favoritas, y nada más.
    let (status, all) = api.get(LISTS, token).await;
    assert_eq!(status, StatusCode::OK, "{all}");
    assert_eq!(
        all["lists"],
        json!([{"id": "favorites", "name": "Favoritas", "kind": "favorites", "filters": null,
                "total": 0, "covers": []}])
    );

    let own = api
        .new_list(token, json!({"name": " Con Laura ", "kind": "manual"}))
        .await;
    let mut newest_first = Vec::new();
    for (kind, title) in EVERY_TYPE {
        let id = entry(&api.db, user.id, kind, title).await;
        newest_first.insert(0, title);
        let before = api.get(&format!("/api/v1/entries/{id}"), token).await.1;
        assert_eq!(before["is_favorite"], false);
        for list in ["favorites", &own] {
            // Repetirlo no falla ni la duplica.
            for _ in 0..2 {
                let (status, body) = api.put(&member(list, &id), token, json!({})).await;
                assert_eq!(status, StatusCode::NO_CONTENT, "{kind} {list} {body}");
            }
        }
        let after = api.get(&format!("/api/v1/entries/{id}"), token).await.1;
        assert_eq!(after["is_favorite"], true);
        // Marcar un corazón no es actividad: no reordena ni invalida una edición abierta.
        assert_eq!(after["updated_at"], before["updated_at"]);
        let (_, lists) = api.get(&format!("/api/v1/entries/{id}/lists"), token).await;
        assert_eq!(
            lists["lists"],
            json!([{"id": own, "name": "Con Laura", "included": true}])
        );
    }
    assert_eq!(api.titles(token, "favorites").await, newest_first);
    assert_eq!(api.titles(token, &own).await, newest_first);

    // Los corazones de la colección llegan con ella, sin más peticiones.
    let (_, page) = api.get("/api/v1/entries/", token).await;
    let hearts = page["entries"].as_array().unwrap();
    assert_eq!(hearts.len(), 5);
    assert!(hearts.iter().all(|entry| entry["is_favorite"] == true));

    let (_, all) = api.get(LISTS, token).await;
    assert_eq!(all["lists"][0]["total"], 5);
    assert_eq!(all["lists"][1]["total"], 5);
    assert_eq!(all["lists"][1]["covers"], json!([null, null, null, null]));
    let (_, page) = api
        .get(&format!("{LISTS}/{own}?limit=2&page=3"), token)
        .await;
    assert_eq!(page["total_pages"], 3);
    assert_eq!(page["entries"][0]["title"], "Frieren");
    for query in ["page=0", "limit=0", "limit=101", "page=x"] {
        let (status, _) = api.get(&format!("{LISTS}/{own}?{query}"), token).await;
        assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "{query}");
    }
}

#[tokio::test]
#[ignore = "Requiere GLYPHLOG_TEST_DATABASE_URL con el esquema migrado"]
async fn a_list_with_filters_follows_the_rating_and_the_status() {
    let api = Api::start().await;
    let user = api.session().await;
    let token = &user.token;
    let mut ids = Vec::new();
    for (kind, title) in EVERY_TYPE {
        ids.push(entry(&api.db, user.id, kind, title).await);
    }
    let auto = async |name: &str, filters: Value| {
        let body = json!({"name": name, "kind": "auto", "filters": filters});
        api.new_list(token, body).await
    };
    let nines = auto("Mis nueves y dieces", json!({"min_rating": 9})).await;
    let playing = auto(
        "Jugando",
        json!({"type": "game", "status": "watching", "genre": "Drama"}),
    )
    .await;
    let everything = auto("Todo", json!({})).await;
    let none = Vec::<String>::new();
    assert_eq!(api.titles(token, &nines).await, none);
    assert_eq!(api.titles(token, &playing).await, none);
    assert_eq!(api.titles(token, &everything).await.len(), 5);

    let game = format!("/api/v1/entries/{}", ids[2]);
    let set = async |change: Value| {
        let (status, body) = api.put(&game, token, change).await;
        assert_eq!(status, StatusCode::OK, "{body}");
    };
    set(json!({"rating": 9})).await;
    assert_eq!(api.titles(token, &nines).await, ["Hades"]);
    set(json!({"rating": 8.5, "status": "watching"})).await;
    assert_eq!(api.titles(token, &nines).await, none);
    assert_eq!(api.titles(token, &playing).await, ["Hades"]);
    set(json!({"status": "completed"})).await;
    assert_eq!(api.titles(token, &playing).await, none);
    set(json!({"status": "watching"})).await;

    // El borrador de una lista cuenta lo mismo que la lista.
    let (status, preview) = api
        .get(&format!("{LISTS}/preview?type=game&genre=Drama"), token)
        .await;
    assert_eq!(status, StatusCode::OK, "{preview}");
    assert_eq!(preview, json!({"total": 1, "covers": [null]}));
    let (_, preview) = api
        .get(&format!("{LISTS}/preview?genre=Terror"), token)
        .await;
    assert_eq!(preview["total"], 0);
    for query in ["type=book", "min_rating=11", "min_rating=8.5", "otro=1"] {
        let (status, _) = api.get(&format!("{LISTS}/preview?{query}"), token).await;
        assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "{query}");
    }
    let (_, genres) = api.get(&format!("{LISTS}/genres"), token).await;
    assert_eq!(genres, json!({"genres": ["Drama"]}));

    // No se guarda nada de lo que entra, ni se puede añadir a mano.
    for request in [Method::PUT, Method::DELETE] {
        let (status, body) = api.probe(&request, &member(&playing, &ids[0]), token).await;
        assert_eq!(status, StatusCode::CONFLICT, "{body}");
    }
    let stored: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM list_entries m JOIN lists l ON l.id = m.list_id WHERE l.user_id = $1",
    )
    .bind(user.id)
    .fetch_one(&api.db)
    .await
    .unwrap();
    assert_eq!(stored, 0);
}

#[tokio::test]
#[ignore = "Requiere GLYPHLOG_TEST_DATABASE_URL con el esquema migrado"]
async fn own_lists_change_their_name_and_only_the_automatic_ones_their_filters() {
    let api = Api::start().await;
    let user = api.session().await;
    let token = &user.token;
    let game = entry(&api.db, user.id, "game", "Hades").await;
    entry(&api.db, user.id, "movie", "Vidas pasadas").await;
    let manual = api
        .new_list(token, json!({"name": "A mano", "kind": "manual"}))
        .await;
    api.put(&member(&manual, &game), token, json!({})).await;
    let auto = api
        .new_list(
            token,
            json!({"name": "Sola", "kind": "auto", "filters": {"type": "game", "genre": "Drama"}}),
        )
        .await;
    let edit =
        async |list: &str, body: Value| api.put(&format!("{LISTS}/{list}"), token, body).await;

    // Cambiar el nombre no toca lo que hay dentro.
    let (status, list) = edit(&manual, json!({"name": "  Verano "})).await;
    assert_eq!(status, StatusCode::OK, "{list}");
    assert_eq!(list["name"], "Verano");
    assert_eq!(list["kind"], "manual");
    assert_eq!(list["total"], 1);
    assert_eq!(api.titles(token, &manual).await, ["Hades"]);

    // Los filtros nuevos sustituyen a todos los anteriores; sin filtros, se quedan como están.
    let (status, list) = edit(
        &auto,
        json!({"name": "Pelis", "filters": {"type": "movie"}}),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{list}");
    let filters = json!({"type": "movie", "status": null, "genre": null, "min_rating": null});
    assert_eq!(list["filters"], filters);
    assert_eq!(api.titles(token, &auto).await, ["Vidas pasadas"]);
    let (_, list) = edit(&auto, json!({"name": "Cine"})).await;
    assert_eq!(list["filters"], filters);
    let (_, all) = api.get(LISTS, token).await;
    let names: Vec<_> = all["lists"]
        .as_array()
        .unwrap()
        .iter()
        .map(|list| &list["name"])
        .collect();
    assert_eq!(names, ["Favoritas", "Verano", "Cine"]);

    for (list, body) in [
        (&manual, json!({"name": "A", "filters": {"type": "game"}})),
        (&manual, json!({"name": " "})),
        (&auto, json!({"name": "a".repeat(61)})),
        (&auto, json!({"name": "A", "kind": "manual"})),
        (&auto, json!({"name": "A", "filters": {"min_rating": 11}})),
    ] {
        let (status, response) = edit(list, body).await;
        assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "{response}");
    }
    let (status, body) = edit("favorites", json!({"name": "Otra"})).await;
    assert_eq!(status, StatusCode::CONFLICT);
    assert_eq!(body["detail"], "Favoritas no se puede editar");
    assert_eq!(
        edit(SOME_ID, json!({"name": "A"})).await.0,
        StatusCode::NOT_FOUND
    );
    let (_, kept) = api.get(&format!("{LISTS}/{auto}"), token).await;
    assert_eq!(kept["list"]["name"], "Cine");
}

#[tokio::test]
#[ignore = "Requiere GLYPHLOG_TEST_DATABASE_URL con el esquema migrado"]
async fn nobody_reads_or_changes_the_lists_of_another_account() {
    let api = Api::start().await;
    let owner = api.session().await;
    let other = api.session().await;
    let mine = entry(&api.db, owner.id, "game", "Hades").await;
    let theirs = entry(&api.db, other.id, "game", "Celeste").await;
    let manual = api
        .new_list(&owner.token, json!({"name": "Mía", "kind": "manual"}))
        .await;
    let auto = api
        .new_list(&owner.token, json!({"name": "Sola", "kind": "auto"}))
        .await;
    for list in ["favorites", &manual] {
        let (status, _) = api.put(&member(list, &mine), &owner.token, json!({})).await;
        assert_eq!(status, StatusCode::NO_CONTENT);
    }

    // La otra cuenta no las ve, no las lee, no las borra y no mete ni saca nada.
    let (_, all) = api.get(LISTS, &other.token).await;
    assert_eq!(all["lists"].as_array().unwrap().len(), 1);
    assert_eq!(all["lists"][0]["total"], 0);
    for list in [&manual, &auto] {
        let path = format!("{LISTS}/{list}");
        for (method, path) in [
            (Method::GET, path.clone()),
            (Method::DELETE, path),
            (Method::PUT, member(list, &theirs)),
            (Method::PUT, member(list, &mine)),
            (Method::DELETE, member(list, &mine)),
        ] {
            let (status, body) = api.probe(&method, &path, &other.token).await;
            assert_eq!(status, StatusCode::NOT_FOUND, "{method} {path} {body}");
            assert_eq!(body["detail"], "Lista no encontrada");
        }
    }
    // Editar una ajena responde igual que editar una que no existe.
    for body in [
        json!({"name": "Robada"}),
        json!({"name": "Robada", "filters": {}}),
    ] {
        let missing = api
            .put(&format!("{LISTS}/{SOME_ID}"), &other.token, body.clone())
            .await;
        assert_eq!(missing.0, StatusCode::NOT_FOUND);
        for list in [&manual, &auto] {
            let path = format!("{LISTS}/{list}");
            assert_eq!(api.put(&path, &other.token, body.clone()).await, missing);
        }
    }
    // Ni mete en las suyas, ni marca, ni consulta una obra ajena.
    let own = api
        .new_list(&other.token, json!({"name": "Suya", "kind": "manual"}))
        .await;
    for (method, path) in [
        (Method::PUT, member(&own, &mine)),
        (Method::DELETE, member(&own, &mine)),
        (Method::PUT, member("favorites", &mine)),
        (Method::DELETE, member("favorites", &mine)),
        (Method::GET, format!("/api/v1/entries/{mine}/lists")),
    ] {
        let (status, body) = api.probe(&method, &path, &other.token).await;
        assert_eq!(status, StatusCode::NOT_FOUND, "{method} {path} {body}");
        assert_eq!(body["detail"], "Entrada no encontrada");
    }
    // Aunque una fila así llegara a la tabla, no saldría.
    sqlx::query("INSERT INTO list_entries (list_id, entry_id) VALUES ($1, $2)")
        .bind(own.parse::<Uuid>().unwrap())
        .bind(mine.parse::<Uuid>().unwrap())
        .execute(&api.db)
        .await
        .unwrap();
    assert!(api.titles(&other.token, &own).await.is_empty());

    // Y a la dueña no le ha cambiado nada.
    let (_, all) = api.get(LISTS, &owner.token).await;
    assert_eq!(all["lists"][1]["name"], "Mía");
    assert_eq!(all["lists"][2]["name"], "Sola");
    for list in ["favorites", &manual, &auto] {
        assert_eq!(api.titles(&owner.token, list).await, ["Hades"], "{list}");
    }
}

#[tokio::test]
#[ignore = "Requiere GLYPHLOG_TEST_DATABASE_URL con el esquema migrado"]
async fn deleting_a_list_keeps_the_works_and_deleting_a_work_leaves_its_lists() {
    let api = Api::start().await;
    let user = api.session().await;
    let token = &user.token;
    let kept = entry(&api.db, user.id, "movie", "Vidas pasadas").await;
    let gone = entry(&api.db, user.id, "anime", "Frieren").await;
    let list = api
        .new_list(token, json!({"name": "Una", "kind": "manual"}))
        .await;
    for list in ["favorites", &list] {
        for id in [&kept, &gone] {
            api.put(&member(list, id), token, json!({})).await;
        }
    }
    let (status, _) = api.delete(&format!("/api/v1/entries/{gone}"), token).await;
    assert_eq!(status, StatusCode::NO_CONTENT);
    assert_eq!(api.titles(token, &list).await, ["Vidas pasadas"]);
    assert_eq!(api.titles(token, "favorites").await, ["Vidas pasadas"]);

    // Sacarla de una lista o de Favoritas no la borra.
    for list in ["favorites", &list] {
        let (status, _) = api.delete(&member(list, &kept), token).await;
        assert_eq!(status, StatusCode::NO_CONTENT);
        assert!(api.titles(token, list).await.is_empty());
        api.put(&member(list, &kept), token, json!({})).await;
    }

    let (status, body) = api.delete(&format!("{LISTS}/favorites"), token).await;
    assert_eq!(status, StatusCode::CONFLICT);
    assert_eq!(body["detail"], "Favoritas no se puede borrar");
    let path = format!("{LISTS}/{list}");
    assert_eq!(api.delete(&path, token).await.0, StatusCode::NO_CONTENT);
    assert_eq!(api.delete(&path, token).await.0, StatusCode::NOT_FOUND);
    assert_eq!(api.get(&path, token).await.0, StatusCode::NOT_FOUND);
    let (status, entry) = api.get(&format!("/api/v1/entries/{kept}"), token).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(entry["is_favorite"], true);
}

#[tokio::test]
#[ignore = "Requiere GLYPHLOG_TEST_DATABASE_URL con el esquema migrado"]
async fn an_account_keeps_at_most_fifty_lists() {
    let api = Api::start().await;
    let user = api.session().await;
    sqlx::query(
        "INSERT INTO lists (id, user_id, name, kind)
         SELECT gen_random_uuid(), $1, 'Lista ' || n, 'manual' FROM generate_series(1, 49) n",
    )
    .bind(user.id)
    .execute(&api.db)
    .await
    .unwrap();
    // Dos a la vez por el último hueco: entra una.
    let body = json!({"name": "La última", "kind": "manual"});
    let (one, two) = tokio::join!(
        api.post(LISTS, &user.token, body.clone()),
        api.post(LISTS, &user.token, body),
    );
    let mut statuses = [one.0, two.0];
    statuses.sort();
    assert_eq!(
        statuses,
        [StatusCode::CREATED, StatusCode::UNPROCESSABLE_ENTITY]
    );
    let (_, all) = api.get(LISTS, &user.token).await;
    assert_eq!(all["lists"].as_array().unwrap().len(), 51);
}

#[tokio::test]
#[ignore = "Requiere GLYPHLOG_TEST_DATABASE_URL con el esquema migrado"]
async fn the_export_includes_the_lists_and_they_go_with_the_account() {
    let api = Api::start().await;
    let user = api.session().await;
    let other = api.session().await;
    let token = &user.token;
    let hades = entry(&api.db, user.id, "game", "Hades").await;
    entry(&api.db, user.id, "movie", "Vidas pasadas").await;
    let manual = api
        .new_list(token, json!({"name": "A mano", "kind": "manual"}))
        .await;
    let filters = json!({"type": "movie", "status": null, "genre": null, "min_rating": null});
    let body = json!({"name": "Pelis", "kind": "auto", "filters": {"type": "movie"}});
    api.new_list(token, body).await;
    api.new_list(token, json!({"name": "Vacía", "kind": "manual"}))
        .await;
    api.new_list(&other.token, json!({"name": "Ajena", "kind": "manual"}))
        .await;
    for list in ["favorites", &manual] {
        api.put(&member(list, &hades), token, json!({})).await;
    }

    let (status, data) = api.get("/api/v1/users/me/export", token).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(data["complete"], true);
    let lists = data["lists"].as_array().unwrap();
    let names: Vec<_> = lists.iter().map(|list| &list["name"]).collect();
    assert_eq!(names, ["A mano", "Pelis", "Vacía"]);
    assert_eq!(
        lists[0]["entries"],
        json!([{"id": hades, "title": "Hades"}])
    );
    assert!(lists[0]["filters"].is_null());
    assert_eq!(lists[1]["filters"], filters);
    assert_eq!(lists[1]["entries"][0]["title"], "Vidas pasadas");
    assert_eq!(lists[2]["entries"], json!([]));
    for exported in data["entries"].as_array().unwrap() {
        let favorite = exported["favorited_at"].is_string();
        assert_eq!(favorite, exported["title"] == "Hades", "{exported}");
    }

    let request = api.request(Method::DELETE, "/api/v1/users/me", token);
    let (status, body) = send(request.json(&json!({"confirmation": "BORRAR"}))).await;
    assert_eq!(status, StatusCode::NO_CONTENT, "{body}");
    let left: i64 = sqlx::query_scalar(
        "SELECT (SELECT count(*) FROM lists WHERE user_id = $1)
              + (SELECT count(*) FROM list_entries WHERE list_id = $2)",
    )
    .bind(user.id)
    .bind(manual.parse::<Uuid>().unwrap())
    .fetch_one(&api.db)
    .await
    .unwrap();
    assert_eq!(left, 0);
}
