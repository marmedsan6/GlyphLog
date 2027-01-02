# Arquitectura del Backend

## Stack

La API es `apps/api-rust`, un binario `glyphlog-api-rust`. ADR-019 y ADR-028 recogen la migración desde FastAPI.

| Tecnología | Versión | Rol |
|---|---|---|
| Rust | edition 2024 | Lenguaje principal |
| Axum | 0.8 | Framework HTTP, routing y extractores |
| Tokio | 1 | Runtime asíncrono |
| SQLx | 0.8 | Acceso a PostgreSQL, macros y migraciones embebidas |
| utoipa + utoipa-axum | 5 / 0.2 | Contrato OpenAPI generado desde `routes!` |
| serde + serde_json | 1 | Deserialización y validación de cuerpos |
| Tower HTTP | 0.6 | CORS y ficheros estáticos de `/uploads/` |
| jsonwebtoken | 10 | Firma y verificación de JWT propios y de Google |
| bcrypt | 0.17 | Hashing de contraseñas |
| reqwest | 0.12 | Cliente HTTP a catálogos, YouTube y JWKS (Rustls) |
| ring | 0.17 | HMAC de las direcciones de las imágenes de catálogo (ADR-036) |
| image + webp | 0.25 / 0.3 | Avatares WebP |
| aws-sdk-bedrockruntime | 1 | Chat SSE y generación JSON con Bedrock |
| chrono + chrono-tz | 0.4 / 0.10 | Fechas y fronteras horarias de Madrid |

---

## Estructura de carpetas

```
apps/api-rust/
├── src/
│   ├── main.rs              # Arranque: servidor, --migrate, --migrate-revert, --purge-source, --openapi, --healthcheck
│   ├── lib.rs               # Módulos y router_with_account_config
│   ├── http.rs              # Rutas, validación, autenticación y registro con routes!
│   ├── *_service.rs         # Lógica de negocio (collection, entry, account, profile, stats…)
│   ├── *_repository.rs      # SQL y persistencia, única capa que toca la BD
│   ├── auth.rs              # Verificación de JWT y tokens de dispositivo
│   ├── error.rs             # ApiError → respuesta HTTP
│   ├── openapi.rs           # Esquemas de los cuerpos validados a mano
│   ├── rate_limit.rs        # Cuotas por IP y ruta
│   ├── migrations.rs        # --migrate y --migrate-revert (ADR-027)
│   ├── purge.rs             # --purge-source: retira una fuente y lo que vino de ella (ADR-030)
│   ├── trakt_client.rs      # Búsqueda y ficha de series y películas, y sus imágenes (ADR-036)
│   ├── catalog_image.rs     # Guarda las imágenes de Trakt y firma sus direcciones (ADR-036)
│   ├── simkl_*.rs           # Conexión opcional con Simkl: OAuth, cifrado, traer lista y enviar cambios (ADR-031)
│   └── *_clients.rs, llm.rs, chat_bedrock.rs, google_auth.rs, …  # Integraciones externas
├── migrations/              # NNNN_nombre.up.sql y .down.sql, en orden
└── tests/                   # migrations.rs y openapi.rs
```

---

## Patrón de capas

El flujo de dependencias sigue una dirección única y estricta:

```mermaid
graph LR
    R["http.rs\nvalida request\nautentica y responde"]
    S["Service\nlógica de negocio\nreglas y validaciones"]
    Repo["Repository\nSQL con SQLx\nacceso a BD"]
    DB[("PostgreSQL")]

    R -->|delega| S
    S -->|delega| Repo
    Repo -->|SQLx| DB
```

- **`http.rs`**: valida la petición con Serde, resuelve el usuario y llama al servicio. Sin lógica de negocio.
- **Service**: aplica reglas de negocio (p. ej. un usuario solo puede ver sus propias entradas). No ejecuta SQL.
- **Repository**: única capa con acceso a la base de datos. La excepción es `ai_quota.rs`, que consulta el pool directamente para reservar gasto (ADR-025).
- **Las rutas se registran con `routes!`** de utoipa-axum: la operación de Axum y su descripción se declaran juntas. `tests/openapi.rs` falla si aparece un `.route()` sin documentar.

---

## Autenticación

