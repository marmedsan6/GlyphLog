# Contrato de comportamiento Python: importación de listas

Fuente: código Python actual de GlyphLog. Todas las rutas de citas son relativas a la raíz del repo `C:/Users/mario/OneDrive/Escritorio/Gestiones/Mias/GlyphLog`, formato `ruta:línea`. Las librerías se leyeron en `apps/api/.venv/Lib/site-packages` (versiones de `apps/api/requirements.txt`: FastAPI 0.136.3, Pydantic 2.13.4, openai 2.53.0). Con el venv del proyecto se ejecutaron comprobaciones puntuales: validación de los esquemas reales (Pydantic), serialización JSON de `ImportParseResponse`, y el constructor del SDK de OpenAI con clave vacía. No se ejecutó ninguna llamada a un LLM, a AniList/IGDB ni a PostgreSQL, ni ningún test. Los puntos marcados como UNCLEAR o NOT FOUND son lo que no se pudo confirmar leyendo el código.

Rutas documentadas: 2 (`POST /api/v1/import/parse` y `POST /api/v1/import/execute`).

Convención: "422 (Pydantic)" significa que el cuerpo falla la validación de FastAPI/Pydantic. El handler global de `apps/api/app/main.py:73-83` devuelve `{"detail": "<msg1>; <msg2>"}` usando solo el campo `msg` de cada error (`main.py:78-82`); el cliente no recibe la ubicación del campo. Los textos `msg` son los de `pydantic_core` 2.13.4 (comprobados con el venv, ver S.9).

---

## Shared

### S.1 Montaje y prefijos

- `apps/api/app/routers/import_router.py:28`: `APIRouter(prefix="/import", tags=["import"])`.
- `apps/api/app/main.py:107`: `app.include_router(import_router, prefix="/api/v1", tags=["import"])`. Rutas finales: `/api/v1/import/parse` y `/api/v1/import/execute`.
- Ambas rutas son `POST` sin `status_code` explícito, así que responden 200 en éxito (`import_router.py:58, 82`).
- Ambas rutas son `async def`, pero las llamadas al LLM dentro del servicio son síncronas (ver Hallazgos H-11).

### S.2 Autenticación

- Ambas rutas usan `auth: AuthenticatedUser = Depends(get_current_user)` (`import_router.py:61, 85`). `get_current_user` es la dependencia **solo JWT** de `apps/api/app/core/security.py:83-123`. No se usa `get_current_user_flexible` (`security.py:143`). **No se aceptan device tokens** (`dt_...`) en estas rutas.
- Esquema: `OAuth2PasswordBearer(tokenUrl="/api/v1/auth/login")` (`security.py:16`).
- Sin cabecera `Authorization: Bearer <token>`: 401 `"Not authenticated"` (`apps/api/.venv/Lib/site-packages/fastapi/security/oauth2.py:418-421`, librería).
- `decode_access_token` (`security.py:58-80`), HS256 (`security.py:65-67`, `config.py:13`):
  - Expirado -> 401 `"Token expirado"` (`security.py:69-74`).
  - Cualquier `jwt.InvalidTokenError` -> 401 `"Token inválido"` (`security.py:75-80`). Un device token `dt_...` no es un JWT y cae aquí.
- `get_current_user` (`security.py:83-123`):
  - `sub` ausente o vacío -> 401 `"Token inválido: falta el subject"` (`security.py:97-102`).
  - `sub` no es UUID -> 401 `"Token inválido: subject no es un UUID válido"` (`security.py:104-111`).
  - Usuario no encontrado -> 401 `"Usuario no encontrado"` (`security.py:116-121`).
  - Devuelve el modelo `User`; el router usa `str(auth.id)` (`import_router.py:77, 95`).
- Los `headers={"WWW-Authenticate": "Bearer"}` de estas excepciones no se reenvían: el handler global de `HTTPException` solo devuelve `{"detail": ...}` (`main.py:51-57`).

### S.3 Rate limiting

- Ninguno. Ni `import_router.py` ni `import_service.py` ni `core/dependencies.py` usan `limiter` (búsqueda de texto: sin coincidencias).
- El `limiter` global (`apps/api/app/core/rate_limiter.py:4-6`) solo aplica a rutas con decorador `@limiter.limit` (`apps/api/app/main.py:44-45`). Configuración `rate_limit_login` y `rate_limit_register` únicamente (`config.py:18-19`).

### S.4 Manejo de errores globales (`apps/api/app/main.py`)

- `HTTPException` -> `JSONResponse(status_code=exc.status_code, content={"detail": exc.detail})` (`main.py:51-57`).
- `RequestValidationError` -> 422 `{"detail": "<msg>; <msg>"}` (`main.py:73-83`).
- Cualquier otra excepción no capturada -> 500 `{"detail": "Internal server error"}` (`main.py:86-93`). Con `DEBUG=true` el detalle es el traceback (`main.py:89`, `config.py:22`).
- Orden de resolución: FastAPI resuelve las dependencias (auth, `get_import_service`) antes de validar el cuerpo (`apps/api/.venv/Lib/site-packages/fastapi/dependencies/utils.py:628-662`, `:706-712`; lectura de código). Una excepción en una dependencia no pasa por los `try` del cuerpo de la ruta.

### S.5 Sesión de base de datos

- `get_db` (`apps/api/app/core/database.py:39-46`): una sesión por petición. Sin commit automático. Si la ruta lanza excepción, hace `rollback()` y la re-lanza (`database.py:43-46`).
- `expire_on_commit=False` (`database.py:19-23`).
- `get_entry_repository` (`apps/api/app/core/dependencies.py:34-35`) recibe la misma sesión `get_db` que el resto de la petición.

### S.6 Dependencias de la importación (`apps/api/app/routers/import_router.py:31-37`)

`get_import_service` construye `ImportService(llm_client, entry_repo, enrichment)` con:
- `llm_client` = `get_llm_client()` (`apps/api/app/core/dependencies.py:129-147`, ver S.7).
- `entry_repo` = `get_entry_repository()` (`dependencies.py:34-35`), con la sesión de la petición.
- `enrichment` = `get_catalog_enrichment_service()` (`dependencies.py:104, 107-109`), singleton con `ExternalSearchService` (`dependencies.py:96`).

### S.7 Selección del proveedor LLM (`apps/api/app/core/dependencies.py:129-147`)

| Valor de `AI_COMPLETION_PROVIDER` | Cliente | Parámetros | Referencia |
|---|---|---|---|
| `openai` | `OpenAIJsonlClient`, **nuevo en cada petición** | `api_key=settings.openai_api_key`, `model=settings.openai_model`, `base_url=settings.openai_base_url or None` | `dependencies.py:136-141` |
| `bedrock` (default) | `_bedrock_client` (singleton, creado al importar el módulo) | `model_id=settings.bedrock_model_id`, `region=settings.bedrock_region`, credenciales `aws_access_key_id`/`aws_secret_access_key` o `None` | `dependencies.py:116-121, 147` |
| Cualquier otro valor | `ValueError("AI_COMPLETION_PROVIDER inválido: <valor>. Usa 'openai' o 'bedrock'.")` | — | `dependencies.py:142-146` |

