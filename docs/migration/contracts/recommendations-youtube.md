# Contrato de comportamiento Python: recomendaciones y descubrimiento YouTube

Fuente: código Python actual de GlyphLog. Todas las rutas de citas son relativas a la raíz del repo `C:/Users/mario/OneDrive/Escritorio/Gestiones/Mias/GlyphLog`, formato `ruta:línea`, con prefijo `apps/api/`. Cuando una cita apunta a `.venv/Lib/site-packages`, es código de la librería instalada (versiones de `apps/api/requirements.txt`: Pydantic 2.13.4, pydantic-settings 2.14.1, boto3 1.43.64, openai 2.53.0, google-api-python-client 2.158.0, youtube-transcript-api 0.6.3, cachetools 5.5.0, httpx 0.27.0).

Verificaciones ejecutadas (scripts temporales fuera del repo, con el venv del proyecto y `-I`):
- `pydantic.ValidationError` es subclase de `ValueError` (Pydantic 2.13.4). Afecta a la Ruta 2 (errores 400).
- `"desc" == SortOrder.desc` devuelve `False` con `Enum` plano. Afecta a `YoutubeDiscoveryService` (orden de la consulta a la colección).
- `Decimal("9.0")` se formatea como `9.0`. Afecta al prompt de recomendaciones (`ratings`).
- Semántica de `retries.max_attempts` de botocore: número de reintentos tras el intento inicial (`.venv/Lib/site-packages/botocore/config.py:155-159`).
- Jerarquía de `ReadTimeoutError` de botocore: hereda de `HTTPClientError` → `BotoCoreError` (`.venv/Lib/site-packages/botocore/exceptions.py:94, 140-147`).
- Valores por defecto del SDK `openai` (no fijados en el código de GlyphLog): timeout 600 s con `connect=5.0`, 2 reintentos (`.venv/Lib/site-packages/openai/_constants.py:9-10`). `APITimeoutError` hereda de `APIConnectionError` (`.venv/Lib/site-packages/openai/_exceptions.py:107, 112`).
- Búsqueda de llamadas HTTP ocultas en la ruta de YouTube y recomendaciones: no hay oEmbed ni cliente HTTP directo (solo `urllib.parse.quote` en `apps/api/app/services/recommendation_service.py:4`).

El inventario original se obtuvo sin realizar llamadas a proveedores ni leer valores de `.env`. El port contrasta el inventario con el [arnés local](../../scripts/migration/recommendations_youtube_parity.py). Los resultados se registran en la [tarea](../../tasks/REFACTOR-rust-recomendaciones-youtube.md).

Rutas documentadas: 2 (`POST /api/v1/recommendations/generate` y `POST /api/v1/discover/youtube/analyze`).
Proveedores documentados: 6 (Bedrock/Claude vía boto3, OpenAI, YouTube Data API v3, youtube-transcript-api, AniList e IGDB con Twitch OAuth; los dos últimos vía la búsqueda de catálogo de recomendaciones).

Convención: "422 (Pydantic)" es un fallo de validación de FastAPI. El handler global `apps/api/app/main.py:73-83` devuelve `{"detail": "<msg1>; <msg2>"}` usando solo el `msg` de cada error. El texto de `msg` lo genera Pydantic y no está fijado en el código: no se copia.

---

## Shared

### S.1 Montaje y prefijos

- `apps/api/app/routers/recommendations.py:26`: `APIRouter(prefix="/recommendations", tags=["recommendations"])`.
- `apps/api/app/main.py:108`: `app.include_router(recommendations_router, prefix="/api/v1", tags=["recommendations"])`.
- Ruta final: `POST /api/v1/recommendations/generate` (`recommendations.py:56`).
- `apps/api/app/routers/youtube_discovery.py:24`: `router = APIRouter()` (sin prefijo).
- `apps/api/app/main.py:110-114`: `app.include_router(youtube_discovery_router, prefix="/api/v1/discover/youtube", tags=["youtube-discovery"])`.
- Ruta final: `POST /api/v1/discover/youtube/analyze` (`youtube_discovery.py:61`).
- Ninguna ruta fija `status_code` en el decorador; éxito = 200 (`recommendations.py:56`, `youtube_discovery.py:61`).
- Ambas rutas son `async def`. Dentro de ellas hay llamadas síncronas bloqueantes (ver Hallazgos H-07).

### S.2 Autenticación

Ambas rutas usan `auth: AuthenticatedUser = Depends(get_current_user)`:
- `apps/api/app/routers/recommendations.py:59`
- `apps/api/app/routers/youtube_discovery.py:64`

**Solo JWT.** `get_current_user` (`apps/api/app/core/security.py:83-123`) solo valida un JWT Bearer. No acepta device tokens `dt_...` de Companion. La variante que sí los acepta, `get_current_user_flexible` (`security.py:143`), no se usa en estas rutas.

- `OAuth2PasswordBearer(tokenUrl="/api/v1/auth/login")`: `apps/api/app/core/security.py:16`. El token va en `Authorization: Bearer <token>`.
- Decodificación: `decode_access_token` con `settings.secret_key` y `settings.algorithm` (`security.py:58-80`). Algoritmo por defecto `HS256` (`apps/api/app/core/config.py:13`).
- Tras decodificar, `get_current_user` consulta el usuario por `UUID(sub)` (`security.py:104-119`).
- Tipo de retorno de `get_current_user`: `User` (`security.py:86`). Las rutas lo anotan como `AuthenticatedUser` (`recommendations.py:59`, `youtube_discovery.py:64`). Solo se usa `auth.id` (`recommendations.py:74`, `youtube_discovery.py:89`), que existe en `User` (`apps/api/app/models/user.py:33`). Ver H-14.

#### S.2.1 Errores de auth (literal)

| Código | `detail` | Condición | Referencia |
|---|---|---|---|
| 401 | `Not authenticated` | Falta cabecera Bearer | `apps/api/.venv/Lib/site-packages/fastapi/security/oauth2.py:417-421` (librería) |
| 401 | `Token expirado` | JWT expirado | `apps/api/app/core/security.py:70-74` (detail en `:72`) |
| 401 | `Token inválido` | JWT inválido (firma, formato) | `apps/api/app/core/security.py:75-80` (detail en `:78`) |
| 401 | `Token inválido: falta el subject` | `sub` ausente o vacío | `apps/api/app/core/security.py:97-102` (detail en `:100`) |
| 401 | `Token inválido: subject no es un UUID válido` | `sub` no es UUID | `apps/api/app/core/security.py:104-111` (detail en `:109`) |
| 401 | `Usuario no encontrado` | El usuario del JWT no existe | `apps/api/app/core/security.py:116-121` (detail en `:119`) |

Todas las 401 llevan `headers={"WWW-Authenticate": "Bearer"}`. El handler global de `StarletteHTTPException` solo devuelve `{"detail": ...}` (`apps/api/app/main.py:51-57`).

Orden de resolución: la decodificación del cuerpo JSON ocurre antes que la autenticación. Un JSON roto devuelve 422 incluso sin token. Con JSON bien formado, FastAPI resuelve auth y las demás dependencias antes de validar el esquema del body.

### S.3 Rate limiting

- **Ninguno** en estas dos rutas. `limiter = Limiter(key_func=get_remote_address)` (`apps/api/app/core/rate_limiter.py:4-6`) solo se usa con `@limiter.limit` en `apps/api/app/routers/auth.py:14, 24, 34`.
- `apps/api/app/routers/recommendations.py` y `apps/api/app/routers/youtube_discovery.py` no importan `limiter` ni tienen decorador de límite.
- Config de rate limit (`apps/api/app/core/config.py:16-19`) solo cubre `rate_limit_login` y `rate_limit_register`.
- El handler `RateLimitExceeded` (`apps/api/app/main.py:60-70`) no puede dispararse en estas rutas.

### S.4 Manejo de errores globales (`apps/api/app/main.py`)

- `StarletteHTTPException` → `{"detail": exc.detail}` con el status de la excepción (`main.py:51-57`).
- `RequestValidationError` → 422 con `{"detail": "; ".join(msg de cada error)}` (`main.py:73-83`).
- `Exception` no capturada → 500 con `{"detail": traceback.format_exc()}` si `settings.debug`, o `{"detail": "Internal server error"}` si no (`main.py:86-93`, texto en `:89`).

Consecuencia para estas rutas: cualquier excepción que salga de una **dependencia** (fuera del `try` del handler de la ruta) llega a este handler general y no al `detail` específico de la ruta. Ver H-09.

### S.5 Configuración usada por estas rutas (`apps/api/app/core/config.py`)

| Setting | Variable de entorno (implícita) | Default | Línea | Usado por |
|---|---|---|---|---|
| `bedrock_model_id` | `BEDROCK_MODEL_ID` | `us.anthropic.claude-haiku-4-5-20251001-v1:0` | `:44` | ambas rutas |
| `bedrock_region` | `BEDROCK_REGION` | `us-east-1` | `:45` | ambas rutas |
| `aws_access_key_id` | `AWS_ACCESS_KEY_ID` | `""` | `:46` | singleton Bedrock (`dependencies.py:119`) |
| `aws_secret_access_key` | `AWS_SECRET_ACCESS_KEY` | `""` | `:47` | singleton Bedrock (`dependencies.py:120`) |
| `ai_completion_provider` | `AI_COMPLETION_PROVIDER` | `bedrock` | `:55` | solo recomendaciones (`dependencies.py:136-146`) |
| `openai_api_key` | `OPENAI_API_KEY` | `""` | `:64` | recomendaciones con provider `openai` |
| `openai_base_url` | `OPENAI_BASE_URL` | `""` | `:65` | recomendaciones con provider `openai` |
| `openai_model` | `OPENAI_MODEL` | `gpt-4o-mini` | `:66` | recomendaciones con provider `openai` |
| `youtube_api_key` | `YOUTUBE_API_KEY` | `""` | `:73` | YouTube discovery |
| `debug` | `DEBUG` | `False` | `:22` | handler 500 (`main.py:89`) |

Nombres presentes en `apps/api/.env.example` (líneas 95-120): `AWS_*`, `BEDROCK_*`, `YOUTUBE_API_KEY`, `AI_PROVIDER`, `OPENAI_API_KEY`, `OPENAI_BASE_URL`. `AI_COMPLETION_PROVIDER` no aparece en ese archivo (U-09).

### S.6 Inyección de dependencias

**Recomendaciones** (`apps/api/app/routers/recommendations.py:29-35`):
- `get_recommendation_service` → `RecommendationService(llm_client, entry_repo, external_search)`.
- `llm_client` = `get_llm_client()` (`apps/api/app/core/dependencies.py:129-147`).
- `entry_repo` = `get_entry_repository()` (`dependencies.py:34-35`), sesión de `get_db`.
- `external_search` = `get_external_search_service()` (`dependencies.py:99-100`), singleton creado en `dependencies.py:90-96`.

