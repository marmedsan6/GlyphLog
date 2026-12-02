# Contrato de comportamiento Python: GlyphAI (chat, agente y conversaciones)

Fuente: código Python actual de GlyphLog. Todas las rutas de citas son relativas a la raíz del repo `C:/Users/mario/OneDrive/Escritorio/Gestiones/Mias/GlyphLog`, formato `ruta:línea`, con prefijo `apps/api/` (backend) o `apps/web/` (cliente). Cuando una cita apunta a `apps/api/.venv/Lib/site-packages`, es código de la librería instalada. Versiones fijadas en `apps/api/requirements.txt`: `langchain-core==1.5.4`, `langchain-aws==1.2.1`, `langgraph==1.2.11`, `boto3==1.43.64`, `fastapi==0.136.3`.

Verificaciones ejecutadas (scripts temporales fuera del repo, en el scratchpad, con `apps/api/.venv/Scripts/python.exe -I`):
- Generación de los esquemas JSON de las 3 herramientas (`build_agent_tools(None)`), con descripción y `required` tal como los guarda LangChain. Salida completa en `C:/Users/mario/AppData/Local/Temp/claude/848de8e4ca2acec7/563e3917-8657-4389-b720-07e3fd430742/scratchpad/glyphai/tools_dump.txt`.
- Mensajes reales de error de Pydantic para `ChatRequest` / `ChatMessage` (`apps/api/app/schemas/ai.py`).
- Equivalencia de `str(HTTPException)` de Starlette (`apps/api/.venv/Lib/site-packages/starlette/exceptions.py:15-16`).
- Defaults de `ChatBedrock`, de `create_react_agent` y del límite de recursión de LangGraph (ver secciones Agente y Model settings).

No se hizo ninguna llamada de red a Bedrock, OpenAI ni a ningún otro proveedor. No se leyó ningún valor de `.env` (solo nombres de variables de `config.py`). No se ejecutó ningún test; los nombres y contenidos de los tests se leyeron, no se corrieron.

Rutas documentadas: 6 (4 de la tarea `/chat`, `GET /conversations`, `GET /conversations/{id}`, `DELETE /conversations/{id}`, más las dos POST `/recommendations` y `/youtube`).
Herramientas del agente documentadas: 3 (`search_collection`, `create_entry`, `update_entry`).
Proveedores LLM documentados: 2 de cara al chat (AWS Bedrock vía `ChatBedrock` de LangChain y AWS Bedrock vía `BedrockClient` de boto3 para recomendaciones y YouTube), más OpenAI solo para recomendaciones cuando `AI_COMPLETION_PROVIDER=openai`.

Convención: "422 (Pydantic)" es un fallo de validación de FastAPI. El handler global `apps/api/app/main.py:73-83` devuelve `{"detail": "<msg1>; <msg2>"}` usando solo el `msg` de cada error. Los `msg` generados por Pydantic se citan solo cuando se han verificado ejecutando el validador.

---

## Shared

### S.1 Montaje y prefijos

- `apps/api/app/routers/ai.py:67`: `router = APIRouter(prefix="/ai", tags=["ai"])`.
- `apps/api/app/main.py:115`: `app.include_router(ai_router, prefix="/api/v1", tags=["ai"])`.
- Rutas finales:
  - `POST /api/v1/ai/chat` (`ai.py:85`)
  - `GET /api/v1/ai/conversations` (`ai.py:178`)
  - `GET /api/v1/ai/conversations/{conversation_id}` (`ai.py:200`)
  - `DELETE /api/v1/ai/conversations/{conversation_id}` (`ai.py:216`)
  - `POST /api/v1/ai/recommendations` (`ai.py:231`)
  - `POST /api/v1/ai/youtube` (`ai.py:328`)
- Ninguna ruta fija `status_code` en el decorador salvo DELETE (`ai.py:216`, 204). Éxito = 200 en las demás.
- Todas las rutas son `async def`.

### S.2 Autenticación

Las 6 rutas usan `auth: User = Depends(get_current_user)`: `ai.py:88, 180, 203, 237, 334`.

**Solo JWT Bearer.** `get_current_user` (`apps/api/app/core/security.py:83-123`) lee el token con `OAuth2PasswordBearer` y decodifica con `decode_access_token` (`security.py:58-80`, clave `settings.secret_key`, algoritmo `settings.algorithm`). No acepta device tokens.

| Código | `detail` | Condición | Referencia |
|---|---|---|---|
| 401 | `Not authenticated` | Falta la cabecera `Authorization: Bearer` | `apps/api/.venv/Lib/site-packages/fastapi/security/oauth2.py:419` |
| 401 | `Token expirado` | JWT expirado (`jwt.ExpiredSignatureError`) | `apps/api/app/core/security.py:69-74` (detail en `:72`) |
| 401 | `Token inválido` | JWT con firma o formato inválido (`jwt.InvalidTokenError`) | `apps/api/app/core/security.py:75-80` (detail en `:78`) |
| 401 | `Token inválido: falta el subject` | `sub` ausente o vacío | `apps/api/app/core/security.py:97-102` (detail en `:100`) |
| 401 | `Token inválido: subject no es un UUID válido` | `sub` no es UUID | `apps/api/app/core/security.py:104-111` (detail en `:109`) |
| 401 | `Usuario no encontrado` | El usuario del JWT no existe | `apps/api/app/core/security.py:116-121` (detail en `:119`) |

Todas las 401 llevan `headers={"WWW-Authenticate": "Bearer"}` (`security.py:101, 110, 120`; la de `Not authenticated` la añade la librería).

Orden de resolución: la dependencia de auth se resuelve antes que la validación del body. Sin token válido, la respuesta es 401 aunque el body sea inválido (mecanismo estándar de FastAPI; no se ha ejecutado contra este endpoint: UNCLEAR, ver pendientes).

### S.3 Rate limiting

- **Ninguno** en las 6 rutas. `apps/api/app/routers/ai.py` no importa `limiter` ni tiene `@limiter.limit` (lectura completa del archivo).
- `limiter = Limiter(key_func=get_remote_address)` (`apps/api/app/core/rate_limiter.py:4-6`) solo se usa en auth.
- Config de rate limit (`apps/api/app/core/config.py:16-19`) cubre solo `rate_limit_login` y `rate_limit_register`.
- El handler `RateLimitExceeded` (`apps/api/app/main.py:60-70`) no puede dispararse en estas rutas.

### S.4 Manejo de errores globales (`apps/api/app/main.py`)

- `StarletteHTTPException` → `{"detail": exc.detail}` con el status de la excepción (`main.py:51-57`).
- `RequestValidationError` → 422 con `{"detail": "; ".join(msg de cada error)}` (`main.py:73-83`).
- `Exception` no capturada → 500 con `{"detail": traceback.format_exc()}` si `settings.debug`, o `{"detail": "Internal server error"}` si no (`main.py:86-93`, literal en `:89`).

Consecuencia: en `/chat`, cualquier excepción antes de crear el `StreamingResponse` (por ejemplo, un fallo de BD en `build_system_prompt`, `ai.py:126`) sale por este handler general y no como SSE. Cualquier excepción dentro del generador SSE se captura en `ai.py:153` (ver Streaming).

### S.5 Inyección de dependencias del módulo IA

- `get_conversation_service` → `ConversationService(ConversationRepository(db))` (`apps/api/app/core/dependencies.py:50-57`).
- `get_agent_service` (`dependencies.py:166-178`): `AIRepository` + `EntryService(entry_repo, progress_event_repo)` → `build_agent_tools(entry_service)` → `AgentService(llm=_chat_bedrock, tools=tools, ai_repository=ai_repository)`. **El modelo del chat es siempre Bedrock**: no hay switch de proveedor (`dependencies.py:174-176`).
- `get_chat_recommendation_service` (`ai.py:76-82`) → `RecommendationService(llm_client, entry_repo, external_search)`, con `llm_client = get_llm_client()` (`dependencies.py:129-147`). Sí sigue el switch `AI_COMPLETION_PROVIDER`.
- `get_youtube_discovery_service` se importa de `apps/api/app/routers/youtube_discovery.py` (`ai.py:40`). Siempre usa Bedrock (ver Ruta 6).

### S.6 Persistencia (tablas y migraciones)

Modelos: `apps/api/app/models/conversation.py`. Migraciones: `apps/api/alembic/versions/2026_08_06_1518_f82a09eb518c_add_ai_conversations.py` (crea ambas tablas e índices) y `apps/api/alembic/versions/2026_08_15_0000_b7e2c4d6f8a1_add_metadata_to_chat_messages.py:27` (añade `metadata`).

**Tabla `conversations`** (`models/conversation.py:23-38`):

| Columna | Tipo | Nulo | Notas | Referencia |
|---|---|---|---|---|
| `id` | UUID, PK | no | `default=uuid.uuid4` | `conversation.py:26` |
| `user_id` | UUID, FK `users.id` `ON DELETE CASCADE`, índice | no | | `conversation.py:27-31`; migración `:28, 42, 45-46` |
| `title` | `String(255)` | no | Primeros 60 caracteres del primer mensaje `user` (ver Ruta 1) | `conversation.py:32`; `conversation_service.py:14, 32` |
| `created_at` | timestamptz | no | `server_default=now()` | `models/base.py:14-18` (mixin) |
| `updated_at` | timestamptz | no | `server_default=now()`, `onupdate=now()` | `models/base.py:19-23` (mixin) |

Relación `messages`: `cascade="all, delete-orphan"`, `order_by=ChatMessage.created_at` (`conversation.py:34-38`).

**Tabla `chat_messages`** (`models/conversation.py:41-64`):

| Columna | Tipo | Nulo | Notas | Referencia |
|---|---|---|---|---|
| `id` | UUID, PK | no | | `conversation.py:44` |
| `conversation_id` | UUID, FK `conversations.id` `ON DELETE CASCADE`, índice | no | | `conversation.py:45-49`; migración `:51, 60-61, 65-67` |
| `role` | `String(10)` | no | Solo `user` y `assistant` se persisten | `conversation.py:51`, comentario `:50` |
| `content` | `Text` | no | | `conversation.py:52` |
| `metadata` | JSON | sí | Atributo Python `message_metadata` (`metadata` está reservado por SQLAlchemy). Payload estructurado | `conversation.py:53-57`; migración `b7e2c4d6f8a1:27` |
| `created_at` | timestamptz | no | `server_default=now()` (sin `onupdate`) | `conversation.py:58-62` |