Valores por defecto (`apps/api/app/core/config.py`):
- `ai_completion_provider = "bedrock"` (`config.py:55`).
- `bedrock_model_id = "us.anthropic.claude-haiku-4-5-20251001-v1:0"` (`config.py:44`).
- `bedrock_region = "us-east-1"` (`config.py:45`).
- `openai_model = "gpt-4o-mini"` (`config.py:66`).
- `openai_api_key = ""` (`config.py:64`), `openai_base_url = ""` (`config.py:65`).

Nota: el `ValueError` del proveedor inválido se lanza al resolver la dependencia, fuera del `try` de la ruta; llega al handler global como 500 `"Internal server error"` (`main.py:86-93`). Con `openai` y clave vacía, el constructor del SDK lanza `OpenAIError` ("Missing credentials...") en la misma fase; comprobado con el `openai` 2.53.0 del venv. Mismo resultado: 500 `"Internal server error"`.

### S.8 Mapeo de errores LLM (`apps/api/app/core/llm_errors.py`)

Función `map_llm_error` (`llm_errors.py:129-134`): primero intenta Bedrock/botocore (`_map_bedrock_error`, `llm_errors.py:37-74`), luego OpenAI (`_map_openai_error`, `llm_errors.py:77-126`); si ninguno aplica devuelve `None`.

**Atención:** en la práctica este mapeo no se alcanza desde `/import/parse` (ver Ruta 1, sección E). Se documentan los textos literales por si el port necesita reproducirlos.

Bedrock (`ClientError`, `llm_errors.py:39-62`):
- Códigos transitorios `ThrottlingException`, `ProvisionedThroughputExceededException`, `ServiceUnavailable`, `TooManyRequestsException`, `SlowDown` (`llm_errors.py:17-23`) -> 503 `"El proveedor de IA (AWS Bedrock) esta saturado o no disponible. Intentalo de nuevo en unos segundos."` (`llm_errors.py:44-50`).
- Códigos de configuración `AccessDeniedException`, `UnrecognizedClientException`, `ExpiredTokenException`, `ValidationException`, `ResourceNotFoundException`, `InsufficientPermissions`, `NoCredential` (`llm_errors.py:26-34`) -> 503 `"El proveedor de IA (AWS Bedrock) no esta bien configurado (<code>). Revisa las credenciales AWS y que el modelo tenga acceso habilitado."` (`llm_errors.py:51-58`).
- Otro código -> 503 `"El proveedor de IA (AWS Bedrock) fallo con el error <code>."` (`llm_errors.py:59-62`).
- `BotoCoreError` -> 503 `"No se pudo contactar con el proveedor de IA (AWS Bedrock). Revisa las credenciales AWS en el servidor."` (`llm_errors.py:64-72`).

OpenAI (`llm_errors.py:90-124`), todos 503:
- `RateLimitError` -> `"El proveedor de IA (OpenAI) esta saturado. Intentalo de nuevo en unos segundos."` (`llm_errors.py:90-96`).
- `AuthenticationError` -> `"El proveedor de IA (OpenAI) rechaza la API key. Revisa OPENAI_API_KEY en el .env."` (`llm_errors.py:97-104`).
- `APIConnectionError` -> `"No se pudo contactar con el proveedor de IA (OpenAI). Revisa OPENAI_BASE_URL y la conexion."` (`llm_errors.py:105-112`).
- `APIStatusError` -> `"El proveedor de IA (OpenAI) respondio con error <status_code>."` (`llm_errors.py:113-118`).
- `OpenAIError` genérico -> `"Error del proveedor de IA (OpenAI): <error>"` (`llm_errors.py:119-124`).

### S.9 Esquemas Pydantic: comprobación de lectura y de ejecución

Comprobación ejecutada con `apps/api/.venv/Scripts/python.exe` (script en el scratchpad, sin leer `.env`). Resultados:

- `ParsedEntry` acepta `year=1920` -> OK. `EntryCreate` con `year=1920` -> `"Input should be greater than or equal to 1950"`.
- `ParsedEntry` sin `confidence` -> `"Field required"`.
- `ParsedEntry` con `progress_total=-1` -> `"Input should be greater than or equal to 0"`.
- `ParsedEntry` con `rating=11` -> `"Input should be less than or equal to 10"`.
- `ParsedEntry` con `type="book"` -> `"Input should be 'anime', 'manga' or 'game'"`.
- `ParsedEntry` con título de 600 caracteres -> OK (sin límite en el esquema).
- `EntryCreate` con `progress_total=12.5` y `progress_unit="episodes"` -> `"Value error, El total de progreso para 'episodes' debe ser un número entero"`.
- `EntryCreate` **no tiene el campo `current_progress`** (`"current_progress" in EntryCreate.model_fields` -> `False`); pasarlo al constructor no deja rastro en el `model_dump()`.
- `ImportParseRequest` con `content` de 9 caracteres -> `"String should have at least 10 characters"`; con 1 000 001 caracteres -> `"String should have at most 1000000 characters"`; con `source="foo"` -> `"Input should be 'mal', 'anilist', 'kitsu', 'steam' or 'text'"`.
- `ImportExecuteRequest` con 501 entradas -> `"List should have at most 500 items after validation, not 501"`; con 0 entradas -> OK; sin `entries` -> `"Field required"`.
- Serialización: `ImportParseResponse` serializa `current_progress` y `progress_total` (`Decimal`) como **cadenas JSON** (`"current_progress":"3"`, `"progress_total":"12"`) y `confidence` como número (`1.0`).

### S.10 Modelo `entries` y restricciones (`apps/api/app/models/entry.py`)

Columnas que toca la importación (`entry.py:57-90`):
- `id` UUID PK, `default=uuid.uuid4` (`entry.py:60`).
- `user_id` UUID FK `users.id` `ON DELETE CASCADE`, indexado, NOT NULL (`entry.py:61-65`).
- `title` String(500) NOT NULL (`entry.py:66`).
- `type` Enum `entry_type` NOT NULL (`entry.py:67`). Valores `anime`, `manga`, `game` (`entry.py:29-32`).
- `status` Enum `entry_status` NOT NULL (`entry.py:68-70`). Valores `watching`, `completed`, `on_hold`, `dropped`, `plan_to_watch` (`entry.py:35-40`).
- `rating` Numeric(3,1) NULL (`entry.py:73`). `year` Integer NULL (`entry.py:74`). `notes` Text NULL (`entry.py:75`). `cover_image` String(500) NULL (`entry.py:76`).
- `genres` JSON NULL (`entry.py:79`). Migración: `apps/api/alembic/versions/2026_08_14_1200_a1c9d2e4f5b6_add_genres_to_entries.py:28`.
- `progress_unit` Enum `progress_unit` NULL (`entry.py:82-84`).
- `progress_total` Numeric(10,2) NULL (`entry.py:85-87`).
- `current_progress` Numeric(10,2) NULL, `default=0` (`entry.py:88-90`).
- `created_at`, `updated_at` timestamptz NOT NULL, `server_default=now()`; `updated_at` con `onupdate=now()` (`apps/api/app/models/base.py:11-24`).