- **Mecanismo principal**: JWT Bearer firmado con `SECRET_KEY` (`ALGORITHM`: HS256, HS384 o HS512).
- **Contraseñas**: `bcrypt` con el coste por defecto; valida también los hashes creados antes de la migración.
- **Login social**: Google verifica el `id_token` con las claves públicas del proveedor (`GOOGLE_JWKS_URL`, por defecto `https://www.googleapis.com/oauth2/v3/certs`), con caché según `Cache-Control` (ADR-006, ADR-019).
- **Tokens de dispositivo**: prefijo `dt_`, se guardan como SHA-256 en `device_tokens.token_hash` y caducan a los 90 días, renovados con el uso. Hay dos ámbitos: `companion` para la extensión y `assistant` para el MCP (ADR-011).
- **Permisos por ruta**: `authenticate` acepta JWT o token de dispositivo; `authenticate_assistant` acepta JWT o token de asistente y rechaza la extensión; `authenticate_jwt` exige sesión web.
- **Sesión web**: el JWT lleva `sid`, la familia de `auth_sessions` de la que sale, y cada petición comprueba con `authenticate_session` que siga abierta, así que cerrarla la invalida al momento. Los tokens sin `sid`, anteriores al despliegue, se aceptan hasta que caducan (ADR-033, ADR-034).

---

### Recuperación y comprobación del correo

El perfil y la exportación incluyen `email_verified` y `google_linked`. Vincular exige el mismo
correo verificado y una sesión web con `sid`. Desvincular conserva la verificación y exige contraseña
configurada. El estado de verificación todavía no restringe funciones.

El registro con contraseña y la petición de recuperación usan `captcha_token` con las acciones
`register` y `recover`. En el acceso, el tercer fallo en 15 minutos devuelve 400 con
`code: "captcha_required"`. Repite la petición con la acción `login`. Un acierto limpia el contador.
Un correo inexistente sigue las mismas reglas. Sin secreto de Turnstile se omiten las tres comprobaciones.

Las cuatro rutas de correo devuelven 503 si el envío está desactivado. Los enlaces llegan en el
fragmento de la URL. El cliente lo retira y entrega el token en el cuerpo JSON. Un enlace caducado,
sustituido, de otro tipo o consumido devuelve 400 con `code: "link_invalid"`. La cuota por IP
usa `RATE_LIMIT_LOGIN` con ventanas independientes para pedir y canjear enlaces. El exceso devuelve
429. La petición pública devuelve 202 incluso si no existe la cuenta, solo admite Google o ha agotado
su cuota de correo. La recuperación por código mantiene su límite y no requiere captcha.

## Endpoints de la API

Todos bajo el prefijo `/api/v1` salvo el health check. `/api/v1/devices` y `/api/v1/entries` sin barra final redirigen a su forma canónica. El contrato se publica con `glyphlog-api-rust --openapi` y vive en `apps/web/openapi.json`.