El mensaje `system` no se persiste: se reconstruye en cada request (`conversation.py:50`, `:3-6`).

---

## Ruta 1: POST /api/v1/ai/chat

- **Método y path**: `POST /api/v1/ai/chat` (`apps/api/app/routers/ai.py:85-175`).
- **Auth**: JWT (S.2), `ai.py:88`.
- **Rate limit**: ninguno (S.3).
- **Media type de respuesta**: `text/event-stream` (`ai.py:168-175`). Ver sección Streaming.

### Request

Modelo `ChatRequest` (`apps/api/app/schemas/ai.py:28-37`):

| Campo | Tipo | Obligatorio | Validación | Referencia |
|---|---|---|---|---|
| `messages` | `list[ChatMessage]` | sí | `min_length=1`, `max_length=50` | `schemas/ai.py:36` |
| `conversation_id` | `UUID \| None` | no (default `None`) | | `schemas/ai.py:37` |

Modelo `ChatMessage` (`schemas/ai.py:12-25`):

| Campo | Tipo | Validación | Referencia |
|---|---|---|---|
| `role` | `Literal["user", "assistant", "system"]` | Solo esos 3 valores | `schemas/ai.py:9, 15` |
| `content` | `str` | `min_length=1`, `max_length=100_000`, y no puede ser solo espacios (validador `content_not_blank`) | `schemas/ai.py:16`; validador `:18-25`, raise en `:23-24` |

Errores de validación verificados ejecutando los validadores (texto `msg` tal como lo devuelve Pydantic):
- `content` solo espacios → `Value error, El mensaje no puede estar vacío` (loc `messages[0].content`).
- `messages: []` → `List should have at least 1 item after validation, not 0`.
- `role` fuera de los 3 valores → `Input should be 'user', 'assistant' or 'system'`.
- `messages` > 50 o `content` > 100 000 caracteres, o `conversation_id` no UUID: 422 con `msg` generado por Pydantic (no ejecutado; el texto no se copia).

### Response

- **200** `StreamingResponse` (sin `response_model`; `ai.py:91, 168`). El status 200 se envía antes de que empiece la generación; los fallos posteriores van dentro del stream.

### Errores

| Status | `detail` | Condición | Referencia |
|---|---|---|---|
| 401 | Ver S.2 | JWT ausente o inválido | `ai.py:88`; S.2 |
| 404 | `Conversación no encontrada` | `conversation_id` no existe o pertenece a otro usuario (`get_for_user` devuelve `None`) | `ai.py:112-116` |
| 422 | Pydantic (ver Request) | Body inválido | `schemas/ai.py:16, 23-24, 36` |
| 500 | `Internal server error` (o traceback en debug) | Fallo antes de crear el stream (p. ej. `build_system_prompt` o `add_message` del mensaje del usuario) | `main.py:86-93`; `ai.py:120-122, 126` |
| SSE | `{"error": "Error interno durante el streaming"}` | Cualquier excepción dentro del generador, con status 200 ya enviado | `ai.py:153-161` |

Errores 502/503 documentados en el docstring del router (`ai.py:14-15`) **no se implementan en esta ruta** (ver Hallazgos H-04).

### Comportamiento

1. Resolución de conversación (`ai.py:108-118`):
   - Si `conversation_id` viene: `get_for_user(conversation_id, auth.id)`; 404 si `None`.
   - Si no viene: `create_for_chat(auth.id, request.messages)` (`ai.py:118`). Crea la conversación con título = primer mensaje `user` (o el primero del array si no hay `user`), `strip()` y recorte a 60 caracteres, o `"Nueva conversación"` si queda vacío (`conversation_service.py:22-33`, `TITLE_MAX_CHARS` en `:15`).
2. Persistencia del turno del usuario (`ai.py:120-122`): `add_message(conversation.id, "user", request.messages[-1].content)`. **Siempre se guarda con rol `user`**, aunque el último mensaje del request tenga otro rol. Se hace antes de llamar al agente.
3. Contexto RAG (`ai.py:126`): `agent.build_system_prompt(auth.id)` (ver Prompts P.4).
4. Generador SSE (`ai.py:128-166`): ver Streaming y Agente.
5. El historial que recibe el modelo es `request.messages` completo, convertido a `{role, content}` (`ai.py:140`). **No se carga desde BD** (ver Agente, H-02).

---

## Ruta 2: GET /api/v1/ai/conversations

- **Método y path**: `GET /api/v1/ai/conversations` (`apps/api/app/routers/ai.py:178-197`).
- **Auth**: JWT (S.2), `ai.py:180`.
- **Rate limit**: ninguno (S.3).

### Request (query)

| Parámetro | Tipo | Default | Validación | Referencia |
|---|---|---|---|---|
| `page` | int | `1` | `ge=1` | `ai.py:182` |
| `limit` | int | `DEFAULT_PAGE_SIZE` = `15` | `ge=1`, `le=50` | `ai.py:183`, `ai.py:70` |

Violaciones: 422 con `msg` generado por Pydantic (no ejecutado).

### Response

**200** `PaginatedConversationsResponse` (`schemas/ai.py:77-84`):

```json
{
  "conversations": [{"id": "uuid", "title": "string", "created_at": "datetime", "updated_at": "datetime"}],
  "total": 0,
  "page": 1,
  "limit": 15,
  "total_pages": 0
}
```

- `ConversationListItem` = `id`, `title`, `created_at`, `updated_at` (`schemas/ai.py:54-62`). No incluye número de mensajes ni último mensaje.
- `total_pages = (total + limit - 1) // limit if total else 0` (`ai.py:190`).

Consulta (`conversation_repository.py:72-100`): filtra `Conversation.user_id == user` y `EXISTS (mensaje)` (excluye conversaciones sin mensajes, `:82-85`), ordena por `updated_at DESC` (`:90`), `OFFSET (page-1)*limit`, `LIMIT limit` (`:91-93`), y cuenta con la misma condición (`:96-99`). El servicio solo delega (`conversation_service.py:49-56`).

### Errores

| Status | `detail` | Condición |
|---|---|---|
| 401 | Ver S.2 | Auth |
| 422 | Pydantic | `page`/`limit` fuera de rango |

No hay 404 en esta ruta. Una página fuera de rango devuelve lista vacía (`OFFSET` sin control; no ejecutado).

---

## Ruta 3: GET /api/v1/ai/conversations/{conversation_id}

- **Método y path**: `GET /api/v1/ai/conversations/{conversation_id}` (`apps/api/app/routers/ai.py:200-213`).
- **Auth**: JWT (S.2), `ai.py:203`.
- **Rate limit**: ninguno (S.3).

### Request

- Path `conversation_id: UUID` (`ai.py:202`). UUID inválido → 422 Pydantic (no ejecutado).

### Response

**200** `ConversationResponse` (`schemas/ai.py:65-74`):

```json
{
  "id": "uuid",
  "title": "string",
  "created_at": "datetime",
  "updated_at": "datetime",
  "messages": [
    {"id": "uuid", "role": "user | assistant | system", "content": "string", "metadata": null, "created_at": "datetime"}
  ]
}
```

- `ChatMessageResponse` (`schemas/ai.py:40-51`). El atributo ORM es `message_metadata`; el JSON expone `metadata` (`schemas/ai.py:46-48`, `validation_alias="message_metadata"`).
- `messages` ordenados por `created_at` ascendente (`models/conversation.py:37`) y cargados con `selectinload` (`conversation_repository.py:30-37`).
- Un mensaje con `metadata` puede traer `{"recommendations": [...]}` (Ruta 5) o `{"suggestions": [...]}` (Ruta 6).

### Errores

| Status | `detail` | Condición | Referencia |
|---|---|---|---|
| 401 | Ver S.2 | Auth | |
| 404 | `Conversación no encontrada` | No existe o es de otro usuario | `ai.py:207-212` |
| 422 | Pydantic | UUID inválido | |

---

## Ruta 4: DELETE /api/v1/ai/conversations/{conversation_id}

- **Método y path**: `DELETE /api/v1/ai/conversations/{conversation_id}` (`apps/api/app/routers/ai.py:216-228`).
- **Auth**: JWT (S.2), `ai.py:219`.
- **Rate limit**: ninguno (S.3).

### Request

- Path `conversation_id: UUID` (`ai.py:218`).

### Response

- **204** sin cuerpo (`ai.py:216`, `-> None` en `:221`).

### Comportamiento

- `ConversationRepository.delete` (`conversation_repository.py:102-113`): carga con `db.get`, comprueba `user_id` (devuelve `False` si no existe o es de otro usuario, sin distinguir), `db.delete(conversation)` y `commit`. El borrado de mensajes lo hace el cascade ORM (`models/conversation.py:34-38`) y el `ON DELETE CASCADE` de la FK (`models/conversation.py:46-48`).

### Errores

| Status | `detail` | Condición | Referencia |
|---|---|---|---|
| 401 | Ver S.2 | Auth | |
| 404 | `Conversación no encontrada` | No existe o es de otro usuario | `ai.py:223-228` |
| 422 | Pydantic | UUID inválido | |

---

## Ruta 5: POST /api/v1/ai/recommendations

- **Método y path**: `POST /api/v1/ai/recommendations` (`apps/api/app/routers/ai.py:231-304`).
- **Auth**: JWT (S.2), `ai.py:237`.
- **Rate limit**: ninguno (S.3).
- **Status**: 200 (no fijado en el decorador, `ai.py:231-234`).

### Qué hace

Genera de 1 a 5 recomendaciones de la colección del usuario con el LLM y las guarda como un mensaje `assistant` en una conversación. Es la misma lógica que `/recommendations/generate` (servicio `RecommendationService.generate_recommendations`), con `limit=5` (`ai.py:73, 278`) y `strict=True` (`ai.py:279`). Los detalles del servicio (métricas, enriquecimiento externo) están documentados en `docs/migration/contracts/recommendations-youtube.md`; aquí solo se documenta lo que cambia en el chat.

### Request

`GenerateChatRecommendationsRequest` (`apps/api/app/schemas/recommendation.py:52-63`):

