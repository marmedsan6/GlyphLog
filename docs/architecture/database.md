# Esquema de Base de Datos

## Herramientas

| Herramienta | Rol |
|---|---|
| PostgreSQL 15 | Motor de base de datos relacional, con enums nativos y `pg_trgm` |
| SQLx 0.8 | Acceso tipado desde Rust, sin ORM ni modelos generados |
| Migraciones SQL de sqlx | Cambios de esquema embebidos en el binario (ADR-027) |

---

## Diagrama ER

```mermaid
erDiagram
    users {
        UUID id PK
        VARCHAR email UK
        VARCHAR hashed_password "NULL"
        BYTEA recovery_code_hash "NULL"
        VARCHAR provider
        VARCHAR provider_id "NULL"
        VARCHAR username "NULL"
        VARCHAR avatar_filename "NULL"
        VARCHAR bio "NULL"
        TIMESTAMP created_at
        TIMESTAMP updated_at
    }

    auth_sessions {
        UUID id PK
        UUID user_id FK
        UUID family_id
        BYTEA token_hash UK
        TIMESTAMP created_at
        TIMESTAMP last_used_at
        TIMESTAMP expires_at
        TIMESTAMP rotated_at "NULL"
        TIMESTAMP revoked_at "NULL"
        TEXT user_agent "NULL"
    }

    entries {
        UUID id PK
        UUID user_id FK
        VARCHAR title
        entry_type type
        entry_status status
        DECIMAL rating "NULL"
        INTEGER year "NULL"
        TEXT notes "NULL"
        VARCHAR cover_image "NULL"
        progress_unit progress_unit "NULL"
        DECIMAL progress_total "NULL"
        DECIMAL current_progress "NULL"
        JSON genres "NULL"
        VARCHAR season "NULL"
        VARCHAR external_source "NULL"
        VARCHAR external_id "NULL"
        TIMESTAMP created_at
        TIMESTAMP updated_at
    }

    progress_events {
        UUID id PK
        UUID entry_id FK
        DECIMAL previous_value "NULL"
        DECIMAL current_value
        progress_unit unit
        TIMESTAMP recorded_at
        TEXT note "NULL"
        VARCHAR source
        progress_event_type event_type
        UUID user_id FK "NULL"
    }

    conversations {
        UUID id PK
        UUID user_id FK
        VARCHAR title
        TIMESTAMP created_at
        TIMESTAMP updated_at
    }

    chat_messages {
        UUID id PK
        UUID conversation_id FK
        VARCHAR role
        TEXT content
        JSON metadata "NULL"
        TIMESTAMP created_at
    }

    device_tokens {
        UUID id PK
        UUID user_id FK
        VARCHAR device_name
        VARCHAR token_hash UK
        VARCHAR scope
        VARCHAR pairing_code UK "NULL"
        TIMESTAMP pairing_expires_at "NULL"
        TIMESTAMP last_used_at "NULL"
        TIMESTAMP expires_at
        BOOLEAN is_revoked
        TIMESTAMP created_at
        TIMESTAMP updated_at
    }

    ai_usage {
        UUID id PK
        UUID user_id FK
        VARCHAR kind
        TIMESTAMP created_at
    }

    ai_calls {
        UUID id PK
        UUID user_id FK "NULL"
        VARCHAR kind
        VARCHAR model
        BIGINT input_tokens
        BIGINT output_tokens
        NUMERIC cost_usd
        TIMESTAMP created_at
    }

    lists {
        UUID id PK
        UUID user_id FK
        VARCHAR name
        TEXT kind
        entry_type filter_type "NULL"
        entry_status filter_status "NULL"
        VARCHAR filter_genre "NULL"
        SMALLINT filter_min_rating "NULL"
        TIMESTAMP created_at
    }

    list_entries {
        UUID list_id PK
        UUID entry_id PK
        TIMESTAMP added_at
    }

    users ||--o{ entries : "tiene"
    users ||--o{ lists : "listas"
    lists ||--o{ list_entries : "obras"
    entries ||--o{ list_entries : "listas"
    entries ||--o{ progress_events : "historial"
    users ||--o{ conversations : "chats"
    conversations ||--o{ chat_messages : "mensajes"
    users ||--o{ device_tokens : "empareja"
    users ||--o{ auth_sessions : "sesiones"
    users ||--o{ ai_usage : "cuota"
    users ||--o{ ai_calls : "gasto"
```