**YouTube** (`apps/api/app/routers/youtube_discovery.py:28-58`):
- `get_youtube_client` (`:28-36`) crea **una instancia nueva** de `YouTubeClient` en cada petición (`:36`).
- `get_bedrock_client` (`:39-45`) crea **una instancia nueva** de `BedrockClient` en cada petición. Es una función homónima distinta de `dependencies.get_bedrock_client` (`apps/api/app/core/dependencies.py:124-126`). Ver H-05.
- `entry_repo` = `get_entry_repository()`.

Las dependencias de YouTube no usan `get_llm_client` ni `AI_COMPLETION_PROVIDER`: el endpoint de YouTube siempre usa Bedrock.

### S.7 Errores de proveedor LLM (`apps/api/app/core/llm_errors.py`)

Mapper compartido. Solo lo usa `/recommendations/generate` (`recommendations.py:13, 40`). El endpoint de YouTube no lo usa (ver S.7 vs `youtube_discovery.py`, sin importación).

`map_llm_error(error)` (`llm_errors.py:129-134`) prueba primero `_map_bedrock_error` y después `_map_openai_error`. Devuelve `None` si el error no es de ninguno de los dos SDK.

**Bedrock** (`llm_errors.py:37-74`). Solo para `botocore.exceptions.ClientError` y `BotoCoreError`:

| Condición | Status | `detail` literal | Referencia |
|---|---|---|---|
| `ClientError` con Code en `_BEDROCK_TRANSIENT_CODES` = `ThrottlingException`, `ProvisionedThroughputExceededException`, `ServiceUnavailable`, `TooManyRequestsException`, `SlowDown` (`llm_errors.py:17-23`) | 503 | `El proveedor de IA (AWS Bedrock) esta saturado o no disponible. Intentalo de nuevo en unos segundos.` | `llm_errors.py:44-49` |
| `ClientError` con Code en `_BEDROCK_CONFIG_CODES` = `AccessDeniedException`, `UnrecognizedClientException`, `ExpiredTokenException`, `ValidationException`, `ResourceNotFoundException`, `InsufficientPermissions`, `NoCredential` (`llm_errors.py:26-34`) | 503 | `El proveedor de IA (AWS Bedrock) no esta bien configurado ({code}). Revisa las credenciales AWS y que el modelo tenga acceso habilitado.` | `llm_errors.py:51-58` |
| Otro `ClientError` | 503 | `El proveedor de IA (AWS Bedrock) fallo con el error {code}.` | `llm_errors.py:59-62` |
| `BotoCoreError` (incluye `NoCredentialsError`, `ReadTimeoutError`, `ConnectTimeoutError`) | 503 | `No se pudo contactar con el proveedor de IA (AWS Bedrock). Revisa las credenciales AWS en el servidor.` | `llm_errors.py:64-72` |

Nota: `ReadTimeoutError` hereda de `HTTPClientError` → `BotoCoreError` (`.venv/Lib/site-packages/botocore/exceptions.py:94, 140-147`), por lo que un timeout de lectura de Bedrock sale como 503 de esta tabla. El código `NoCredential` de la lista de configuración nunca coincide con `NoCredentialsError`, que no es `ClientError`; esa excepción cae en la rama `BotoCoreError`.

**OpenAI** (`llm_errors.py:77-126`). Se importan las excepciones de `openai` dentro de la función; si la importación falla devuelve `None` (`:80-88`). Orden de comprobación: `RateLimitError`, `AuthenticationError`, `APIConnectionError`, `APIStatusError`, `OpenAIError` (`:90-124`):

| Condición | Status | `detail` literal | Referencia |
|---|---|---|---|
| `RateLimitError` | 503 | `El proveedor de IA (OpenAI) esta saturado. Intentalo de nuevo en unos segundos.` | `llm_errors.py:90-96` |
| `AuthenticationError` | 503 | `El proveedor de IA (OpenAI) rechaza la API key. Revisa OPENAI_API_KEY en el .env.` | `llm_errors.py:97-104` |
| `APIConnectionError` (incluye `APITimeoutError`) | 503 | `No se pudo contactar con el proveedor de IA (OpenAI). Revisa OPENAI_BASE_URL y la conexion.` | `llm_errors.py:105-112` |
| `APIStatusError` | 503 | `El proveedor de IA (OpenAI) respondio con error {error.status_code}.` | `llm_errors.py:113-118` |
| `OpenAIError` genérico | 503 | `Error del proveedor de IA (OpenAI): {error}` (incluye el texto del error) | `llm_errors.py:119-124` |

Nota: el `detail` de OpenAI `OpenAIError` expone `str(error)` al cliente (ver H-10).

### S.8 Proveedor LLM de recomendaciones (`apps/api/app/core/dependencies.py:129-147`)

`get_llm_client()` elige por `settings.ai_completion_provider`:
- `"openai"` → `OpenAIJsonlClient(api_key=settings.openai_api_key, model=settings.openai_model, base_url=settings.openai_base_url or None)` (`dependencies.py:136-141`). **Nueva instancia en cada petición.**
- Distinto de `"openai"` y `"bedrock"` → `ValueError` con mensaje `AI_COMPLETION_PROVIDER inválido: {valor!r}. Usa 'openai' o 'bedrock'.` (`dependencies.py:142-146`). Se lanza durante la resolución de dependencias, fuera del `try` de la ruta: sale como 500 con `detail` `Internal server error` (S.4). Ver H-09.
- `"bedrock"` → devuelve el singleton `_bedrock_client` (`dependencies.py:147`, creado en `:116-121`).

---

## Ruta 1: POST /api/v1/recommendations/generate

### 1. Método, ruta, auth, rate limit

- Método: `POST`. Ruta: `/api/v1/recommendations/generate` (`recommendations.py:26, 56`; `main.py:108`).
- Auth: JWT Bearer obligatoria (S.2). **No acepta device tokens.**
- Rate limit: **ninguno** (S.3).
- Status de éxito: 200 (`recommendations.py:56`, `response_model=GenerateRecommendationsResponse`).

### 2. Request schema

Clase `GenerateRecommendationsRequest` (`apps/api/app/schemas/recommendation.py:38-42`). Cuerpo JSON obligatorio (la ruta recibe `request: GenerateRecommendationsRequest`, `recommendations.py:58`). Un body vacío `{}` es válido porque ambos campos tienen default.

| Campo | Tipo | Requerido | Default | Validadores | Línea |
|---|---|---|---|---|---|
| `type` | `EntryType \| None` | No | `None` | Enum `EntryType`: `"anime"`, `"manga"`, `"game"` (`apps/api/app/models/entry.py:29-32`). Cualquier otro valor → 422 (S.4). | `schemas/recommendation.py:41` |
| `limit` | `int` | No | `10` | `ge=1`, `le=20`. Fuera de rango → 422 (S.4). | `schemas/recommendation.py:42` |

- Campos extra en el JSON: Pydantic v2 los ignora por defecto (no hay `extra="forbid"` en `schemas/recommendation.py`).
- No hay validador adicional de `type` ni de `limit` en el servicio (`recommendation_service.py:42-48`).

### 3. Response

Modelo `GenerateRecommendationsResponse` (`schemas/recommendation.py:45-49`), status 200.

| Campo | Tipo | Notas | Línea |
|---|---|---|---|
| `recommendations` | `list[Recommendation]` | Longitud entre 0 y `limit` (ver abajo) | `:48` |
| `metadata` | `RecommendationMetadata` | | `:49` |

`Recommendation` (`schemas/recommendation.py:11-24`):

| Campo | Tipo | Requerido | Default | Validación | Fuente en el servicio |
|---|---|---|---|---|---|
| `title` | `str` | Sí | — | — | LLM (`recommendation_service.py:114`) |
| `type` | `EntryType` | Sí | — | Enum | LLM, sin filtro (ver H-12) |
| `match_percentage` | `int` | Sí | — | `ge=0`, `le=100` | LLM |
| `reason` | `str` | Sí | — | — | LLM |
| `genres` | `list[str]` | No | `[]` | — | LLM |
| `year` | `int \| None` | No | `None` | `ge=1900`, `le=2100` (no se revalida al asignar) | Asignado desde AniList/IGDB (`recommendation_service.py:284`) |
| `external_url` | `str \| None` | No | `None` | Sin validación de URL | Asignado (`recommendation_service.py:273-282`) |
| `cover_image_url` | `str \| None` | No | `None` | Sin validación de URL | Asignado (`recommendation_service.py:283`) |
| `similar_to` | `list[str]` | No | `[]` | — | LLM |

`RecommendationMetadata` (`schemas/recommendation.py:27-35`):

| Campo | Tipo | Requerido | Valor real en este endpoint | Línea |
|---|---|---|---|---|
| `analyzed_entries` | `int` (`ge=0`) | Sí | `len(entries)` tras el filtro por `type` (`recommendation_service.py:156`) | `schemas/recommendation.py:30` |
| `favorite_genres` | `list[str]` | No | Géneros ordenados por frecuencia desc y luego alfabético (`recommendation_service.py:163-173`) | `:31` |
| `avg_rating` | `float` (`0-10`) | Sí | Media de `rating` no nulos; `0.0` si no hay (`recommendation_service.py:148-149, 158`) | `:32` |
| `completion_rate` | `float` (`0-100`) | Sí | `completadas / total * 100` sobre las entradas filtradas (`recommendation_service.py:145-146, 159`) | `:33` |
| `tokens_used` | `int \| None` | No | **Siempre `null`**: nunca se asigna (`recommendation_service.py:137-143, 155-161`) | `:34` |
| `model` | `str` | Sí | Ver `_get_model_name` (`recommendation_service.py:175-182`) | `:35` |

Reglas de la lista `recommendations` (`recommendation_service.py:112-117`):
- El LLM devuelve un array; se toman **los primeros `limit` elementos** (`[:limit]`, `:112`) y **después** cada uno se valida con `Recommendation(**item)`. Los que fallan se descartan con `logger.warning` (`:113-117`). No hay reintento.
- Por tanto la lista puede tener menos de `limit` elementos y el status sigue siendo 200 (ver H-11).
- Orden: el del LLM (no se reordena).
- No hay deduplicación.

`_get_model_name` (`recommendation_service.py:175-182`):
- Si `"haiku"` está en `settings.bedrock_model_id` (en minúsculas) → `"claude-haiku-4.5"`.
- Si `"sonnet"` → `"claude-sonnet-4.5"`.
- Si no → el propio `bedrock_model_id`.
- Se calcula igual aunque el provider sea `openai` (ver H-19).

### 4. Errores

Orden de evaluación en la ruta (`recommendations.py:56-77`): auth → dependencias (`get_recommendation_service`) → validación de body (→ 422) → cuerpo de la función dentro de `try`. Errores de dependencias fuera del `try` (ver U-01).