| Campo | Tipo | Obligatorio | Validación | Referencia |
|---|---|---|---|---|
| `type` | `EntryType` | sí | `anime \| manga \| game` | `schemas/recommendation.py:59`; `models/entry.py:29-33` |
| `conversation_id` | `UUID \| None` | no | Si viene, debe ser de la sesión | `schemas/recommendation.py:60-62` |

Valor inválido de `type` → 422 Pydantic (no ejecutado; test `test_ai_router.py:440`).

### Response

**200** `GenerateChatRecommendationsResponse` (`schemas/recommendation.py:65-74`):

```json
{
  "conversation_id": "uuid",
  "recommendations": [
    {
      "title": "string",
      "type": "anime | manga | game",
      "match_percentage": 0,
      "reason": "string",
      "genres": ["string"],
      "year": null,
      "external_url": null,
      "cover_image_url": null,
      "similar_to": ["string"]
    }
  ],
  "metadata": {
    "analyzed_entries": 0,
    "favorite_genres": ["string"],
    "avg_rating": 0.0,
    "completion_rate": 0.0,
    "tokens_used": null,
    "model": "string"
  }
}
```

- `Recommendation` (`schemas/recommendation.py:11-25`): `match_percentage` 0-100, `year` 1900-2100, `similar_to` con default. Las recomendaciones que no validan se descartan en silencio (`recommendation_service.py:112-117`).
- `RecommendationMetadata` (`schemas/recommendation.py:27-35`).

### Comportamiento

1. Resolución de conversación (`ai.py:253-271`):
   - Si viene `conversation_id`: `get_for_user`, 404 si no existe (`ai.py:254-261`).
   - Si no: crea conversación con título `Recomiéndame {type}` (`ai.py:263-267`) y **guarda el mensaje `user` con ese texto** (`ai.py:269-271`) antes de generar.
2. Generación (`ai.py:274-287`): `recommendation_service.generate_recommendations(user_id, entry_type=type, limit=5, strict=True)` (`recommendation_service.py:42-130`).
3. Persistencia del resultado (`ai.py:289-298`): un único mensaje `assistant`:
   - `content` = `RecommendationService.format_recommendations_as_text(recs, type)` (`ai.py:290-292`; `recommendation_service.py:293-310`).
   - `metadata` = `{"recommendations": [rec.model_dump(mode="json") ...]}` (`ai.py:293-295`).
4. Respuesta con `conversation_id`, `recommendations` y `metadata` del servicio (`ai.py:300-304`).

### Errores

| Status | `detail` | Condición | Referencia |
|---|---|---|---|
| 401 | Ver S.2 | Auth | |
| 404 | `Conversación no encontrada` | `conversation_id` ajeno o inexistente | `ai.py:257-261` |
| 422 | Texto de `InsufficientCollectionError` (ver abajo) | Modo `strict` sin suficientes entradas | `ai.py:281-285` |
| 422 | Pydantic | `type` inválido | |
| 503 | Ver tabla de Bedrock abajo | Error `ClientError` o `BotoCoreError` de Bedrock | `ai.py:286-287`, `:307-311`; `core/llm_errors.py` |
| 502 | `El proveedor de IA devolvió una respuesta inesperada. Inténtalo de nuevo.` | `ValueError` (p. ej. respuesta no es array JSON) | `ai.py:312-320` (literal en `:316-318`) |
| 500 | `Error interno al generar recomendaciones` | Otras excepciones | `ai.py:321-325` |

Textos de `InsufficientCollectionError` (`recommendation_service.py:70-72, 83-85, 86-89`):
- Sin mínimo de 5 entradas: `Necesitas al menos 5 entradas en tu colección para recibir recomendaciones.`
- Colección vacía: `No tienes entradas en tu colección para recibir recomendaciones.`
- Sin entradas del tipo pedido: `No tienes entradas de tipo '{entry_type.value}'. Añade alguna antes de pedir recomendaciones de ese tipo.`

Mapeo de errores del proveedor (`apps/api/app/core/llm_errors.py`, función `map_llm_error` en `:129`). Solo las ramas de Bedrock, que son las que usa el chat por defecto:

| Condición | Status | `detail` literal | Referencia |
|---|---|---|---|
| `ClientError` con código transitorio (`ThrottlingException`, `ProvisionedThroughputExceededException`, `ServiceUnavailable`, `TooManyRequestsException`, `SlowDown`) | 503 | `El proveedor de IA (AWS Bedrock) esta saturado o no disponible. Intentalo de nuevo en unos segundos.` | `llm_errors.py:17-23, 43-49` |
| `ClientError` con código de configuración (`AccessDeniedException`, `UnrecognizedClientException`, `ExpiredTokenException`, `ValidationException`, `ResourceNotFoundException`, `InsufficientPermissions`, `NoCredential`) | 503 | `El proveedor de IA (AWS Bedrock) no esta bien configurado ({code}). Revisa las credenciales AWS y que el modelo tenga acceso habilitado.` | `llm_errors.py:26-34, 51-58` |
| Otro `ClientError` | 503 | `El proveedor de IA (AWS Bedrock) fallo con el error {code}.` | `llm_errors.py:59-62` |
| `BotoCoreError` (incluye `NoCredentialsError`, `ReadTimeoutError`, `ConnectTimeoutError`) | 503 | `No se pudo contactar con el proveedor de IA (AWS Bedrock). ...` (texto completo en `llm_errors.py:68-70`) | `llm_errors.py:64-72` |

Las ramas de OpenAI (`llm_errors.py:77-126`) se aplican solo si `AI_COMPLETION_PROVIDER=openai`; su detalle está en `docs/migration/contracts/recommendations-youtube.md` (S.7).

---

## Ruta 6: POST /api/v1/ai/youtube

- **Método y path**: `POST /api/v1/ai/youtube` (`apps/api/app/routers/ai.py:328-402`).
- **Auth**: JWT (S.2), `ai.py:334`.
- **Rate limit**: ninguno (S.3).
- **Status**: 200 (`ai.py:328-331`). El docstring indica que puede tardar 60-90 s (`ai.py:371`).

### Qué hace

Analiza hasta 5 canales de YouTube, extrae menciones de anime/manga/juegos con Bedrock y guarda un mensaje `assistant` con las sugerencias. Es la misma lógica que `/discover/youtube/analyze` (`YoutubeDiscoveryService.analyze_channels`). El detalle de la extracción de YouTube (transcripciones, caché) está en `docs/migration/contracts/recommendations-youtube.md`; aquí se documenta el flujo del chat y el prompt que usa el servicio.

### Request

`GenerateChatYoutubeRequest` (`apps/api/app/schemas/youtube_discovery.py:120-137`):

| Campo | Tipo | Obligatorio | Validación | Referencia |
|---|---|---|---|---|
| `channel_urls` | `list[str]` | sí | `min_length=1`, `max_length=5` | `schemas/youtube_discovery.py:128-133` |
| `conversation_id` | `UUID \| None` | no | Si viene, debe ser de la sesión | `schemas/youtube_discovery.py:134-136` |

### Response

**200** `GenerateChatYoutubeResponse` (`schemas/youtube_discovery.py:140-145`):

```json
{
  "conversation_id": "uuid",
  "suggestions": [
    {
      "title": "string",
      "type": "anime | manga | game",
      "mentioned_by": "string",
      "video_title": "string",
      "video_url": "http URL",
      "opinion": "positive | mixed | negative",
      "rating": null,
      "timestamp": null,
      "in_collection": false,
      "external_url": null,
      "cover_image_url": null
    }
  ],
  "metadata": {
    "channels_analyzed": 0,
    "videos_analyzed": 0,
    "titles_found": 0,
    "new_suggestions": 0,
    "tokens_used": 0,
    "analyzed_at": "datetime"
  }
}
```

- `YoutubeSuggestion` (`schemas/youtube_discovery.py:16-55`); `video_url` es `HttpUrl`.
- `AnalysisMetadata` (`schemas/youtube_discovery.py:57-94`). `tokens_used` siempre es 0 (`youtube_discovery_service.py:182`, TODO en código).

### Comportamiento

1. Mensaje de disparo (`ai.py:348-350`): `"Descubre contenido de estos canales:\n" + "\n".join(channel_urls)`.
2. Resolución de conversación (`ai.py:351-364`): si viene `conversation_id`, `get_for_user` con 404; si no, `create_for_chat` con ese mensaje como título (ver H-16).
3. Persistencia del turno `user` con el mismo texto (`ai.py:366-369`), **antes** de analizar.
4. Análisis (`ai.py:372-376`): `youtube_service.analyze_channels(user_id, channel_urls)` (`youtube_discovery_service.py:43-191`). Pasos del servicio: para cada URL, `extract_channel_id`, `get_channel_info`, `get_recent_videos(max_results=20)`, `get_video_transcript` con fallback título + descripción (`youtube_discovery_service.py:78-127`); `_analyze_with_claude` (`:130`, prompt en P.6); cruce con la colección del usuario (`:144-152`, `limit=1000`) y construcción de `YoutubeSuggestion` (`:157-173`).
5. Persistencia del resultado (`ai.py:389-396`): mensaje `assistant` con `content` = `format_suggestions_as_text(suggestions)` (`youtube_discovery_service.py:310-326`) y `metadata = {"suggestions": [...]}`.
6. Respuesta (`ai.py:398-402`).

Formato de texto persistido (`youtube_discovery_service.py:317-326`):
- Sin sugerencias: `No encontré menciones de anime/manga/videojuegos en esos canales.`
- Con sugerencias: `Estas son las {N} menciones que he encontrado:` y una línea por sugerencia: `- {title} ({type}, {ya en tu lista | nuevo}) mencionado por {mentioned_by} en "{video_title}"`.

### Errores

| Status | `detail` | Condición | Referencia |
|---|---|---|---|
| 401 | Ver S.2 | Auth | |
| 404 | `Conversación no encontrada` | `conversation_id` ajeno o inexistente | `ai.py:355-359` |
| 422 | Pydantic | `channel_urls` vacío o > 5 | `schemas/youtube_discovery.py:128-133` |
| 503 | `YouTube discovery no está disponible en este momento. Configure YOUTUBE_API_KEY para habilitar esta funcionalidad.` | `YOUTUBE_API_KEY` vacía. Se lanza en la **dependencia**, antes del cuerpo de la ruta, así que no se persiste nada | `apps/api/app/routers/youtube_discovery.py:28-36` (literal en `:33-34`) |
| 400 | `str(e)` | `ValueError` en `analyze_channels` | `ai.py:377-381`. UNCLEAR: alcanzabilidad (ver pendientes) |
| 500 | `Error al analizar canales de YouTube. Verifica que las URLs sean válidas.` | Otra excepción en el análisis o en la construcción de `YoutubeSuggestion` | `ai.py:382-387` |