---

## Descripción de tablas

### `users`

Almacena las cuentas de usuario. Admite registro/login local y login social (Google OAuth), además de perfil público.

| Columna | Tipo | Restricciones | Descripción |
|---|---|---|---|
| `id` | `UUID` | PK | Identificador único del usuario |
| `email` | `VARCHAR(255)` | NOT NULL, UNIQUE INDEX | Dirección de email, usada como identificador de login |
| `hashed_password` | `VARCHAR(255)` | NULL | Contraseña hasheada con bcrypt (NULL para usuarios OAuth) |
| `recovery_code_hash` | `BYTEA` | NULL | SHA-256 del código de recuperación (migración `0006_recovery_code`, ADR-034); NULL si la cuenta no tiene |
| `provider` | `VARCHAR(20)` | NOT NULL, default `'local'` | Proveedor de identidad: `'local'`, `'google'`, etc. |
| `provider_id` | `VARCHAR(255)` | NULL | ID único en el proveedor OAuth (`sub` de Google) |
| `username` | `VARCHAR(20)` | NULL, único case-insensitive | Identidad pública; se guarda en minúsculas |
| `avatar_filename` | `VARCHAR(255)` | NULL | Nombre del avatar subido en `/uploads/avatars/` (NULL = avatar DiceBear) |
| `bio` | `VARCHAR(500)` | NULL | Biografía pública opcional |
| `created_at` | `TIMESTAMPTZ` | NOT NULL, default `now()` | Fecha de creación |
| `updated_at` | `TIMESTAMPTZ` | NOT NULL, default `now()` | Última modificación |

### `entries`

Almacena cada ítem registrado en la colección de un usuario (anime, manga, videojuego, serie o película), con su configuración de progreso y el enlace al catálogo externo.

| Columna | Tipo | Restricciones | Descripción |
|---|---|---|---|
| `id` | `UUID` | PK | Identificador único |
| `user_id` | `UUID` | NOT NULL, FK → `users.id` ON DELETE CASCADE | Usuario propietario |
| `title` | `VARCHAR(500)` | NOT NULL | Título de la obra |
| `type` | `entry_type` (enum) | NOT NULL | `anime`, `manga`, `game`, `series` o `movie` (ADR-036) |
| `status` | `entry_status` (enum) | NOT NULL, CHECK `ck_entries_movie_status` | Estado de seguimiento; en `movie` solo `plan_to_watch`, `completed` o `dropped` |
| `rating` | `NUMERIC(3,1)` | NULL | Puntuación 1.0–10.0 |
| `year` | `INTEGER` | NULL | Año de publicación |
| `notes` | `TEXT` | NULL | Notas personales |
| `cover_image` | `VARCHAR(500)` | NULL | Ruta relativa de la portada |
| `progress_unit` | `progress_unit` (enum) | NULL | Unidad de progreso, derivada del tipo (ADR-009): `episodes` en anime y series, `chapters` en manga, `hours` en juegos y `views` en películas |
| `progress_total` | `NUMERIC(10,2)` | NULL, CHECK `>= 0` | Total objetivo de progreso; en una película siempre es 1 |
| `current_progress` | `NUMERIC(10,2)` | NULL, CHECK `>= 0` y `<= progress_total` | Progreso actual |
| `genres` | `JSON` | NULL | Géneros que devuelve el catálogo |
| `season` | `VARCHAR(6)` | NULL, solo `anime`, CHECK `winter`, `spring`, `summer` o `fall` | Temporada de emisión |
| `external_source` | `VARCHAR(10)` | NULL, CHECK `anilist`, `igdb` o `trakt`, en pareja con `external_id` | Catálogo de origen |
| `external_id` | `VARCHAR(32)` | NULL, en pareja con `external_source` | Identificador en el catálogo |
| `favorited_at` | `TIMESTAMPTZ` | NULL | Cuándo entró en Favoritas; NULL si no lo está (migración `0012_lists`, ADR-045) |
| `created_at` | `TIMESTAMPTZ` | NOT NULL, default `now()` | Fecha de creación |
| `updated_at` | `TIMESTAMPTZ` | NOT NULL, default `now()` | Última modificación |

