# SPEC: foro (hito 1.2.5)

Maqueta aprobada por Mario el 02/01/2027 (v7, diseño «Portadas»). Alcance en [PLAN-version-1.2](../tasks/PLAN-version-1.2.md). Reutiliza la participación, los bloqueos y la moderación de la ADR-048.

## Reglas

1. **Leer:** cualquiera con cuenta y sesión web (`web_user`; un token de dispositivo no vale).
2. **Publicar, responder, votar, editar y denunciar en el foro:** correo confirmado, nombre de usuario y no estar suspendido, en el mismo orden y con los mismos mensajes que `BlockerReason::forbidden`. Denunciar solo pide sesión, igual que en los comentarios.
3. **Borrar lo propio** se puede siempre, aunque la cuenta esté suspendida.
4. **Visibilidad.** No se ve lo de una cuenta suspendida ni lo de alguien con quien hay un bloqueo, en cualquiera de los dos sentidos. Vale para publicaciones, respuestas, recuentos, última respuesta y portadas de «Se habla de». Lo propio siempre lo ve su autor. Lo que no se ve responde 404, igual que lo que no existe.
5. **Votos:** uno por persona y publicación, solo positivos. No se vota lo propio (403). Solo las publicaciones se votan. No cuentan los votos de cuentas suspendidas; los de alguien bloqueado, sí.
6. **Respuestas:** un solo nivel, de la más antigua a la más nueva.
7. **Obra enlazada:** opcional, elegida de la propia colección y solo si está vinculada al catálogo. Se guarda una copia de tipo, fuente, id, título y portada. La portada solo se guarda si es de un catálogo (`is_shared_cover`, sin `/uploads/`): una subida desaparece al borrar la entrada. Borrar la entrada no toca la publicación.
8. **Spoilers:** `||así||` dentro del texto. Solo el extracto de la lista los interpreta, para no mandarlos.
9. **Borrar una publicación** borra sus respuestas y votos. Las denuncias sobreviven.
10. **Límites por hora y cuenta, en memoria:** 5 publicaciones, 20 respuestas, 20 ediciones, 120 votos (poner o quitar) y las 20 denuncias que ya se comparten con los comentarios.
11. **Textos:** título de 1 a 120 caracteres en una sola línea; texto de la publicación de 0 a 4000; respuesta de 1 a 1000. Sin caracteres de control (salvo el salto de línea en los textos) y `\r\n` pasa a `\n`, como en `comment_service::clean`. Un título o una respuesta hechos solo de marcas `||` no valen.

## Datos: migración `0016_forum`

Solo añade tablas: la API anterior tiene que seguir funcionando con la base ya migrada, porque volver atrás es cambiar la imagen.

- `forum_posts`: `id`, `user_id` (borrado en cascada), `section`, `title`, `text`, `work_type`, `work_source`, `work_external_id`, `work_title`, `work_cover`, `created_at`, `edited_at`. Un `CHECK` exige que los cuatro primeros campos de la obra estén todos o ninguno; la portada puede faltar.
- `forum_replies`: `id`, `post_id` y `user_id` (ambos en cascada), `text`, `created_at`, `edited_at`.
- `forum_votes`: clave primaria `(post_id, user_id)`, ambos en cascada, y `created_at`.
- `forum_reports`: como `comment_reports`, con `target_id`, `kind` (`post` o `reply`), `post_id` (sin clave foránea), `post_title`, `reporter_id`, `author_id`, `text`, `reason`, `created_at` y `resolved_at`. En una publicación, `text` es el título, una línea en blanco y el texto. Una copia por versión denunciada. Es una tabla aparte y no más columnas en `comment_reports`: la API anterior no sabría leer filas sin obra.

Secciones: `questions` (Dudas), `recommendations` (Recomendaciones), `anime_manga` (Anime y manga), `games` (Juegos), `series_movies` (Series y películas), `glyphlog` (GlyphLog).

## API

Todo bajo `/api/v1`, con la etiqueta `forum` y `Cache-Control` privado. Los nombres de los esquemas son literales: la web los importa de `api.d.ts`.