Restricciones (`entry.py:99-120`):
- Índice único `uq_entries_user_title_type` sobre `(user_id, title, type)` (`entry.py:100`). Migración: `apps/api/alembic/versions/2026_06_12_1912_adc57cb8eb31_add_unique_constraint_user_title_type.py:23`. **Es sensible a mayúsculas** (`title` sin `lower`), y **incluye `type`**.
- `CHECK progress_total IS NULL OR progress_total >= 0` (`entry.py:105-108`).
- `CHECK current_progress IS NULL OR current_progress >= 0` (`entry.py:109-112`).
- `CHECK progress_total IS NULL OR current_progress IS NULL OR current_progress <= progress_total` (`entry.py:114-120`).

Mapeo de unidad fija por tipo (`entry.py:49-54`): `anime -> episodes`, `manga -> chapters`, `game -> hours`.

No hay triggers en `apps/api/alembic` (búsqueda de texto: sin coincidencias).

### S.11 Esquema de la entrada de catálogo (`apps/api/app/schemas/entry.py`)

`EntryCreate` (`schemas/entry.py:54-114`), usado por la importación:
- `title: str` (`:56`), validador: `strip()`, no vacío, máx. 500 (`:70-78`).
- `type: EntryType` (`:57`), `status: EntryStatus` (`:57`).
- `rating: float | None`, `ge=1.0, le=10.0` (`:58`).
- `year: int | None`, `ge=1950, le=2100` (`:59`).
- `notes: str | None`, `max_length=5000` (`:60`), validador `strip()` (`:80-85`).
- `cover_image: str | None`, `max_length=500` (`:62`).
- `genres: list[str] | None` (`:65`), validador: `strip`, sin vacíos, sin duplicados sin distinguir mayúsculas, `None` si queda vacío (`:87-103`).
- `progress_unit: ProgressUnit | None` (`:67`), `progress_total: float | None`, `ge=0` (`:68`).
- Validador de modelo (`:105-114`): unidad compatible con el tipo (`_validate_progress_unit_for_type`, `:24-37`); `progress_total` no negativo; `progress_total` entero salvo `hours` (`_require_integer_total_for_unit`, `:40-51`).

`EntryUpdate` (`schemas/entry.py:117-193`), usado en el enriquecimiento: `genres: list[str] | None` (`:125`), `cover_image` (`:124`), validador `genres_clean` (`:150-166`), rechazo de `null` en `type`/`status` (`:168-177`).

`EntryCreate` no tiene `current_progress` (ver S.9).

---

## Route 1: POST /api/v1/import/parse

**Código:** `apps/api/app/routers/import_router.py:58-79`. Servicio `apps/api/app/services/import_service.py:54-102`.

### 1. Método, ruta, auth, rate limit

- Método `POST`, ruta `/api/v1/import/parse` (`import_router.py:58`, `main.py:107`).
- Auth: **JWT bearer** (`import_router.py:61`, `security.py:83-123`). Ver S.2.
- Rate limit: **ninguno** (S.3).
- Tags: `import` (`import_router.py:28`).
- Descripción OpenAPI (docstring, `import_router.py:64-75`): "Parsea una lista de contenido con Claude/Bedrock." y lista las fuentes: `mal` (XML o HTML), `anilist` (JSON export), `kitsu` (JSON export), `steam` (lista de juegos), `text` (texto libre). Indica "~5-15k tokens por lista de 100 entradas". La docstring no refleja que el proveedor puede ser OpenAI (S.7).

### 2. Request

**Content-Type:** `application/json`. Un solo parámetro Pydantic `request: ImportParseRequest` (`import_router.py:59-60`), así que el cuerpo es el objeto directamente (sin envoltorio). No hay `multipart/form-data` ni subida de ficheros. El frontend lee el fichero en el navegador (`apps/web/src/utils/import-file.ts`) y envía solo el texto.

Esquema `ImportParseRequest` (`apps/api/app/schemas/import_schema.py:44-55`):

| Campo | Tipo | Obligatorio | Default | Validadores / restricciones | Referencia |
|---|---|---|---|---|---|
| `source` | `ImportSource` (enum string) | sí | — | Valores: `"mal"`, `"anilist"`, `"kitsu"`, `"steam"`, `"text"` | `import_schema.py:47`, enum `:11-18` |
| `content` | `str` | sí | — | `min_length=10`, `max_length=1_000_000` (caracteres). Sin `strip()` en el esquema | `import_schema.py:48-55` |

Valores exactos de `ImportSource` (`import_schema.py:14-18`): `MAL="mal"`, `ANILIST="anilist"`, `KITSU="kitsu"`, `STEAM="steam"`, `TEXT="text"`.

Errores de validación del cuerpo: ver Errores.

**Formatos de fichero y parseo.** El backend no parsea XML, JSON ni HTML con librerías. Solo hay dos mecanismos:

1. **MAL, bloques `<anime>`:** si `source == "mal"` y el contenido contiene al menos un bloque `<anime>...</anime>` (regex `<anime>.*?</anime>` con `re.DOTALL`, `import_service.py:38, 162-163`), el contenido se divide en chunks de hasta 30 bloques (`MAX_CHUNK_ENTRIES = 30`, `import_service.py:35`). Cada chunk = cabecera (todo el texto antes del primer `<anime>`, `import_service.py:175-181`) + bloques unidos con `"\n"` + `"\n"` (`import_service.py:167-171`). El XML no se interpreta: el LLM recibe el texto crudo.
2. **Resto de casos** (anilist, kitsu, steam, text, y MAL sin bloques `<anime>`, por ejemplo HTML): `_split_content` cae al fallback por líneas (`import_service.py:146-153`). Se toman las líneas no vacías; si hay 30 o menos, el chunk es el contenido original sin modificar (`:146-148`); si hay más, se agrupan de 30 en 30 líneas no vacías unidas con `"\n"` (`:150-153`). Un JSON multilínea se parte por líneas (ver Hallazgos H-15).

Ningún formato se valida antes del LLM. No hay detección de formato por contenido: el `source` solo cambia el texto del prompt (`_get_format_description`, `import_service.py:269-278`) y la regla de bloques MAL.

### 3. Response

Status **200**. Modelo `ImportParseResponse` (`import_schema.py:58-64`):

| Campo | Tipo | Notas | Referencia |
|---|---|---|---|
| `entries` | `list[ParsedEntry]` | Obligatorio. Orden: el de los chunks, y dentro de cada chunk el del LLM. Puede contener duplicados (no se filtran) | `import_schema.py:61`, `import_service.py:80-84, 102` |
| `warnings` | `list[str]` | `default_factory=list` | `import_schema.py:62-64` |

Cada `ParsedEntry` (`import_schema.py:21-41`), serializado por Pydantic (S.9 para `Decimal`):

| Campo | Tipo | Obligatorio | Restricciones | Línea |
|---|---|---|---|---|
| `title` | `str` | sí | sin `strip`, sin longitud máxima | `:24` |
| `type` | `EntryType` | sí | `anime`, `manga`, `game` | `:25`, `entry.py:29-32` |
| `status` | `EntryStatus` | sí | `watching`, `completed`, `on_hold`, `dropped`, `plan_to_watch` | `:26`, `entry.py:35-40` |
| `rating` | `int \| null` | no (default `None`) | `ge=1`, `le=10` | `:27` |
| `current_progress` | `Decimal \| null` | no (default `None`) | `ge=0`; validador `v < 0` -> "El progreso no puede ser negativo" (inalcanzable tras `ge=0`) | `:28, :36-41` |
| `progress_total` | `Decimal \| null` | no (default `None`) | `ge=0`; mismo validador | `:29` |
| `year` | `int \| null` | no (default `None`) | `ge=1900`, `le=2100` | `:30` |
| `notes` | `str \| null` | no (default `None`) | `max_length=1000` | `:31` |
| `confidence` | `float` | **sí** (sin default) | `ge=0.0`, `le=1.0` | `:32-34` |