Los fallos del LLM dentro de `_analyze_with_claude` **no llegan a estos errores**: se capturan y devuelven `[]` (`youtube_discovery_service.py:305-307`), así que la respuesta es 200 con `suggestions: []` (ver H-17).

---

## Streaming (POST /api/v1/ai/chat)

### Cabeceras y media type

- `media_type="text/event-stream"` (`apps/api/app/routers/ai.py:170`).
- Cabeceras: `Cache-Control: no-cache` y `X-Accel-Buffering: no` (`ai.py:171-174`). La segunda desactiva el buffering de nginx.
- Status 200 (no hay `status_code` explícito en `StreamingResponse`).
- Charset: UNCLEAR si Starlette añade `; charset=utf-8` al `Content-Type`. El test solo comprueba el prefijo `text/event-stream` (`apps/api/tests/routers/test_ai_router.py:104`).
- Keep-alives: NOT FOUND. No hay comentarios `:` ni eventos de ping en `ai.py` ni en `agent_service.py`.
- Sin `event:`, sin `id:`, sin `retry:`. Solo líneas `data: <payload>` seguidas de una línea vacía.

### Eventos (todos son `data: ...\n\n`)

Serialización: `json.dumps(obj, ensure_ascii=False)` con separadores por defecto (`": "` y `", "`).

| Orden | Evento en el wire | Origen | Referencia |
|---|---|---|---|
| 1 (siempre) | `data: {"conversation_id": "<uuid>"}` | Id de la conversación nueva o reanudada | `ai.py:133-139` |
| N | `data: {"delta": "<texto>"}` | Cada `AgentEvent` tipo `delta`: fragmento de texto de un `AIMessageChunk` con texto no vacío | `ai.py:146-148`; `agent_service.py:116-119` |
| N | `data: {"tool": "<texto>"}` | Cada `ToolMessage`: `<texto>` es el valor de retorno de la herramienta (cadena), no su nombre ni sus argumentos | `ai.py:149-150`; `agent_service.py:120-123` |
| último (solo si todo fue bien) | `data: [DONE]` | Evento `done` del agente | `ai.py:151-152`; `agent_service.py:125` |
| alternativo (fallo) | `data: {"error": "Error interno durante el streaming"}` | Excepción en el generador (`except Exception`). No se emite `[DONE]` después | `ai.py:153-161` |

Ejemplo de flujo, construido a partir del código (no capturado de una ejecución real):

```
data: {"conversation_id": "<uuid>"}

data: {"delta": "Voy a añadirlo. "}

data: {"tool": "Entrada 'Frieren' creada correctamente."}

data: {"delta": "Hecho."}

data: [DONE]

```

Notas de orden y contenido:
- `conversation_id` siempre es el primer evento, también al reanudar una conversación (`ai.py:133-139`).
- Los `delta` y `tool` se emiten en el orden en que LangGraph los produce (`agent_service.py:105-123`).
- `[DONE]` se emite solo si el agente termina normalmente. Si hay excepción, se envía el evento `error` y el stream termina sin `[DONE]`.
- Si el modelo no genera texto (solo tool calls sin respuesta textual), no hay ningún `delta`; el stream acaba en `[DONE]` y **no se persiste mensaje `assistant`** (`ai.py:163`, ver H-06).
- No hay eventos para el id del mensaje persistido, para el título ni para el estado de la herramienta.

### Errores dentro del stream

- Captura: `except Exception as e` (`ai.py:153`). Se registra con `logger.error` (`ai.py:154`) y se envía el evento `error` con el texto fijo `Error interno durante el streaming` (`ai.py:155-161`).
- El detalle real de la excepción no se envía al cliente; solo va al log.
- Tras el error, `finally` guarda el texto parcial acumulado si existe (ver Agente, persistencia).
- `asyncio.CancelledError` (desconexión del cliente) no es `Exception` y no entra en ese `except` (ver H-07).

### Parseo en el cliente web

Archivo: `apps/web/src/services/ai.service.ts`. Función `streamChat` (`ai.service.ts:67-133`). No usa `EventSource` porque necesita `POST` con body (`ai.service.ts:4-6`).

| Paso | Qué hace | Referencia |
|---|---|---|
| Request | `fetch(CHAT_ENDPOINT, {method: "POST", headers: {Content-Type: application/json, Authorization: Bearer <token>}, body: JSON.stringify({messages, conversation_id: conversationId ?? null})})` | `ai.service.ts:54, 72-82` |
| 401 | `clearSession()`, `window.location.href = '/login?sessionExpired=1'`, lanza error | `ai.service.ts:84-89` |
| Otro status no OK | Lee `detail` del JSON con `extractApiError` (fallback `Error del servidor (<status>)`) | `ai.service.ts:91-93, 136-147` |
| Lectura | `response.body.getReader()` + `TextDecoder` con `{stream: true}` | `ai.service.ts:95-106` |
| Trozos incompletos | Se separa por `\n`; el último trozo se guarda en `buffer` hasta el siguiente chunk | `ai.service.ts:109-110` |
| Filtro de línea | Solo líneas que empiezan por `data: ` tras `trim()` | `ai.service.ts:112-113` |
| `[DONE]` | Emite `{type: 'done'}` y termina la función | `ai.service.ts:115-118` |
| JSON | `JSON.parse`; si tiene `conversation_id` (string) → `conversation_id`; si tiene `delta` (string) → `delta`; si tiene `error` (string) → `error`. Otro payload, como `{"tool": ...}`, se **ignora** | `ai.service.ts:119-127` |
| Errores de parseo | Se ignora la línea malformada | `ai.service.ts:128-130` |

Consumo en el hook `apps/web/src/hooks/useAIChat.ts`:
- Historial enviado: todos los mensajes del estado con contenido no vacío más el nuevo, solo `{role, content}` (`useAIChat.ts:110-113`). Es el historial completo del cliente; el servidor no lo recalcula.
- `conversation_id` → guarda el id en ref y estado (`useAIChat.ts:123-125`).
- `delta` → concatena al último mensaje del asistente (`useAIChat.ts:126-133`).
- `error` → `setError(event.message)` y `break` (`useAIChat.ts:134-137`).
- Excepción → `setError` (`useAIChat.ts:139-141`).
- `finally` elimina la burbuja del asistente si quedó vacía (`useAIChat.ts:144-146`).
- El evento `tool` no tiene manejador: el usuario no ve feedback de herramientas (H-22).

Consumidores del hook: `apps/web/src/pages/chat/chat.page.tsx` y `apps/web/src/components/shared/chat/chat-widget.tsx`.

---

## Agente (grafo LangGraph)

### Construcción

- `AgentService._build_agent(system_prompt)` llama a `create_react_agent(self.llm, self.tools, prompt=system_prompt)` (`apps/api/app/services/agent_service.py:75-81`). Se construye **en cada petición** (`agent_service.py:96`).
- `create_react_agent` está marcado como **deprecado** en la librería (`apps/api/.venv/Lib/site-packages/langgraph/prebuilt/chat_agent_executor.py:274-277`, mensaje: "moved to `langchain.agents`... `create_agent`").
- `self.llm` = `_chat_bedrock` (`dependencies.py:174-176`, ver Model settings).
- Las herramientas son las 3 de `build_agent_tools` (`agent_service.py`, `apps/api/app/ai/tools.py:140`).

### Nodos y aristas

Definidos por el prebuilt sin hooks (`chat_agent_executor.py:867-872, 958-991`):

| Elemento | Definición | Referencia |
|---|---|---|
| Nodo `agent` | Llama al LLM con los mensajes y el `prompt` | `chat_agent_executor.py:867-870` |
| Nodo `tools` | `ToolNode` con las 3 herramientas | `chat_agent_executor.py:872` |
| Entrada | `agent` (no hay `pre_model_hook`, así que `entrypoint = "agent"`) | `chat_agent_executor.py:800, 885` |
| Arista condicional `agent` → `tools` / `END` | `should_continue`: si el último mensaje es `AIMessage` con `tool_calls`, va a `tools`; si no, termina (`END`) | `chat_agent_executor.py:831-845, 964-969` |
| Arista `tools` → `agent` | Incondicional (no hay `return_direct`) | `chat_agent_executor.py:985-991` |

Bucle ReAct: `agent` → (con tool calls) `tools` → `agent` … hasta un `AIMessage` sin tool calls.

### Estado

- `AgentState` (prebuilt, `chat_agent_executor.py:57-62`): `messages: Sequence[BaseMessage]` con reducer `add_messages`, y `remaining_steps: NotRequired[RemainingSteps]`. Marcado como deprecado en favor de `langchain.agents.AgentState`.
- GlyphLog no define estado propio. El `user_id` no es estado: viaja en `config["configurable"]["user_id"]` (`agent_service.py:103`) y las herramientas lo leen de `RunnableConfig` (`apps/api/app/ai/tools.py:25-27`).

### Límite de pasos

- GlyphLog no fija `recursion_limit`. `agent.astream` se llama sin ese campo (`agent_service.py:103-109`).
- El valor por defecto de LangGraph es `DEFAULT_RECURSION_LIMIT = 10007`, sobrescribible con la variable de entorno `LANGGRAPH_DEFAULT_RECURSION_LIMIT` (`apps/api/.venv/Lib/site-packages/langgraph/_internal/_config.py:32`, aplicado en `:335`). Ese límite se usa para `stop = step + recursion_limit + 1` (`langgraph/pregel/_loop.py:1701`).
- Consecuencia: **no hay tope práctico de iteraciones del bucle de herramientas** (H-09).
- El campo `remaining_steps` tiene un default de 25 en `AgentStatePydantic` (`chat_agent_executor.py:74`), pero el valor real lo proporciona LangGraph como managed value. Si quedan menos de 2 pasos y hay tool calls, `call_model` devuelve el mensaje `Sorry, need more steps to process this request.` (`chat_agent_executor.py:620-635, 684-690, 711-717`). UNCLEAR: si ese texto llega como `delta` al cliente, porque `stream_mode="messages"` emite tokens del LLM y no está verificado que incluya ese mensaje de nodo. Con el límite de 10007 es poco probable que se alcance.