### `works`

Caché de catálogo compartida por todos los usuarios (ADR-030). Guarda lo que cada fuente dice de una obra, con una fila por fuente e identificador: la misma obra se descarga una vez para toda la base. `external_id` es el id de la obra en esa fuente: el de AniList o IGDB en el catálogo de la entrada y, en lo que aportan Simkl, Steam y Trakt, el suyo. Trakt y Simkl numeran series y películas por separado, así que cada tipo de obra tiene su origen propio (ADR-036).

| Columna | Tipo | Restricciones | Descripción |
|---|---|---|---|
| `source` | `VARCHAR(10)` | NOT NULL, PK junto a `external_id`, CHECK `anilist`, `igdb`, `simkl`, `steam`, `trakt_show`, `trakt_film`, `simkl_show` o `simkl_film` | Fuente del bloque |
| `external_id` | `VARCHAR(32)` | NOT NULL, PK junto a `source` | Identificador de la obra en esa fuente |
| `data` | `JSONB` | NOT NULL | Lo que devolvió la fuente; vacío significa que no tiene la obra. En una serie, `seasons` guarda sus temporadas sin los especiales (ADR-036) |
| `fetched_at` | `TIMESTAMPTZ` | NOT NULL, default `now()` | Última consulta a la fuente |

La restricción de clave primaria es `works_pkey` (`source`, `external_id`) y el CHECK, `ck_works_source`. La fila no tiene usuario: `entries` sigue guardando sus propios campos de catálogo.

### `simkl_authorizations`, `simkl_connections` y `simkl_synced_entries`

Conexión opcional con Simkl (ADR-031). La primera guarda el intento de permiso en curso; las otras dos, el permiso concedido y lo último que se envió a Simkl de cada obra, sea anime, serie o película.

| Tabla | Columna | Tipo | Restricciones | Descripción |
|---|---|---|---|---|
| `simkl_authorizations` | `user_id` | `UUID` | PK, FK → `users.id` ON DELETE CASCADE | Persona que está conectando; un intento a la vez |
| | `state_hash` | `BYTEA` | NOT NULL | SHA-256 del `state` de OAuth: el `state` no se guarda en claro |
| | `verifier` | `BYTEA` | NOT NULL | `code_verifier` de PKCE, cifrado con AES-256-GCM |
| | `expires_at` | `TIMESTAMPTZ` | NOT NULL, default `now() + interval '10 minutes'` | Caducidad del intento |
| `simkl_connections` | `user_id` | `UUID` | PK, FK → `users.id` ON DELETE CASCADE | Cuenta conectada; una por persona |
| | `grant_id` | `UUID` | NOT NULL, UNIQUE | Permiso vigente; cambia al volver a conectar |
| | `tokens` | `BYTEA` | NOT NULL | Acceso y refresco cifrados con AES-256-GCM, con el `user_id` como dato asociado |
| | `expires_at` | `TIMESTAMPTZ` | NOT NULL | Caducidad del token de acceso; se renueva a falta de un día |
| | `connected_at` | `TIMESTAMPTZ` | NOT NULL, default `clock_timestamp()` | Última conexión |
| | `can_write` | `BOOLEAN` | NOT NULL | Si el permiso incluye `media:write` |
| | `send_changes` | `BOOLEAN` | NOT NULL, default `false` | Si se envían a Simkl los cambios de la biblioteca |
| | `needs_reconnect` | `BOOLEAN` | NOT NULL, default `false` | Simkl rechazó el permiso: hay que volver a conectar |
| | `activities` | `JSONB` | NULL | Última respuesta de `activities`, para pedir solo lo que cambió; `lists` nombra las listas de Simkl que se leyeron enteras (`anime`, `shows`, `movies`) |
| | `last_import_at` | `TIMESTAMPTZ` | NULL | Última importación confirmada |
| | `preview` | `JSONB` | NULL | Revisión pendiente de confirmar, tal como se enseñó |
| | `preview_at` | `TIMESTAMPTZ` | NULL | Cuándo se generó la revisión; caduca a la hora |
| `simkl_synced_entries` | `entry_id` | `UUID` | PK, FK → `entries.id` ON DELETE CASCADE | Entrada tal como la conoce Simkl |
| | `user_id` | `UUID` | NOT NULL, FK → `simkl_connections` ON DELETE CASCADE | Conexión a la que pertenece |
| | `external_id` | `TEXT` | NOT NULL | Identificador de catálogo de la entrada al enviarla: AniList en el anime y Trakt en series y películas |
| | `status` | `entry_status` (enum) | NOT NULL | Estado enviado |
| | `progress` | `INTEGER` | NULL | Episodios enviados |
| | `rating` | `DOUBLE PRECISION` | NULL | Nota enviada |
| | `unsent` | `BOOLEAN` | NOT NULL, default `false` | Simkl no reconoció la obra o rechazó el cambio; no se repite, pero se avisa en la página de Simkl |