### 4. Errores

| Código | `detail` literal | Condición | Referencia |
|---|---|---|---|
| 401 | `Not authenticated` | Falta cabecera Bearer | `oauth2.py:418-421` (librería) |
| 401 | `Token expirado` | JWT expirado | `security.py:69-74` |
| 401 | `Token inválido` | JWT no válido, o device token `dt_...` | `security.py:75-80` |
| 401 | `Token inválido: falta el subject` | `sub` ausente o vacío | `security.py:97-102` |
| 401 | `Token inválido: subject no es un UUID válido` | `sub` no es UUID | `security.py:104-111` |
| 401 | `Usuario no encontrado` | El usuario del token no existe | `security.py:116-121` |
| 422 | `"<msg>; <msg>"` (Pydantic) | Falla `ImportParseRequest`. Mensajes: `String should have at least 10 characters`, `String should have at most 1000000 characters`, `Input should be 'mal', 'anilist', 'kitsu', 'steam' or 'text'`, `Field required` (S.9) | `main.py:73-83` |
| 422 | `Error al parsear la lista: <str(error)>` | Excepción `ValueError` que escapa de `parse_import`. **No se identificó ningún camino** (U-3) | `import_router.py:45-50` |
| 500 | `Error interno al procesar la importación` | Excepción no-LLM que escapa de `parse_import` (por ejemplo, fallo de BD en `list_by_user`, `import_service.py:309`) | `import_router.py:51-55` |
| 500 | `Internal server error` | Fallo al resolver dependencias: proveedor LLM inválido, o `OpenAIError` con clave OpenAI vacía (S.7) | `main.py:86-93` |
| 503 | (textos de S.8) | **No alcanzable desde esta ruta**: los errores del LLM se capturan por chunk (sección E) | `import_service.py:85-91` |

**E. Errores del LLM dentro de la ruta: no devuelven error HTTP.**
- Cualquier excepción durante `_parse_chunk` (incluidos `ClientError`, `BotoCoreError`, `OpenAIError`, `ValueError` de JSON, `KeyError`) se captura en `parse_import` (`import_service.py:81-91`). El chunk se omite y se añade un warning:
  `f"Error al analizar el bloque {idx + 1} de {len(chunks)}: no se pudieron extraer sus entradas."` (`import_service.py:88-90`).
  Ejemplo: `"Error al analizar el bloque 1 de 2: no se pudieron extraer sus entradas."`.
- El `try` de la ruta (`import_router.py:76-79`) solo recibe excepciones que escapen de `parse_import`. Con un fallo del LLM, la respuesta es **200** con `entries` parcial o vacío y `warnings` con el mensaje anterior.
- Con todos los chunks fallidos: `{"entries": [], "warnings": ["Error al analizar el bloque 1 de N: ...", ...]}`, 200.

### 5. Uso del LLM

**Proveedor y modelo:** S.7. Por defecto Bedrock con `us.anthropic.claude-haiku-4-5-20251001-v1:0` (`config.py:44`), región `us-east-1` (`config.py:45`). Con `AI_COMPLETION_PROVIDER=openai`, `gpt-4o-mini` (`config.py:66`).

**Llamadas:** una por chunk, **secuenciales** (`import_service.py:81-91`). Nº de llamadas = `ceil(N_bloques_o_líneas / 30)`. El contenido nunca llega vacío: el esquema exige al menos 10 caracteres (`import_schema.py:50`), así que siempre hay al menos un chunk.

**Parámetros de la llamada:**
- Temperatura: `0.3` (`import_service.py:113`).
- `max_tokens`: 4096 en ambos proveedores (valor por defecto del cliente, no se sobrescribe desde `dependencies.py`): Bedrock `bedrock/client.py:27` (enviado en `client.py:79`); OpenAI `llm.py:63` (enviado en `llm.py:87`).
- Bedrock: `anthropic_version="bedrock-2023-05-31"` (`bedrock/client.py:78`). Llamada síncrona `invoke_model` (`bedrock/client.py:122-125`).
- Bedrock timeouts: `connect_timeout=10`, `read_timeout=25`, `retries={"max_attempts": 2, "mode": "standard"}` (`bedrock/client.py:54-56`). Semántica exacta de `max_attempts` según botocore: UNCLEAR (U-4).
- OpenAI: `chat.completions.create(model, messages, temperature, max_tokens)` (`llm.py:83-88`). Sin `response_format`. Sin timeout ni `max_retries` explícitos: valores del SDK instalado (`timeout` connect 5.0 / read 600, `max_retries` 2; comprobado con `openai` 2.53.0, `requirements.txt:37`).
- Reintentos de la aplicación: **ninguno**. Un chunk fallido no se reintenta.
- Timeout total de la petición: **ninguno** en `parse_import`.

**System prompt** (`import_service.py:114-117`), texto literal (las dos cadenas se concatenan):

```
You are a parser for anime/manga/game lists. Extract structured data accurately.
```

Para OpenAI se envía como mensaje `role: system` (`llm.py:79-80`). Para Bedrock, como campo `system` (`bedrock/client.py:83-84`).

**Prompt de usuario**, plantilla literal en `apps/api/app/services/import_service.py:284-302` (método `_build_parse_prompt`, `import_service.py:280-302`):

```python
return f"""You are a parser for anime/manga/game lists. Parse this {source.value} list and extract entries.

Input format: {format_description}

For each entry, extract:
- title (string, canonical English name if possible)
- type (anime | manga | game)
- status (watching | completed | on_hold | dropped | plan_to_watch)
- rating (integer 1-10, null if not present)
- current_progress (decimal, null if not present)
- progress_total (decimal, null if not present)
- year (integer, null if not present)
- notes (string, null if not present)
- confidence (float 0.0-1.0, how confident you are in this parse)

Return ONLY a JSON array of entries, no additional text.

List content:
{content[:MAX_PARSE_CONTENT_CHARS]}"""  # Limitar para no exceder límites de contexto
```

**Variables interpoladas:**
- `source.value`: valor del enum en minúsculas: `mal`, `anilist`, `kitsu`, `steam` o `text` (`import_service.py:284`, `import_schema.py:14-18`).
- `format_description`: según `source` (`import_service.py:269-278`, `_get_format_description`):
  - `mal`: `"MyAnimeList XML export or HTML table copied from the web interface"` (`:272`).
  - `anilist`: `"AniList JSON export from settings"` (`:273`).
  - `kitsu`: `"Kitsu JSON export"` (`:274`).
  - `steam`: `"Steam library list copied from the Steam client"` (`:275`).
  - `text`: `"Free-form text (e.g., 'Death Note - Completed - 9/10')"` (`:276`).
  - Sin coincidencia: `"Unknown format"` (`:278`); inalcanzable con el enum.