| Status | `detail` literal | Condición | Línea |
|---|---|---|---|
| 401 | Ver S.2.1 | Token ausente, inválido, expirado o usuario inexistente | `security.py:70-119` |
| 422 | Ver nota (Pydantic) | `type` fuera de `anime`/`manga`/`game`; `limit` fuera de 1..20 o no entero | `main.py:73-83` |
| 500 | `Internal server error` (no debug) o traceback (debug) | `AI_COMPLETION_PROVIDER` distinto de `openai`/`bedrock`: `ValueError` en `get_llm_client` durante la resolución de dependencias | `dependencies.py:142-146`, `main.py:86-93` |
| 503 | Ver S.7 (Bedrock) | `ClientError` o `BotoCoreError` de Bedrock (incluye timeouts y credenciales) | `recommendations.py:40`, `llm_errors.py:37-74` |
| 503 | Ver S.7 (OpenAI) | Excepciones del SDK `openai` (incluye `APITimeoutError` y `APIConnectionError`) | `llm_errors.py:77-126` |
| 502 | `El proveedor de IA devolvio una respuesta inesperada. Intentalo de nuevo.` | `ValueError` no mapeado por S.7. Casos: (a) la respuesta no es array JSON (`recommendation_service.py:107-108`, mensaje interno `Claude no devolvió un array JSON`, no se devuelve al cliente); (b) JSON inválido en Bedrock (`bedrock/client.py:219-224`) u OpenAI (`llm.py:48-52`); (c) `_extract_text` sin `content` (`bedrock/client.py:92-93`, mensaje interno `Respuesta de Bedrock sin contenido`); (d) `json.loads` del body de Bedrock (`JSONDecodeError` es `ValueError`, `bedrock/client.py:127`) | `recommendations.py:43-48`, `:45` |
| 500 | `Error interno al generar recomendaciones` | Cualquier excepción no mapeada y no `ValueError`. Ej.: `KeyError`/`IndexError` en `_extract_text` si `content[0]["text"]` no existe (`bedrock/client.py:90-91`) | `recommendations.py:49-53`, `:52` |

Notas:
- `_map_generation_error` (`recommendations.py:38-53`) llama primero a `map_llm_error`; si devuelve `HTTPException`, la lanza. Si no, usa `ValueError` → 502 y el resto → 500.
- Un `InsufficientCollectionError` no puede salir de esta ruta: el endpoint llama con `strict` por defecto `False` (`recommendations.py:73-75`, `recommendation_service.py:47`).
- Con menos de 5 entradas no hay error: solo `logger.warning` (`recommendation_service.py:68-73`).
- Con cero entradas (o cero del tipo pedido) no hay error: se llama al LLM con la colección vacía. Ver H-13.
- La lista vacía tras validación devuelve 200 con `recommendations: []`.

**Comportamiento ante fallo del LLM:** el servicio no reintenta. Cualquier excepción dentro del `try` de `generate_recommendations` se registra (`recommendation_service.py:128-130`) y se relanza al router, que la mapea según la tabla anterior. No hay respuesta parcial ni fallback.

**Comportamiento ante timeout:**
- Bedrock: connect 10 s, read 25 s, `max_attempts` 2 (`bedrock/client.py:53-58`). Un timeout agotado sale como `BotoCoreError` → 503 "No se pudo contactar con el proveedor..." (S.7).
- OpenAI: no hay timeout en `llm.py:58-70`. Se usan los defaults del SDK (600 s de lectura, 5 s de conexión, 2 reintentos; ver preámbulo). Un timeout de conexión sale como `APITimeoutError` → 503 (S.7).
- Sin timeout global del endpoint: NOT FOUND (ver U-06).

### 5. Uso del LLM

#### 5.1 Selección y configuración

| Aspecto | Valor | Referencia |
|---|---|---|
| Provider | `settings.ai_completion_provider`: `bedrock` (default) u `openai` | `config.py:55`, `dependencies.py:136-147` |
| Modelo Bedrock | `settings.bedrock_model_id` (default `us.anthropic.claude-haiku-4-5-20251001-v1:0`) | `config.py:44`, `dependencies.py:117` |
| Región Bedrock | `settings.bedrock_region` (default `us-east-1`) | `config.py:45`, `dependencies.py:118` |
| Credenciales Bedrock | `aws_access_key_id`/`aws_secret_access_key` si ambos no vacíos; si no, cadena por defecto de boto3 | `dependencies.py:119-120`, `bedrock/client.py:61-63` |
| `max_tokens` Bedrock | `4096` (default del constructor, no se pasa en `dependencies.py:116-121`) | `bedrock/client.py:27`, `:80` |
| Modelo OpenAI | `settings.openai_model` (default `gpt-4o-mini`) | `config.py:66`, `dependencies.py:137-140` |
| `max_tokens` OpenAI | `4096` (default de `OpenAIJsonlClient`; no se pasa en `dependencies.py:137-141`) | `llm.py:63-66`, `:87` |
| `temperature` | `0.8` (fijo en el servicio) | `recommendation_service.py:101-103` |
| `system` | Ver 5.2 | `recommendation_service.py:104` |
| Reintentos (app) | Ninguno | `recommendation_service.py:99-130` |
| Reintentos (SDK) | Bedrock: `max_attempts: 2` (botocore: reintentos tras el intento inicial). OpenAI: default del SDK (2) | `bedrock/client.py:56`, `.venv/.../botocore/config.py:155-159`, `.venv/.../openai/_constants.py:10` |
| Timeouts | Bedrock: connect 10 s, read 25 s. OpenAI: no configurado (default SDK) | `bedrock/client.py:53-55` |
| Caché de resultados LLM | **No hay** (cada petición invoca al LLM) | `recommendation_service.py:99-105` |
| Cómo llama el servicio | `invoke_json(prompt=..., temperature=0.8, system=...)`, síncrono | `recommendation_service.py:101-105`, `llm.py:27-34` |

#### 5.2 Prompt de sistema (verbatim)

`apps/api/app/services/recommendation_service.py:104`:

```text
You are a recommendation engine for anime/manga/videogames.
```

#### 5.3 Prompt de usuario (plantilla verbatim)

Plantilla en `apps/api/app/services/recommendation_service.py:219-241` (f-string; las llaves simples son variables, se copian tal cual):

```text
Analyze this user's collection and recommend {limit} new titles{type_filter} that match their taste.

USER COLLECTION (sorted by rating DESC):
{entries_formatted}

PATTERNS:
- Completion rate: {completion_rate:.1f}%
- Average rating: {avg_rating:.1f}/10
- Total entries: {len(entries)}
{favorite_genres_line}

Recommend {limit} titles the user hasn't watched/read/played yet.
Prioritize titles similar to their highest-rated entries and matching their favorite genres.

For each recommendation, provide:
- title (string)
- type (anime | manga | game)
- match_percentage (0-100, based on similarity to their taste)
- reason (string, explain WHY this matches their taste, reference specific titles they rated high)
- genres (array of strings)
- similar_to (array of strings, titles from their collection)

Return ONLY a JSON array of recommendations, no additional text.
```

Variables interpoladas (y su origen):

| Variable | Cómo se construye | Línea |
|---|---|---|
| `{limit}` | `request.limit` (1..20, default 10) | `recommendation_service.py:219`, `schemas/recommendation.py:42` |
| `{type_filter}` | `" (only {entry_type.value})"` si hay `type`; cadena vacía si no | `recommendation_service.py:211` |
| `{entries_formatted}` | Líneas de `_format_prompt_entry` unidas con `"\n"` (ver 5.4), sobre entradas con `rating` no nulo, ordenadas por `rating` desc, **máximo 30** | `recommendation_service.py:192-203` |
| `{completion_rate:.1f}` | `completadas / len(entries) * 100` sobre las entradas filtradas por tipo | `recommendation_service.py:205-206` |
| `{avg_rating:.1f}` | Media de `rating` no nulos; `0.0` si no hay | `recommendation_service.py:208-209` |
| `{len(entries)}` | Número de entradas filtradas (incluye las que no tienen rating) | `recommendation_service.py:227` |
| `{favorite_genres_line}` | `- Favorite genres: <g1>, <g2>, ...` con los géneros de `favorite_genres`; si no hay: `- Favorite genres: (none detected)` | `recommendation_service.py:213-217` |

Datos del usuario en el prompt: títulos, tipo, estado y rating vienen directamente de la BD. El usuario controla los títulos y los géneros, que se insertan sin sanitizar en el prompt (ver H-16).

Entradas sin `rating`: no se listan en `{entries_formatted}` (`recommendation_service.py:193-195`) pero sí cuentan en `{len(entries)}` y en `completion_rate`.

#### 5.4 Formato de cada línea de entrada

`apps/api/app/services/recommendation_service.py:246-250`:

```python
genres = f", genres: {', '.join(entry.genres)}" if entry.genres else ""
return (
    f"- {entry.title} ({entry.type.value}, {entry.status.value}, "
    f"{entry.rating}/10{genres})"
)
```

Ejemplo de salida: `- Attack on Titan (anime, completed, 9.0/10, genres: Action, Drama)`. `{entry.rating}` es `Decimal` (`apps/api/app/models/entry.py:73`), que se imprime con su escala (`9.0`).

#### 5.5 Formato de salida esperado, parseo y validación

Parseo del texto de respuesta:

1. **Bedrock** (`apps/api/app/integrations/bedrock/client.py`):
   - `invoke` envía `anthropic_version: "bedrock-2023-05-31"`, `max_tokens`, `temperature`, `messages=[{role: user, content: prompt}]` y `system` si existe (`:77-84`). Llama a `invoke_model` (`:122-125`).
   - Respuesta: `json.loads(response["body"].read())` y texto `content[0]["text"]` (`:127-128`; `:90-91`). Solo el primer bloque de contenido.
   - `invoke_json` (`:187-224`) quita fences: si aparece `` ```json ``, toma lo que hay entre esa marca y la siguiente `` ``` ``; si no, toma lo que hay entre la primera `` ``` `` y la siguiente (`:209-217`). Después `json.loads` (`:219-224`). Si falla → `ValueError("La respuesta no es JSON válido: ...")` (`:222-224`).
2. **OpenAI** (`apps/api/app/integrations/llm.py`): `_extract_json` (`:37-52`) con la misma lógica de fences. `text = response.choices[0].message.content or ""` (`:89`). Error → `ValueError("La respuesta del modelo no es JSON valido: ...")` (`:48-52`).

Validación en el servicio (`recommendation_service.py:107-117`):
- Si el resultado no es `list` → `ValueError("Claude no devolvió un array JSON")` (`:107-108`) → 502 (S.7 / ruta 1, sección 4).
- Por cada elemento de `[:limit]`: `Recommendation(**item)`. Si falla (incluido si `item` no es dict) → `logger.warning` y se descarta (`:113-117`).

Forma esperada descrita en el prompt (`recommendation_service.py:233-239`): objeto por elemento con `title`, `type`, `match_percentage`, `reason`, `genres`, `similar_to`. Los campos `year`, `external_url` y `cover_image_url` no se piden al LLM.

No hay reparación de JSON ni reintento con el LLM.

#### 5.6 Post-proceso tras el LLM

`_enrich_recommendations` (`recommendation_service.py:252-290`) se ejecuta sobre las recomendaciones válidas. Ver sección 6.

### 6. Llamadas externas (además del LLM)

Cada recomendación válida se enriquece **de forma secuencial** (`recommendation_service.py:254-290`) llamando a `ExternalSearchService.search(rec.title, rec.type)` (`:258`). Sin timeout global (U-06). Errores por recomendación: se capturan y se registran como warning (`:289-290`); la recomendación se devuelve igualmente sin `external_url`/`cover_image_url`/`year`.

Búsqueda: `ExternalSearchService.search` (`apps/api/app/services/external_search_service.py:65-130`):
- Clave de caché `"{query.strip().lower()}::{tipo o 'all'}"` (`:69-73`). Caché de éxito TTL 3600 s, maxsize 1000 (`:58`, `:76-78`, `:123-124`). Caché negativa TTL 60 s (`:61`, `:82-84`, `:126-128`). Solo se guarda en caché si **ninguna** llamada falló (`:123-128`).
- Por tipo (`:88-100`):
  - `anime` → `AniListClient.search_by_type(client, query, EntryType.anime)`.
  - `manga` → `AniListClient.search_by_type(client, query, EntryType.manga)`.
  - `game` → `IgdbClient.search_games(client, query)`.
  - Sin tipo → no ocurre aquí (la recomendación siempre trae tipo, `schemas/recommendation.py:15`).
- `httpx.AsyncClient()` nuevo por búsqueda (`:88`). Sin parámetros de timeout en el cliente; los timeouts son los de cada llamada (sección 8).

Coincidencia (`recommendation_service.py:260-285`):
- Coincide si `r.title.lower() == rec.title.lower()` **y** `r.type == rec.type` (`:261-265`). Sin `strip`, sin normalización de acentos ni de romaji/inglés. El primer match gana (`:267-268`).
- Juegos (`rec.type == game`): si `match.slug` existe → `external_url = "https://www.igdb.com/games/{slug}"` (`:272-273`); si no → `"https://www.igdb.com/search?type=1&q={quote(match.title)}"` (`:274-277`). El slug **no** se codifica (ver H-15).
- Anime/manga: `external_url = "https://anilist.co/search/{quote(match.title)}"` (`:279-282`). Es una búsqueda, no una página por ID.
- `cover_image_url = match.cover_image` (`:283`), `year = match.year` (`:284`).
- `quote` es `urllib.parse.quote` con su comportamiento por defecto (`:4`).

Esta ruta **no** usa `get_game_playtime` (HowLongToBeat) ni `CatalogEnrichmentService`.

### 7. Lectura de BD (entradas del usuario)

Única lectura: `self.entry_repository.list_by_user(user_id)` (`recommendation_service.py:66`).
- `EntryRepository.list_by_user` (`apps/api/app/repositories/entry_repository.py:158-166`): `select(Entry).where(Entry.user_id == user_id)`. **Sin orden, sin límite, sin paginación, sin eager loading** (`progress_events` no se carga).
- Filtro por tipo en Python, no en SQL: `[e for e in all_entries if e.type == entry_type]` (`recommendation_service.py:76-79`).
- Campos usados del `Entry`: `title`, `type`, `status`, `rating`, `genres` (`recommendation_service.py:145-170`, `:193-203`; modelo en `apps/api/app/models/entry.py:66, 67-70, 73, 79`).
- Límites que afectan al prompt: solo las 30 entradas con mejor rating entran al prompt (`recommendation_service.py:201`). Los géneros favoritos se calculan sobre **todas** las entradas filtradas (`:153`).
- Escrituras: ninguna. La ruta no escribe en BD.

---

## Ruta 2: POST /api/v1/discover/youtube/analyze

### 1. Método, ruta, auth, rate limit

- Método: `POST`. Ruta: `/api/v1/discover/youtube/analyze` (`youtube_discovery.py:24, 61`; `main.py:110-114`).
- Auth: JWT Bearer obligatoria (S.2). **No acepta device tokens.**
- Rate limit: **ninguno** (S.3).
- Status de éxito: 200 (`youtube_discovery.py:61`, `response_model=YoutubeAnalysisResponse`).

### 2. Request schema

Clase `YoutubeAnalysisRequest` (`apps/api/app/schemas/youtube_discovery.py:96-104`). Cuerpo JSON obligatorio (`youtube_discovery.py:63`).

| Campo | Tipo | Requerido | Default | Validadores | Línea |
|---|---|---|---|---|---|
| `channel_urls` | `list[str]` | Sí | — | `min_length=1`, `max_length=5`. Cada elemento es `str` sin validación de URL ni de formato. Se aceptan duplicados y cadenas vacías. | `schemas/youtube_discovery.py:99-104` |

Límites: entre 1 y 5 elementos; fuera de rango → 422 (S.4). Test: `tests/routers/test_youtube_discovery.py:97-134` (6 canales → 422; lista vacía → 422).

Formatos de URL que reconoce `YouTubeClient.extract_channel_id` (`apps/api/app/integrations/youtube/client.py:49-83`). Se busca con `re.search` en cualquier parte de la cadena; el host no se comprueba:
1. `/channel/<id>` con `[a-zA-Z0-9_-]+` (`client.py:66-68`) → el id se usa directo.
2. `/@<handle>` con `[a-zA-Z0-9_.-]+` (`:71-74`) → consulta a la API (sección 6).
3. `/c/<nombre>` o `/user/<nombre>` con `[a-zA-Z0-9_.-]+` (`:77-80`) → consulta a la API.
4. Cualquier otra cadena → `None` (`:82-83`) → el canal se omite (`apps/api/app/services/youtube_discovery_service.py:79-82`).

No reconoce `youtu.be`, `m.youtube.com` como caso especial ni URLs sin esquema distinto de lo que capturan los regex.

### 3. Response

Modelo `YoutubeAnalysisResponse` (`schemas/youtube_discovery.py:107-117`), status 200.

| Campo | Tipo | Línea |
|---|---|---|
| `suggestions` | `list[YoutubeSuggestion]` | `:110-113` |
| `metadata` | `AnalysisMetadata` | `:114-117` |

`YoutubeSuggestion` (`schemas/youtube_discovery.py:16-54`):

| Campo | Tipo | Requerido | Validación | Origen real | Línea |
|---|---|---|---|---|---|
| `title` | `str` | Sí | — | LLM `title` (sin normalizar) | `:24` |
| `type` | `EntryType` | Sí | Enum (validado en servicio) | LLM `type` | `:25` |
| `mentioned_by` | `str` | Sí | — | `channel_info["title"]` vía `channel_name` | `:26` |
| `video_title` | `str` | Sí | — | LLM `video_title` | `:27` |
| `video_url` | `HttpUrl` | Sí | Pydantic `HttpUrl` (se normaliza) | LLM `video_url` | `:28` |
| `opinion` | `str` | Sí | Solo en servicio: `positive`/`mixed`/`negative` | LLM `opinion` | `:29-32` |
| `rating` | `int \| None` | No | `ge=1`, `le=10` (Pydantic). Fuera de rango → error (H-08) | LLM `rating` | `:33-38` |
| `timestamp` | `str \| None` | No | Sin validación de tipo | LLM `timestamp` | `:39-42` |
| `in_collection` | `bool` | Sí | Comparación de títulos (sección 7) | Calculado | `:43-46` |
| `external_url` | `HttpUrl \| None` | No | — | **Siempre `None`** (`youtube_discovery_service.py:170`, TODO) | `:47-50` |
| `cover_image_url` | `HttpUrl \| None` | No | — | **Siempre `None`** (`youtube_discovery_service.py:171`, TODO) | `:51-54` |

`AnalysisMetadata` (`schemas/youtube_discovery.py:57-93`):

| Campo | Tipo | Validación | Valor real | Línea |
|---|---|---|---|---|
| `channels_analyzed` | `int` (`ge=0`) | — | Canales con info y al menos un vídeo (`youtube_discovery_service.py:99`); se mantiene en 0 si no hay vídeos (`:102-111`) | `:65-69` |
| `videos_analyzed` | `int` (`ge=0`) | — | Suma de vídeos de canales válidos (`:100`) | `:70-74` |
| `titles_found` | `int` (`ge=0`) | — | `len(mentions)` tras validación del servicio (`:180`) | `:75-79` |
| `new_suggestions` | `int` (`ge=0`) | — | Sugerencias con `in_collection == False` (`:175`) | `:80-84` |
| `tokens_used` | `int` (`ge=0`) | — | **Siempre `0`** (`:182`, TODO) | `:85-89` |
| `analyzed_at` | `datetime` | — | `datetime.utcnow()` (naive, `:110, :140, :183`) | `:90-93` |

Orden de `suggestions`: el del LLM (no se reordena). No hay deduplicación: la misma mención en dos vídeos genera dos sugerencias.

Respuesta vacía válida: 200 con `suggestions: []` y metadata a cero en los casos de la sección 4.

### 4. Errores

Orden de evaluación (`youtube_discovery.py:61-110`): auth (401) → dependencias `get_youtube_discovery_service` (503 de API key, errores de construcción) → validación de body (422) → cuerpo dentro de `try`. Ver U-01 sobre el orden exacto entre dependencias y 422.

| Status | `detail` literal | Condición | Línea |
|---|---|---|---|
| 401 | Ver S.2.1 | Auth JWT fallida | `security.py:70-119` |
| 422 | Ver nota (Pydantic) | `channel_urls` ausente, vacío o con más de 5 elementos, o tipo distinto de lista de strings | `schemas/youtube_discovery.py:99-104`, `main.py:73-83` |
| 503 | `YouTube discovery no está disponible en este momento. Configure YOUTUBE_API_KEY para habilitar esta funcionalidad.` | `settings.youtube_api_key` vacía (comprobada en cada petición) | `youtube_discovery.py:30-35` |
| 400 | `str(e)` (variable) | `ValueError` que sale de `analyze_channels` fuera del `try` del LLM. El caso real: `pydantic.ValidationError` al construir `YoutubeSuggestion` (`youtube_discovery_service.py:157-173`): `video_url` no es URL válida, `rating` fuera de 1..10 o no convertible, `timestamp` no str. El texto contiene los valores del LLM (ver H-10) | `youtube_discovery.py:98-103` |
| 500 | `Error al analizar canales de YouTube. Verifica que las URLs sean válidas e inténtalo de nuevo.` | Cualquier otra excepción dentro de `analyze_channels` (ej.: `AttributeError` si `title` no es str, `googleapiclient` distinto de `HttpError`) | `youtube_discovery.py:104-110`, `:108-109` |
| 500 | `Internal server error` (no debug) o traceback (debug) | Excepción en dependencias (`YouTubeClient.__init__` → `build(...)`, `BedrockClient.__init__` → boto3), fuera del `try` | `youtube_discovery.py:28-58`, `main.py:86-93` |

Tests de error existentes: 503 sin API key (`tests/routers/test_youtube_discovery.py:137-159`), 500 si el servicio lanza `Exception` (`:162-183`), 422 con 6 canales y con lista vacía (`:97-134`).

**Errores que NO llegan al cliente (el servicio responde 200):**
- Fallo de Bedrock de cualquier tipo (`ClientError`, `BotoCoreError`, timeout de lectura de 25 s, JSON inválido o truncado, respuesta no-lista): `_analyze_with_claude` captura `Exception` y devuelve `[]` (`youtube_discovery_service.py:260-307`). Luego el servicio devuelve `[]` con metadata de "sin menciones" (`:132-141`).
- `HttpError` de la YouTube Data API en cualquier llamada (`get_channel_info`, `get_recent_videos`, búsqueda por handle o por username): el cliente devuelve `None` o `[]` (`youtube/client.py:105-107, 128-129, 165-167, 203-205, 259-261`). El canal se omite (`youtube_discovery_service.py:84-92`).
- Fallo de transcript (cualquier excepción): devuelve `None` y el servicio usa título + descripción (`youtube/client.py:309-314`, `youtube_discovery_service.py:118-122`).
- Ningún canal válido: 200 con `suggestions: []` y metadata a cero (`youtube_discovery_service.py:102-111`).
- Mención inválida del LLM (campos ausentes, `type` u `opinion` fuera de enum, no dict): se descarta (`youtube_discovery_service.py:272-298`).

**Comportamiento ante fallo o timeout del LLM:** descrito en el punto anterior. No hay reintento en la app. Los reintentos de botocore (2) sí existen (`bedrock/client.py:56`). El `read_timeout` de 25 s de Bedrock (`:53-58`) se traduce a 200 vacío.

**Comportamiento ante fallo o timeout de YouTube:** un estado HTTP de error omite el canal. Un timeout de transporte de Data API llega al 500 del router. Un timeout levantado durante la transcripción se captura y usa el título y la descripción.

### 5. Uso del LLM

#### 5.1 Cliente y configuración

| Aspecto | Valor | Referencia |
|---|---|---|
| Provider | **Siempre Bedrock**. No usa `get_llm_client` ni `AI_COMPLETION_PROVIDER` | `youtube_discovery.py:39-45`, `:15` |
| Instancia | Nueva por petición, sin credenciales explícitas (cadena por defecto de boto3) | `youtube_discovery.py:39-45` (vs singleton con credenciales en `dependencies.py:116-121`) |
| Modelo | `settings.bedrock_model_id` | `youtube_discovery.py:42`, `config.py:44` |
| Región | `settings.bedrock_region` | `youtube_discovery.py:43`, `config.py:45` |
| `max_tokens` | `4096` (fijado en el router) | `youtube_discovery.py:44` |
| `temperature` | `0.3` | `youtube_discovery_service.py:263` |
| `system` | Ver 5.2 | `youtube_discovery_service.py:264` |
| Llamada | `invoke_json(prompt=user_prompt, temperature=0.3, system=system_prompt)`, **síncrona** dentro de un método `async` | `youtube_discovery_service.py:260-265` |
| Reintentos (app) | Ninguno | `youtube_discovery_service.py:260-307` |
| Reintentos (botocore) | `max_attempts: 2` | `bedrock/client.py:56` |
| Timeouts | connect 10 s, read 25 s | `bedrock/client.py:53-55` |
| Caché de resultados LLM | **No hay** | — |
| Tokens | `tokens_used` siempre `0` | `youtube_discovery_service.py:182` |

#### 5.2 Prompt de sistema (verbatim)

`apps/api/app/services/youtube_discovery_service.py:218-228`:

```text
You are a content analyzer for YouTube videos about anime, manga, and videogames.
Extract mentions of specific anime/manga/game titles from these video transcripts.