| Método | Ruta | Recurso | Auth |
|---|---|---|---|
| `POST` | `/auth/register` | Registro local | No |
| `POST` | `/auth/login` | Login local (JWT) | No |
| `POST` | `/auth/google` | Login/registro con Google OAuth | No |
| `POST` | `/auth/recover/request` | `email`, `captcha_token`. Solicitud en segundo plano, 202 | No |
| `POST` | `/auth/recover/link` | `token`, `new_password`. En una hora, cambia la contraseña y devuelve `recovery_code`, 200 | No |
| `POST` | `/auth/email/confirm` | `token`. Confirma en 24 horas, 204 | No |
| `POST` | `/users/me/email/confirmation` | Pide otro enlace, 202. Si ya está confirmado, 409 | Web |
| `POST` | `/users/me/google` | `id_token`. Vincula Google y confirma el correo, 204 | Web |
| `DELETE` | `/users/me/google` | Desvincula, 204. Sin contraseña, 409 | Web |
| `POST` | `/auth/recover` | Cambiar la contraseña con el código de recuperación, sin sesión (ADR-034) | No |
| `GET` | `/auth/sessions` | Sesiones web abiertas (ADR-034) | JWT |
| `DELETE` | `/auth/sessions/{session_id}` | Cerrar una sesión a distancia (ADR-034) | JWT |
| `GET` | `/devices/` | Listar dispositivos y tokens | JWT |
| `POST` | `/devices/pair` | Generar código de emparejamiento | JWT |
| `POST` | `/devices/activate` | Activar el dispositivo y obtener el token | No |
| `POST` | `/devices/assistant` | Crear token de asistente (MCP) | JWT |
| `POST` | `/devices/unpair` | Revocar el propio dispositivo al desvincular la extensión | Dispositivo |
| `DELETE` | `/devices/{device_id}` | Revocar dispositivo | JWT |
| `GET` | `/entries/` | Listar entradas (filtros, búsqueda, orden, paginación) | JWT o dispositivo |
| `POST` | `/entries/` | Crear entrada (multipart) | JWT o dispositivo |
| `GET` | `/entries/{entry_id}` | Detalle de entrada | JWT o dispositivo |
| `PUT` | `/entries/{entry_id}` | Actualizar metadatos | JWT o asistente |
| `DELETE` | `/entries/{entry_id}` | Eliminar entrada | JWT o asistente |
| `POST` | `/entries/{entry_id}/cover` | Subir/actualizar portada; se publica recodificada a WebP y sin metadatos | JWT |
| `POST` | `/entries/{entry_id}/progress` | Actualizar progreso | JWT o dispositivo |
| `POST` | `/entries/{entry_id}/progress/reset` | Reiniciar progreso | JWT |
| `GET` | `/entries/{entry_id}/progress/history` | Historial de progreso | JWT |
| `GET` | `/entries/{entry_id}/details` | Ficha de la obra según los catálogos (ADR-030) | JWT |
| `PUT` | `/entries/{entry_id}/catalog-link` | Vincular la entrada a una obra del catálogo | JWT |
| `GET` | `/entries/{entry_id}/lists` | Las listas que llena la persona y si la entrada está en cada una (ADR-045) | JWT |
| `GET` | `/lists` | Favoritas y las listas propias, con su total y sus primeras portadas (ADR-045) | JWT |
| `POST` | `/lists` | Crear una lista: `manual`, o `auto` con filtros. Máximo, 50 por cuenta | JWT |
| `GET` | `/lists/preview` | Lo que entraría ahora en una lista con esos filtros | JWT |
| `GET` | `/lists/genres` | Géneros que hay en la colección | JWT |
| `GET` | `/lists/{list_id}` | Una lista y una página de sus obras; `favorites` es la de Favoritas | JWT |
| `PUT` | `/lists/{list_id}` | Cambiar el nombre y, si es `auto`, los filtros (sustituyen a los anteriores); `favorites` responde 409 | JWT |
| `DELETE` | `/lists/{list_id}` | Borrar una lista sin borrar sus obras; `favorites` responde 409 | JWT |
| `PUT` | `/lists/{list_id}/entries/{entry_id}` | Añadir una entrada a Favoritas o a una lista `manual` | JWT |
| `DELETE` | `/lists/{list_id}/entries/{entry_id}` | Quitarla; sigue en la colección | JWT |
| `GET` | `/users/me` | Perfil del usuario | JWT o asistente |
| `PATCH` | `/users/me` | Actualizar perfil | JWT |
| `POST` | `/users/me/avatar` | Subir avatar | JWT |
| `DELETE` | `/users/me/avatar` | Eliminar avatar | JWT |
| `PUT` | `/users/me/password` | Cambiar la contraseña y devolver otro código de recuperación; cierra las demás sesiones y revoca los tokens de dispositivo (ADR-034) | JWT |
| `POST` | `/users/me/recovery-code` | Generar un código de recuperación nuevo; pide la contraseña actual | JWT |
| `GET` | `/users/me/export` | Descargar los datos de la cuenta en JSON, sin límite de tamaño; acaba en `"complete":true` | JWT |
| `DELETE` | `/users/me` | Borrar la cuenta con sus datos, portadas y avatar (ADR-034) | JWT |
| `GET` | `/stats/overview` | Estadísticas de la colección | JWT o dispositivo |
| `GET` | `/home/me` | Resumen personal del inicio | JWT o dispositivo |
| `GET` | `/home/for-you` | Recomendaciones del inicio | JWT o dispositivo |
| `GET` | `/external/search` | Búsqueda en catálogos externos (AniList, IGDB y Trakt) | JWT o dispositivo |
| `GET` | `/external/games/playtime` | Tiempo de juego (IGDB) | JWT o dispositivo |
| `GET` | `/external/images/{group}/{id}/{signature}/{file}` | Portada o fondo de una serie o película, firmado y guardado en `uploads/catalog` (ADR-036) | No |
| `GET` | `/discover/anime-season` | Anime de la temporada | No |
| `GET` | `/discover/manga` | Manga en tendencia o nuevo | No |
| `GET` | `/discover/games` | Juegos esperados | No |
| `GET` | `/discover/releases` | Estrenos de series o películas de este mes o el que viene (Trakt) | No |
| `POST` | `/discover/youtube/analyze` | Análisis de canales de YouTube | JWT |
| `POST` | `/import/parse` | Leer listas externas (MyAnimeList, AniList, Kitsu, Steam o texto) | JWT |
| `POST` | `/import/execute` | Ejecutar importación | JWT |
| `GET` | `/integrations/simkl` | Estado de la conexión con Simkl (ADR-031) | JWT |
| `PATCH` | `/integrations/simkl` | Activar o desactivar el envío de cambios a Simkl | JWT |
| `DELETE` | `/integrations/simkl` | Desconectar Simkl y revocar el permiso | JWT |
| `POST` | `/integrations/simkl/authorize` | Dirección de Simkl para dar permiso (OAuth con PKCE) | JWT |
| `POST` | `/integrations/simkl/callback` | Canjear el código de la vuelta de Simkl | JWT |
| `POST` | `/integrations/simkl/preview` | Vista previa de lo que se traería de Simkl | JWT |
| `POST` | `/integrations/simkl/import` | Importar lo confirmado en la vista previa | JWT |
| `POST` | `/recommendations/generate` | Recomendaciones con LLM | JWT |
| `POST` | `/ai/chat` | Chat GlyphAI (SSE) | JWT |
| `GET` | `/ai/listings` | Obras populares del catálogo por año, mes o temporada, o las de la colección, en páginas de 12; no gasta IA (ADR-040 y ADR-042) | JWT |
| `GET` | `/ai/conversations` | Listar conversaciones | JWT |
| `GET` | `/ai/conversations/{conversation_id}` | Detalle de conversación | JWT |
| `DELETE` | `/ai/conversations/{conversation_id}` | Eliminar conversación | JWT |
| `POST` | `/ai/conversations/{conversation_id}/proposals/{proposal_id}/save` | Guardar una propuesta de GlyphAI | JWT |
| `POST` | `/ai/conversations/{conversation_id}/proposals/{proposal_id}/discard` | Descartar una propuesta de GlyphAI | JWT |
| `POST` | `/ai/recommendations` | Recomendaciones de GlyphAI | JWT |
| `POST` | `/ai/youtube` | Análisis de YouTube en GlyphAI | JWT |
| `POST` | `/feedback` | Mensaje de «¿Echas algo en falta?», con captura si es un fallo. 10 al día por persona | JWT |
| `GET` | `/inbox` | Mensajes pendientes | JWT de `GLYPHLOG_ADMIN_USER_ID` |
| `GET` | `/inbox/{id}/screenshot` | Captura de un mensaje | JWT de `GLYPHLOG_ADMIN_USER_ID` |
| `POST` | `/inbox/{id}/done` | Marca un mensaje como hecho | JWT de `GLYPHLOG_ADMIN_USER_ID` |
| `GET` | `/health` | Health check | No |