- `content[:MAX_PARSE_CONTENT_CHARS]`: el chunk, truncado a 120 000 caracteres (`import_service.py:27, 302`). Con chunks de hasta 30 entradas esto rara vez trunca (ver H-14).

**Formato de salida esperado:** un array JSON de objetos con las claves del prompt (`title`, `type`, `status`, `rating`, `current_progress`, `progress_total`, `year`, `notes`, `confidence`). Las claves y valores reales no se fuerzan con herramientas ni con JSON mode; solo lo pide el texto.

**Parseo de la respuesta:**
- Bedrock (`bedrock/client.py:187-224`): `invoke` (`:95-139`) devuelve `content[0].text` (`:87-93`, error `ValueError("Respuesta de Bedrock sin contenido")` si no hay `content`). Luego: si el texto contiene "```json", se toma lo que hay entre esa marca y el siguiente "```"; si no, entre el primer "```" y el siguiente; `.strip()` (`:209-217`); `json.loads` (`:219-224`). Error: `ValueError("La respuesta no es JSON válido: <e>")` (`:224`).
- OpenAI (`llm.py:37-52`, `_extract_json`): misma lógica de fences (`:39-46`); `json.loads` (`:48-52`). Error: `ValueError("La respuesta del modelo no es JSON valido: <e>")` (`:52`). Texto `content` vacío -> `""` (`llm.py:89`), que falla en `json.loads`.
- `_parse_chunk` (`import_service.py:104-131`):
  - Si el resultado no es `list` -> `ValueError("Claude no devolvió un array JSON")` (`:120-121`). Un objeto JSON suelto también falla aquí.
  - Por cada elemento: `ParsedEntry(**item)` (`:124-126`). Si falla (cualquier excepción, incluido un elemento que no es dict): solo `logger.warning(f"Error validando entrada '{title}': {e}")` (`:127-129`). **No se añade warning a la respuesta.**
  - Devuelve la lista de `ParsedEntry` válidos, en orden (`:131`).

**Fallo del LLM o salida inválida:**
- Excepción del cliente o de parseo JSON -> chunk omitido + warning en la respuesta (sección E).
- Salida que no es lista -> chunk omitido + warning.
- Elementos inválidos -> se descartan sin aviso al usuario (log únicamente).
- Lista vacía `[]` -> cero entradas de ese chunk, sin warning.
- Respuesta 200 en todos los casos.

### 6. Efectos secundarios

Ninguno en BD: la ruta solo lee (`EntryRepository.list_by_user`, `import_service.py:309`, `entry_repository.py:158-166`). No crea `progress_events`, no escribe `entries`, no descarga imágenes.

**Deduplicación de aviso** (`import_service.py:304-321`, `_mark_duplicates`):
- Lee **todas** las entradas del usuario sin paginación (`list_by_user`, `entry_repository.py:158-166`).
- Conjunto de títulos existentes: `e.title.lower().strip()` (`import_service.py:310`).
- Cuenta las entradas parseadas cuyo `title.lower().strip()` está en ese conjunto (`:313-316`). **No compara el tipo.**
- Si hay al menos una, añade al final de `warnings`: `f"{duplicates_found} entradas ya existen en tu colección y serán omitidas"` (`:318-321`). Ejemplo: `"3 entradas ya existen en tu colección y serán omitidas"`.
- No modifica `entries` ni marca ninguna entrada.

**Orden de `warnings`:** primero los de chunks (en orden de chunk), después el de duplicados (`import_service.py:88-91` y `:97`).

**Llamadas externas:** solo al LLM. No se llama a AniList ni a IGDB en esta ruta.

---

## Route 2: POST /api/v1/import/execute

**Código:** `apps/api/app/routers/import_router.py:82-101`. Servicio `apps/api/app/services/import_service.py:183-267`.

### 1. Método, ruta, auth, rate limit

- Método `POST`, ruta `/api/v1/import/execute` (`import_router.py:82`, `main.py:107`).
- Auth: **JWT bearer** (`import_router.py:85`, `security.py:83-123`). Ver S.2.
- Rate limit: **ninguno** (S.3).
- Docstring OpenAPI (`import_router.py:88-93`): "Ejecuta la importación de entradas parseadas. Crea las entradas en batch dentro de una transacción. Las entradas duplicadas (por título) se omiten automáticamente." **La parte de "transacción" no coincide con el código** (ver Hallazgos H-3).

### 2. Request

**Content-Type:** `application/json`. Parámetro `request: ImportExecuteRequest` (`import_router.py:84`).

Esquema `ImportExecuteRequest` (`apps/api/app/schemas/import_schema.py:74-79`):

| Campo | Tipo | Obligatorio | Default | Restricciones | Referencia |
|---|---|---|---|---|---|
| `entries` | `list[ParsedEntry]` | sí | — | `max_length=500` (número de elementos). Lista vacía es válida (comprobado) | `import_schema.py:77-79` |

Cada elemento es un `ParsedEntry` (`import_schema.py:21-41`), con las mismas restricciones de la Ruta 1, sección 3. `confidence` es obligatorio aunque no se use en esta ruta. El cliente debe reenviar el objeto tal como lo devolvió `/parse`.

### 3. Response

Status **200**. Modelo `ImportExecuteResponse` (`import_schema.py:82-89`):

| Campo | Tipo | Restricciones | Referencia |
|---|---|---|---|
| `created` | `int` | `ge=0`. Número de entradas insertadas | `import_schema.py:85` |
| `skipped` | `int` | `ge=0`. Número de entradas omitidas por duplicado | `import_schema.py:86` |
| `errors` | `list[ImportError]` | `default_factory=list`. Una entrada por fallo | `import_schema.py:87-89` |

Cada `ImportError` (`import_schema.py:67-71`): `title: str` (obligatorio), `error: str` (obligatorio).

Ejemplo de forma: `{"created": 2, "skipped": 1, "errors": [{"title": "X", "error": "Error al crear: ..."}]}`.

**Suma:** `created + skipped + len(errors) == len(entries)` (cada entrada cae en exactamente un contador, `import_service.py:202-262`).

**Orden de `errors`:** el de la lista de entrada (bucle secuencial, `import_service.py:202`). No hay ordenación.

### 4. Errores

| Código | `detail` literal | Condición | Referencia |
|---|---|---|---|
| 401 | `Not authenticated`, `Token expirado`, `Token inválido`, `Token inválido: falta el subject`, `Token inválido: subject no es un UUID válido`, `Usuario no encontrado` | Auth (S.2) | `security.py` (ver Ruta 1) |
| 422 | `"<msg>; <msg>"` (Pydantic) | `ImportExecuteRequest` o algún `ParsedEntry` inválido. Mensajes comprobados: `List should have at most 500 items after validation, not 501`, `Field required` (p. ej. falta `confidence`, o falta `entries`), `Input should be 'anime', 'manga' or 'game'`, `Input should be greater than or equal to 0`, etc. (S.9) | `main.py:73-83` |
| 500 | `Error interno al ejecutar la importación` | Excepción que escape de `execute_import`. **Inalcanzable en la práctica**: todo el cuerpo del bucle está dentro de un `try` que captura `Exception` (ver H-20) | `import_router.py:94-101` |
| 200 (en `errors[].error`) | `Error al crear: <str(e)>` | Fallo por entrada (ver tabla de errores por entrada abajo). Es un error **dentro de una respuesta 200** | `import_service.py:258-262` |