IMPORTANT:
1. Extract ONLY explicit mentions of specific titles (not generic statements like "I love anime")
2. Determine if the mention is positive, mixed, or negative
3. Extract numerical ratings if explicitly stated (e.g., "9 out of 10", "8/10")
4. Estimate timestamp based on position in transcript (optional, best effort)
5. Normalize title to canonical English name

Return ONLY a JSON array of mentions. No additional text.
```

#### 5.3 Bloque de vídeos (verbatim)

`apps/api/app/services/youtube_discovery_service.py:207-216`. Se genera un bloque por vídeo y se unen con `"\n---\n"`:

```python
videos_text = []
for idx, video in enumerate(videos, 1):
    videos_text.append(
        f"VIDEO {idx}: \"{video['title']}\"\n"
        f"CHANNEL: {video['channel_name']}\n"
        f"URL: {video['url']}\n"
        f"TRANSCRIPT: {video['transcript'][:2000]}\n"  # Limitar a 2000 chars por vídeo
    )

videos_prompt = "\n---\n".join(videos_text)
```

Forma renderizada de un bloque: `VIDEO 1: "<título>"` / `CHANNEL: <nombre del canal>` / `URL: https://www.youtube.com/watch?v=<id>` / `TRANSCRIPT: <primeros 2000 caracteres>`.

#### 5.4 Prompt de usuario (plantilla verbatim)

`apps/api/app/services/youtube_discovery_service.py:230-258` (f-string; en el código fuente las llaves literales van duplicadas `{{ }}`; aquí se copian tal cual aparecen en el archivo):

```text
Analyze these YouTube video transcripts from anime/manga/gaming channels.
Extract mentions of specific anime/manga/videogame titles with their opinions.

{videos_prompt}

For each title mentioned, extract:
- title (string, canonical name)
- type (anime | manga | game)
- opinion (positive | mixed | negative)
- rating (integer 1-10 if explicitly mentioned, else null)
- timestamp (string, approximate time in video where mentioned, e.g., "12:34", or null)
- channel_name (string, from the VIDEO metadata above)
- video_title (string, from the VIDEO metadata above)
- video_url (string, from the VIDEO metadata above)

Return ONLY a JSON array of mentions, no additional text.
Example format:
[
  {{
    "title": "Death Note",
    "type": "anime",
    "opinion": "positive",
    "rating": 9,
    "timestamp": "3:42",
    "channel_name": "The Anime Man",
    "video_title": "Top 10 Psychological Thrillers",
    "video_url": "https://www.youtube.com/watch?v=..."
  }}
]
```

Variable interpolada: `{videos_prompt}` (ver 5.3). Todos los vídeos de todos los canales válidos van en un único prompt. No hay límite de número de vídeos en el servicio (máximo 20 por canal y 5 canales, `youtube_discovery_service.py:89`, `youtube_discovery.py:85`). Límite por vídeo: 2000 caracteres (`:213`); el cliente ya truncó el transcript a 10000 caracteres (`youtube/client.py:302-304`).

Datos de terceros dentro del prompt: títulos de vídeo, nombres de canal, URLs y transcripts (de YouTube) se insertan sin sanitizar (ver H-16).

#### 5.5 Formato de salida esperado, parseo y validación

1. `BedrockClient.invoke_json` (`bedrock/client.py:187-224`): mismo parseo que en la ruta 1 (sección 5.5, punto 1). Errores de parseo → `ValueError` → **capturado** en `_analyze_with_claude` → `[]` (`youtube_discovery_service.py:305-307`).
2. Si el resultado no es `list` → log de error y `[]` (`youtube_discovery_service.py:267-269`).
3. Por cada elemento:
   - Si no es `dict` → se omite (`:273-275`).
   - Campos requeridos: `title`, `type`, `opinion`, `channel_name`, `video_title`, `video_url`. Si falta alguno → se omite con warning (`:278-288`).
   - `type` ∈ `["anime", "manga", "game"]` (`:291-293`).
   - `opinion` ∈ `["positive", "mixed", "negative"]` (`:296-298`).
   - No se validan: `title` (tipo), `video_url` (formato), `rating` (rango, tipo), `timestamp` (tipo). Estos se validan después al construir `YoutubeSuggestion` (sección 4, 400).
4. La validación de `YoutubeSuggestion` ocurre **fuera** de `_analyze_with_claude`, en `analyze_channels` (`youtube_discovery_service.py:157-173`). Un error aquí no se captura y llega a la ruta (400 o 500, sección 4).

Ejemplo de salida esperada: ver el ejemplo en el prompt de usuario (5.4).

#### 5.6 Post-proceso

Las menciones válidas se convierten en `YoutubeSuggestion` con `external_url=None` y `cover_image_url=None` (TODO explícito, `youtube_discovery_service.py:170-171`). No hay consulta a AniList ni RAWG/IGDB en esta ruta (el docstring del servicio menciona "futuro", `:6`, `:57`). Ver NOT FOUND N-03.

### 6. Llamadas externas (además del LLM)

#### 6.1 Flujo por canal

Para cada URL de `channel_urls` (`youtube_discovery_service.py:78-100`), en orden y de forma **secuencial**:
1. `extract_channel_id(url)` (`youtube/client.py:49-83`). Si `None` → se omite (`service:79-82`).
2. `get_channel_info(channel_id)` (`client.py:169-205`). Si `None` → se omite (`service:84-87`).
3. `get_recent_videos(channel_id, max_results=20)` (`client.py:207-261`). Si vacío → se omite (`service:89-92`).
4. Se añade `channel_name = channel_info["title"]` a cada vídeo (`service:95-96`).

Después (`service:113-123`), para **cada** vídeo (secuencial): `get_video_transcript(video["video_id"])` (`client.py:263-314`). Si no hay transcript, se usa `f"{title}. {description}"` (`service:118-122`).

#### 6.2 YouTube Data API v3

Cliente: `googleapiclient.discovery.build("youtube", "v3", developerKey=api_key)` (`youtube/client.py:39`). Dependencia: `google-api-python-client==2.158.0` (`requirements.txt:48`). La API key viene de `settings.youtube_api_key` (`config.py:73`) y se pasa como `developerKey` (`client.py:39`); el código no la construye en cabeceras ni en query. No se escribe en ningún log del código.

Endpoints usados:

| # | Función | Método / endpoint | Params | Campos leídos | Líneas | Errores |
|---|---|---|---|---|---|---|
| a | `_get_channel_id_by_handle` | `channels().list` | `part="id"`, `forHandle=<handle sin @>` | `items[0].id` | `client.py:92-104` | `HttpError` → fallback a b |
| b | `_search_channel_by_handle` | `search().list` | `part="snippet"`, `q=<handle>`, `type="channel"`, `maxResults=1` | `items[0].id.channelId` | `client.py:145-158` | `HttpError` → `None` |
| c | `_get_channel_id_by_username_or_search` | `channels().list` | `part="id"`, `forUsername=<nombre>` | `items[0].id` | `client.py:115-122` | `HttpError` → fallback a b |
| d | `get_channel_info` | `channels().list` | `part="snippet,statistics"`, `id=<channel_id>` | `id`, `snippet.title` (usado), `snippet.description`, `statistics.subscriberCount` (default `"0"`), `statistics.videoCount` (default `"0"`). Solo `title` se usa en el servicio | `client.py:180-201`, `service:96` | `HttpError` → `None` |
| e | `get_recent_videos` | `search().list` | `part="id,snippet"`, `channelId`, `type="video"`, `order="date"`, `maxResults=20`, `publishedAfter=<utcnow - 180 días en ISO>+"Z"` | `id.videoId`, `snippet.title`, `snippet.description`, `snippet.publishedAt`, `snippet.channelTitle`. `url = https://www.youtube.com/watch?v=<videoId>` | `client.py:229-252` | `HttpError` → `[]` |

