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

## Endpoints de la API

Todos bajo el prefijo `/api/v1` salvo el health check. `/api/v1/devices` y `/api/v1/entries` sin barra final redirigen a su forma canónica. El contrato se publica con `glyphlog-api-rust --openapi` y vive en `apps/web/openapi.json`.

| Método | Ruta | Recurso | Auth |
|---|---|---|---|
| `POST` | `/auth/register` | Registro local | No |
| `POST` | `/auth/login` | Login local (JWT) | No |
| `POST` | `/auth/google` | Login/registro con Google OAuth | No |
| `POST` | `/auth/recover` | Cambiar la contraseña con el código de recuperación, sin sesión (ADR-034) | No |
| `GET` | `/auth/sessions` | Sesiones web abiertas (ADR-034) | JWT |
| `DELETE` | `/auth/sessions/{session_id}` | Cerrar una sesión a distancia (ADR-034) | JWT |
| `GET` | `/devices/` | Listar dispositivos y tokens | JWT |
| `POST` | `/devices/pair` | Generar código de emparejamiento | JWT |
| `POST` | `/devices/activate` | Activar el dispositivo y obtener el token | No |
| `POST` | `/devices/assistant` | Crear token de asistente (MCP) | JWT |
| `DELETE` | `/devices/{device_id}` | Revocar dispositivo | JWT |
| `GET` | `/entries/` | Listar entradas (filtros, búsqueda, orden, paginación) | JWT o dispositivo |
| `POST` | `/entries/` | Crear entrada (multipart) | JWT o dispositivo |
| `GET` | `/entries/{entry_id}` | Detalle de entrada | JWT o dispositivo |
| `PUT` | `/entries/{entry_id}` | Actualizar metadatos | JWT o asistente |
| `DELETE` | `/entries/{entry_id}` | Eliminar entrada | JWT o asistente |
| `POST` | `/entries/{entry_id}/cover` | Subir/actualizar portada | JWT |
| `POST` | `/entries/{entry_id}/progress` | Actualizar progreso | JWT o dispositivo |
| `POST` | `/entries/{entry_id}/progress/reset` | Reiniciar progreso | JWT |
| `GET` | `/entries/{entry_id}/progress/history` | Historial de progreso | JWT |
| `GET` | `/entries/{entry_id}/details` | Ficha de la obra según los catálogos (ADR-030) | JWT |
| `PUT` | `/entries/{entry_id}/catalog-link` | Vincular la entrada a una obra del catálogo | JWT |
| `GET` | `/users/me` | Perfil del usuario | JWT o asistente |
| `PATCH` | `/users/me` | Actualizar perfil | JWT |
| `POST` | `/users/me/avatar` | Subir avatar | JWT |
| `DELETE` | `/users/me/avatar` | Eliminar avatar | JWT |
| `PUT` | `/users/me/password` | Cambiar la contraseña y devolver otro código de recuperación; cierra las demás sesiones y revoca los tokens de dispositivo (ADR-034) | JWT |
| `POST` | `/users/me/recovery-code` | Generar un código de recuperación nuevo; pide la contraseña actual | JWT |
| `GET` | `/users/me/export` | Descargar los datos de la cuenta en JSON | JWT |
| `DELETE` | `/users/me` | Borrar la cuenta con sus datos, portadas y avatar (ADR-034) | JWT |
| `GET` | `/stats/overview` | Estadísticas de la colección | JWT o dispositivo |
| `GET` | `/home/me` | Resumen personal del inicio | JWT o dispositivo |
| `GET` | `/home/for-you` | Recomendaciones del inicio | JWT o dispositivo |
| `GET` | `/external/search` | Búsqueda en catálogos externos (AniList/IGDB) | JWT o dispositivo |
| `GET` | `/external/games/playtime` | Tiempo de juego (IGDB) | JWT o dispositivo |
| `GET` | `/discover/anime-season` | Anime de la temporada | No |
| `GET` | `/discover/manga` | Manga en tendencia o nuevo | No |
| `GET` | `/discover/games` | Juegos esperados | No |
| `POST` | `/discover/youtube/analyze` | Análisis de canales de YouTube | JWT |
| `POST` | `/import/parse` | Parsear listas externas (MAL/AniList/texto) | JWT |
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
| `GET` | `/ai/conversations` | Listar conversaciones | JWT |
| `GET` | `/ai/conversations/{conversation_id}` | Detalle de conversación | JWT |
| `DELETE` | `/ai/conversations/{conversation_id}` | Eliminar conversación | JWT |
| `POST` | `/ai/conversations/{conversation_id}/proposals/{proposal_id}/save` | Guardar una propuesta de GlyphAI | JWT |
| `POST` | `/ai/conversations/{conversation_id}/proposals/{proposal_id}/discard` | Descartar una propuesta de GlyphAI | JWT |
| `POST` | `/ai/recommendations` | Recomendaciones de GlyphAI | JWT |
| `POST` | `/ai/youtube` | Análisis de YouTube en GlyphAI | JWT |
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
| `YOUTUBE_API_KEY` | API key de YouTube para descubrimiento | `...` |
| `AI_COMPLETION_PROVIDER` | Proveedor LLM: `bedrock` (por defecto) u `openai` | `openai` / `bedrock` |
| `OPENAI_API_KEY`, `OPENAI_BASE_URL`, `OPENAI_MODEL` | Proveedor compatible con OpenAI (ADR-014) | `sk-...` |
| `BEDROCK_REGION`, `BEDROCK_MODEL_ID` | Región y modelo de Bedrock | `us-east-1` |
| `GLYPHAI_DAILY_LIMIT`, `GLYPHAI_MINUTE_LIMIT`, `GLYPHAI_MONTHLY_BUDGET` | Cuotas de GlyphAI (ADR-025) | `30` |