**Errores por entrada** (`import_service.py:258-262`, mensaje `f"Error al crear: {str(e)}"`). Se generan cuando algo falla dentro del `try` de cada entrada (`:203-256`):
- `find_by_title_and_user` falla, por ejemplo `MultipleResultsFound` por `scalar_one_or_none` (`entry_repository.py:155-156`, ver H-6).
- Construcción de `EntryCreate` falla (`import_service.py:215-226`): título vacío tras `strip()`, título > 500, año 1900-1949 (EntryCreate exige 1950-2100), `progress_total` no entero para `anime`/`manga`, y similares (S.11). El `str(e)` es el de `pydantic.ValidationError`, de formato multilínea (U-2).
- `repository.create` falla: `IntegrityError` (se hace rollback y se re-lanza, `entry_repository.py:108-110`), u otro error de BD.
- Nota: el `try` de enriquecimiento (`import_service.py:236-256`) tiene su propio `except` y **no** genera error en la respuesta.

### 5. Uso del LLM

**Ninguno.** `execute_import` no llama a `llm_client`. Las dependencias del `ImportService` se construyen igual (`import_router.py:31-37`), pero la ruta no usa el LLM. La resolución de `get_llm_client` se ejecuta igualmente como parte de `get_import_service` (`import_router.py:32`), así que un proveedor mal configurado también hace fallar esta ruta con 500 `"Internal server error"` (S.7, Hallazgos H-21).

### 6. Efectos secundarios

**Procedimiento por entrada** (`import_service.py:202-262`), en orden de entrada:

1. **Duplicado:** `find_by_title_and_user(title=entry.title.strip(), user_id)` (`:205-207`). Consulta `lower(title) == lower(:title)` **sin filtrar por tipo** y con `scalar_one_or_none` (`entry_repository.py:146-156`). Si existe -> `skipped += 1`, log debug, siguiente entrada (`:209-212`).
2. **Construcción de `EntryCreate`** (`:215-226`):
   - `title = entry.title.strip()`.
   - `type = entry.type`, `status = entry.status`, `rating = entry.rating`, `year = entry.year`, `notes = entry.notes`.
   - `progress_unit = FIXED_UNIT_BY_TYPE[entry.type]` (`:222`, `entry.py:49-54`): anime -> `episodes`, manga -> `chapters`, game -> `hours`.
   - `progress_total = entry.progress_total`.
   - `current_progress = entry.current_progress or Decimal("0")` (`:224`). **Este valor se pierde** (ver Hallazgos H-4).
   - `cover_image = None` (`:225`): "No se importa cover_image".
   - No se pasan `genres` (no existe el campo en el constructor).
3. **Inserción:** `repository.create(user_id=UUID(user_id), data=entry_data)` (`:229-231`) -> `entry_repository.py:89-110`:
   - `Entry(user_id, title, type, status, rating, year, notes, cover_image, progress_unit, progress_total, current_progress=0)` (`entry_repository.py:90-102`). **`current_progress=0` fijo** (`:101`).
   - `add`, `commit`, `refresh` (`:103-106`). `IntegrityError` -> `rollback` y re-lanzar (`:108-110`).
4. `created += 1` (`import_service.py:232`).
5. **Enriquecimiento best-effort** (`import_service.py:235-256`), solo si `self.enrichment is not None` (siempre lo es en esta ruta, `dependencies.py:104, 107-109`):
   - `find_enrichment(entry_data.title, entry_data.type)` (`:238-240`), ver abajo.
   - Si `genres` no está vacío -> `update_fields["genres"]` (`:242-243`). Si hay `cover_image` -> `update_fields["cover_image"]` (`:244-245`).
   - Si hay algo que actualizar: `repository.update(created_entry.id, user_id=UUID(user_id), data=EntryUpdate(**update_fields))` (`:246-251`) -> `entry_repository.py:112-128`: `get_by_id`, asigna los campos presentes en `data` (`exclude_unset=True`), `commit`, `refresh`.
   - Cualquier excepción aquí -> `logger.debug` (`:252-256`). **No se informa en la respuesta** y la entrada cuenta como `created`.

**Búsqueda de catálogo `find_enrichment`** (`catalog_enrichment_service.py:33-54`):
- Llama a `ExternalSearchService.search(title, entry_type=entry_type)` (`:45`).
- Recorre `response.results` y devuelve el **primero** que cumpla `result.title.lower() == title.lower() and result.type == entry_type` (`:46-51`). Devuelve `genres` y `cover_image` de ese resultado.
- Cualquier excepción -> `logger.warning` y `CatalogEnrichment()` vacío (`:52-54`). Nunca lanza.
- Sin coincidencia -> vacío.

**Búsqueda `ExternalSearchService.search`** (`external_search_service.py:65-130`):
- Clave de caché `f"{query.strip().lower()}::{entry_type.value}"` (`:69-73`). Caché de éxito TTL 3600 s, máx. 1000 (`:58`). Caché negativa TTL 60 s tras cualquier fallo (`:61`, `:82-84`, `:128`).
- Con `entry_type=anime`: solo AniList, `search_by_type(..., ANIME)` (`:89-90`). Con `manga`: solo AniList, `MANGA` (`:91-92`). Con `game`: solo IGDB (`:93-94`).
- Resultados ordenados por título en minúsculas (`:119`). Caché solo si no hubo fallos (`:123-128`).
- AniList (`anilist_client.py`): endpoint `https://graphql.anilist.co` (`:79`). `perPage: 5`, `sort: SEARCH_MATCH` (`:46-47`). Timeout 5.0 s por intento (`:97`). Hasta 3 intentos, reintenta 429/500/502/503/504 y errores de red (`:89`, `:112`, `:139-149`). `title = english or romaji or "Sin título"` (`:213-216` anime, `:229-232` manga). `genres = item.genres or []` (`:225`, `:246`). `cover_image = coverImage.large` (`:221`, `:242`). Constructores: `_build_anime_result` (`:212`) y `_build_manga_result` (`:228`).
- IGDB (`igdb_client.py`): sin credenciales -> `[]` (`:114-116`). Token OAuth de Twitch con timeout 10 s (`:76`). Búsqueda `search "<query>"; limit 5; where version_parent = null;` (`:124-127`), **sin escapar comillas** (ver H-16 de la lista de riesgos). Timeout 5.0 s (`:134`). `title = name or "Sin título"` (`:143`). `genres = [g.name ...]` (`:144`). `cover_image` = `https://images.igdb.com/igdb/image/upload/t_cover_big/{image_id}.jpg` (`igdb_client.py:26`, `:152-153`).

**Transacción y atomicidad:**
- No hay transacción global. `get_db` no inicia ni confirma (`database.py:39-46`). Cada `create` hace `commit` propio (`entry_repository.py:105`); cada `update` del enriquecimiento hace su propio `commit` (`:123`).
- **No es todo-o-nada.** Si el proceso falla a mitad, las entradas ya confirmadas permanecen. Si una entrada falla, las demás siguen (`import_service.py:202-262`).

**Eventos de progreso:** no se crean. La ruta no llama a `ProgressEventRepository` (`entry_repository.py:89-110` no lo toca). No hay triggers de BD (S.10). Resultado: ninguna fila nueva en `progress_events`.