Ninguna de las tres guarda tokens en claro: `simkl_authorizations.verifier` y `simkl_connections.tokens` solo se abren con `SIMKL_TOKEN_KEY`. Borrar la cuenta se lleva por delante las tres.

### `lists` y `list_entries`

Listas propias (migración `0012_lists`, ADR-045). Favoritas no tiene fila aquí: es `entries.favorited_at`.

| Tabla | Columna | Tipo | Restricciones | Descripción |
|---|---|---|---|---|
| `lists` | `id` | `UUID` | PK | Identificador |
| | `user_id` | `UUID` | NOT NULL, FK → `users.id` ON DELETE CASCADE | Propietario |
| | `name` | `VARCHAR(60)` | NOT NULL, sin dejarlo en blanco | Nombre |
| | `kind` | `TEXT` | NOT NULL, CHECK `manual` o `auto` | Quién la llena: la persona o los filtros |
| | `filter_type`, `filter_status`, `filter_genre`, `filter_min_rating` | `entry_type`, `entry_status`, `VARCHAR(100)`, `SMALLINT` 1–10 | NULL; solo en `auto` | Filtros; NULL no filtra |
| | `created_at` | `TIMESTAMPTZ` | NOT NULL | Fecha de creación |
| `list_entries` | `list_id`, `entry_id` | `UUID` | PK conjunta, FK ON DELETE CASCADE a `lists` y `entries` | Obra de una lista `manual` |
| | `added_at` | `TIMESTAMPTZ` | NOT NULL | Cuándo se añadió |

Las obras de una lista `auto` no se guardan: se calculan al consultarla.

### `progress_events`

Historial inmutable de cambios de progreso (ADR-008). Cada evento documenta el valor previo y el posterior.

| Columna | Tipo | Restricciones | Descripción |
|---|---|---|---|
| `id` | `UUID` | PK | Identificador único |
| `entry_id` | `UUID` | NOT NULL, FK → `entries.id` ON DELETE CASCADE | Entrada asociada |
| `previous_value` | `NUMERIC(10,2)` | NULL | Valor previo al evento |
| `current_value` | `NUMERIC(10,2)` | NOT NULL | Valor posterior al evento |
| `unit` | `progress_unit` (enum) | NOT NULL | Unidad del evento |
| `recorded_at` | `TIMESTAMPTZ` | NOT NULL, default `now()` | Momento del evento |
| `note` | `TEXT` | NULL | Nota opcional (motivo del reset) |
| `source` | `VARCHAR(50)` | NOT NULL | Origen: `web`, `browser_extension`, `assistant` o `glyphai` |
| `event_type` | `progress_event_type` (enum) | NOT NULL | `update` o `reset` |
| `user_id` | `UUID` | NULL, FK → `users.id` ON DELETE SET NULL | Usuario que registró el evento |

### `conversations` y `chat_messages`