- `publishedAfter` usa `datetime.utcnow() - timedelta(days=180)` (`client.py:237-238`). Ventana de 6 meses.
- Los campos `published_at` y `channel_title` se guardan en el dict pero no se usan en el análisis.
- Caché de vídeos: `TTLCache(maxsize=100, ttl=86400)` por instancia de `YouTubeClient` (`client.py:41-45`), clave `"{channel_id}:{max_results}"` (`:222`). La instancia se crea por petición (H-04).
- Búsqueda sin paginación: solo la primera página de `maxResults=20`.
- Cuota: el docstring de la ruta dice "~100-500 units" (`youtube_discovery.py:85`). No hay medición en código (U-08).

Lo que el código **no** hace: no comprueba el campo `quotaExceeded` ni distingue el tipo de `HttpError` (cualquiera → `None`/`[]`).

#### 6.3 youtube-transcript-api (transcripts)

Llamada: `YouTubeTranscriptApi.list_transcripts(video_id)` (`client.py:283`), dependencia `youtube-transcript-api==0.6.3` (`requirements.txt:50`). Es una librería que obtiene los subtítulos sin API key (comentario en `requirements.txt:49`). No se usa proxy, cookies ni cabeceras propias.

Lógica (`client.py:278-314`):
1. `languages` por defecto `["en", "es"]` (`:278-279`).
2. `find_manually_created_transcript(languages)` (`:287`). Si `NoTranscriptFound` → 3.
3. `find_generated_transcript(languages)` (`:291`). Si `NoTranscriptFound` → log y `None` (`:293-296`).
4. `transcript.fetch()` (`:299`). Texto: `" ".join(entry["text"] for entry in ...)` (`:300`).
5. Truncado a 10000 caracteres (`:303-304`).
6. Errores: `TranscriptsDisabled` o `VideoUnavailable` → warning y `None` (`:309-311`). Cualquier otra `Exception` → error y `None` (`:312-314`).

Las excepciones se importan de `youtube_transcript_api._errors` (ruta privada del paquete, `client.py:19-23`).

La versión 0.6.3 usa `requests.Session.get()` sin timeout en los dos GET (`_transcripts.py:95-96, 320-322`). El flujo real lee el HTML, reintenta una vez con `CONSENT=YES+<valor>` si aparece el formulario de consentimiento y obtiene el XML de la pista elegida. El XML concatena el texto de los hijos directos después de decodificar entidades y eliminar marcas. El parser exige `start` y usa `0.0` si falta `dur` (`_transcripts.py:52-99, 131-176, 385-395`).

#### 6.4 Lo que no hay

- oEmbed: NOT FOUND (no hay llamadas a `youtube.com/oembed`).
- Catálogo (AniList, IGDB, RAWG) en esta ruta: NOT FOUND. El servicio no importa `ExternalSearchService` (`youtube_discovery_service.py:14-17`).

### 7. Lectura de BD (cruce con la colección)

Única lectura: `self.entry_repo.get_all(...)` (`youtube_discovery_service.py:144-152`), con estos parámetros:

| Parámetro | Valor | Línea |
|---|---|---|
| `user_id` | `auth.id` del JWT | `:145-146` |
| `entry_type` | `None` (todas) | `:146` |
| `search` | `None` | `:147` |
| `sort_by` | `"created_at"` (string) | `:148` |
| `sort_order` | `"desc"` (string) | `:149` |
| `limit` | `1000` | `:150` |
| `offset` | `0` | `:151` |

Implementación `EntryRepository.get_all` (`apps/api/app/repositories/entry_repository.py:30-65`):
- `sort_order` se compara con `SortOrder.desc` (`:49`). `SortOrder` es un `Enum` plano (`apps/api/app/schemas/entry.py:19-21`). `"desc" == SortOrder.desc` es **`False`** (verificado). Por eso el orden aplicado es **ascendente** (`:52`): las 1000 entradas más antiguas, no las más recientes. Ver H-01.
- `sort_by` se busca en `sort_field_map` con clave `SortField` (`:41-47`). `"created_at"` no coincide con el miembro del Enum, así que cae en el default `Entry.created_at` (`:47`). El resultado final coincide con el de `created_at`, pero por el fallback, no por la clave.
- `_base_query` filtra siempre por `user_id` (`:16-28`).
- `selectinload(Entry.progress_events)` (`:59`) carga eventos de progreso que no se usan.

Comparación de títulos (`youtube_discovery_service.py:154-158`):
- `user_titles = {entry.title.lower() for entry in user_entries}` (`:154`).
- `in_collection = mention["title"].lower() in user_titles` (`:158`).
- Sin `strip`, sin normalización de acentos, sin comparación por tipo. Una entrada "Death Note" de manga cuenta como "ya en colección" para una mención de anime con el mismo título (ver H-23).

Escrituras: ninguna.

---

## Proveedor: Bedrock (Claude vía boto3)

Usado por: ruta 2 (siempre), ruta 1 (si `AI_COMPLETION_PROVIDER=bedrock`, que es el default).

### Cliente

- `apps/api/app/integrations/bedrock/client.py:20-68`: clase `BedrockClient`.
- Constructor: `model_id` (default `us.anthropic.claude-haiku-4-5-20251001-v1:0`, `:25`), `region` (`us-east-1`, `:26`), `max_tokens` (`4096`, `:27`), `aws_access_key_id`/`aws_secret_access_key` (`None`, `:28-29`).
- Configuración de cliente: `connect_timeout=10`, `read_timeout=25`, `retries={"max_attempts": 2, "mode": "standard"}` (`:53-58`).
- Credenciales: si ambas están, se pasan explícitas (`:61-63`); si no, cadena por defecto de boto3 (comentario `:59-60`).
- Instancias:
  - Singleton `_bedrock_client` con credenciales de settings (`dependencies.py:116-121`), usado por recomendaciones (`dependencies.py:147`).
  - Nueva por petición sin credenciales explícitas, `max_tokens=4096` (`youtube_discovery.py:39-45`), usada por YouTube.

### Llamada

- `invoke` (`bedrock/client.py:95-139`) usa `client.invoke_model(modelId=..., body=json.dumps(...))` (`:122-125`).
- Cuerpo (`:70-85`): `anthropic_version: "bedrock-2023-05-31"` (`:79`), `max_tokens` (`:80`), `temperature` (`:81`), `messages` (`:82`), `system` si existe (`:83-84`).
- Respuesta: `json.loads(response["body"].read())` (`:127`) y `content[0]["text"]` (`:90-91`).
- Errores: `ClientError` → log y re-raise (`:132-136`). Otros → log y re-raise (`:137-139`).
- `invoke_json` (`:187-224`): sección 5.5 de la ruta 1.

### Retries y timeouts

- Retries: 2 reintentos de botocore en modo `standard` (`bedrock/client.py:56`; `.venv/.../botocore/config.py:155-159`). Qué errores reintenta el modo standard: NOT FOUND en el código de GlyphLog (lo decide botocore).
- Timeouts: connect 10 s, read 25 s (`:53-55`).

### Streaming

`open_chat_stream` (`:141-185`) pertenece al chat de GlyphAI; no se usa en estas rutas.

---

## Proveedor: OpenAI (solo recomendaciones, `AI_COMPLETION_PROVIDER=openai`)

### Cliente

- `apps/api/app/integrations/llm.py:55-90`: clase `OpenAIJsonlClient`.
- Constructor: `api_key`, `model`, `base_url` (opcional), `max_tokens=4096` (`:58-64`). `OpenAI(**client_kwargs)` con `api_key` y `base_url` si no es vacío (`:67-70`).
- Instancia nueva por petición (`dependencies.py:136-141`).
- Valores desde settings: `openai_api_key` (default `""`, `config.py:64`), `openai_model` (`gpt-4o-mini`, `:66`), `openai_base_url` (`""`, `:65`).

### Llamada

- `chat.completions.create(model, messages, temperature, max_tokens)` (`llm.py:83-88`).
- Mensajes: `system` opcional y `user` (`:78-81`).
- Texto: `response.choices[0].message.content or ""` (`:89`).
- Parseo: `_extract_json` (`:37-52`), sección 5.5 de la ruta 1.

### Timeouts y reintentos

- No configurados en el código (`llm.py:67-70`). Defaults del SDK `openai` 2.53.0: timeout de 600 s con `connect=5.0` y 2 reintentos (`.venv/Lib/site-packages/openai/_constants.py:9-10`).

### Errores

Mapeados en S.7 (OpenAI). Con API key vacía y sin otras credenciales, el SDK lanza un error al construir el cliente y FastAPI responde 500 durante la resolución de la dependencia (U-03).

---

## Proveedor: YouTube Data API v3

Ver ruta 2, sección 6.2 (endpoints, params, campos y errores). Resumen de configuración:
- Clave: `settings.youtube_api_key` → `developerKey` (`youtube/client.py:39`, `config.py:73`). Sin clave: 503 antes de crear el cliente (`youtube_discovery.py:30-35`).
- Caché por instancia, 24 h, 100 entradas (`client.py:41-45`). Efectiva solo dentro de una petición (H-04).
- `build("youtube", "v3")` usa el discovery document incluido en el SDK cuando no se suministra `discoveryServiceUrl` (`googleapiclient/discovery.py:281-291, 414-419`). El transporte usa 60 s de timeout de socket salvo un default de socket explícito (`googleapiclient/http.py:75, 1931-1948`). `execute()` usa `num_retries=0` (`:877-883`).
- `JsonModel` trata HTTP 204 como un objeto vacío. Ante una respuesta 200 con texto que no es JSON, devuelve el texto, y el acceso a `.get()` provoca el 500 del router (`googleapiclient/model.py:234-238, 295-311`).

---

## Proveedor: youtube-transcript-api 0.6.3

Ver ruta 2, sección 6.3. Sin API key, sin timeout, sin reintentos en el código.

---

## Proveedor: AniList (GraphQL, solo recomendaciones anime/manga)

Usado por `ExternalSearchService.search` con tipo `anime` o `manga` (`external_search_service.py:88-92`). Cliente: `apps/api/app/integrations/anilist_client.py`.

### Endpoint y método

- `BASE_URL = "https://graphql.anilist.co"` (`anilist_client.py:79`).
- `POST` con JSON `{"query": ..., "variables": ...}` (`:94-97`). Sin cabeceras propias ni API key (`apps/api/app/integrations/anilist_client.py:74-77` documenta que no requiere API key).
- Timeout por petición: `5.0` s (`:98`).