### Historial

- **Fuente**: el body del request, no la BD. `ai.py:140` pasa `request.messages` completo a `agent.astream`.
- **Conversión** (`agent_service.py:97-101`): `role == "user"` → `HumanMessage(content)`; **cualquier otro rol** (incluido `assistant` y `system`) → `AIMessageChunk(content)`.
- **Truncado**: ninguno en el camino vivo. El límite de 20 mensajes (`MAX_HISTORY_MESSAGES`, `apps/api/app/services/ai_service.py:40`, aplicado en `ai_service.py:135`) pertenece a `AIService`, que no se usa (ver H-04). El único límite es el de `ChatRequest`: 50 mensajes (`schemas/ai.py:36`) y 100 000 caracteres por mensaje (`schemas/ai.py:16`).
- El contexto de la colección no va en el historial sino en el system prompt (`agent_service.py:70-73`; Prompts P.3-P.4).

### Entrada al modelo: system prompt

- Se pasa como `prompt=system_prompt` a `create_react_agent` (`agent_service.py:79-80`), construido una vez por request en `ai.py:126` (`build_system_prompt`), antes de abrir el stream. No se reconstruye después de las herramientas: si `create_entry` añade una entrada, el system prompt del mismo turno sigue mostrando la colección anterior.
- Cómo LangGraph convierte un `prompt` de tipo `str` en mensaje (SystemMessage u otro): UNCLEAR, no releído.

### Streaming del agente

- `agent.astream(..., config=config, stream_mode="messages")` (`agent_service.py:105-109`). Cada elemento es una tupla `(message, metadata)`; se toma `chunk[0]` (`agent_service.py:110-114`).
- `AIMessageChunk` con texto no vacío → `AgentEvent("delta", texto)` (`agent_service.py:116-119`). El texto se extrae con `_extract_text`, que acepta `str` o lista de bloques `{"type": "text", "text": ...}` (`agent_service.py:27-46`).
- `ToolMessage` → `AgentEvent("tool", texto)` (`agent_service.py:120-123`).
- Al terminar el `async for`, `AgentEvent("done")` (`agent_service.py:125`).
- `AgentEvent` es un dataclass con `type` y `content` (`agent_service.py:49-54`).
- **Un `AIMessage` (no chunk) se descarta sin emitir nada**: solo se trata `AIMessageChunk` (`agent_service.py:116`). Ver H-27.

### Persistencia: cuándo y qué

| Momento | Escritura | Commit | Referencia |
|---|---|---|---|
| Antes del stream, solo si no hay `conversation_id` | Inserta `conversations` (título) | Sí, dentro de `create` | `ai.py:117-118`; `conversation_service.py:22-33`; `conversation_repository.py:19-28` |
| Antes del stream | Inserta `chat_messages` (`user`, `request.messages[-1].content`) y pone `conversations.updated_at = now()` | Sí, en `add_message` | `ai.py:120-122`; `conversation_repository.py:39-70` |
| Durante el stream | Herramientas `create_entry` / `update_entry` escriben en `entries` vía `EntryService` | Sí, en `EntryRepository` (`entry_repository.py:105, 123, 143`) | `tools.py:56-138`; `entry_service.py:105-204` |
| Al final del generador (`finally`), solo si hubo texto | Inserta `chat_messages` (`assistant`, concatenación de todos los `delta`, sin `metadata`) y actualiza `updated_at` | Sí | `ai.py:162-166`; `conversation_repository.py:39-70` |

- La respuesta `assistant` es la concatenación de **todos** los deltas de toda la ejecución, sin separadores entre turnos del modelo (H-06).
- Los `tool` events y los tool calls **no** se persisten.
- El system prompt **no** se persiste (`models/conversation.py:50`).
- El texto del asistente y los cambios de herramientas no son atómicos entre sí: un cambio en `entries` ya confirmado no se revierte si el stream falla después.

### Desconexión del cliente

- UNCLEAR. El `except Exception` (`ai.py:153`) no captura `asyncio.CancelledError` (que es `BaseException`), así que no se envía evento de error. El `finally` (`ai.py:162-166`) intenta guardar el texto parcial. Que el `await` del `add_message` dentro del `finally` se complete tras una cancelación de anyio/Starlette **no está verificado** en este código ni ejecutado. Por eso no se documenta como garantía (ver H-07).

---

## Tools

Las herramientas se construyen con `build_agent_tools(entry_service)` (`apps/api/app/ai/tools.py:30-140`), que cierra sobre el `EntryService`. La lógica de validación y errores 409/422/404 vive en `EntryService` (`apps/api/app/services/entry_service.py`).

Reglas comunes:
- El `user_id` se lee de `config["configurable"]["user_id"]` con `_user_id_from` (`tools.py:25-27`) y nunca de los argumentos del LLM (`tools.py:3-5`).
- Todas las herramientas devuelven `str`. El resultado va al modelo como `ToolMessage` y, además, al cliente como evento `tool` (`ai.py:149-150`).
- Los errores se capturan (`create_entry` y `update_entry`) y se devuelven como texto, no se lanzan.
- Los esquemas JSON son los que genera LangChain a partir de la firma y el docstring. Se verificaron ejecutando el factory. `required` lista **todos** los parámetros, incluidos los que aceptan `null`.

Las descripciones se muestran tal como las almacena `BaseTool.description`. Eso significa que las líneas posteriores a la primera conservan la indentación de 8 espacios del docstring en el código fuente (`tools.py:35-44, 58-80, 101-122`). Aquí se muestran sin esa indentación, por legibilidad. El texto semántico es idéntico.

### Herramienta 1: `search_collection`

- **Definición**: `apps/api/app/ai/tools.py:33-54` (`@tool` en `:33`, `def` en `:34`).
- **Nombre**: `search_collection`.
- **Descripción** (verbatim, sin la indentación del docstring):

```
Consulta la colección del usuario (anime/manga/juegos).

Devuelve las entradas del usuario, opcionalmente filtradas por título
(búsqueda por subcadena). Úsala para responder preguntas sobre qué está
viendo/leyendo/jugando el usuario, o para localizar una entrada antes de
actualizarla.

Args:
    query: Texto opcional para filtrar por título. Vacío devuelve todas.
```

- **JSON Schema que recibe el modelo** (args, verificado):

```json
{
  "type": "object",
  "properties": {
    "query": {"anyOf": [{"type": "string"}, {"type": "null"}], "title": "Query"}
  },
  "required": ["query"],
  "title": "search_collection"
}
```

- **Implementación**: `EntryService.get_all(user_id=..., search=query or None, limit=50)` (`tools.py:45-50`). Por defecto `page=1` y orden `created_at DESC` (`entry_service.py:52-60`). La búsqueda es `ILIKE %texto%` sobre el título (`apps/api/app/repositories/entry_repository.py:26-27`).
- **Salida al modelo**:
  - Sin resultados: `El usuario no tiene entradas que coincidan.` (`tools.py:51-52`). Se detecta con `entries.total == 0`.
  - Con resultados: una línea por entrada, unidas con `\n`, formato `{title} [{type}] — {status}` (`tools.py:53-54`). Ejemplo: `Frieren [anime] — watching`.
  - **No incluye el id de la entrada** (H-01). Solo muestra hasta 50 entradas, sin indicar si hay más (H-15).
- **Errores**: ninguno capturado. Una excepción del servicio sale a LangGraph (sin verificar cómo la trata `ToolNode`).

### Herramienta 2: `create_entry`

- **Definición**: `apps/api/app/ai/tools.py:56-97` (`@tool` en `:56`, `def` en `:57`).
- **Nombre**: `create_entry`.
- **Descripción** (verbatim):

```
Crea una entrada nueva en la colección del usuario.

Úsala cuando el usuario pida añadir un anime/manga/videojuego a su
colección.

Args:
    title: Título de la obra.
    type: Uno de "anime", "manga" o "game".
    status: Uno de "watching", "completed", "on_hold", "dropped", "plan_to_watch".
    rating: Puntuación 1-10, o None si no se indica.
    year: Año de publicación, o None.
    notes: Notas libres, o None.
    genres: Lista de géneros, o None.
```

- **JSON Schema** (args, verificado):

```json
{
  "type": "object",
  "properties": {
    "title": {"title": "Title", "type": "string"},
    "type": {"title": "Type", "type": "string"},
    "status": {"title": "Status", "type": "string"},
    "rating": {"anyOf": [{"type": "number"}, {"type": "null"}], "title": "Rating"},
    "year": {"anyOf": [{"type": "integer"}, {"type": "null"}], "title": "Year"},
    "notes": {"anyOf": [{"type": "string"}, {"type": "null"}], "title": "Notes"},
    "genres": {"anyOf": [{"items": {"type": "string"}, "type": "array"}, {"type": "null"}], "title": "Genres"}
  },
  "required": ["title", "type", "status", "rating", "year", "notes", "genres"],
  "title": "create_entry"
}
```

- **Implementación** (`tools.py:81-95`): construye `EntryCreate(title, type=EntryType(type), status=EntryStatus(status), rating, year, notes, genres)` y llama a `EntryService.create` (`entry_service.py:105-128`). `EntryType(type)` y `EntryStatus(status)` lanzan si el valor no existe.
- **Validaciones de `EntryCreate`** aplicadas por Pydantic: `rating` 1-10, `year` 1950-2100, `notes` ≤ 5000 (`apps/api/app/schemas/entry.py:58-60`), además de validadores de título, notas, géneros y del modelo (`schemas/entry.py:70-115`). Todas se capturan en el `except` de la herramienta.
- **Errores del servicio** (`entry_service.py:105-128`): 422 si la unidad de progreso no encaja con el tipo, y 409 `Ya tienes esta entrada en tu colección` si hay `IntegrityError`.
- **Salida al modelo**:
  - Éxito: `Entrada '{created.title}' creada correctamente.` (`tools.py:95`).
  - Error: `No se pudo crear la entrada: {e}` (`tools.py:96-97`). `{e}` es `str(e)`. Para `HTTPException` de Starlette eso produce `"<status>: <detail>"` (`starlette/exceptions.py:15-16`), por ejemplo `No se pudo crear la entrada: 409: Ya tienes esta entrada en tu colección` (H-14).

### Herramienta 3: `update_entry`