---

## Variables de entorno

| Variable | Descripción | Ejemplo |
|---|---|---|
| `DATABASE_URL` | DSN de PostgreSQL; acepta el prefijo `postgresql+asyncpg://` | `postgresql://user:pass@localhost:5432/glyphlog` |
| `SECRET_KEY` | Clave para firmar JWT (mínimo 32 caracteres) | `supersecretkey...` |
| `ALGORITHM` | Algoritmo de firma JWT | `HS256` |
| `ACCESS_TOKEN_EXPIRE_MINUTES` | Expiración del token en minutos | `60` |
| `ALLOWED_ORIGINS` | Orígenes CORS permitidos, lista JSON | `["http://localhost:5173"]` |
| `GOOGLE_CLIENT_ID` | Client ID de Google OAuth; vacío devuelve 503 | `123456-abcdef.apps.googleusercontent.com` |
| `GOOGLE_JWKS_URL` | Override opcional de las claves públicas de Google | `https://www.googleapis.com/oauth2/v3/certs` |
| `RATE_LIMIT_LOGIN` | Límite de login por IP | `5/minute` |
| `RATE_LIMIT_REGISTER` | Límite de registro por IP | `3/minute` |
| `GLYPHLOG_RUST_BIND` | Dirección del servidor | `0.0.0.0:8000` |
| `FORWARDED_ALLOW_IPS` | Proxies de confianza para leer `X-Forwarded-For`; vacío desactiva la confianza | `172.28.0.0/16` |
| `PGTZ` | Zona de la sesión SQLx; sin ella la sesión va en UTC | `Europe/Madrid` |
| `IGDB_CLIENT_ID`, `IGDB_CLIENT_SECRET` | Credenciales de IGDB para catálogo y tiempo de juego | `...` |
| `SIMKL_CLIENT_ID` | Client ID de Simkl para las notas de IMDb y MyAnimeList (ADR-030) y para la conexión con la cuenta (ADR-031); vacío deja a Simkl fuera de la ficha y de las integraciones | `...` |
| `SIMKL_CLIENT_SECRET` | Secreto de la aplicación de Simkl; vacío usa el cliente público, con el `client_id` en el cuerpo de la petición | `...` |
| `SIMKL_REDIRECT_URI` | Dirección de vuelta registrada en Simkl; debe coincidir carácter a carácter | `https://glyphlog.qzz.io/profile/simkl` |
| `SIMKL_TOKEN_KEY` | Clave de los tokens de Simkl: 32 bytes en hexadecimal. Vacía o mal formada, la integración queda desactivada | `openssl rand -hex 32` |
| `SIMKL_AUTHORIZE_URL` | Override opcional de la página de permiso de Simkl | `https://simkl.com/oauth2/authorize` |
| `SIMKL_BASE_URL`, `STEAM_BASE_URL` | Overrides opcionales de los endpoints de Simkl y Steam | `https://api.simkl.com` |
| `TRAKT_CLIENT_ID` | Client ID de la aplicación de Trakt: la única credencial del catálogo de series y películas (ADR-036). Vacío, no se buscan series ni películas; se pueden añadir a mano | `...` |
| `TRAKT_BASE_URL`, `TRAKT_IMAGE_BASE_URL` | Overrides opcionales de la API de Trakt y del host de sus imágenes | `https://api.trakt.tv`, `https://media.trakt.tv` |
| `YOUTUBE_API_KEY` | API key de YouTube para descubrimiento | `...` |
| `GLYPHLOG_ADMIN_USER_ID` | Cuenta que puede abrir el buzón. Sin ella, nadie | UUID |
| `AI_COMPLETION_PROVIDER` | Proveedor LLM: `bedrock` (por defecto) u `openai` | `openai` / `bedrock` |
| `OPENAI_API_KEY`, `OPENAI_BASE_URL`, `OPENAI_MODEL` | Proveedor compatible con OpenAI (ADR-014) | `sk-...` |
| `BEDROCK_REGION`, `BEDROCK_MODEL_ID` | Región y modelo de Bedrock | `us-east-1` |
| `GLYPHAI_DAILY_LIMIT`, `GLYPHAI_MINUTE_LIMIT`, `GLYPHAI_MONTHLY_BUDGET` | Cuotas de GlyphAI (ADR-025) | `30` |
| `GLYPHAI_DAILY_BUDGET`, `GLYPHAI_USER_DAILY_BUDGET` | Tope de gasto en 24 h, en USD, de toda la app y de cada usuario (ADR-025); `0` no deja gastar | `2`, `1` |