Las lee `main.rs` y los módulos que las necesitan; en local llegan por `apps/api/.env` y en producción por `.env.production`. Los overrides de catálogo, YouTube y timeouts están en [`docs/migration/README.md`](../migration/README.md#variables).

---

## Integraciones externas

| Cliente | Archivo | Propósito |
|---|---|---|
| AniList | `catalog_clients.rs`, `discover_clients.rs` | Búsqueda de anime y manga (GraphQL) y temporada |
| IGDB | `catalog_clients.rs`, `discover_clients.rs` | Búsqueda de videojuegos, juegos esperados y tiempo de juego (ADR-026) |
| Simkl | `work_clients.rs`, `simkl_service.rs`, `simkl_import.rs`, `simkl_send.rs` | Notas de IMDb, MyAnimeList y Simkl de una obra de anime (ADR-030) y conexión opcional con la cuenta para traer la lista y enviar cambios (ADR-031); la primera solo necesita `SIMKL_CLIENT_ID` y la segunda, además, `SIMKL_TOKEN_KEY` |
| Steam | `work_clients.rs` | Porcentaje de reseñas positivas de un juego, con el id que da IGDB (ADR-030) |
| YouTube | `youtube_client.rs`, `youtube_transcript.rs` | Descubrimiento de vídeos y transcripciones |
| Bedrock | `llm.rs`, `chat_bedrock.rs` | Generación JSON y chat por SSE |
| OpenAI compatible | `llm.rs` | Proveedor local/desarrollo (ADR-014) |
| Google | `google_auth.rs` | JWKS y validación del `id_token` |

La caché de descubrimiento vive en memoria y usa las fronteras horarias de Madrid (ADR-021).

---

## Conexión con Simkl

`simkl_service.rs` habla con Simkl en nombre de la persona. Es opcional: sin `SIMKL_TOKEN_KEY` el servicio no se construye y las rutas que lo necesitan responden `503`.

- **Permiso.** `POST /integrations/simkl/authorize` devuelve la página de Simkl, con OAuth V2 y PKCE (`S256`); `SIMKL_AUTHORIZE_URL` solo cambia a qué host apunta. El `state` se guarda hasheado y el `code_verifier` cifrado en `simkl_authorizations`, con diez minutos de vida; la vuelta consume el `state`, así que un código solo sirve una vez.
- **Tokens.** Se guardan cifrados con AES-256-GCM en `simkl_connections.tokens`, con el UUID de la persona como dato asociado: la fila de una cuenta no abre con otra. `SIMKL_CLIENT_SECRET` es opcional; sin él se usa el cliente público de Simkl.
- **Renovación.** Antes de cada llamada se mira la caducidad; a falta de un día se renueva y se sigue. Un `401` de Simkl se reintenta una vez con el token nuevo; si el refresco se rechaza, la conexión queda en `needs_reconnect` y hay que volver a conectar. Sin `media:write`, la fila pasa a solo lectura y el envío se apaga.
- **Traer la lista.** `preview` guarda la respuesta de `activities`, pide solo lo que cambió (`date_from`) y resuelve cada anime contra AniList por lotes de 50. Nada se escribe en la biblioteca hasta que la persona confirma: lo que se enseñó queda en `simkl_connections.preview` y la importación aplica exactamente eso, dentro de la hora siguiente.
- **Enviar cambios.** `run_simkl` arranca con el servidor y recorre cada 30 s las conexiones con envío activo: compara cada anime con su fila de `simkl_synced_entries` y manda la diferencia en lotes de 50 (historial, estado, nota y las bajadas de episodio). Como la comparación es contra la base local, ningún otro camino de escritura necesita saber que Simkl existe.

Las cuatro rutas que llaman a Simkl (`authorize`, `callback`, `preview` e `import`) comparten un límite propio de 20 peticiones por minuto e IP. Las siete solo aceptan la sesión web: ni la extensión ni el MCP llegan aquí.