- **Definición**: `apps/api/app/ai/tools.py:99-138` (`@tool` en `:99`, `def` en `:100`).
- **Nombre**: `update_entry`.
- **Descripción** (verbatim):

```
Actualiza campos de una entrada existente de la colección.

Úsala cuando el usuario pida cambiar el estado, rating, progreso o notas
de una entrada que ya existe. Primero localiza la entrada con
`search_collection` para obtener su `entry_id`.

Args:
    entry_id: UUID de la entrada a actualizar.
    status: Nuevo estado (watching/completed/on_hold/dropped/plan_to_watch), o None.
    rating: Nueva puntuación 1-10, o None.
    current_progress: Nuevo progreso actual, o None.
    notes: Nuevas notas, o None.
    genres: Nueva lista de géneros, o None.
```

- **JSON Schema** (args, verificado):

```json
{
  "type": "object",
  "properties": {
    "entry_id": {"title": "Entry Id", "type": "string"},
    "status": {"anyOf": [{"type": "string"}, {"type": "null"}], "title": "Status"},
    "rating": {"anyOf": [{"type": "number"}, {"type": "null"}], "title": "Rating"},
    "current_progress": {"anyOf": [{"type": "number"}, {"type": "null"}], "title": "Current Progress"},
    "notes": {"anyOf": [{"type": "string"}, {"type": "null"}], "title": "Notes"},
    "genres": {"anyOf": [{"items": {"type": "string"}, "type": "array"}, {"type": "null"}], "title": "Genres"}
  },
  "required": ["entry_id", "status", "rating", "current_progress", "notes", "genres"],
  "title": "update_entry"
}
```

- **Implementación** (`tools.py:123-136`): `EntryService.update(entry_id=UUID(entry_id), user_id, data=EntryUpdate(status=EntryStatus(status) if status else None, rating, current_progress, notes, genres))` (`entry_service.py:130-204`). Si `status` es cadena vacía, se trata como `None`.
- **Errores del servicio**: 404 `Entrada no encontrada` (`entry_service.py:131-136`), 409 por historial de progreso o duplicado (`:142-160, 195-198`), 422 por unidad o por progreso actual mayor que el total (`:162-170, 186-190`).
- **Salida al modelo**:
  - Éxito: `Entrada '{updated.title}' actualizada correctamente.` (`tools.py:136`).
  - Error: `No se pudo actualizar la entrada: {e}` (`tools.py:137-138`). Un UUID inválido en `entry_id` produce el `ValueError` de `UUID(...)` dentro del `try`, así que también llega como texto.

---

## Prompts

Todos los prompts están en `apps/api/app/core/ai_prompts.py` salvo los del servicio de recomendaciones y de YouTube (secciones P.5 y P.6).

### P.1 Identidad (`GLYPHAI_IDENTITY`)

Ruta: `apps/api/app/core/ai_prompts.py:11-13`. Sin variables.

```
Eres GlyphAI, el asistente personal de GlyphLog, especializado exclusivamente en anime, manga y videojuegos.

Conoces la colección del usuario (sus entradas con tipo, estado, rating, géneros, año, progreso y notas) y la usas para dar respuestas y recomendaciones personalizadas. Puedes consultar y modificar la colección del usuario usando tus herramientas.
```

### P.2 Instrucciones y guardrails (`GLYPHAI_INSTRUCTIONS`)

Ruta: `apps/api/app/core/ai_prompts.py:15-22`. Sin variables.

```
Instrucciones:
- Responde SIEMPRE en el idioma que use el usuario.
- DOMINIO: solo ayudas con anime, manga y videojuegos. Si el usuario pregunta por cualquier otro tema (política, deportes, programación, salud, etc.), responde cortésmente que solo puedes ayudar con anime, manga y videojuegos, y redirige la conversación a ese ámbito.
- TEMAS SENSIBLES: rechaza de forma neutral cualquier petición sobre temas sensibles (salud/medicina, asesoramiento legal, contenido violento o ilegal). Un simple "No puedo ayudar con eso" sin entrar en detalles.
- CERO INVENCIÓN: nunca inventes títulos, estados, ratings, géneros o datos de la colección. Si un dato no está en el contexto, dilo honestamente y, si hace falta, usa tus herramientas para consultarlo.
- USO DE HERRAMIENTAS: cuando el usuario pida "añade X", "marca Y como completado", "pon un 9 a Z" o similar, usa la herramienta correspondiente (create_entry / update_entry / search_collection). Después confirma en una frase corta qué has hecho.
- ESTILO: sé conciso y natural, como un amigo experto. Usa markdown con listas (y negrita) cuando ayude a claridad, pero sin abusar.
- Si el usuario no tiene entradas, ofrécele ayuda general (qué registrar, cómo empezar) sin inventar su colección.
```

### P.3 Plantilla del system prompt (`build_system_prompt`)

Ruta: `apps/api/app/core/ai_prompts.py:25-39`. Variable: `collection_context` (texto de P.4, o cadena vacía).

Sección de colección (`ai_prompts.py:32-37`):

```
COLECCIÓN DEL USUARIO:
{collection_context}
```

Si `collection_context` está vacío (`ai_prompts.py:35-37`):

```
COLECCIÓN DEL USUARIO:
(El usuario aún no tiene entradas registradas.)
```

Ensamblado final (`ai_prompts.py:39`), con `\n\n` entre bloques:

```
{GLYPHAI_IDENTITY}

{collection_section}

{GLYPHAI_INSTRUCTIONS}
```

Quién la llama: `AgentService.build_system_prompt` (`agent_service.py:70-73`) y `ai.py:126`.

### P.4 Contexto RAG de la colección (cómo se inserta el dato del usuario)

Ruta: `apps/api/app/services/ai_context.py`. Sin embedding: la colección completa se serializa a texto.

1. Origen: `AIRepository.get_user_collection_summary(user_id)`: todas las entradas del usuario, `created_at DESC` (`apps/api/app/repositories/ai_repository.py:23-33`).
2. Orden de prioridad (`ai_context.py:48-56`): clave `(completed y rating no nulo, rating o 0, created_at)`, descendente.
3. Límite de entradas: 200 (`ai_context.py:17`, aplicado en `:58`).
4. Formato por entrada (`ai_context.py:20-35`). Se unen con `, ` y los campos vacíos se omiten:
   - `{title} [{type}] — {status}`
   - `géneros: {g1, g2}` si hay géneros
   - `rating {rating}/10` si `rating` no es nulo
   - `año {year}` si no es nulo
   - `progreso {current}/{total}` si hay progreso o total; `current` cae a 0 y `total` a `?`
   - `notas: {notes}` si hay notas (texto sin escapar, hasta 5000 caracteres, `schemas/entry.py:60`)
5. Cabecera (`ai_context.py:62`): `TU COLECCIÓN ({n} entradas):`, seguida de las líneas unidas con `\n`.
6. Presupuesto: `MAX_CONTEXT_CHARS = 3000 * 4 = 12 000` (`ai_context.py:14-15`). Mientras supere el límite, se quita la última línea, que es la de menor prioridad (`ai_context.py:64-66`).
7. Si la lista está vacía, devuelve `""` (`ai_context.py:45-46`), y P.3 usa la rama de "sin entradas".

Ejemplo de forma (generado a partir del formato, no de datos reales):

```
TU COLECCIÓN (2 entradas):
Frieren [anime] — completed, géneros: Fantasía, Drama, rating 9.0/10, año 2023, progreso 28/28
Berserk [manga] — on_hold, notas: lectura pausada
```

Nota: `rating` se imprime tal cual lo guarda Pydantic (`float`), así que `9.0` aparece como `9.0`.

### P.5 Recomendaciones (usado por `POST /ai/recommendations`)

Servicio: `apps/api/app/services/recommendation_service.py`.

- **System** (`recommendation_service.py:104`), literal:

```
You are a recommendation engine for anime/manga/videogames.
```

- **User** (`recommendation_service.py:219-241`). Es una f-string. Variables: `limit` (5 en el chat), `type_filter` (`" (only {tipo})"` o cadena vacía), `entries_formatted` (hasta 30 entradas con rating, de mayor a menor, `recommendation_service.py:192-203`, formato en `:244-250`), `completion_rate` (% de `completed` sobre el total, con 1 decimal), `avg_rating` (media de ratings, con 1 decimal), `len(entries)`, `favorite_genres_line`.

```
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

Formato de cada entrada del prompt (`recommendation_service.py:244-250`): `- {title} ({type}, {status}, {rating}/10{, genres: g1, g2})`.
Línea de favoritos (`recommendation_service.py:213-217`): `- Favorite genres: {g1, g2}` o `- Favorite genres: (none detected)`.

- **Parámetros de llamada** (`recommendation_service.py:101-105`): `invoke_json(prompt=..., temperature=0.8, system=...)`. Implementación: `BedrockClient` (`apps/api/app/integrations/bedrock/client.py`) o `OpenAIJsonlClient` (`apps/api/app/integrations/llm.py`), según `get_llm_client`.
- **Parseo de la salida** (`recommendation_service.py:107-117`): debe ser `list`; si no, `ValueError("Claude no devolvió un array JSON")`. Cada item se valida con `Recommendation(**item)` y los que fallan se omiten; se toman los primeros `limit`.
- `BedrockClient.invoke_json` (`client.py:187-224`) quita fences ```` ```json ```` o ```` ``` ```` y hace `json.loads`. Si falla, `ValueError("La respuesta no es JSON válido: ...")`.

### P.6 Análisis de YouTube (usado por `POST /ai/youtube`)

Servicio: `apps/api/app/services/youtube_discovery_service.py:193-307`.

- **System** (`youtube_discovery_service.py:218-228`), literal:

```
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

- **Bloque de vídeos** (`youtube_discovery_service.py:207-216`). Por cada vídeo, separado por `\n---\n`:

```
VIDEO {idx}: "{video.title}"
CHANNEL: {video.channel_name}
URL: {video.url}
TRANSCRIPT: {transcript[:2000]}
```

El transcript se recorta a 2000 caracteres. Si no hay transcript, se usa `{title}. {description}` (`youtube_discovery_service.py:118-120`).

- **User** (`youtube_discovery_service.py:230-258`). Es una f-string. `{videos_prompt}` es el bloque anterior. En el código, las llaves del ejemplo aparecen como `{{` y `}}` (escape de f-string); el texto enviado usa `{` y `}`:

```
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

- **Parámetros de llamada** (`youtube_discovery_service.py:261-265`): `invoke_json(prompt=user, temperature=0.3, system=system)` sobre `BedrockClient` (`routers/youtube_discovery.py:39-45`, `max_tokens=4096`).
- **Filtro de la salida** (`youtube_discovery_service.py:267-303`): debe ser lista (si no, `return []`, `:267-269`); cada mención debe ser `dict` con los campos `title`, `type`, `opinion`, `channel_name`, `video_title`, `video_url` (`:278-288`); `type` ∈ {anime, manga, game} (`:291-293`); `opinion` ∈ {positive, mixed, negative} (`:296-298`). Las que no cumplen se descartan en silencio.
- **Errores**: `except Exception` → log y `return []` (`youtube_discovery_service.py:305-307`).

### P.7 Formato de texto persistido (salida de las rutas POST del chat)

No es un prompt, pero el texto va al historial que luego ve el agente:
- Recomendaciones (`recommendation_service.py:293-310`): `Te he recomendado estos {N} {etiqueta}:` con etiqueta `anime`, `manga` o `videojuegos`, y una línea `- {title} ({match_percentage}% match): {reason}` por recomendación.
- YouTube: ver Ruta 6.

Como el texto persistido se devuelve al historial del agente en turnos posteriores (`ai.py:290-292`, comentario en `recommendation_service.py:298-300`), el modelo lo lee como turno `assistant` del cliente (H-02).

### Herramientas como prompt

Las descripciones y esquemas de herramientas (`tools.py`) también se envían al modelo. Están en la sección Tools, verbatim.

---

## Model settings

| Ajuste | Valor | Origen | Referencia |
|---|---|---|---|
| Model id (chat) | `settings.bedrock_model_id`, default `us.anthropic.claude-haiku-4-5-20251001-v1:0` | Env `BEDROCK_MODEL_ID` (nombre implícito de pydantic-settings) | `apps/api/app/core/config.py:44`; `dependencies.py:154` |
| Región (chat) | `settings.bedrock_region`, default `us-east-1` | Env `BEDROCK_REGION` | `config.py:45`; `dependencies.py:155` |
| `aws_region` | Definida, default `us-east-1`, **no se usa** en ningún sitio (grep) | Env `AWS_REGION` | `config.py:48` |
| Credenciales | Si `aws_access_key_id` y `aws_secret_access_key` no están vacías, se pasan explícitas; si no, cadena por defecto de boto3. No se leen valores | Env `AWS_ACCESS_KEY_ID`, `AWS_SECRET_ACCESS_KEY` | `config.py:46-47`; `dependencies.py:156-157` |
| Clase del modelo | `ChatBedrock` (`langchain_aws`), instancia única creada al importar el módulo | | `dependencies.py:153-158`; clase en `apps/api/.venv/Lib/site-packages/langchain_aws/chat_models/bedrock.py:771` |
| Temperature | **No se fija.** `ChatBedrock.temperature` queda en `None` y `langchain_aws` no lo envía si es `None` | | `dependencies.py:153-158`; `langchain_aws/llms/bedrock.py:396-432` (guardas `is not None`) |
| Max tokens | **No se fija.** Se pasa `self.max_tokens = None` (`llms/bedrock.py:1207-1215`). Con `None`, `prepare_input` para Anthropic usa `max_tokens = 1024` si no hay otro valor (`llms/bedrock.py:384-387`) | | H-12 |
| Streaming del modelo | `streaming` no se fija: default `False` del campo (`llms/bedrock.py:765`). `astream` usa `_stream` (`chat_models/bedrock.py:899`) porque el opt-out de `_should_stream` solo aplica si `streaming` se ha fijado explícitamente a `False` (`langchain_core/language_models/chat_models.py:530-535`) | | `dependencies.py:150-152` (comentario) |
| `disable_streaming` | No se pasa; default `False` (`langchain_core/language_models/chat_models.py:325`). El comentario de `dependencies.py:150-152` lo menciona pero no lo fija | | H-11 |
| Reintentos (chat) | **No se configuran** en GlyphLog. `ChatBedrock.config` es `None` por defecto (`llms/bedrock.py:734`). Modo de reintentos por defecto de botocore: `legacy` (`botocore/config.py:373`). Número máximo de intentos del modo legacy: UNCLEAR, no verificado | | `dependencies.py:153-158` |
| Timeouts (chat) | **No se configuran.** `langchain_aws` no fija `read_timeout` en `llms/` ni `chat_models/` (grep; `connect_timeout` no comprobado). Timeout por defecto de botocore: 60 s (`botocore/endpoint.py:39`). Que sea ese el valor efectivo: UNCLEAR | | |
| Proveedor del chat | **Siempre Bedrock.** `get_agent_service` ignora cualquier switch. `ai_provider` (default `"openai"`), `anthropic_api_key`, `anthropic_model`, `openai_api_key`, `openai_base_url`, `openai_model` no se usan en el camino del chat | | `dependencies.py:174-176`; `config.py:58-68` (ver H-13) |
| `get_chat_model()` | Definida, sin usos en el código (grep) | | `dependencies.py:161-163` |
| Límite de pasos del grafo | Default de LangGraph: 10007 | | `langgraph/_internal/_config.py:32` |

Otros clientes LLM, por contraste (no usados por el chat):
- `BedrockClient` (recomendaciones y YouTube): `max_tokens=4096` por defecto (`apps/api/app/integrations/bedrock/client.py:27`); en YouTube se crea con `max_tokens=4096` en cada petición (`apps/api/app/routers/youtube_discovery.py:39-45`). Reintentos `max_attempts=2`, modo `standard`, `connect_timeout=10`, `read_timeout=25` (`client.py:53-57`). Temperatura fijada por el llamador: 0.8 en recomendaciones (`recommendation_service.py:103`), 0.3 en YouTube (`youtube_discovery_service.py:263`).
- `OpenAIJsonlClient` (solo recomendaciones con `AI_COMPLETION_PROVIDER=openai`): `max_tokens=4096` (`apps/api/app/integrations/llm.py:63`). El SDK de OpenAI aplica sus propios timeouts y reintentos (ver recommendations-youtube.md).
- `AIService` (no usado): `BEDROCK_MAX_TOKENS = 2048` y `ANTHROPIC_MAX_TOKENS = 2048` (`apps/api/app/services/ai_service.py:43-44`).

Configuración de `AI_COMPLETION_PROVIDER` (`config.py:55`, default `bedrock`) afecta a `/ai/recommendations` y a `/recommendations/generate`, no al chat ni a YouTube.

---

## Hallazgos

Cada hallazgo indica si es un bug probable, un riesgo o una inconsistencia. Se han comprobado por lectura del código; los que dependen de ejecución real se marcan como UNCLEAR.

**H-01 (bug, alta).** `search_collection` devuelve `{title} [{type}] — {status}` sin el `id` (`apps/api/app/ai/tools.py:53-54`), pero `update_entry` exige `entry_id` como UUID (`tools.py:101-106, 126`) y su descripción dice que el id se obtiene con `search_collection` (`tools.py:112-113`). El modelo no tiene forma de obtener el id, así que `update_entry` depende de que lo invente o falle. El test `test_update_entry_requires_entry_id` (`apps/api/tests/services/test_agent_tools.py:77-99`) pasa un UUID ya conocido y no cubre el flujo real.

**H-02 (riesgo de seguridad y de integridad, alta).** El historial lo manda el cliente. `ChatRequest.messages` acepta roles `user`, `assistant` y `system` (`schemas/ai.py:9, 15`). El agente recibe el array completo (`ai.py:140`, `agent_service.py:97-101`), y no se recarga desde BD aunque haya `conversation_id`. La BD guarda solo el último mensaje como `user` (`ai.py:120-122`). Consecuencias:
- Un cliente puede inyectar turnos `assistant` o `system` falsos en el contexto del modelo.
- Lo que se ve en la conversación guardada puede diferir de lo que vio el modelo.
- El último mensaje siempre se guarda con rol `user`, aunque el request acabe en `assistant` (`ai.py:120-122`).

**H-03 (riesgo, media).** Los datos de la colección entran sin escapar en el system prompt, incluido `notes` (hasta 5000 caracteres, `schemas/entry.py:60`) y los títulos (`ai_context.py:20-35`, `ai_prompts.py:33`). Un texto en notas puede intentar redefinir instrucciones (inyección indirecta). El riesgo queda acotado porque la colección es del propio usuario, pero el texto puede saltar a otros turnos si se comparte la colección.

**H-04 (código muerto e inconsistencia de documentación, media).** `AIService` (`apps/api/app/services/ai_service.py`, 307 líneas) no lo importa ningún router ni dependencia (grep). Sus tests (`apps/api/tests/services/test_ai_service.py`) prueban código no alcanzable desde la API. El docstring del router promete `502` (proveedor) y `503` (no configurado) en `/chat` (`ai.py:14-15`), y el de `config.py:59-60` promete un `503` en modo degradado. Ninguno existe en el camino vivo: el fallo del proveedor llega como evento SSE `error` genérico (`ai.py:153-161`). El docstring también describe el stream con solo `delta` y `[DONE]` (`ai.py:3-4, 95-101`) y omite `conversation_id`, `tool` y `error`.

**H-05 (riesgo, media).** Credenciales o modelo mal configurados no devuelven `503` en `/chat`, sino un error SSE genérico con status 200 (`ai.py:153-161`). El cliente lo muestra como "Error interno durante el streaming". Además, `ChatBedrock` se crea al importar el módulo (`dependencies.py:153-158`) y no se valida hasta la primera llamada (UNCLEAR: si `langchain_aws` falla antes en la construcción).

**H-06 (inconsistencia de datos, media).** El mensaje `assistant` persistido concatena todos los `delta` de toda la ejecución sin separador (`ai.py:131, 147, 164-166`). Si el modelo habla antes y después de una herramienta, el texto guardado mezcla los turnos (`"Voy a añadirlo.Hecho."`). Además, si no hay texto, no se guarda nada (`ai.py:163`), y el historial queda con el turno del usuario sin respuesta.

**H-07 (UNCLEAR, media).** La desconexión del cliente: `asyncio.CancelledError` no entra en `except Exception` (`ai.py:153`), así que no hay evento de error. El `finally` (`ai.py:162-166`) hace un `await` de BD durante la cancelación; si la cancelación del stream se repite en ese `await`, el texto parcial no se guardará. No verificado ni ejecutado.

**H-08 (riesgo, baja).** Sin keep-alives ni ping SSE (NOT FOUND). Un tool-loop largo sin texto puede dejar la conexión sin datos durante mucho tiempo; `X-Accel-Buffering: no` (`ai.py:173`) solo desactiva el buffer de nginx.

**H-09 (riesgo, alta).** No hay tope efectivo de iteraciones del bucle de herramientas: el límite de LangGraph es 10007 (`langgraph/_internal/_config.py:32`) y GlyphLog no lo fija (`agent_service.py:103-109`). Un modelo que encadene `update_entry`/`search_collection` puede consumir tokens y tiempo sin control, y el stream no tiene timeout propio.

**H-10 (deuda de migración, media).** `create_react_agent` está deprecado en la librería (`langgraph/prebuilt/chat_agent_executor.py:274-277`) y `AgentState` también (`:53-56`). El mensaje de la librería indica `langchain.agents.create_agent`. Es un punto a decidir en el port a Rust: no es un error hoy, pero el API puede cambiar.

**H-11 (inconsistencia de comentario, baja).** `dependencies.py:150-152` dice `disable_streaming=False` para permitir el streaming, pero ese argumento no se pasa. El streaming funciona porque `streaming` no se fija (`langchain_core/language_models/chat_models.py:530-535`). Si alguien fija `streaming=False` en `ChatBedrock`, el stream de tokens se desactiva en silencio.

**H-12 (riesgo, media).** El chat no fija `max_tokens` ni temperatura (`dependencies.py:153-158`). Por el código de `langchain_aws`, las respuestas del chat quedan limitadas a 1024 tokens de salida (`llms/bedrock.py:384-387`, con `max_tokens=None` desde `llms/bedrock.py:1207-1215`), mientras recomendaciones y YouTube usan 4096 (`bedrock/client.py:27`, `routers/youtube_discovery.py:44`). Verificado por lectura, no ejecutado.

**H-13 (inconsistencia de configuración, media).** `ai_provider` (default `openai`, `config.py:61`) y las variables `OPENAI_*` y `ANTHROPIC_*` (`config.py:64-68`) se documentan como proveedor del chat, pero el chat siempre usa Bedrock (`dependencies.py:174-176`). `aws_region` (`config.py:48`) y `get_chat_model` (`dependencies.py:161-163`) no tienen usos. Un operador que cambie `AI_PROVIDER` no altera el chat.

**H-14 (riesgo, media).** Las herramientas devuelven al modelo, y de ahí al cliente como evento `tool` (`ai.py:149-150`), el texto de excepciones internas. `str(HTTPException)` produce `"<status>: <detail>"` (`starlette/exceptions.py:15-16`), así que `No se pudo crear la entrada: 409: Ya tienes esta entrada en tu colección`. Además, un `ValueError` de `UUID(...)` o de `EnumType(...)` se muestra tal cual (`tools.py:96-97, 137-138`).

**H-15 (limitación, media).** `search_collection` devuelve como máximo 50 entradas (`tools.py:49-50`), sin indicar si hay más aunque `total` está disponible (`tools.py:51`). Con colecciones grandes, el modelo solo ve las 50 más recientes (orden `created_at DESC` por defecto, `entry_service.py:57-58`).

**H-16 (inconsistencia de datos, media).** Las rutas `/recommendations` y `/youtube` persisten el turno `user` antes de validar y generar (`ai.py:262-271, 366-369`). Si la colección no alcanza el mínimo (422), el análisis falla (400, 500) o el LLM devuelve algo inválido, queda en el listado una conversación con solo un mensaje `user` (el listado la muestra porque tiene un mensaje, `conversation_repository.py:82-85`). Además, en `/youtube` el título es el propio mensaje de disparo, que contiene saltos de línea y las URLs, porque `create_for_chat` usa el primer mensaje `user` recortado a 60 caracteres (`conversation_service.py:28-33`, `ai.py:348-350`).

**H-17 (bug, media).** En `/youtube`, `_analyze_with_claude` captura cualquier excepción y devuelve `[]` (`youtube_discovery_service.py:305-307`), así que un fallo de Bedrock o un JSON inválido se traduce en `200` con `suggestions: []`. El `500` de `ai.py:382-387` solo se alcanza por fallos fuera de ese `try`, por ejemplo la validación `HttpUrl` de `YoutubeSuggestion` (`youtube_discovery_service.py:157-173`, fuera del `try`). El `400` (`ai.py:377-381`) depende de un `ValueError` que `analyze_channels` no lanza de forma explícita (`youtube_discovery_service.py:66-67` lo documenta; `:78-82` solo hace `continue`). UNCLEAR: si algún `ValueError` sale de `YouTubeClient`.

**H-18 (inconsistencia, baja).** `GET /conversations` pagina con `OFFSET` sin límite superior en `page` (`ai.py:182`). Una página alta devuelve lista vacía sin error (no ejecutado).

**H-19 (bug, baja).** En `analyze_channels`, la consulta de la colección pasa `sort_by="created_at"` y `sort_order="desc"` como cadenas (`youtube_discovery_service.py:144-152`), pero `SortOrder` es un `Enum` plano (`apps/api/app/schemas/entry.py:19-21`) y el repositorio compara `sort_order == SortOrder.desc` (`apps/api/app/repositories/entry_repository.py:49`). Esa comparación es falsa, así que el orden sale ascendente. Con más de 1000 entradas, el cruce con la colección usa las 1000 más antiguas. Ya documentado en `recommendations-youtube.md`.

**H-20 (riesgo, baja).** El historial no tiene truncado en el camino vivo, con hasta 50 mensajes de hasta 100 000 caracteres cada uno (`schemas/ai.py:16, 36`, `agent_service.py:97-101`). Un request puede llevar varios MB al modelo. El truncado de 20 mensajes solo existe en `AIService` (`ai_service.py:40, 135`), que no se usa.

**H-21 (UNCLEAR, baja).** Timeouts y reintentos del chat: ni `ChatBedrock` ni GlyphLog los fijan (`dependencies.py:153-158`). Mientras tanto, recomendaciones y YouTube usan `connect_timeout=10`, `read_timeout=25`, `max_attempts=2` (`bedrock/client.py:53-57`). Un tool-loop largo puede superar el read timeout por defecto de botocore (60 s) entre fragmentos o no. No verificado.

**H-22 (gap, baja).** El evento `tool` se emite (`ai.py:149-150`) con el comentario de que sirve para mostrar "consultando tu colección…" (`agent_service.py:121-122`), pero el cliente no tiene manejador (`ai.service.ts:121-127`). El usuario no ve progreso de herramientas.

**H-23 (cobertura, media).** Los tests de la ruta mockean el agente (`apps/api/tests/routers/test_ai_router.py:46-57`), así que no cubren: eventos `tool` a través del router, evento `error` a mitad del stream, ausencia de `[DONE]` tras error, ni el mapeo de rol `system`. Los tests de agente (`apps/api/tests/services/test_agent_service.py`) parchean `_build_agent`, así que no ejecutan el grafo real. No hay test de desconexión.

**H-24 (inconsistencia, baja).** El `chat` de recomendaciones sigue el switch `AI_COMPLETION_PROVIDER` (`ai.py:76-82`, `dependencies.py:136-146`), pero `/youtube` siempre usa Bedrock (`routers/youtube_discovery.py:39-45`). Un entorno de desarrollo con `openai` tendrá recomendaciones con OpenAI y YouTube con Bedrock.

**H-25 (riesgo, baja).** `get_agent_service` construye un `EntryService` con `progress_event_repo` (`dependencies.py:172`); las herramientas solo usan `get_all`, `create` y `update`, que consultan `progress_event_repo.has_events` (`entry_service.py:99-103, 140`). No es un fallo, pero acopla la lectura de progreso a la ruta de chat.

**H-26 (inconsistencia de comentario, baja).** El docstring de `apps/api/app/schemas/ai.py:29-34` dice que el widget flotante "no envía `conversation_id`". Es cierto para el hook (`useAIChat.ts:7-8`), pero el hook sí envía `conversationIdRef.current` cuando ya existe (`useAIChat.ts:122`), así que el widget también persiste tras el primer mensaje si el id no se resetea (UNCLEAR: no revisado `chat-widget.tsx` línea a línea).

**H-27 (bug, baja).** `AgentService.astream` solo trata `AIMessageChunk` (`agent_service.py:116`). Un `AIMessage` completo que llegue en `stream_mode="messages"` se descarta sin error y sin evento. Con `streaming` fijado a `False` (H-11) y el `_generate` no streaming, la respuesta entera podría perderse en silencio. Verificado por lectura; no ejecutado.

### Pendientes (UNCLEAR / NOT FOUND)

- UNCLEAR: charset en `Content-Type` del SSE (Starlette puede añadirlo; no verificado).
- NOT FOUND: keep-alives o pings SSE en `ai.py` y `agent_service.py`.
- UNCLEAR: orden de validación 401 vs 422 para `/chat` (mecanismo de FastAPI, no ejecutado con este endpoint).
- UNCLEAR: comportamiento exacto ante desconexión del cliente (H-07).
- UNCLEAR: cómo LangGraph convierte el `prompt` de `create_react_agent` (`agent_service.py:79-80`) en mensaje de sistema.
- UNCLEAR: si el texto `Sorry, need more steps to process this request.` llega al cliente como `delta` (`chat_agent_executor.py:684-690`).
- UNCLEAR: máximo de reintentos del modo `legacy` de botocore para el chat (`botocore/config.py:373`).
- UNCLEAR: timeouts efectivos del chat (read 60 s por defecto de botocore; no confirmado).
- UNCLEAR: si `ChatBedrock` falla en la construcción con credenciales ausentes o solo en la primera llamada (H-05).
- UNCLEAR: alcanzabilidad del `400` de `/youtube` (H-17).
- UNCLEAR: si `ToolNode` de LangGraph convierte una excepción de herramienta en `ToolMessage` o la propaga (`search_collection` no captura excepciones).
- UNCLEAR: si `chat-widget.tsx` reinicia `conversationId` entre sesiones (H-26).
- NOT FOUND: tests del grafo real (ejecución de `create_react_agent` con herramientas en tests).