| Ruta | Entrada | Respuesta |
|---|---|---|
| `GET /forum/overview` | | `ForumOverview` |
| `GET /forum/posts` | `section`, `mine` (bool), `sort` (`popular` por defecto, `recent`), `page`, `limit` (1 a 50, 20 por defecto) | `ForumPage` |
| `POST /forum/posts` | `ForumPostWrite` | 201 `ForumPost` |
| `GET /forum/posts/{post_id}` | | `ForumPost` |
| `PUT /forum/posts/{post_id}` | `ForumPostWrite` | `ForumPost` |
| `DELETE /forum/posts/{post_id}` | | 204 |
| `PUT` y `DELETE /forum/posts/{post_id}/vote` | | 204, repetible sin error |
| `POST /forum/posts/{post_id}/report` | `CommentReport` | 204 |
| `GET /forum/posts/{post_id}/replies` | `page`, `limit` (1 a 100, 50 por defecto) | `ForumReplyPage` |
| `POST /forum/posts/{post_id}/replies` | `ForumReplyWrite` | 201 `ForumReply` |
| `PUT /forum/replies/{reply_id}` | `ForumReplyWrite` | `ForumReply` |
| `DELETE /forum/replies/{reply_id}` | | 204 |
| `POST /forum/replies/{reply_id}/report` | `CommentReport` | 204 |
| `POST /inbox/forum-reports/{report_id}/resolve` | `ForumReportResolution` | 204 |

```text
ForumSection        enum con las seis secciones
ForumOverview       { total, mine, sections: ForumSectionCount[6], works: ForumTalkedWork[0..6] }
ForumSectionCount   { section, count }
ForumTalkedWork     { post_id, work: ForumWork }          obras distintas, primero la publicación más reciente
ForumPage           { posts: ForumPostSummary[], total, page, limit, total_pages }
ForumPostSummary    { id, author: Person, own, section, title, excerpt, work: ForumWork|null, votes, voted,
                      replies, last_reply: ForumLastReply|null, created_at, edited_at|null }
ForumPost           igual, con `text` en lugar de `excerpt`
ForumLastReply      { username, created_at }
ForumWork           { type, external_source, external_id, title, cover_image|null, entry_id|null }
                      entry_id: la entrada de quien mira para esa misma obra, si la tiene
ForumPostWrite      { section, title, text, entry_id|null, keep_work }
                      entry_id: entrada propia que se enlaza. keep_work (por defecto false): al editar,
                      deja la obra que ya había y no mira entry_id; en POST no tiene efecto
ForumReplyPage      { replies: ForumReply[], total, page, limit, total_pages }
ForumReply          { id, author: Person, own, by_post_author, text, created_at, edited_at|null }
ForumReplyWrite     { text }
ForumInboxReport    { id, kind: 'post'|'reply', author: Person, texts[], reasons[], reporters,
                      post_id, post_title, post_exists, exists, replies, created_at }
                      id es target_id; exists: si lo denunciado sigue publicado; replies: las que tiene la publicación
ForumReportResolution { action: 'delete'|'suspend'|'dismiss', seen_until }
```

`Inbox` gana `forum_reports: ForumInboxReport[]`.

- **Extracto:** cada `||trozo||` se cambia por `(spoiler)`, los espacios y saltos seguidos pasan a uno, y se corta a 200 caracteres con `…`. Usa la misma regla que `splitSpoilers` en la web: una marca sin pareja se queda como texto.
- **Populares:** `(votos + 1) / (días desde que se publicó + 3)`, de mayor a menor; a igualdad, lo más nuevo. Así lo antiguo cede el sitio sin desaparecer y lo recién publicado se ve.
- **Resolver una denuncia** sigue las reglas de `moderation_service::resolve`: solo resuelve lo leído (`seen_until`), borra lo denunciado al borrar o suspender, y la cuenta de administración no se puede suspender.
- **Suspender** una cuenta, desde un comentario o desde el foro, oculta también todo lo que escribió en el foro. Al quitar la suspensión vuelve, menos lo borrado.

## Datos de la cuenta

La descarga de la cuenta incluye `forum_posts`, `forum_replies`, `forum_votes` y `forum_reports` (las enviadas, sin el texto ajeno). Borrar la cuenta borra lo suyo en cascada, incluidas las respuestas de otros a sus publicaciones.

## Web

- `/community` (lista), `/community/new`, `/community/:id`, `/community/:id/edit` y `/community/rules`. «Comunidad» entra en el menú lateral y en la barra inferior, que pasa a seis botones.
- La lista guarda la sección, «Mis publicaciones» y el orden en la dirección.
- Estados: sección vacía, publicación borrada, límite alcanzado (el texto escrito no se pierde), sin poder participar y carga.

## Hecho cuando

Dos cuentas publican, responden, votan, denuncian y borran en ordenador y móvil, el límite frena una ráfaga, un bloqueo o una suspensión ocultan todo lo que dice la regla 4 y la API anterior arranca y responde con la base migrada.