### Consulta para un tipo (verbatim)

`apps/api/app/integrations/anilist_client.py:44-58`:

```graphql
query ($search: String, $type: MediaType) {
  Page(perPage: 5) {
    media(search: $search, type: $type, sort: SEARCH_MATCH) {
      title { english romaji }
      seasonYear
      episodes
      chapters
      startDate { year }
      genres
      coverImage { large }
    }
  }
}
```

Variables (`anilist_client.py:177-180`): `{"search": <título>, "type": "ANIME" | "MANGA"}`.

Nota: la consulta combinada `SEARCH_QUERY` (`:18-39`) no se usa en esta ruta (solo cuando `entry_type` es `None`, `external_search_service.py:97-100`, que no ocurre aquí).

### Reintentos y timeouts

- `max_retries = 2`, `delay = 0.5` (`anilist_client.py:89-90`). Hasta 3 intentos.
- Reintenta en `429, 500, 502, 503, 504` (`:112`) y en `httpx.RequestError`/`TimeoutException` (`:139-149`).
- Espera: `Retry-After` (máximo 120 s) o backoff `delay` doblando cada vez, más jitter `uniform(0, 0.5)` (`:115-131`). El backoff del caso de red es `delay` sin jitter (`:145`).
- Otros códigos (ej. 400, 404) → `None` sin reintento (`:133-137`).
- `200` con `errors` y sin `data` → `None` (`:103-106`).
- Excepción inesperada → `None` (`:150-152`).

### Interpretación y mapeo

- `data` como dict o `{}` (`:108-109`).
- `_parse_typed_response` lee `data["Page"]["media"]` (`:204-209`).
- Por item (`_build_anime_result` `:212-226`, `_build_manga_result` `:228-247`):
  - `title`: `title.english` o `title.romaji` o `"Sin título"` (`:213-217`, `:229-233`).
  - `year`: anime → `seasonYear` (`:220`); manga → `startDate.year` (`:234-237`).
  - `cover_image`: `coverImage.large` (`:221`, `:242`).
  - `progress_total`: anime → `episodes`; manga → `chapters`, convertido con `_to_decimal_or_none` (0 o null → `None`) (`:224`, `:245`, `:61-68`).
  - `genres`: lista o `[]` (`:225`, `:246`).
  - `source="AniList"`, `type` del tipo pedido.

### Errores

Sección de reintentos. Un `None` de AniList marca `has_failures` en la búsqueda (`external_search_service.py:104-128`) y no se guarda en caché positiva.

---

## Proveedor: IGDB (Twitch OAuth, solo recomendaciones tipo game)

Usado por `ExternalSearchService.search` con tipo `game` (`external_search_service.py:93-94`). Cliente: `apps/api/app/integrations/igdb_client.py`.

### Credenciales

- `IGDB_CLIENT_ID` e `IGDB_CLIENT_SECRET` desde `settings.igdb_client_id` / `igdb_client_secret` (`config.py:36-37`), inyectados en `dependencies.py:91-94`.
- Si alguna está vacía → `search_games` devuelve `[]` sin llamadas de red (`igdb_client.py:114-116`, `_configured` en `:53-55`). En ese caso no es un fallo: la búsqueda se cachea (`external_search_service.py:123-124`).
- Valores reales: NO leídos (no se imprime ningún secreto).

### Token OAuth de Twitch

- `POST https://id.twitch.tv/oauth2/token` (`igdb_client.py:24, 69-77`).
- Parámetros de query: `client_id`, `client_secret`, `grant_type=client_credentials` (`:71-75`).
- Timeout: `10.0` s (`:76`).
- Status ≠ 200 → log con `response.text` y `None` (`:78-82`). El texto de la respuesta se escribe en el log.
- Lee `access_token` y `expires_in` (`:84-88`). Caduca a `expires_in - 3600` s (`:30`, `:88-89`).
- Caché en memoria con `asyncio.Lock` (`:50-51`, `:57-66`).
- `httpx.RequestError`/`TimeoutException` o cualquier excepción → `None` (`:92-97`).

### Búsqueda

- `POST https://api.igdb.com/v4/games` (`igdb_client.py:25, 130-134`).
- Cabeceras (`:99-104`): `Client-ID: <client_id>`, `Authorization: Bearer <token>`, `Accept: application/json`.
- Cuerpo: texto Apicalypse (`:124-127`), `content=body`:
  ```text
  fields name,slug,first_release_date,genres.name,cover.image_id; search "{query}"; limit 5; where version_parent = null;
  ```
  `{query}` se interpola sin escapar (ver H-15).
- Timeout: `5.0` s (`:135`).
- Status ≠ 200 → `None` (`:136-138`).
- Mapeo por item (`:142-160`): `title = name` o `"Sin título"` (`:143`); `genres` = nombres no vacíos (`:144`); `year` = año UTC de `first_release_date` (`:33-40`, `:151`); `cover_image` = `IGDB_COVER_URL` con `image_id`, plantilla `https://images.igdb.com/igdb/image/upload/t_cover_big/{image_id}.jpg` (`:26`, `:152-154`); `slug` (`:157`); `source="IGDB"`.
- Excepciones → `None` (`:163-168`).

### Lo que no hace

- No reintenta la búsqueda (solo el token se reobtiene al caducar).
- No usa `Retry-After`.

---

## Pruebas

| Archivo | Cubre | Líneas relevantes |
|---|---|---|
| `apps/api/tests/routers/test_youtube_discovery.py` | Ruta 2 con servicio mockeado: éxito (`:17-78`), 401 sin token (`:81-93`), 422 con 6 canales (`:96-118`), 422 con lista vacía (`:121-134`), 503 sin API key (`:137-159`), 500 si el servicio lanza `Exception` (`:162-183`), `in_collection` (`:186-236`), tipos anime/manga/game (`:239-316`) | `:17-316` |
| `apps/api/tests/services/test_youtube_discovery_service.py` | Servicio con mocks: éxito (`:56-131`), `in_collection` (`:133-187`), sin vídeos (`:189-209`), fallback de transcript (`:211-261`), menciones inválidas filtradas (`:263-333`), varios canales (`:335-426`), `format_suggestions_as_text` (`:429-463`) | `:53-463` |
| `apps/api/tests/services/test_recommendation_service.py` | Servicio: géneros favoritos (`:38-55`), prompt contiene géneros y favoritos (`:58-80`), modo `strict` con <5 entradas y sin entradas del tipo (`:83-108`) | `:38-108` |

Lo que **no** cubren los tests:
- `POST /api/v1/recommendations/generate`: sin tests de router (NOT FOUND, N-01). Solo el servicio.
- Prompt de recomendaciones: solo subcadenas (`test_recommendation_service.py:69-70, 80`).
- Prompt de YouTube y parseo de respuesta de Bedrock: no hay tests del texto del prompt.
- Errores de LLM en la ruta 1 (`map_llm_error`, 502/500): sin tests (NOT FOUND, N-02).
- `YouTubeClient` (extract_channel_id, caché, transcripts): sin tests (NOT FOUND, N-04).
- `BedrockClient`, `OpenAIJsonlClient`, `_extract_json`: sin tests en `apps/api/tests` (NOT FOUND, N-05).
- `ExternalSearchService` y clientes AniList/IGDB en el contexto de recomendaciones: cubierto en otros tests (`tests/services/test_external_search_service.py`), no revisado aquí.
- Rate limit: solo `tests/routers/test_rate_limit.py` (no revisado en detalle; no contiene estas rutas, `grep` sin coincidencias).

---

## UNCLEAR / NOT FOUND

### UNCLEAR (el código no basta para fijar el comportamiento)

- **U-01.** Decodificación JSON → auth → dependencias de servicio → validación del esquema, cubierto por los modos del arnés.
- **U-02.** Botocore estándar comprueba fallos transitorios de transporte, 500/502/503/504, códigos transitorios o de throttling y reglas del modelo de servicio (`botocore/retries/standard.py:491-566, 581-616`). Se comprueban casos representativos con SDK local. La equivalencia de todos los códigos y backoffs entre SDK sigue abierta.
- **U-03.** `OpenAI(api_key="")` lanza `OpenAIError` al construir el cliente sin otras credenciales. Se verificó localmente. En esta ruta ocurre durante la resolución de la dependencia, por lo que responde 500 (`openai/_client.py:209-234`).
- **U-04.** Discovery estático de YouTube v3. El arnés usa el documento instalado y sustituye su `rootUrl`.
- **U-05.** Data API usa el timeout de socket descrito arriba. El cliente Python de transcripciones deja el timeout sin configurar. Rust aplica un presupuesto explícito por vídeo.
- **U-06.** Las rutas carecen de timeout global. Los “60-90 segundos” de `youtube_discovery.py:79` son orientativos.
- **U-07.** `analyzed_at` usa ISO 8601 sin zona y conserva microsegundos cuando existen. El arnés compara su forma y cercanía a UTC.
- **U-08.** El coste de cuota figura solo como estimación de la docstring (`youtube_discovery.py:83-85`). Los tests locales comprueban las peticiones y la respuesta a 403, sin medir cuota real.
- **U-09.** `AI_COMPLETION_PROVIDER` tiene default `bedrock` en `config.py:55` y no figura en `apps/api/.env.example`.
- **U-10.** Los tests comparan los `detail` de cuerpos ausentes, JSON roto, tipos incorrectos, límites y errores acumulados en la versión instalada de Pydantic.

### NOT FOUND (no existe en el código o en los tests)

- **N-01** Tests de router para `POST /api/v1/recommendations/generate`. Solo hay tests del servicio (`apps/api/tests/services/test_recommendation_service.py`). Una búsqueda en `apps/api/tests` no encuentra `recommendations/generate`.
- **N-02** Tests de `map_llm_error` y del mapeo 502/500 de la ruta de recomendaciones (`recommendations.py:38-53`).
- **N-03** Consulta de catálogos (AniList, IGDB, RAWG) en la ruta de YouTube: no implementada (`youtube_discovery_service.py:170-171`, TODO). `YoutubeDiscoveryService` no importa `ExternalSearchService` (`youtube_discovery_service.py:14-17`).
- **N-04** Tests de `YouTubeClient` (`extract_channel_id`, caché, transcripts). Solo hay mocks en `test_youtube_discovery_service.py`.
- **N-05** Tests de `BedrockClient`, `OpenAIJsonlClient` y `_extract_json` en `apps/api/tests`.
- **N-06** Rate limit para estas rutas: no existe (S.3).
- **N-07** oEmbed u otra llamada de YouTube fuera de Data API v3 y youtube-transcript-api: no existe (búsqueda en `app/integrations/youtube`, `app/services/youtube_discovery_service.py`, `app/routers/youtube_discovery.py`).

---

## Hallazgos