Las lee `main.rs` y los módulos que las necesitan; en local llegan por `apps/api/.env` y en producción por `.env.production`. Los overrides de catálogo, YouTube y timeouts están en [`docs/migration/README.md`](../migration/README.md#variables).

---

## Integraciones externas

| Cliente | Archivo | Propósito |
|---|---|---|
| AniList | `catalog_clients.rs`, `discover_clients.rs` | Búsqueda de anime y manga (GraphQL) y temporada |
| IGDB | `catalog_clients.rs`, `discover_clients.rs` | Búsqueda de videojuegos, juegos esperados y tiempo de juego (ADR-026) |
| Simkl | `work_clients.rs`, `simkl_service.rs`, `simkl_import.rs`, `simkl_send.rs` | Notas de IMDb, MyAnimeList y Simkl de una obra de anime (ADR-030) y conexión opcional con la cuenta para traer la lista y enviar cambios de anime, series y películas (ADR-031); la primera solo necesita `SIMKL_CLIENT_ID` y la segunda, además, `SIMKL_TOKEN_KEY`, y las series y películas, `TRAKT_CLIENT_ID` |
| Trakt | `trakt_client.rs`, `catalog_image.rs` | Búsqueda y ficha de series y películas con temporadas, fechas de emisión y sinopsis en español, más sus imágenes (ADR-036). Solo necesita `TRAKT_CLIENT_ID` |
| Steam | `work_clients.rs` | Porcentaje de reseñas positivas de un juego, con el id que da IGDB (ADR-030) |
| YouTube | `youtube_client.rs`, `youtube_transcript.rs` | Descubrimiento de vídeos y transcripciones |
| Bedrock | `llm.rs`, `chat_bedrock.rs` | Generación JSON y chat por SSE |
| OpenAI compatible | `llm.rs` | Proveedor local/desarrollo (ADR-014) |
| Google | `google_auth.rs` | JWKS y validación del `id_token` |

La caché de descubrimiento vive en memoria y usa las fronteras horarias de Madrid (ADR-021).

---

## Series y películas

Son dos tipos más de `entries` (`series` y `movie`), con `external_source` a `trakt` y la obra en `works` (ADR-036). El anime y el manga siguen en AniList y los juegos en IGDB. Simkl añade notas y, con la cuenta conectada, trae y envía también series y películas (ADR-031).

- **Una serie, una entrada.** El progreso es un número: los episodios vistos en total. La temporada y el episodio salen de `works.data.seasons`, que se guarda sin la temporada 0 (especiales) y con la fecha de los episodios que faltaban por emitir al descargarla, así que lo emitido se sabe al día sin volver a preguntar.
- **Una película, 0 o 1 visionados.** Unidad `views`, total 1 y solo `plan_to_watch`, `completed` y `dropped`; la restricción `ck_entries_movie_status` lo sostiene en la base. Estado y progreso se escriben juntos: el estado sale del visionado y el visionado, del estado.
- **El catálogo manda en el total.** `works_repository::sync_series` pone `progress_total` y `release_status` al vincular la serie y cada vez que el catálogo anuncia o recorta una temporada. Sustituye al total escrito a mano y no baja de lo ya visto; en una serie vinculada, la API rechaza otro total con `422`. No pasa por el historial ni toca `updated_at`: no es actividad. Un episodio anunciado y sin emitir responde `422`.
- **Duplicados.** `entry_repository::has_duplicate` toma un bloqueo por persona hasta el final de la transacción: dos altas simultáneas con claves distintas en los índices (una con año y otra sin él) no se cuelan. Reiniciar una entrada con otro tipo pasa por la misma comprobación.
- **Respuestas tardías o rotas.** `works_repository::save` descarta lo que se pidió antes que lo guardado, y unas temporadas incoherentes cuentan como caída del catálogo: se conserva lo que había.
- **Imágenes.** `catalog_image.rs` descarga la portada y el fondo de Trakt, comprueba que son WebP y los guarda en `uploads/catalog`; devuelve `/api/v1/external/images/...` con una firma HMAC-SHA256 de 16 bytes, derivada de `SECRET_KEY`. La ruta es pública y responde con `Cache-Control` de 30 días; sin firma válida, `404`.
- **Retirar la fuente.** `--purge-source trakt` borra sus filas de `works` y limpia en las entradas lo que vino de ahí: portada, géneros y final. Las imágenes ya descargadas se borran a mano.

---

## Importación de listas

`import_file.rs` lee sin IA las exportaciones oficiales de MyAnimeList, Kitsu (el mismo XML) y AniList (JSON), sea cual sea la fuente elegida. Las dos últimas solo traen el id de cada obra: el título, el año y el total se piden a AniList en lotes de 50. Si AniList corta por su límite, se entrega lo resuelto y se avisa; al repetir, `ExternalSearchService::works` conserva una hora lo ya pedido. Lo que AniList no ha contestado no entra con el título del fichero: al repetir, con otro título, saldría duplicado. Cada obra lleva su `anilist_id` hasta el guardado, que lo usa para reconocer las que ya están y para poner portada y géneros sin buscar. Cinco ficheros por minuto y persona. Lo demás (texto, listas copiadas de la web, Steam) pasa por el modelo en `import_service.rs` y gasta cupo. La web solo envía la lista de la descarga de AniList, sin el correo ni la actividad. Decisión: ADR-047.

`import_input.rs` conserva por dónde iba cada obra: `current_progress` se guarda sin pasar del total (en los juegos sí puede) y sin crear eventos en el historial, porque no es un avance de ese día. Una película lo saca de su estado.

## Conexión con Simkl

`simkl_service.rs` habla con Simkl en nombre de la persona. Es opcional: sin `SIMKL_TOKEN_KEY` el servicio no se construye y las rutas que lo necesitan responden `503`.

- **Permiso.** `POST /integrations/simkl/authorize` devuelve la página de Simkl, con OAuth V2 y PKCE (`S256`); `SIMKL_AUTHORIZE_URL` solo cambia a qué host apunta. El `state` se guarda hasheado y el `code_verifier` cifrado en `simkl_authorizations`, con diez minutos de vida; la vuelta consume el `state`, así que un código solo sirve una vez.
- **Tokens.** Se guardan cifrados con AES-256-GCM en `simkl_connections.tokens`, con el UUID de la persona como dato asociado: la fila de una cuenta no abre con otra. `SIMKL_CLIENT_SECRET` es opcional; sin él se usa el cliente público de Simkl.
- **Renovación.** Antes de cada llamada se mira la caducidad; a falta de un día se renueva y se sigue. Un `401` de Simkl se reintenta una vez con el token nuevo; si el refresco se rechaza, la conexión queda en `needs_reconnect` y hay que volver a conectar. Sin `media:write`, la fila pasa a solo lectura y el envío se apaga.
- **Traer la lista.** `preview` guarda la respuesta de `activities` y lee tres listas de Simkl: `all-items/anime`, `all-items/shows` y `all-items/movies`. El anime se resuelve contra AniList por lotes de 50. Las series y las películas, contra Trakt, por su id de IMDb o, si no lo traen, de TMDB, comprobando que la obra sea del tipo pedido; solo se piden si hay `TRAKT_CLIENT_ID`. Si la persona ya tiene la obra y su ficha está en `works`, se empareja sin salir a la red. Se buscan en Trakt como mucho 300 obras nuevas cada cinco minutos, entre todas las personas, y cada vista previa deja de buscar a los 35 segundos: lo que falte se cuenta en `remaining` y sale al repetirla. Nada se escribe en la biblioteca hasta que la persona confirma: lo que se enseñó queda en `simkl_connections.preview` y la importación aplica exactamente eso, dentro de la hora siguiente.
- **Qué listas se han leído.** `simkl_connections.activities.lists` apunta las que se leyeron enteras, para no volver a pedirlas si lo único que cambia es otra. Una lista que se quedó a medias, o con algún título que no se sabe a cuál de las entradas corresponde, no se apunta y la próxima vez se pide entera; una conexión anterior, sin `lists`, solo tenía leído el anime.
- **Choques.** En los choques manda GlyphLog: una obra que ya existe no cambia de estado, de episodios ni de nota salvo que se marque a mano, y entonces se toma lo que diga Simkl. Se marcan por el `entry_id` de la entrada; por compatibilidad, el anime acepta aún el id de AniList. Una entrada escrita a mano se empareja por título; en series y películas, si las dos tienen año, además tiene que coincidir. Si le corresponden varias obras de Simkl, no se elige ninguna: la persona tiene que vincular la suya.
- **Qué entra de Simkl.** Una serie entra con lo visto y, si ya ha terminado, con su total; una película, con 0 o 1 visionados y solo pendiente, vista o abandonada, así que cualquier otro estado suyo entra como pendiente.
- **Enviar cambios.** `run_simkl` arranca con el servidor y recorre cada 30 s las conexiones con envío activo: compara cada obra con su fila de `simkl_synced_entries` y manda la diferencia en lotes de 50 (historial, estado, nota y las bajadas de episodio). Viaja con el id de AniList el anime y con el de IMDb las series y películas, y una obra sin ese id cuenta en `unsent`. Una serie lleva sus episodios repartidos por temporadas (`use_tmdb_seasons`, porque Trakt numera como TMDB); los que Trakt todavía no conoce esperan a que los tenga, y mientras tanto la serie no se marca como completada en Simkl. Lo que lleva más de diez minutos esperando también cuenta en `unsent`. Las películas no se borran nunca de Simkl: al desmarcarlas pasan a pendientes. Si Trakt no responde y la ficha no está guardada, se reintenta en la siguiente pasada. Como la comparación es contra la base local, ningún otro camino de escritura necesita saber que Simkl existe.

Las cuatro rutas que llaman a Simkl (`authorize`, `callback`, `preview` e `import`) comparten un límite propio de 20 peticiones por minuto e IP. Las siete solo aceptan la sesión web: ni la extensión ni el MCP llegan aquí.