Persistencia de conversaciones de GlyphAI (issue #45). El mensaje `system` no se persiste: se reconstruye en cada petición con el contexto RAG.

| Tabla | Columna | Tipo | Descripción |
|---|---|---|---|
| `conversations` | `id` | `UUID` PK | Identificador del hilo |
| | `user_id` | `UUID` FK → `users.id` | Propietario |
| | `title` | `VARCHAR(255)` | Título auto-generado |
| `chat_messages` | `id` | `UUID` PK | Identificador del mensaje |
| | `conversation_id` | `UUID` FK → `conversations.id` | Hilo asociado |
| | `role` | `VARCHAR(10)` | `user` o `assistant` |
| | `content` | `TEXT` | Contenido del mensaje |
| | `metadata` | `JSON` | Datos del mensaje, como las propuestas pendientes (ADR-023) |

### `device_tokens`

Tokens de acceso limitado para dispositivos externos (extensión Chrome y MCP, ADR-011). El token se almacena hasheado (SHA-256) y solo se muestra en texto plano una vez durante la activación.

| Columna | Tipo | Restricciones | Descripción |
|---|---|---|---|
| `id` | `UUID` | PK | Identificador |
| `user_id` | `UUID` | FK → `users.id` ON DELETE CASCADE | Propietario |
| `device_name` | `VARCHAR(50)` | NOT NULL | Nombre descriptivo |
| `token_hash` | `VARCHAR(64)` | NOT NULL, UNIQUE | SHA-256 del token (nunca el token plano) |
| `scope` | `VARCHAR(20)` | NOT NULL, default `'companion'` | `companion` (extensión) o `assistant` (MCP) |
| `pairing_code` | `VARCHAR(10)` | NULL, UNIQUE parcial | Código temporal del emparejamiento |
| `pairing_expires_at` | `TIMESTAMPTZ` | NULL | Caducidad del código de emparejamiento |
| `last_used_at` | `TIMESTAMPTZ` | NULL | Último uso |
| `expires_at` | `TIMESTAMPTZ` | NOT NULL | Expiración (90 días, renovable con el uso) |
| `is_revoked` | `BOOLEAN` | NOT NULL | Si fue revocado manualmente |
| `created_at`, `updated_at` | `TIMESTAMPTZ` | NOT NULL, default `now()` | Alta y última modificación |

### `auth_sessions`

Sesiones web con token de refresco (migración `0005_auth_sessions`, ADR-033 y ADR-034). Una fila por token emitido; el token en claro no se guarda nunca, solo su SHA-256. Al renovar, la fila queda marcada con `rotated_at` y nace otra con el mismo `family_id`. El `sid` del JWT de acceso es esa familia, y cada petición comprueba que siga abierta.

| Columna | Tipo | Restricciones | Descripción |
|---|---|---|---|
| `id` | `UUID` | PK | Identificador de la fila |
| `user_id` | `UUID` | NOT NULL, FK → `users.id` ON DELETE CASCADE | Propietario de la sesión |
| `family_id` | `UUID` | NOT NULL | Sesión a la que pertenece la fila; sobrevive a las renovaciones |
| `token_hash` | `BYTEA` | NOT NULL, UNIQUE | SHA-256 del token de refresco (nunca el token plano) |
| `created_at` | `TIMESTAMPTZ` | NOT NULL, default `clock_timestamp()` | Alta de la fila |
| `last_used_at` | `TIMESTAMPTZ` | NOT NULL, default `clock_timestamp()` | Último uso |
| `expires_at` | `TIMESTAMPTZ` | NOT NULL | Caducidad de la fila, 90 días desde que se creó |
| `rotated_at` | `TIMESTAMPTZ` | NULL | Momento en que se cambió por otra fila; delata la reutilización |
| `revoked_at` | `TIMESTAMPTZ` | NULL | Sesión cerrada a mano o por seguridad |
| `user_agent` | `TEXT` | NULL | Cabecera `User-Agent` con la que se abrió |

### `ai_usage` y `ai_calls`

Control del gasto de GlyphAI (ADR-025).

| Tabla | Columna | Tipo | Descripción |
|---|---|---|---|
| `ai_usage` | `id` | `UUID` PK | Identificador del consumo |
| | `user_id` | `UUID` FK → `users.id` ON DELETE CASCADE | Usuario que consume |
| | `kind` | `VARCHAR(30)` | Tipo de llamada |
| | `created_at` | `TIMESTAMPTZ` | Momento del consumo |
| `ai_calls` | `id` | `UUID` PK | Identificador de la llamada |
| | `user_id` | `UUID` FK → `users.id` ON DELETE SET NULL | Usuario (NULL si la cuenta desaparece) |
| | `kind` | `VARCHAR(30)` | Tipo de llamada |
| | `model` | `VARCHAR` | Modelo empleado |
| | `input_tokens`, `output_tokens` | `BIGINT` | Tokens consumidos |
| | `cost_usd` | `NUMERIC` | Coste calculado de la llamada |

---

## Enums

### `entry_type`

| Valor | Descripción |
|---|---|
| `anime` | Serie o película de animación japonesa |
| `manga` | Cómic o novela gráfica japonesa |
| `game` | Videojuego |
| `series` | Serie, con todas sus temporadas en una sola entrada (ADR-036) |
| `movie` | Película: 0 o 1 visionados (ADR-036) |

### `entry_status`

| Valor | Descripción |
|---|---|
| `watching` | En progreso (viendo / leyendo / jugando) |
| `completed` | Finalizado |
| `on_hold` | En pausa |
| `dropped` | Abandonado |
| `plan_to_watch` | Pendiente |

### `progress_unit`

| Valor | Descripción |
|---|---|
| `episodes` | Unidad fija para `anime` y `series`; en una serie, los episodios vistos de todas las temporadas (ADR-036) |
| `chapters` | Unidad fija para `manga` |
| `hours` | Unidad fija para `game` |
| `views` | Unidad fija para `movie`: 0 o 1 visionados (ADR-036) |
| `volumes`, `minutes`, `percentage` | Obsoletos para entradas nuevas; se conservan por compatibilidad con datos históricos (ADR-009) |

### `progress_event_type`

| Valor | Descripción |
|---|---|
| `update` | Cambio manual de progreso |
| `reset` | Reinicio explícito de progreso |

---

## Índices y Restricciones de Unicidad

| Tabla | Índice / Restricción | Columnas | Tipo | Justificación |
|---|---|---|---|---|
| `users` | `ix_users_email` | `email` | UNIQUE INDEX | Lookup en login |
| `users` | `ix_users_provider_provider_id` | `provider`, `provider_id` | UNIQUE PARTIAL INDEX | Unicidad de cuentas OAuth (`provider_id IS NOT NULL`) |
| `users` | `ix_users_username_lower` | `lower(username)` | UNIQUE INDEX | Unicidad case-insensitive del username |
| `entries` | `uq_entries_user_work` | `user_id`, `type`, `external_source`, `external_id` | UNIQUE PARTIAL INDEX | Una entrada por obra del catálogo (`external_id IS NOT NULL`, migración `0009_unique_work`, ADR-036) |
| `entries` | `uq_entries_user_unlinked` | `user_id`, `title`, `type`, `COALESCE(year, 0)` | UNIQUE PARTIAL INDEX | Sin vínculo, un título por tipo y año; un año que falta cuenta como el mismo (`external_id IS NULL`, ADR-036) |
| `entries` | `ix_entries_title_trigram` | `title` | GIN (`pg_trgm`) | Búsqueda por similitud de título |
| `entries` | `ix_entries_user_id_created_at` | `user_id`, `created_at` | COMPOSITE INDEX | Listados paginados ordenados por fecha |
| `entries` | `ix_entries_user_type_created` | `user_id`, `type`, `created_at` | COMPOSITE INDEX | Listados filtrados por tipo |
| `entries` | `ix_entries_user_title_lower` | `user_id`, `lower(title)` | COMPOSITE INDEX | Búsqueda y orden por título |
| `entries` | `ix_entries_user_rating` | `user_id`, `rating` | PARTIAL INDEX | Orden por nota (`rating IS NOT NULL`) |
| `entries` | `ix_entries_user_id` | `user_id` | INDEX | Acceso por usuario |
| `entries` | `ix_entries_external_ref` | `external_source`, `external_id` | PARTIAL INDEX | Propagar el total del catálogo a las entradas de la obra (`external_id IS NOT NULL`, ADR-030) |
| `entries` | `entries_user_favorites` | `user_id`, `favorited_at` | PARTIAL INDEX | Favoritas de una persona (`favorited_at IS NOT NULL`, ADR-045) |
| `lists` | `lists_user` | `user_id`, `created_at` | INDEX | Listas de una persona |
| `list_entries` | `list_entries_entry` | `entry_id` | INDEX | Listas de una entrada, y su borrado en cascada |
| `simkl_synced_entries` | `ix_simkl_synced_user` | `user_id` | INDEX | Recorrer lo enviado de una conexión (ADR-031) |
| `progress_events` | `ix_progress_events_entry_id_recorded_at` | `entry_id`, `recorded_at` | COMPOSITE INDEX | Historial ordenado |
| `device_tokens` | `device_tokens_token_hash_key` | `token_hash` | UNIQUE | Un token por dispositivo |
| `device_tokens` | `ix_device_tokens_pairing_code` | `pairing_code` | UNIQUE PARTIAL INDEX | Un código de emparejamiento vivo |
| `device_tokens` | `ix_device_tokens_user_id` | `user_id` | INDEX | Listado de dispositivos |
| `auth_sessions` | `auth_sessions_token_hash_key` | `token_hash` | UNIQUE | Un token de refresco por fila |
| `auth_sessions` | `auth_sessions_user_alive` | `user_id` | PARTIAL INDEX | Sesiones vivas de una persona (`revoked_at IS NULL`) |
| `auth_sessions` | `auth_sessions_family` | `family_id` | INDEX | Renovar y cerrar por familia |
| `conversations` | `ix_conversations_user_id` | `user_id` | INDEX | Listado de conversaciones |
| `chat_messages` | `ix_chat_messages_conversation_id` | `conversation_id` | INDEX | Mensajes del hilo |
| `ai_usage` | `ix_ai_usage_user_id_created_at` | `user_id`, `created_at` | COMPOSITE INDEX | Cuotas por ventana |
| `ai_calls` | `ix_ai_calls_created_at` | `created_at` | INDEX | Gasto por periodo |

---

## Migraciones

Las migraciones son archivos SQL en `apps/api-rust/migrations/`, con un `.up.sql` y un `.down.sql` por versión (`0001_baseline`, `0002_…`). `sqlx::migrate!()` las embebe en el binario, así que la imagen que despliega el esquema es la misma que ejecuta la API (ADR-027).

### Comandos principales

```bash
# Aplica las migraciones pendientes; no arranca el servidor ni migra al arrancar
cargo run --manifest-path apps/api-rust/Cargo.toml -- --migrate

# Deshace la última migración aplicada; se niega con la foto inicial
cargo run --manifest-path apps/api-rust/Cargo.toml -- --migrate-revert

# En el stack local, con la imagen ya construida
docker compose build && docker compose run --rm migrations && docker compose up -d
```

Una base creada con Alembic se adopta si está en la revisión `f8c4e6a1b3d5`: se compara el catálogo con la referencia de la foto inicial, se registra el checksum sin ejecutarla y se conserva `alembic_version`. Cualquier otro estado aborta con el nombre del objeto que falta o sobra.

### Convención de nombres

`NNNN_nombre_en_snake_case`: `0002_add_status_column_to_entries`. El `.down.sql` revierte exactamente lo que aplica el `.up.sql`.

### Reglas

- Nunca modificar una migración ya aplicada en producción. Si hay que corregir algo, se añade una nueva.
- El servidor no migra al arrancar: el despliegue lanza `--migrate` antes de sustituir la API, y un fallo deja la versión anterior en marcha.
- La reversión de un despliegue es, si el esquema cambió, `--migrate-revert` con la imagen nueva y después la imagen anterior de Rust.
- La 0007 (`series_and_movies`) solo añade valores a `entry_type` y `progress_unit`, así que la API anterior sigue leyendo mientras se despliega. Con series o películas guardadas no se puede deshacer: la bajada de la 0008 falla si alguna está vinculada a Trakt, y la de la 0007 se niega siempre, porque la versión anterior no sabría leerlas (ADR-036).
- La 0010 (`simkl_screen`) apunta como ya enviadas las series y películas de quien tenía activado el envío, igual que al activarlo, para que actualizar no suba la biblioteca entera. Su bajada borra esas filas y olvida `activities.lists`, así que la siguiente vista previa vuelve a pedir las listas enteras.
- La 0012 (`lists`) solo añade una columna y dos tablas, así que la API anterior sigue funcionando. Su bajada borra las favoritas y las listas, no las obras.
- `apps/api-rust/tests/migrations.rs` crea bases desechables y comprueba la subida desde cero, la adopción de Alembic, el rechazo de un catálogo divergente y la negativa a deshacer la foto inicial.