Comportamientos que parecen bug o riesgo. Cada uno cita el código. No se propone solución: el objetivo del contrato es documentar el comportamiento actual.

**H-01 — Orden ascendente en la consulta de colección de YouTube (bug).**
`youtube_discovery_service.py:148-149` pasa `sort_order="desc"` como string. `entry_repository.py:49` compara `sort_order == SortOrder.desc` con `SortOrder` como `Enum` plano (`schemas/entry.py:19-21`). La comparación es `False` (verificado), así que se aplica `column.asc()` (`entry_repository.py:52`). Con más de 1000 entradas, la detección de "ya en colección" usa las 1000 más antiguas y puede marcar como nuevas entradas que el usuario ya tiene.

**H-02 — Fallos del LLM de YouTube se devuelven como 200 vacío (riesgo).**
`youtube_discovery_service.py:305-307` captura cualquier excepción y devuelve `[]`. Con `max_tokens=4096` (`youtube_discovery.py:44`), una respuesta truncada produce JSON inválido y también se devuelve como 200 vacío. El cliente no puede distinguir "no hay menciones" de "Bedrock falló" ni de "respuesta truncada".

**H-03 — Errores de YouTube Data API se tragan (riesgo).**
`youtube/client.py:105-107, 128-129, 165-167, 203-205, 259-261` capturan `HttpError` y devuelven `None`/`[]`. Una cuota agotada (`quotaExceeded`) o una clave inválida se convierten en canales omitidos y un 200 vacío. No hay código que diferencie esos casos.

**H-04 — Caché de vídeos de YouTube ineficaz (riesgo).**
`youtube/client.py:41-45` crea un `TTLCache` de 24 h por instancia, y `youtube_discovery.py:36` crea una instancia nueva por petición (dependencia sin caché entre peticiones). Cada análisis consume cuota de nuevo aunque los canales ya se hayan analizado.

**H-05 — Dos clientes Bedrock distintos con credenciales distintas (riesgo).**
`youtube_discovery.py:39-45` construye `BedrockClient` sin `aws_access_key_id`/`aws_secret_access_key`, a diferencia del singleton de `dependencies.py:116-121`. En despliegues sin `~/.aws` (contenedor Docker, según el comentario de `dependencies.py:113-115`) el endpoint de YouTube depende de las variables de entorno de boto3 y puede fallar de forma distinta a las recomendaciones. Además `youtube_discovery.py:44` fija `max_tokens=4096` por separado.

**H-06 — El endpoint de YouTube ignora `AI_COMPLETION_PROVIDER` (riesgo / inconsistencia).**
La ruta 1 puede usar OpenAI (`dependencies.py:136-141`); la ruta 2 siempre usa Bedrock (`youtube_discovery.py:39-45`). Con `AI_COMPLETION_PROVIDER=openai` y sin credenciales AWS, la ruta 2 no funciona aunque la ruta 1 sí.

**H-07 — Llamadas síncronas bloqueantes dentro de rutas `async` (riesgo).**
- `recommendation_service.py:101` llama `invoke_json` (síncrono, boto3 o SDK OpenAI) desde `async def`.
- `youtube_discovery_service.py:116` llama `get_video_transcript` (síncrono, red) para cada vídeo; hasta 100 llamadas secuenciales.
- `youtube_discovery_service.py:79-89` y `youtube/client.py:169-205, 207-261` (síncronos, `googleapiclient`).
- `youtube_discovery_service.py:260-265` (síncrono, Bedrock con read timeout de 25 s).
El router documenta 60-90 s (`youtube_discovery.py:79`). Mientras tanto el event loop queda bloqueado para todas las demás peticiones.

**H-08 — Un `rating` del LLM fuera de 1..10 produce 400 (riesgo).**
`youtube_discovery_service.py:167` pasa `mention.get("rating")` sin validar. `schemas/youtube_discovery.py:33-38` lo restringe a 1..10. Un 0, un 11 o una cadena no numérica sale como `ValidationError` → 400 (`youtube_discovery.py:98-103`) en lugar de descartarse como las demás menciones inválidas (`youtube_discovery_service.py:272-298`).

**H-09 — Errores de dependencias no llegan al `detail` de la ruta (riesgo).**
- Recomendaciones: `AI_COMPLETION_PROVIDER` inválido → `ValueError` en `dependencies.py:142-146` → 500 `Internal server error` (`main.py:89`). No es el `detail` de `recommendations.py:52`.
- YouTube: fallos al construir `YouTubeClient` o `BedrockClient` (`youtube_discovery.py:28-45`) → 500 genérico, no `Error al analizar canales...` (`youtube_discovery.py:108-109`).
Los dos casos se ven como "Internal server error" en modo no debug.

**H-10 — El `detail` de error expone contenido del LLM y del proveedor (riesgo).**
- `youtube_discovery.py:98-103` devuelve `str(e)` como `detail`. Para `ValidationError`, incluye los valores rechazados del JSON que devolvió el LLM como `input_value`, con abreviación de valores largos.
- `llm_errors.py:123-124` devuelve `f"Error del proveedor de IA (OpenAI): {error}"`, que incluye el texto del error del SDK.
- `llm_errors.py:61` incluye el código de error de AWS.

**H-11 — La lista de recomendaciones puede ser más corta que `limit`, sin reintento (riesgo).**
`recommendation_service.py:112` toma `[:limit]` antes de validar. Los elementos que fallan la validación (`:113-117`) se descartan, y no hay segundo intento. El cliente recibe 200 con menos elementos que `limit`.

**H-12 — El filtro por `type` no se aplica al resultado del LLM (riesgo).**
`recommendation_service.py:76-79` filtra solo las entradas de entrada, no la respuesta. Si el usuario pide `type=anime`, el LLM puede devolver `manga` o `game` y se devuelve igual (`Recommendation.type` acepta cualquier `EntryType`, `schemas/recommendation.py:15`). La búsqueda de enriquecimiento sí usa el tipo devuelto (`recommendation_service.py:258`).

**H-13 — El endpoint llama al LLM aunque la colección esté vacía o tenga menos de 5 entradas (inconsistencia con la docstring).**
`recommendations.py:70` documenta "Requisito mínimo: 5 entradas". El código solo registra un warning (`recommendation_service.py:68-73`); `strict` es `False` (`recommendations.py:73-75`). Se gasta tokens de Bedrock (`recommendations.py:68`) con una colección vacía. Para `_calculate_metadata` con 0 entradas, la metadata sale con `avg_rating=0.0` y `completion_rate=0.0` (`recommendation_service.py:136-143`).

**H-14 — Tipo de la dependencia de auth distinto de su anotación (riesgo bajo).**
`get_current_user` devuelve `User` (`security.py:86`), pero las dos rutas lo anotan como `AuthenticatedUser` (`recommendations.py:59`, `youtube_discovery.py:64`). Funciona en tiempo de ejecución porque solo se usa `auth.id`, que existe en `User` (`models/user.py:33`). `AuthenticatedUser` (`security.py:126-140`) no se crea en estas rutas, así que `source` no está disponible.

**H-15 — Interpolación sin escapar en la consulta IGDB (riesgo).**
`igdb_client.py:124-127` inserta `query` (el título que devolvió el LLM) en `search "{query}"` sin escapar comillas. Un título con `"` rompe la consulta Apicalypse. El 4xx/5xx resultante hace que `search_games` devuelva `None` (`igdb_client.py:136-138`), lo que se trata como fallo y se guarda en la caché negativa (`external_search_service.py:126-128`) durante 60 s.
Además, `recommendation_service.py:273` pone el `slug` en la URL sin `quote`.

**H-16 — Prompt injection por datos de terceros (riesgo).**
- YouTube: títulos de vídeo, nombres de canal, transcripts y descripciones (de YouTube, controlados por terceros) se insertan sin sanitizar en el prompt (`youtube_discovery_service.py:207-216, 230-233`). El resultado solo se valida por enum y campos (`:272-298`), así que un vídeo puede introducir menciones arbitrarias.
- Recomendaciones: títulos y géneros del usuario se insertan sin sanitizar (`recommendation_service.py:246-250`).

**H-17 — Sin rate limit en endpoints costosos (riesgo).**
Ambas rutas consumen tokens de Bedrock y cuota de YouTube, y no tienen `@limiter.limit` (S.3). `apps/api/app/core/rate_limiter.py:4-6` solo se aplica a auth. La protección es solo la JWT.

**H-18 — `_enrich_recommendations` es secuencial y sin timeout global (riesgo de latencia).**
`recommendation_service.py:254-290` busca cada recomendación en serie. Con AniList, cada búsqueda puede tardar hasta 3 intentos × 5 s más backoff (`anilist_client.py:89-98, 115-131`). Con 20 recomendaciones el peor caso no tiene límite de tiempo en la app.

**H-19 — `metadata.model` informa del modelo de Claude aunque se use OpenAI (inconsistencia).**
`recommendation_service.py:175-182` usa solo `settings.bedrock_model_id`, incluso cuando `AI_COMPLETION_PROVIDER=openai` (`dependencies.py:136-141`). Además `tokens_used` siempre es `null` (`recommendation_service.py:137-143, 155-161`).

**H-20 — Métricas de YouTube sin implementar (inconsistencia).**
`tokens_used` siempre `0` (`youtube_discovery_service.py:182`, TODO), `external_url` y `cover_image_url` siempre `null` (`:170-171`, TODO). La docstring del servicio dice "enriquecido con catálogos externos (futuro)" (`:6, :57`).

**H-21 — `datetime.utcnow()` naive en la ruta de YouTube (bajo).**
`youtube/client.py:237-238` usa `datetime.utcnow()` para `publishedAfter` y agrega `Z`. `youtube_discovery_service.py:110, 140, 183` lo usa para `analyzed_at`, que Pydantic serializa en ISO 8601 sin zona (U-07).

**H-22 — Sin deduplicación de menciones entre vídeos (inconsistencia).**
`youtube_discovery_service.py:157-173` genera una sugerencia por mención. La misma obra en varios vídeos aparece varias veces en `suggestions`, y `new_suggestions` (`:175`) cuenta duplicados.

**H-23 — Comparación de títulos sin normalizar ni considerar el tipo (riesgo bajo).**
`youtube_discovery_service.py:154-158` compara solo `lower()`. Un manga y un anime con el mismo título se consideran la misma entrada. El LLM devuelve el nombre en inglés canónico (`:226`), pero las entradas del usuario pueden tener otro idioma; eso marca como nuevas obras que ya están en la colección.

**H-24 — Transcript truncado en dos sitios (informativo).**
El cliente trunca a 10000 (`youtube/client.py:303-304`) y el servicio a 2000 (`youtube_discovery_service.py:213`). El 2000 es el que llega al LLM; el truncado a 10000 no tiene efecto en el prompt.

**H-25 — `get_current_user` sin device tokens en estas rutas (informativo).**
Las rutas de recomendaciones y YouTube no aceptan device tokens de Companion (S.2). Si el cliente Companion las necesita, debe usar JWT.