**Tablas y columnas escritas:**

| Tabla | Columnas | Cuándo | Referencia |
|---|---|---|---|
| `entries` (INSERT) | `id` (default uuid4), `user_id`, `title` (stripped), `type`, `status`, `rating`, `year`, `notes`, `cover_image` (NULL), `progress_unit` (fijo por tipo), `progress_total`, `current_progress` (siempre 0), `created_at`/`updated_at` (server default) | Por entrada no duplicada y válida | `entry_repository.py:90-106`, `models/base.py:11-24` |
| `entries` (UPDATE) | `genres` (JSON), `cover_image` | Solo si el catálogo devuelve géneros o portada | `import_service.py:241-251`, `entry_repository.py:118-124` |
| `entries.updated_at` | `onupdate=now()` | En el UPDATE del enriquecimiento | `models/base.py:19-23` |

- No se escribe `genres` en el INSERT (la columna queda NULL hasta el UPDATE).
- `cover_image` guarda la URL externa (AniList/IGDB), no un fichero local (no hay descarga en esta ruta).

**Orden de resultados:** input order. No hay ordenación por título ni por fecha.

**Llamadas externas durante la petición:** por cada entrada creada, búsqueda en AniList o IGDB (sección anterior). Secuencial. No hay límite de tiempo global (ver H-10).

---

## Hallazgos

Comportamiento que parece un error o un riesgo. No son cambios de contrato, pero el port debe decidir si los replica o los corrige. Todo se basa en lectura de código salvo que se indique.

- **H-1 (fallos del LLM ocultos como 200).** Los errores del LLM se capturan por chunk (`apps/api/app/services/import_service.py:81-91`). El handler de `main.py` y `map_llm_error` (`apps/api/app/core/llm_errors.py:129-134`) nunca se alcanzan desde `/import/parse`. Una caída de Bedrock, credenciales erróneas o cuota agotada devuelven **200** con `entries: []` y un warning genérico. La clasificación 503 del mapeo no se usa. El test e2e `apps/e2e/e2e-tests/tests/import/import-real.spec.ts:16-18` espera 503 sin credenciales; no coincide con el código.
- **H-2 (entradas descartadas sin aviso).** Un elemento que no valide `ParsedEntry` se descarta solo con `logger.warning` (`import_service.py:124-129`). El usuario no ve warning. Ejemplos de salida del LLM que se descartan: `confidence` ausente, `progress_total` negativo y `type` fuera del enum (comprobados con el venv, S.9). `rating: 8.5` también se descartaría porque `rating` es `int` (lectura de Pydantic, no comprobada).
- **H-3 (docstring falso sobre transacción).** `import_router.py:91` dice "Crea las entradas en batch dentro de una transacción". No hay transacción: `create` hace `commit` por entrada (`entry_repository.py:105`) y `update` también (`:123`). Un fallo a mitad deja las anteriores confirmadas. El port debe decidir si mantiene el comportamiento por entrada (el código actual) o pasa a todo-o-nada (lo que promete la docstring).
- **H-4 (`current_progress` se pierde siempre).** `execute_import` pasa `current_progress` (`import_service.py:224`), pero `EntryCreate` no tiene ese campo (`schemas/entry.py:54-68`, comprobado: `False`), y `EntryRepository.create` fija `current_progress=0` (`entry_repository.py:101`). Todas las entradas importadas quedan con progreso 0, aunque el LLM lo haya extraído. Sí se validan `progress_total` y su coherencia (`EntryCreate`, `schemas/entry.py:105-114`), aunque luego no se guarde el progreso.
- **H-5 (deduplicación solo por título, ignora tipo).** `find_by_title_and_user` compara `lower(title)` sin `type` (`entry_repository.py:152-153`), y `_mark_duplicates` también (`import_service.py:310-315`). Un anime "Dune" y un manga "Dune" no pueden coexistir por importación: el segundo se cuenta como `skipped`. La BD permite ambos (índice `(user_id, title, type)` sensible a mayúsculas, `entry.py:100`, migración `2026_06_12_1912_adc57cb8eb31...:23`). La comparación de la app es case-insensitive y el índice es case-sensitive; la app omite más casos de los que la BD prohibiría.
- **H-6 (posible 422/`errors` por duplicados múltiples).** `find_by_title_and_user` usa `scalar_one_or_none()` (`entry_repository.py:155-156`). Si el usuario ya tiene dos entradas cuyo título coincide en minúsculas (lo permite el índice, por ejemplo "Dune" anime y "DUNE" manga), la búsqueda lanza `MultipleResultsFound`, que se convierte en `errors` con `Error al crear: ...` (`import_service.py:258-262`). Lectura de código; no reproducido en BD.
- **H-7 (rango de año incompatible).** `ParsedEntry.year` admite 1900-2100 (`import_schema.py:30`), pero `EntryCreate.year` exige 1950-2100 (`schemas/entry.py:59`). Una entrada de 1900-1949 pasa `/parse` y `/execute` la marca como error `Error al crear: ...`. Comprobado con el venv (S.9).
- **H-8 (título sin límite en parse).** `ParsedEntry.title` no tiene longitud máxima (`import_schema.py:24`), pero `EntryCreate` rechaza más de 500 (`schemas/entry.py:76-77`). Comprobado: 600 caracteres pasan `/parse` y fallan en `/execute`.
- **H-9 (fallo de enriquecimiento invisible).** Un error al actualizar géneros/portada se registra en debug (`import_service.py:252-256`) y la entrada cuenta como `created`. No hay forma de saber en la respuesta que faltan géneros.
- **H-10 (enriquecimiento síncrono, secuencial y sin límite global).** Por cada entrada creada se hace una o más peticiones HTTP a AniList (hasta 3 intentos y esperas de reintento, `anilist_client.py:89, 112-131`) o a IGDB (token + búsqueda). Con hasta 500 entradas, la petición puede tardar mucho sin timeout global. El caché de `ExternalSearchService` es solo en memoria de proceso (`external_search_service.py:58`), así que no se comparte entre procesos.
- **H-11 (llamadas bloqueantes dentro de `async def`).** `parse_import` es `async` (`import_service.py:54`), pero llama a `self.llm_client.invoke_json` de forma síncrona (`import_service.py:83`, `:111`). Con Bedrock, `invoke_model` es síncrono (`bedrock/client.py:122-125`) y puede tardar hasta `read_timeout=25` s por intento (`bedrock/client.py:55`). Mientras tanto, el event loop queda bloqueado. Lo mismo para el cliente síncrono de OpenAI (`llm.py:83-88`).
- **H-12 (sin device tokens en la importación).** Ambas rutas usan `get_current_user` (solo JWT, `import_router.py:61, 85`). Un device token `dt_...` recibe 401 `"Token inválido"` (`security.py:75-80`). Otras rutas (estadísticas) sí aceptan device tokens (`stats.py:16`). Si el port quiere paridad con la extensión, es un cambio; hoy no hay llamador de `/import` que use device token (búsqueda en `apps/web` y `apps/e2e`: solo la SPA).
- **H-13 (sin rate limit en rutas que consumen LLM).** Ninguna de las dos rutas tiene límite (S.3). `/parse` consume tokens de pago en cada petición (docstring `import_router.py:74`). El handler de 429 existe (`main.py:60-70`) pero no se aplica.
- **H-14 (truncado silencioso, contra el comentario).** El comentario de `import_service.py:23-24` dice que las listas mayores "se truncan y se avisa al usuario". No hay aviso en ningún sitio: el truncado ocurre en `_build_parse_prompt` (`import_service.py:302`) sin añadir warning. Además, el truncado solo se da si un chunk supera 120 000 caracteres: un contenido de 30 líneas o menos (no MAL) se envía **entero** (`_split_content` devuelve `[content]`, `import_service.py:146-148`), y el prompt lo corta sin aviso si pasa de 120 000.
- **H-15 (JSON partido por líneas).** Para `anilist`, `kitsu` y `steam`, el fallback divide por líneas no vacías en grupos de 30 (`import_service.py:146-153`). Un export JSON multilínea se parte en fragmentos que no son JSON válido; cada fragmento va a un LLM distinto. Riesgo de pérdida de chunks (warning) o de entradas alucinadas. No ejecutado con un export real.
- **H-16 (IGDB sin escapar la consulta).** `search "{query}";` (`igdb_client.py:126`) inserta el título sin escapar. Un título con comillas dobles rompe la consulta Apicalypse; la petición devuelve no-200 y `search_games` devuelve `None` (`igdb_client.py:136-138`), lo que se marca como fallo (`external_search_service.py:112-114`) y deja la caché negativa 60 s (`:128`). Consecuencia: enriquecimiento vacío para esa entrada, sin error visible.
- **H-17 (límite de tamaño incompatible entre frontend y backend).** El frontend acepta ficheros de hasta 3 MB en bytes (`apps/web/src/utils/import-file.ts:9, 37-38`). El backend limita `content` a 1 000 000 de caracteres (`import_schema.py:50-53`). Un fichero ASCII de 1 MB a 3 MB pasa el frontend y recibe 422 `"String should have at most 1000000 characters"`. El esquema habla de "~250k caracteres" para MAL (`import_schema.py:53`).
- **H-18 (texto interno en la respuesta 200).** `errors[].error` contiene `str(e)` de la excepción (`import_service.py:260`), que puede incluir texto de SQLAlchemy/Pydantic, sin normalizar.
- **H-19 (422 sin ubicación del campo).** El handler global solo une los `msg` (`main.py:78-82`). Un cliente no sabe qué campo falló en un `ParsedEntry` de 500 elementos. Afecta a todo el API, pero aquí el cuerpo es grande.
- **H-20 (`except` de la ruta inalcanzable).** `execute_import` captura toda excepción por entrada (`import_service.py:202-262`); el `try` de la ruta (`import_router.py:94-101`) no tiene camino real. La respuesta 500 `"Error interno al ejecutar la importación"` no es alcanzable (NOT FOUND trigger).
- **H-21 (fallo de configuración = 500 genérico).** Con `AI_COMPLETION_PROVIDER` inválido, o con `openai` y clave vacía, `get_llm_client` lanza fuera del `try` de la ruta (`dependencies.py:136-146`, `import_router.py:31-37`). El cliente ve `"Internal server error"` (`main.py:89`) en `/execute` también, aunque no use el LLM. Comprobado el caso de clave vacía con el SDK del venv.
- **H-22 (duplicados en `/parse` sin marca por entrada).** `_mark_duplicates` solo cuenta (`import_service.py:313-321`), no marca. `ImportParseResponse` no tiene campo por entrada (`import_schema.py:58-64`). El frontend no puede preseleccionar. Además carga toda la colección sin paginar (`entry_repository.py:158-166`).
- **H-23 (`parse` sin `strip` del contenido).** `content` no se normaliza (`import_schema.py:48-55`), así que diez espacios pasan la validación. El frontend exige 10 caracteres tras `trim()` (`apps/web/src/pages/import/import.page.tsx:44-48`), pero el backend no hace `trim()`: la validación del backend es más laxa que la del cliente.
- **H-24 (tests insuficientes).** Solo existe `apps/api/tests/services/test_import_service_chunking.py`. Cubre chunking MAL, fallback por líneas, concatenación con un chunk fallido y enriquecimiento de `execute_import`. No hay tests de rutas, de auth, de deduplicación por tipo, de `current_progress`, de validación de `ParsedEntry`, de errores LLM a nivel de HTTP ni del prompt.
- **H-25 (warnings sin orden de severidad).** Los warnings de chunk y el de duplicados aparecen en la misma lista de strings, sin código ni campo estructurado (`import_schema.py:62-64`). El frontend solo muestra texto (`import.page.tsx`). El port debe mantener strings idénticos si el frontend los compara.

---

## UNCLEAR / NOT FOUND (resumen)

- **U-1 NOT FOUND tests de rutas de importación.** No hay tests de `/import/parse` ni de `/import/execute` en `apps/api/tests` (búsqueda por `import_router`, `ImportParse`, `/import/`: sin coincidencias fuera de `test_import_service_chunking.py`).
- **U-2 UNCLEAR formato de `errors[].error`** cuando la causa es un `pydantic.ValidationError`: `str(e)` es multilínea y su texto depende de Pydantic 2.13.4. No se ejecutó un caso completo de `EntryCreate` inválido en la ruta.
- **U-3 UNCLEAR camino de `Error al parsear la lista`** (`import_router.py:45-50`, 422). No encontré ninguna excepción `ValueError` que escape de `parse_import`: los `ValueError` de los clientes se capturan por chunk. Posible caso: `_mark_duplicates`, sin identificar.
- **U-4 UNCLEAR reintentos de botocore** con `retries={"max_attempts": 2, "mode": "standard"}` (`bedrock/client.py:56`): la semántica exacta (si `max_attempts` cuenta el intento inicial) la define botocore; no verificada.
- **U-5 UNCLEAR calidad de la salida del LLM.** Qué devuelven realmente Claude Haiku 4.5 o `gpt-4o-mini` con este prompt (formato, claves, `confidence`) no se puede saber leyendo el código; no se ejecutó ninguna llamada.
- **U-6 UNCLEAR `Bedrock content[0].text`.** Si la respuesta trae varios bloques de contenido, solo se usa el primero (`bedrock/client.py:90-92`). No verificado con respuestas reales.
- **U-7 NOT FOUND timeout total de `/parse`.** No hay límite de tiempo global en `parse_import` ni en la ruta (`import_service.py:54-102`, `import_router.py:58-79`).
- **U-8 NOT FOUND triggers o procedimientos de BD** que creen `progress_events` o toquen `entries` (búsqueda en `apps/api/alembic`: ninguna coincidencia).
- **U-9 NOT FOUND sanitización o normalización del contenido** antes del LLM (no hay strip, filtro de caracteres de control, ni límite por línea).
- **U-10 UNCLEAR comportamiento del formato `text` con el LLM.** El backend solo pasa el texto libre; cómo interpreta el modelo "Death Note - Completed - 9/10" depende del modelo, no del código.
- **U-11 UNCLEAR `openai_base_url` no vacío.** `base_url` se pasa al SDK (`dependencies.py:140`, `llm.py:68-69`); no se comprobó el comportamiento con un endpoint compatible real.
