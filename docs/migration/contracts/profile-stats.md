# Contrato de comportamiento Python: perfil y estadísticas

Fuente: código Python actual de GlyphLog. Todas las rutas de citas son relativas a la raíz del repo `C:/Users/mario/OneDrive/Escritorio/Gestiones/Mias/GlyphLog`, formato `ruta:línea`. Las librerías se leyeron en `apps/api/.venv/Lib/site-packages` (versiones de `apps/api/requirements.txt`: FastAPI 0.136.3, Pydantic 2.13.4, Pillow 11.2.1, asyncpg 0.31.0). Nada se ha ejecutado contra una base de datos ni se han lanzado tests; los puntos marcados como UNCLEAR o NOT FOUND son lo que no se pudo confirmar leyendo el código.

Rutas documentadas: 5 (4 de perfil en `/api/v1/users/me`, 1 de estadísticas en `/api/v1/stats/overview`).

Convención: "422 (Pydantic)" significa que el cuerpo o los parámetros fallan la validación de FastAPI/Pydantic. El handler global de `apps/api/app/main.py:73-83` devuelve `{"detail": "<msg1>; <msg2>"}` usando solo el campo `msg` de cada error (`main.py:79-82`). Los textos `msg` de Pydantic son las plantillas en inglés de `pydantic_core` (confirmadas en `apps/api/.venv/Lib/site-packages/pydantic_core/_pydantic_core.cp311-win_amd64.pyd`), no ejecutadas.

---

## Shared

### S.1 Configuración relevante

Estas rutas no leen variables de `apps/api/app/core/config.py`. Dependen de:
- `DATABASE_URL` (conexión, vía `apps/api/app/core/database.py:13-17`).
- `DEBUG` (traceback en 500 y docs OpenAPI, `apps/api/app/main.py:31-34, 89`).
- `allowed_origins` (CORS, `apps/api/app/core/config.py:23`, `apps/api/app/main.py:36-42`). CORS permite `Authorization` y `Content-Type` (`main.py:41`).

Ningún límite de tasa (rate limit) aplica a estas rutas (ver S.8).

### S.2 Autenticación JWT de usuario (`apps/api/app/core/security.py`)

- Esquema: `OAuth2PasswordBearer(tokenUrl="/api/v1/auth/login")` (`security.py:16`). Sin cabecera `Authorization: Bearer <token>` FastAPI responde 401 `"Not authenticated"` (`apps/api/.venv/Lib/site-packages/fastapi/security/oauth2.py:419-420, 539`, comportamiento de la librería).
- `decode_access_token` (`security.py:58-80`): `jwt.decode(token, secret_key, algorithms=[algorithm])` (HS256). Expirado -> 401 `"Token expirado"` (`security.py:69-74`). Cualquier `jwt.InvalidTokenError` (incluye un device token `dt_...`, que no es un JWT) -> 401 `"Token inválido"` (`security.py:75-80`). Inferencia: `jwt.DecodeError` hereda de `InvalidTokenError`; no ejecutado.
- `get_current_user` (`security.py:83-123`), la dependencia que usan **todas** las rutas de perfil:
  - `sub` ausente o vacío -> 401 `"Token inválido: falta el subject"` (`security.py:97-102`).
  - `sub` no es UUID -> 401 `"Token inválido: subject no es un UUID válido"` (`security.py:104-111`).
  - Usuario no existe (`UserRepository.get_by_id`) -> 401 `"Usuario no encontrado"` (`security.py:113-121`).
  - Devuelve el modelo `User` completo (`security.py:123`).
- **Los device tokens (`dt_...`) no sirven en las rutas de perfil**: `get_current_user` no tiene la rama de prefijo. El token llega a `jwt.decode` y falla con 401 `"Token inválido"`.

### S.3 Device tokens y dependencia flexible (solo estadísticas)

`get_current_user_flexible` (`apps/api/app/core/security.py:143-208`) es la dependencia de `stats.py:16`. Su detalle completo está en `docs/migration/contracts/auth-devices.md` (S.4 y S.5). Resumen de lo que aplica a estadísticas:

- Token sin prefijo `dt_`: delega en `get_current_user` (`security.py:154-157`) y produce `AuthenticatedUser(source="web")`.
- Token con prefijo `dt_` (`DEVICE_TOKEN_PREFIX`, `apps/api/app/services/device_token_service.py:28`):
  1. Hash SHA-256 y búsqueda activa por hash (`security.py:165-167`). Sin fila -> 401 `"Device token inválido o revocado"` (`security.py:169-174`).
  2. `expires_at < now` -> 401 `"Device token expirado. Vuelve a emparejar el dispositivo desde GlyphLog."` (`security.py:176-183`).
  3. `pairing_code` no nulo (pendiente de activar) -> 401 `"Este dispositivo no ha sido activado."` (`security.py:185-191`).
  4. Usuario no existe -> 401 `"Usuario no encontrado"` (`security.py:193-202`).
  5. Renovación: `update_last_used` (`security.py:204-206`, `apps/api/app/repositories/device_token_repository.py:122-133`). Ver Hallazgos H-12.
- La dependencia no cambia el `user_id` usado por `StatsService`: usa `auth.id` (`apps/api/app/routers/stats.py:34`), que es `AuthenticatedUser.user.id` (`security.py:139-140`).

### S.4 Manejo de errores globales (`apps/api/app/main.py`)

- `HTTPException` (incluidas las de perfil/estadísticas) -> `JSONResponse(status_code=exc.status_code, content={"detail": exc.detail})` (`main.py:51-57`). **No se reenvían `exc.headers`**, así que `WWW-Authenticate` no llega al cliente aunque se defina (`security.py:72-79`, etc.).
- `RequestValidationError` -> 422, `{"detail": "<msg>; <msg>"}` (`main.py:73-83`).
- Cualquier otra excepción no capturada -> 500, `{"detail": "Internal server error"}` o traceback si `DEBUG=true` (`main.py:86-93`). Incluye `IntegrityError` de SQLAlchemy y errores de disco no capturados.
- El orden de errores para una petición sin token y con cuerpo inválido: FastAPI resuelve primero las dependencias (`apps/api/.venv/Lib/site-packages/fastapi/dependencies/utils.py:628-662`) y valida el cuerpo después (`utils.py:706-712`). Una excepción de la dependencia de auth se propaga antes que el 422. Conclusión de lectura de código, no ejecutada.

### S.5 Sesión de base de datos (`apps/api/app/core/database.py`)

- `AsyncSessionLocal` con `expire_on_commit=False` (`database.py:19-23`) y `pool_pre_ping=True` (`database.py:13-17`).
- `get_db` (`database.py:39-46`): una sesión por petición (FastAPI reutiliza la misma dependencia dentro de una petición). **No hace commit.** Si el endpoint lanza excepción, hace `rollback()` y la re-lanza (`database.py:43-46`). Si no lanza, la sesión se cierra sin commit, lo que equivale a rollback de cualquier escritura sin commit.
- Los commits son explícitos en el repositorio de perfil: `update_profile` (`apps/api/app/repositories/profile_repository.py:159`), `update_avatar` (`:165`), `clear_avatar` (`:171`).

### S.6 Modelos

**`users`** (`apps/api/app/models/user.py`, tabla en `:30-31`):

| Columna | Tipo | Nulable | Default / notas | Línea |
|---|---|---|---|---|
| `id` | UUID (PK) | no | `uuid.uuid4` | `:33` |
| `email` | String(255) | no | unique, index | `:34` |
| `hashed_password` | String(255) | sí | NULL para OAuth | `:38` |
| `provider` | String(20) | no | default `"local"` | `:43-45` |
| `provider_id` | String(255) | sí | `sub` de Google | `:49` |
| `username` | String(20) | sí | sin default; NULL hasta que se configura | `:54` |
| `avatar_filename` | String(255) | sí | NULL = avatar DiceBear | `:57` |
| `bio` | String(500) | sí | | `:59` |
| `created_at` | timestamptz | no | `server_default now()` | `models/base.py:14-18` |
| `updated_at` | timestamptz | no | `server_default now()`, `onupdate now()` | `models/base.py:19-23` |

- Índice único funcional `ix_users_username_lower` sobre `lower(username)` (`user.py:78`). Migración: `apps/api/alembic/versions/2026_07_16_1846_bdfeda823326_add_username_avatar_filename_and_bio_to_.py:23-26` (columnas `username`, `avatar_filename`, `bio`; índice en `:26`). Coincide con el modelo.
- `username` no tiene `CHECK` de longitud o patrón en BD. La validación es solo de Pydantic (S.7 / Ruta 2).

**`entries`** (`apps/api/app/models/entry.py:57-121`): columnas usadas por estadísticas:
- `user_id` UUID FK `users.id` `ON DELETE CASCADE` (`entry.py:61-65`), indexado.
- `type` Enum `entry_type` (`entry.py:67`).
- `status` Enum `entry_status` (`entry.py:68-70`).
- `rating` Numeric(3,1), nullable (`entry.py:73`).
- `progress_unit` Enum `progress_unit`, nullable (`entry.py:82-84`).
- `current_progress` Numeric(10,2), nullable, default 0 (`entry.py:88-90`).
- `created_at` (timestamptz, mixin, `models/base.py:14-18`).

**`progress_events`** (`apps/api/app/models/progress_event.py:19-62`): `entry_id` FK `entries.id` `ON DELETE CASCADE` (`:28-31`); `recorded_at` `DateTime(timezone=True)`, `server_default now()` (`:42-46`); `event_type` Enum (`:51-53`); `user_id` FK `users.id` `ON DELETE SET NULL` (`:56-59`). Las estadísticas **no** usan `progress_events.user_id`; filtran por `entries.user_id` mediante join (ver Ruta 5).

### S.7 Enums (`apps/api/app/models/enums.py`, `apps/api/app/models/entry.py`)

- `ProgressUnit` (`enums.py:6-12`): `episodes`, `chapters`, `volumes`, `minutes`, `percentage`, `hours`.
- `ProgressEventType` (`enums.py:15-17`): `update`, `reset`.
- `EntryType` (`entry.py:29-32`): `anime`, `manga`, `game`. El orden de definición es el orden en que `_count_by_type` y las demás métricas por tipo generan las claves.
- `EntryStatus` (`entry.py:35-40`): `watching`, `completed`, `on_hold`, `dropped`, `plan_to_watch`. Mismo criterio de orden.

### S.8 Rate limiting

- Ninguno. `apps/api/app/routers/profile.py` y `apps/api/app/routers/stats.py` no tienen decoradores `@limiter.limit` (lectura completa de ambos archivos).
- El `limiter` global (`apps/api/app/core/rate_limiter.py`) solo aplica a rutas con decorador (`apps/api/app/main.py:44-45`).

### S.9 Avatares: servido estático (`apps/api/app/main.py`)

- `_uploads_dir = Path("uploads")`, creado al importar (`main.py:119-120`).
- `app.mount("/uploads", StaticFiles(directory="uploads"), name="uploads")` (`main.py:121`). Ruta relativa al directorio de trabajo del proceso.
- Se sirve sin autenticación. Ningún middleware ni dependencia protege `/uploads`.
- En Docker: `WORKDIR /app` (`apps/api/Dockerfile:7`). Volumen de desarrollo `./apps/api/uploads:/app/uploads` (`docker-compose.yml:37`, `docker-compose.dev.yml:52`). Producción: volumen nombrado `uploads:/app/uploads` (`docker-compose.prod.yml:45`, `:82`).

### S.10 Constantes de subida (`apps/api/app/core/uploads.py`)

- `UPLOAD_DIR = Path("uploads/covers")` (`uploads.py:12`), usado por portadas (fuera de alcance).
- `AVATAR_DIR = Path("uploads/avatars")` (`uploads.py:13`). Relativa al directorio de trabajo.
- `MAX_AVATAR_SIZE = 2 * 1024 * 1024` = 2 097 152 bytes (`uploads.py:17`). Comparación `len(content) > max_size` (`uploads.py:62`): el tamaño exacto de 2 MiB se acepta.

### S.11 Validación de imagen por magic bytes (`apps/api/app/core/uploads.py:42-66`)

`_detect_extension` (`uploads.py:42-50`) decide el formato solo por firma binaria:
- JPEG: `content[:3] == b"\xff\xd8\xff"` -> `.jpg` (`uploads.py:44-45`).
- PNG: `content[:8] == b"\x89PNG\r\n\x1a\n"` -> `.png` (`uploads.py:46-47`).
- WebP: `content[:4] == b"RIFF"` y `content[8:12] == b"WEBP"` -> `.webp` (`uploads.py:48-49`).
- Cualquier otro contenido -> `None`.

El `Content-Type` declarado por el cliente y el nombre de fichero **no se leen**.

`_validate_image` (`uploads.py:53-66`) se ejecuta en este orden: formato (422, `uploads.py:55-60`), después tamaño (422, `uploads.py:62-66`).

### S.12 Tests relevantes

- `apps/api/tests/routers/test_profile.py`: 12 tests (ver Rutas 1-4).
- `apps/api/tests/routers/test_stats.py`: 4 tests (ver Ruta 5).
- `apps/api/tests/services/test_profile_service.py`: 12 tests, con `ProfileRepository` mockeado (`AsyncMock`). Ver Ruta 2 y H-1.
- `apps/api/tests/services/test_stats_service.py`: 11 tests, con sesión real (`db_session`).
- La subida de avatar (`test_profile.py:190-218`) ejecuta `save_avatar` real con un PNG 1x1, sin mock. No hay tests de JPEG, WebP ni de tamaño máximo (ver U-3).

---

## Route 1: GET /api/v1/users/me

**Código:** `apps/api/app/routers/profile.py:16-21`. Servicio `apps/api/app/services/profile_service.py:70-77`. Repositorio `apps/api/app/repositories/profile_repository.py:145-146`.

1. **Método y ruta:** `GET /api/v1/users/me`. Prefijo `/api/v1/users` (`apps/api/app/main.py:104`), ruta `/me` (`profile.py:16`).
   **Auth:** JWT bearer, dependencia `get_current_user` (`profile.py:18`, S.2). No acepta device tokens.
   **Rate limit:** ninguno (S.8).

2. **Cuerpo / parámetros:** ninguno.

3. **Respuesta:** `200 OK`, `response_model=UserProfileResponse` (`profile.py:16`; `apps/api/app/schemas/profile.py:179-186`):
   - `id`: `UUID` (serializado como string).
   - `email`: `str`. Valor almacenado de `users.email`, que es el normalizado en registro (ver `docs/migration/contracts/auth-devices.md` S.11).
   - `username`: `str | None`. Valor de `users.username` (NULL si nunca se ha configurado).
   - `avatar_url`: `str`. Construido por `ProfileService._avatar_url` (`profile_service.py:51-54`):
     - Si `user.avatar_filename` es truthy: `f"/uploads/avatars/{user.avatar_filename}"` (`profile_service.py:53`). Ruta relativa, sin host.
     - Si no: `_generated_avatar_url(user.id)` (`profile_service.py:56-59`) = `https://api.dicebear.com/9.x/pixel-art/svg?seed={user_id}`, donde `{user_id}` es el UUID con guiones.
   - `bio`: `str | None`.
   - No incluye `hashed_password`, `provider`, `provider_id`, `created_at` ni `updated_at`.

4. **Errores:**
   - **401** del JWT (S.2): `"Token expirado"`, `"Token inválido"`, `"Token inválido: falta el subject"`, `"Token inválido: subject no es un UUID válido"`, `"Usuario no encontrado"`. Sin cabecera: `"Not authenticated"` (librería).
   - **404** `"Usuario no encontrado"` (`profile_service.py:72-76`). Solo si `ProfileRepository.get_by_id` devuelve `None`. Inalcanzable en la práctica: `get_current_user` ya devuelve 401 si el usuario no existe (`security.py:113-121`). Ver H-10.
   - **422** (Pydantic): sin cuerpo, no aplica.
   - **500** `"Internal server error"` (S.4).

5. **Efectos secundarios:**
   - Lectura: `SELECT` de `users` por clave primaria (`db.get(User, user_id)`, `profile_repository.py:146`). Lo ejecuta además `get_current_user` (`security.py:113-114`), en la misma sesión.
   - Sin `commit`, sin escritura.
   - Llamadas externas: ninguna (el avatar DiceBear es solo una URL en la respuesta, no se llama).

---

## Route 2: PATCH /api/v1/users/me

**Código:** `apps/api/app/routers/profile.py:24-30`. Servicio `apps/api/app/services/profile_service.py:79-100`. Repositorio `apps/api/app/repositories/profile_repository.py:148-161`. Esquema `apps/api/app/schemas/profile.py:189-217`.

1. **Método y ruta:** `PATCH /api/v1/users/me`.
   **Auth:** JWT bearer, `get_current_user` (`profile.py:27`, S.2). No acepta device tokens.
   **Rate limit:** ninguno (S.8).

2. **Cuerpo** `UserProfileUpdate` (`apps/api/app/schemas/profile.py:189-217`). Sin `model_config`, así que las claves extra se ignoran (comportamiento por defecto de Pydantic v2; no se rechaza `email` ni otros campos). Ningún campo es obligatorio.
   - `username`: `str | None`, default `None` (`schemas/profile.py:190-196`).
     - `min_length=3`, `max_length=20` (`schemas/profile.py:192-193`).
     - `pattern=r"^[a-zA-Z0-9_]+$"` (`schemas/profile.py:194`). Acepta mayúsculas, dígitos y `_`. No acepta espacios ni guiones.
     - Validador `normalize_username` (`schemas/profile.py:203-208`): si no es `None`, devuelve `v.lower()` (`schemas/profile.py:208`). No hay `strip()`, pero el patrón ya impide espacios.
     - Unicidad: ver paso 3 de la lógica (`profile_service.py:87-93`) y el índice `ix_users_username_lower` (`user.py:78`).
   - `bio`: `str | None`, default `None` (`schemas/profile.py:197-201`).
     - `max_length=500` (`schemas/profile.py:199`). Se aplica al valor **sin recortar** (las restricciones de `Field` se evalúan antes del validador `after`).
     - Validador `strip_bio` (`schemas/profile.py:210-217`): `None` -> `None` (`:213-214`); si `v.strip()` queda vacío -> `None` (`:215-217`); si no, devuelve el valor recortado.
   - **Omitido vs null vs vacío:**
     - Omitido, `null`, `""` y solo espacios producen `None` en el esquema (`schemas/profile.py:190`, `:214`, `:216`).
     - En el servicio, `username is None` no provoca comprobación ni cambio (`profile_service.py:87-88`).
     - En el repositorio, `username is None` y `bio is None` no escriben nada (`profile_repository.py:155-158`).
     - Resultado: **ni omitir ni enviar `null` ni enviar `""` cambia el valor almacenado**. No hay forma de borrar `username` ni `bio` (ver H-1 y H-2).

3. **Lógica** (`profile_service.py:79-100`):
   1. Carga el usuario por id (`profile_repository.py:146`). Si no existe -> 404 (`profile_service.py:81-85`).
   2. Si `data.username` no es `None` y es distinto de `user.username` (`profile_service.py:88`): comprueba `username_exists(new_username)` (`profile_repository.py:148-152`). Si existe -> 409 (`profile_service.py:89-93`).
   3. Llama `update_profile(user, username=new_username, bio=data.bio)` (`profile_service.py:95-99`). Escribe solo campos no `None` (`profile_repository.py:155-158`) y hace `commit()` y `refresh()` (`:159-160`), siempre, incluso sin cambios.
   4. Devuelve `_to_response(updated_user)` (`profile_service.py:100`).

4. **Respuesta:** `200 OK`, `response_model=UserProfileResponse` (`profile.py:24`). Mismos campos que la Ruta 1, con el estado ya actualizado. `username` queda en minúsculas si se envió.

5. **Errores:**
   - **422** (Pydantic). Los mensajes llegan en el `detail` unidos con `"; "` (`main.py:79-82`). Textos:
     - `username` < 3 caracteres: plantilla `String should have at least {min_length} characters` (pydantic_core).
     - `username` > 20 caracteres: `String should have at most {max_length} characters`.
     - `username` con caracteres fuera del patrón: `String should match pattern '^[a-zA-Z0-9_]+$'`.
     - `bio` > 500 caracteres (contando el valor original, sin recortar): `String should have at most 500 characters`.
     - Tipo incorrecto (p. ej. número en `username`): mensaje de tipo de Pydantic (no verificado; UNCLEAR U-4).
     - Textos de plantilla de pydantic_core (no ejecutado). Ver U-4.
   - **401** del JWT (S.2).
   - **404** `"Usuario no encontrado"` (`profile_service.py:82-85`). Inalcanzable en la práctica, igual que la Ruta 1.
   - **409** `"Este nombre de usuario ya está en uso"` (`profile_service.py:90-93`). Se lanza si `ProfileRepository.username_exists` devuelve `True`. La consulta es `SELECT users.id FROM users WHERE users.username ILIKE :param` (`profile_repository.py:150`), con `scalar_one_or_none()` (`:152`). Ver H-3 y H-4 para los fallos de esta consulta.
   - **500** `"Internal server error"`: si el `commit` falla por `IntegrityError` de `ix_users_username_lower` en una carrera entre la comprobación y el `UPDATE` (`profile_repository.py:159`). No hay captura (S.4). Ver H-5.
   - **500**: `MultipleResultsFound` de SQLAlchemy en `scalar_one_or_none` (`profile_repository.py:152`) si la consulta `ILIKE` devuelve más de una fila. Ver H-4.

6. **Efectos secundarios:**
   - `SELECT` de `users` por id (`profile_repository.py:146`).
   - Si se pide cambiar `username` a un valor distinto del actual: `SELECT id FROM users WHERE username ILIKE <valor>` (`profile_repository.py:150`).
   - `UPDATE users SET username = :u, updated_at = now()` si `username` no es `None` (`profile_repository.py:155-156`). `updated_at` se actualiza por `onupdate=func.now()` (`models/base.py:19-23`).
   - `UPDATE users SET bio = :b, updated_at = now()` si `bio` no es `None` (`profile_repository.py:157-158`).
   - `commit()` y `refresh()` (`profile_repository.py:159-160`) siempre.
   - Sin llamadas externas.

---

## Route 3: POST /api/v1/users/me/avatar

**Código:** `apps/api/app/routers/profile.py:33-39`. Servicio `apps/api/app/services/profile_service.py:102-118`. Repositorio `apps/api/app/repositories/profile_repository.py:163-167`. Helpers `apps/api/app/core/uploads.py:20-113`. Esquema `apps/api/app/schemas/profile.py:220-221`.

1. **Método y ruta:** `POST /api/v1/users/me/avatar`.
   **Auth:** JWT bearer, `get_current_user` (`profile.py:36`, S.2). No acepta device tokens.
   **Rate limit:** ninguno (S.8).

2. **Cuerpo:** `multipart/form-data`. Un único campo de archivo `avatar`, obligatorio (`profile.py:35`: `avatar: UploadFile = File(...)`).
   - Sin campo `avatar` -> 422 (Pydantic, `"Field required"` en pydantic_core; U-4).
   - Sin `Content-Type` del archivo validado: el tipo que declare el cliente se ignora (S.11).
   - Tamaño máximo: **2 MiB = 2 097 152 bytes** (`uploads.py:17`), comparado con `>` (`uploads.py:62`).
   - Tipos aceptados por firma binaria: **JPEG, PNG, WebP** (S.11, `uploads.py:42-50`).
   - Sin campos extra en el formulario.

3. **Respuesta:** `200 OK`, `response_model=AvatarUploadResponse` (`profile.py:33`; `schemas/profile.py:220-221`):
   - `avatar_url`: `str` = `"/uploads/avatars/{user_id}.webp"` (ruta relativa). Se construye con `_avatar_url(updated_user)` (`profile_service.py:118`, `:53`) a partir de `avatar_filename` = `f"{user_id}.webp"`.
   - No devuelve el perfil completo (solo `avatar_url`).

4. **Lógica** (`profile_service.py:102-118`), en este orden exacto:
   1. Carga el usuario (`profile_repository.py:146`). Si no existe -> 404 (`profile_service.py:104-108`).
   2. **Borra el avatar anterior antes de validar la imagen**: si `user.avatar_filename` es truthy, llama `delete_avatar_file(user.avatar_filename)` (`profile_service.py:110-112`; `uploads.py:109-113`). Ver H-6.
   3. `save_avatar(file, user_id)` (`profile_service.py:114`; `uploads.py:84-106`):
      - `_ensure_avatar_dir()` crea `uploads/avatars` si no existe (`uploads.py:31-39`, `:86`).
      - `content = await file.read()` (`uploads.py:88`). Lee el archivo entero en memoria antes de comprobar el tamaño.
      - `_validate_image(content, MAX_AVATAR_SIZE)` (`uploads.py:89`, `:53-66`): primero formato, luego tamaño.
      - Procesado con Pillow (`uploads.py:92-99`):
        - `Image.open(BytesIO(content))` y `convert("RGB")` (`uploads.py:93-94`). Cualquier excepción -> 422 (`uploads.py:95-99`).
        - **No hay redimensionado, recorte ni cambio de dimensiones.** Las dimensiones de salida son las de entrada.
        - Se conserva solo el primer fotograma de imágenes animadas (`Image.open` y `convert` cargan el primer frame; comportamiento de Pillow, no ejecutado).
        - La transparencia se pierde al pasar a RGB: `convert("RGB")` descarta el canal alfa (comportamiento de Pillow, no ejecutado).
      - Nombre de fichero: `f"{user_id}.webp"` (`uploads.py:101`). Ruta: `AVATAR_DIR / filename` (`uploads.py:102`) = `uploads/avatars/{user_id}.webp`.
      - Escritura: `rgb_image.save(filepath, format="WEBP", quality=85, method=6)` (`uploads.py:104`).
        - Formato de salida: **WebP, calidad 85, método 6**, con pérdida (no `lossless`).
        - **EXIF, ICC y XMP no se escriben.** Pillow 11.2.1 `WebPImagePlugin.py:191-199, 286-287` solo toma `icc_profile`, `exif` y `xmp` de los argumentos de `save`, y aquí no se pasan. Ninguna metadata de la imagen de origen se copia.
      - Devuelve `"/uploads/avatars/{user_id}.webp"` (`uploads.py:106`).
   4. `filename = Path(avatar_path).name` -> `"{user_id}.webp"` (`profile_service.py:115`).
   5. `update_avatar(user, filename)` (`profile_service.py:117`; `profile_repository.py:163-167`): asigna `avatar_filename`, `commit()`, `refresh()`.
   6. Devuelve `AvatarUploadResponse(avatar_url=_avatar_url(updated_user))` (`profile_service.py:118`).

5. **Errores:**
   - **422** `"Formato de imagen no válido. Usa JPG, PNG o WebP."` (`uploads.py:57-60`, detalle en `:59`). Contenido cuyos primeros bytes no son JPEG, PNG ni WebP (RIFF....WEBP). Se evalúa antes del tamaño.
   - **422** `"La imagen no puede superar los 2MB."` (`uploads.py:62-66`, detalle en `:65`, que es f-string con `max_size // (1024*1024)` = `2`). Contenido de magic bytes válido con más de 2 097 152 bytes. Comprobado después de leer todo el archivo.
   - **422** `"No se pudo procesar la imagen. Asegúrate de que sea un archivo válido."` (`uploads.py:96-99`, detalle en `:98`). Magic bytes válidos pero `Image.open` o `convert("RGB")` fallan (cabecera corrupta, truncada, etc.). Cualquier `Exception` de Pillow se captura aquí, incluido `DecompressionBombError` (Pillow lanza esa excepción por encima de 2 × `MAX_IMAGE_PIXELS`, ver H-7).
   - **404** `"Usuario no encontrado"` (`profile_service.py:105-108`).
   - **500** `"Error de permisos al crear directorio de avatares. Contacta al administrador."` (`uploads.py:36-38`, detalle en `:38`). `PermissionError` al crear `uploads/avatars`.
   - **422** (Pydantic): falta el campo `avatar` (U-4).
   - **401** del JWT (S.2).
   - **500** `"Internal server error"`: errores de escritura en disco en `filepath.write`/`rgb_image.save` (`uploads.py:104`), que no están capturados; errores de BD en `commit` (`profile_repository.py:165`). Ver H-6 para el estado resultante.
   - **429** no aplica.

6. **Efectos secundarios:**
   - Lectura de `users` por id (`profile_repository.py:146`).
   - **Borrado de fichero** `uploads/avatars/<avatar_filename anterior>` si existía (`uploads.py:109-113`). Ocurre **antes** de validar la nueva imagen.
   - **Escritura de fichero** `uploads/avatars/{user_id}.webp` (`uploads.py:104`). Si ya existía un fichero con ese nombre (avatar previo del mismo usuario), se sobrescribe. Como el nombre es fijo por usuario, el borrado previo y la escritura afectan al mismo nombre cuando el avatar anterior ya era `{user_id}.webp`.
   - `UPDATE users SET avatar_filename = '{user_id}.webp', updated_at = now()` (`profile_repository.py:164`), `commit()` (`:165`), `refresh()` (`:166`).
   - Sin llamadas externas.
   - Directorio: `uploads/avatars` relativo al directorio de trabajo (`uploads.py:13`), con el montaje `/uploads` de S.9.

---

## Route 4: DELETE /api/v1/users/me/avatar

**Código:** `apps/api/app/routers/profile.py:42-47`. Servicio `apps/api/app/services/profile_service.py:120-132`. Repositorio `apps/api/app/repositories/profile_repository.py:169-173`. Helper `apps/api/app/core/uploads.py:109-113`.

1. **Método y ruta:** `DELETE /api/v1/users/me/avatar`.
   **Auth:** JWT bearer, `get_current_user` (`profile.py:44`, S.2). No acepta device tokens.
   **Rate limit:** ninguno (S.8).

2. **Cuerpo / parámetros:** ninguno.

3. **Respuesta:** `200 OK`, `response_model=UserProfileResponse` (`profile.py:42`). Perfil completo como en la Ruta 1. Tras el borrado, `avatar_url` es la URL DiceBear (`profile_service.py:53-54` con `avatar_filename` NULL).

4. **Lógica** (`profile_service.py:120-132`):
   1. Carga el usuario (`profile_repository.py:146`). Si no existe -> 404 (`profile_service.py:122-126`).
   2. Si `user.avatar_filename` es truthy (`profile_service.py:128`):
      - `delete_avatar_file(user.avatar_filename)` (`profile_service.py:129`; `uploads.py:109-113`): `if filepath.exists(): filepath.unlink()`. Si el fichero no existe no hay error.
      - `clear_avatar(user)` (`profile_service.py:130`; `profile_repository.py:169-173`): `avatar_filename = None`, `commit()`, `refresh()`.
   3. Si no tenía avatar, no hay escritura ni commit (`profile_service.py:128-130` no se ejecuta).
   4. Devuelve `_to_response(user)` (`profile_service.py:132`).

5. **Errores:**
   - **404** `"Usuario no encontrado"` (`profile_service.py:123-126`). Inalcanzable en la práctica (ver H-10).
   - **401** del JWT (S.2).
   - **500** `"Internal server error"`: si `unlink()` lanza `OSError` (por ejemplo, permisos de fichero), no se captura (`uploads.py:112-113`). El `clear_avatar` no se ejecuta y la BD conserva `avatar_filename`. Ver H-6.
   - **500** por `commit()` fallido (`profile_repository.py:171`).

6. **Efectos secundarios:**
   - Lectura de `users` por id.
   - **Borrado** de `uploads/avatars/<avatar_filename>` si existe (`uploads.py:111-113`).
   - `UPDATE users SET avatar_filename = NULL, updated_at = now()` (`profile_repository.py:170`), `commit()` (`:171`), `refresh()` (`:172`). Solo si había avatar.
   - Sin llamadas externas.

---

## Route 5: GET /api/v1/stats/overview

**Código:** `apps/api/app/routers/stats.py:14-35`. Servicio `apps/api/app/services/stats_service.py:18-230`. Esquema de respuesta `apps/api/app/schemas/stats.py:6-36`.

1. **Método y ruta:** `GET /api/v1/stats/overview`. Prefijo `/api/v1` (`apps/api/app/main.py:109`), ruta `/stats/overview` (`stats.py:14`).
   **Auth:** **JWT bearer o device token** mediante `get_current_user_flexible` (`stats.py:16`, S.3). Es la única ruta de este contrato que acepta device tokens (`dt_...`).
   **Rate limit:** ninguno (S.8).

2. **Cuerpo / parámetros:** ninguno.

3. **Respuesta:** `200 OK`, `response_model=UserStats` (`stats.py:14`; `apps/api/app/schemas/stats.py:6-36`). Todos los campos son obligatorios (`Field(...)`).

   | Campo | Tipo JSON | Restricción | Línea del esquema |
   |---|---|---|---|
   | `total_entries` | int | — | `schemas/stats.py:9` |
   | `by_type` | object `{str: int}` | — | `schemas/stats.py:10` |
   | `by_status` | object `{str: int}` | — | `schemas/stats.py:11-13` |
   | `avg_rating` | number | `ge=0`, `le=10` | `schemas/stats.py:14` |
   | `avg_rating_by_type` | object `{str: number}` | — | `schemas/stats.py:15` |
   | `completion_rate` | number | `ge=0`, `le=100` | `schemas/stats.py:16-18` |
   | `completion_rate_by_type` | object `{str: number}` | — | `schemas/stats.py:19-21` |
   | `top_genres` | array de pares `[str, int]` | — | `schemas/stats.py:22-24` |
   | `rating_distribution` | object `{"1".."10": int}` (claves int en Python, string en JSON) | `dict[int,int]` | `schemas/stats.py:25-27` |
   | `total_progress` | object `{str: number}` | — | `schemas/stats.py:28-30` |
   | `entries_by_month` | array de pares `[str "YYYY-MM", int]` | — | `schemas/stats.py:31-33` |
   | `current_streak_days` | int | — | `schemas/stats.py:34-36` |

   - La respuesta se construye como `UserStats(**stats)` (`stats.py:35`), así que Pydantic valida el dict del servicio antes de serializar.
   - Las tuplas de Python se serializan como arrays JSON (`[name, count]`).

4. **Errores:**
   - **401** del flujo JWT (S.2 vía `get_current_user`): `"Token expirado"`, `"Token inválido"`, `"Token inválido: falta el subject"`, `"Token inválido: subject no es un UUID válido"`, `"Usuario no encontrado"`.
   - **401** del flujo device token (S.3): `"Device token inválido o revocado"` (`security.py:169-174`), `"Device token expirado. Vuelve a emparejar el dispositivo desde GlyphLog."` (`security.py:176-183`), `"Este dispositivo no ha sido activado."` (`security.py:185-191`), `"Usuario no encontrado"` (`security.py:193-202`).
   - **401** `"Not authenticated"` (librería, sin cabecera Authorization).
   - **500** `"Internal server error"` (S.4) para errores de BD en las consultas de `StatsService`.
   - **422** no aplica (sin parámetros).

5. **Efectos secundarios:**
   - **JWT:** solo lecturas (`SELECT` de `users`, luego de `entries`, `progress_events`). Sin escritura.
   - **Device token:** `UPDATE device_tokens SET last_used_at = now(), expires_at = now + 90 días WHERE id = ...` (`device_token_repository.py:122-133`). **No hay `commit` en el camino de la petición** (S.5). Ver H-12.
   - Sin llamadas externas.

6. **Definición de cada métrica** (todas calculadas en Python sobre la lista completa de entradas del usuario, salvo las dos últimas que van a BD):

   **Carga base** (`stats_service.py:37-39`):
   ```python
   stmt = select(Entry).where(Entry.user_id == user_id)
   ```
   Sin filtro por `status`, `type` ni fecha. Se cargan todas las entradas en memoria (`list(result.scalars().all())`). Sin paginación.

   **Colección vacía** (`stats_service.py:41-42`): si `entries` está vacía, devuelve `_empty_stats()` (`stats_service.py:85-100`) sin hacer las consultas de fecha ni de racha. Valores:
   - `total_entries = 0`, `by_type` y `by_status` con todas las claves a 0 (`:89-90`).
   - `avg_rating = 0.0`, `avg_rating_by_type` con todas las claves a `0.0` (`:91-92`), `completion_rate = 0.0`, `completion_rate_by_type` con claves a `0.0` (`:93-94`).
   - `top_genres = []`, **`rating_distribution = {}`** (`:96`, no `{1..10: 0}`; ver H-9), `total_progress = {}` (`:97`), `entries_by_month = []` (`:98`), `current_streak_days = 0` (`:99`).

   **`total_entries`** (`stats_service.py:45`): `len(entries)`. Cuenta todas las entradas, sin filtrar por estado ni tipo.

   **`by_type`** (`stats_service.py:102-105`): `Counter(e.type.value for e in entries)`, devuelto para cada tipo de `EntryType` en orden de definición (`anime`, `manga`, `game`), con 0 si no hay entradas de ese tipo.

   **`by_status`** (`stats_service.py:107-110`): igual que `by_type` sobre `e.status.value`, con las claves en orden `watching`, `completed`, `on_hold`, `dropped`, `plan_to_watch`.

   **`avg_rating`** (`stats_service.py:112-115`):
   ```python
   ratings = [float(e.rating) for e in entries if e.rating is not None]
   return sum(ratings) / len(ratings) if ratings else 0.0
   ```
   Media aritmética de las entradas con `rating` no nulo. Entradas sin rating no cuentan en el denominador. **Sin redondeo**: valor float completo. Si no hay ratings, `0.0`.

   **`avg_rating_by_type`** (`stats_service.py:117-129`): la misma media por tipo, con `defaultdict(list)` por `e.type.value`. Para cada `EntryType` sin ratings, `0.0`. **Sin redondeo.**

   **`completion_rate`** (`stats_service.py:131-136`):
   ```python
   completed = sum(1 for e in entries if e.status == EntryStatus.completed)
   return (completed / len(entries)) * 100
   ```
   Porcentaje sobre **todas** las entradas (cualquier tipo y estado en el denominador, incluido `plan_to_watch`, `dropped`, etc.). **Sin redondeo**: por ejemplo 2/3 da `66.66666666666667`. La doc de ejemplo del esquema (`schemas/stats.py:52`) muestra un decimal, pero el código no redondea.

   **`completion_rate_by_type`** (`stats_service.py:138-154`): para cada tipo, `completed_del_tipo / total_del_tipo * 100`, o `0.0` si el tipo no tiene entradas. **Sin redondeo.**

   **`rating_distribution`** (`stats_service.py:156-162`):
   ```python
   ratings = [round(float(e.rating)) for e in entries if e.rating is not None]
   counter = Counter(ratings)
   return {i: counter.get(i, 0) for i in range(1, 11)}
   ```
   - Redondeo con `round()` de Python: **mitad hacia par** (banker's rounding). Ejemplos del código de prueba: `7.3 -> 7`, `8.8 -> 9`, `9.1 -> 9`, `5.5 -> 6` (`apps/api/tests/services/test_stats_service.py:195-234`). `6.5 -> 6` y `7.5 -> 8` por la misma regla (inferencia de la regla de Python, no probada en tests).
   - Solo cuenta valores redondeados entre 1 y 10 inclusive. Un rating que redondea fuera de ese rango (p. ej. `0`) no aparece en ningún bucket, pero sí cuenta en `avg_rating` (ver H-10 / H-11).
   - Las claves son siempre `1..10`, con 0 si no hay entradas.
   - Los ratings de entrada se validan con `ge=1.0, le=10.0` (`apps/api/app/schemas/entry.py:58, 121`). Un rating fuera de [1,10] solo puede existir si se escribió en BD sin pasar por la API.

   **`total_progress`** (`stats_service.py:164-173`):
   ```python
   progress_by_unit = defaultdict(Decimal)
   for entry in entries:
       if entry.current_progress is not None and entry.progress_unit is not None:
           progress_by_unit[entry.progress_unit.value] += entry.current_progress
   return {unit: float(total) for unit, total in progress_by_unit.items()}
   ```
   - Suma de `Entry.current_progress` (valor **actual** de cada entrada, no el historial de `progress_events`) agrupada por `progress_unit`. Solo entran entradas con ambos campos no nulos (`stats_service.py:169`).
   - Las claves son solo las unidades presentes (`episodes`, `chapters`, `volumes`, `minutes`, `percentage`, `hours`). Sin unidades presentes, `{}`.
   - Suma en `Decimal` y conversión a `float` sin redondeo adicional.

   **`entries_by_month`** (`stats_service.py:175-194`):
   ```python
   twelve_months_ago = datetime.now() - timedelta(days=365)
   stmt = (
       select(
           func.to_char(Entry.created_at, "YYYY-MM").label("month"),
           func.count(Entry.id).label("count"),
       )
       .where(Entry.user_id == user_id, Entry.created_at >= twelve_months_ago)
       .group_by("month")
       .order_by("month")
   )
   ```
   - Ventana: `created_at` de la entrada, **no** de los eventos de progreso.
   - Ventana de 365 días naturales (no 12 meses de calendario), contados desde `datetime.now()` (hora local naïve del proceso Python, `:178`).
   - Agrupa por mes en formato `YYYY-MM` según `to_char` evaluado en la zona horaria de la sesión de PostgreSQL (`:183`). Sin zona explícita en el código (ver U-1).
   - Orden ascendente por la cadena `month` (`:189`), que coincide con orden cronológico para `YYYY-MM`.
   - **Solo aparecen meses con al menos una entrada**: no hay relleno con ceros.
   - Salida: lista de `(month, count)` (`:194`).

   **`current_streak_days`** (`stats_service.py:196-230`):
   ```python
   stmt = (
       select(func.date(ProgressEvent.recorded_at).label("event_date"))
       .join(Entry)
       .where(Entry.user_id == user_id)
       .distinct()
       .order_by(func.date(ProgressEvent.recorded_at).desc())
       .limit(100)
   )
   ```
   - Fechas distintas de **cualquier** evento de progreso (`update` y `reset` cuentan igual; no hay filtro por `event_type`) de las entradas del usuario, en orden descendente, como máximo **100 fechas distintas** (`:210`).
   - `today = datetime.now().date()` (`:220`), fecha local naïve del proceso Python.
   - Cuenta días consecutivos **desde hoy hacia atrás**: `expected_date = today - timedelta(days=i)` (`:224`) y se detiene en el primer hueco (`:225-228`).
   - **Si no hay evento hoy, la racha es 0**, aunque haya eventos ayer (ver H-8).
   - Si hay más de 100 días consecutivos, el resultado se limita a 100 (ver H-8).
   - Sin eventos -> `0` (`:216-217`).

   **Ordenación de listas:**
   - `entries_by_month`: ascendente por mes (`:189`).
   - `top_genres`: siempre `[]` (`stats_service.py:61-62`, marcador "placeholder"). Ver H-9.
   - Resto de métricas por tipo/estado: orden de definición del enum (S.7).

   **Zona horaria**: ver U-1.

7. **Llamadas externas:** ninguna.

---

## Hallazgos

Comportamiento que parece un error o un riesgo. No son cambios de contrato, pero el port debe decidir si los replica o los corrige.

- **H-1 (bio no se puede borrar).** `UserProfileUpdate.strip_bio` convierte `""` y `"   "` en `None` (`apps/api/app/schemas/profile.py:213-217`). El repositorio solo escribe si `bio is not None` (`apps/api/app/repositories/profile_repository.py:157-158`). Resultado: `PATCH {"bio": ""}` y `{"bio": "   "}` no cambian la bio, aunque el comentario de `schemas/profile.py:216` dice "Permitir string vacío explícitamente para limpiar la bio". El test `apps/api/tests/services/test_profile_service.py:141-157` ("clear bio") mockea el repositorio, así que no detecta el fallo.
- **H-2 (username no se puede borrar y omitido = null).** Ni omitir ni `null` cambian `username` o `bio` (`profile_service.py:87-88`, `profile_repository.py:155-158`). No hay forma de volver `username` a NULL. Ver también el punto de `null` frente a omitido en Ruta 2.
- **H-3 (ILIKE con comodín `_`).** `username_exists` usa `User.username.ilike(username)` (`profile_repository.py:150`). En ILIKE, `_` es comodín de un carácter, y el patrón de `username` permite `_` (`schemas/profile.py:194`). Ejemplo: pedir `a_c` da 409 si existe `abc`. Riesgo de falso 409.
- **H-4 (MultipleResultsFound -> 500).** `scalar_one_or_none()` (`profile_repository.py:152`) lanza `MultipleResultsFound` si la consulta `ILIKE` de H-3 devuelve más de una fila (por ejemplo `___` con dos usuarios de 3 caracteres en `username`). El resultado es 500 `"Internal server error"` (`main.py:86-93`). Lectura de código; no reproducido.
- **H-5 (carrera de unicidad -> 500).** La comprobación de `username_exists` no es atómica con el `UPDATE`. Dos peticiones simultáneas pueden pasar la comprobación; la segunda falla en `commit()` con `IntegrityError` de `ix_users_username_lower` (`user.py:78`) y el usuario recibe 500 genérico, no 409.
- **H-6 (avatar: borrado antes de validar).** En `upload_avatar`, el archivo anterior se borra (`profile_service.py:110-112`) **antes** de `save_avatar` (`profile_service.py:114`), que es donde se valida formato y tamaño (`uploads.py:89`). Si la nueva imagen es inválida (422), el avatar anterior ya está borrado del disco mientras `users.avatar_filename` sigue apuntando a él. El `avatar_url` queda roto. Lo mismo ocurre si `unlink` falla en `delete_avatar` (`uploads.py:112-113`).
- **H-7 (avatar: lectura completa sin límite de streaming y sin límite de píxeles propio).**
  - `await file.read()` (`uploads.py:88`) carga todo el archivo en memoria antes de comprobar `MAX_AVATAR_SIZE` (`uploads.py:89`). No hay respuesta 413 ni límite de cuerpo en la capa de la app.
  - No hay límite de dimensiones propio. Pillow 11.2.1 avisa por encima de `MAX_IMAGE_PIXELS` (`PIL/Image.py:81`, 89 478 485 píxeles) y lanza error por encima del doble (`PIL/Image.py:3429-3441`). Una imagen de 2 MB con muchos píxeles puede consumir mucha memoria al decodificar y dará 422 solo si supera el doble.
- **H-8 (racha de estadísticas).** `current_streak_days` exige que haya evento **hoy** (`stats_service.py:224`). Un usuario que registró ayer y no hoy ve racha 0. Además, la consulta está limitada a 100 fechas (`:210`), así que la racha se trunca en 100.
- **H-9 (forma de la respuesta vacía vs no vacía).** Con datos, `rating_distribution` siempre tiene claves `1..10` (`stats_service.py:162`). Sin entradas devuelve `{}` (`:96`). El cliente debe tratar ambos casos. `top_genres` siempre es `[]` (`:61-62`), aunque el esquema lo describe como "Top 10 géneros" (`schemas/stats.py:22-23`).
- **H-10 (404 inalcanzable en perfil).** Las cuatro rutas de perfil devuelven 404 `"Usuario no encontrado"` si el usuario no existe, pero `get_current_user` ya devuelve 401 en ese caso (`security.py:113-121`). Es código muerto, no un fallo funcional.
- **H-11 (redondeo y ratings fuera de rango).**
  - `round()` de Python usa redondeo mitad hacia par (`stats_service.py:159`): `5.5 -> 6`, `6.5 -> 6`, `7.5 -> 8`, `8.5 -> 8`. Un usuario que espera redondeo "clásico" verá resultados distintos.
  - Un rating cuyo redondeo cae fuera de 1..10 desaparece de `rating_distribution` pero entra en `avg_rating` (`:112-115`). Fuera de alcance para la API (`schemas/entry.py:58` valida 1..10), pero sí si hay datos fuera de la API.
- **H-12 (renovación de device token no se persiste en estadísticas).** `update_last_used` ejecuta el `UPDATE` sin `commit` (`apps/api/app/repositories/device_token_repository.py:122-133`) y `get_db` no hace commit (`apps/api/app/core/database.py:39-46`). Al cerrar la sesión, el `UPDATE` se revierte. Así, `last_used_at` y la renovación de 90 días de un device token no se guardan cuando se usa en `/stats/overview` (ni en otras rutas que usan la misma dependencia, fuera de alcance). El comentario de `device_token_repository.py:133` dice "se ejecuta tras la respuesta", que no coincide con el código. Lectura de código; no verificado en BD.
- **H-13 (zona horaria mezclada).** `datetime.now()` (naïve, zona local del proceso Python: `stats_service.py:178, 220`) se compara con `created_at` y `recorded_at` (timestamptz) y se usa para agrupar con `to_char` y `date()` en la zona de la sesión PostgreSQL (`:183, :205`). Si el proceso Python y PostgreSQL no comparten zona horaria, los meses, la ventana de 365 días y la racha pueden desplazarse. Ver U-1.
- **H-14 (ventana de 365 días, no 12 meses).** `entries_by_month` usa `timedelta(days=365)` (`stats_service.py:178`), así que el primer mes puede ser parcial y no hay relleno de meses vacíos (`:181-189`).
- **H-15 (carga completa en memoria).** `get_user_stats` carga todas las entradas del usuario (`stats_service.py:37-39`) y calcula en Python. El docstring de `stats.py:31` promete "<100ms con hasta 1000 entradas" sin medición en el código.
- **H-16 (`total_progress` no es historial).** El nombre "Progreso acumulado" (`schemas/stats.py:28-30`, `stats.py:27`) sugiere suma de progreso registrado, pero el código suma `Entry.current_progress` (`stats_service.py:170`), es decir, el valor actual de cada entrada. Los `progress_events` no intervienen.
- **H-17 (estadísticas en lectura con device token).** `get_current_user_flexible` en `/stats/overview` es el único lugar de este contrato donde un GET escribe en BD (`security.py:204-206`), aunque el commit no ocurra (H-12).

---

## UNCLEAR / NOT FOUND (resumen)

- **U-1 UNCLEAR zona horaria.** `datetime.now()` (naïve, zona local del proceso) en `stats_service.py:178, 220`; `to_char` y `date()` en la zona de sesión de PostgreSQL (`stats_service.py:183, 205`); no hay `SET TIME ZONE` ni `timezone` en `apps/api/app/core/database.py`. Además, la comparación `Entry.created_at >= <datetime naïve>` (`stats_service.py:186`) con asyncpg 0.31.0 depende de cómo asyncpg codifica un `datetime` naïve para `timestamptz`. No verificado; requiere la configuración real del servidor PostgreSQL.
- **U-2 UNCLEAR orden exacto de validación** en `PATCH /me` cuando el token es válido y el cuerpo tiene varios errores: Pydantic acumula los errores de cada campo; el formato exacto no se ejecutó.
- **U-3 NOT FOUND tests de JPEG/WebP, tamaño máximo y errores de Pillow en avatar.** No hay ningún test de subida de JPEG ni WebP, de tamaño máximo de 2 MB, ni del 422 de Pillow (`uploads.py:96-99`) en `apps/api/tests/routers/test_profile.py` ni en `apps/api/tests/services/test_profile_service.py`. El test de éxito (`test_profile.py:190-218`) ejecuta `save_avatar` real con PNG 1x1 y mockea el repositorio. El caso de formato (`test_profile.py:220-240`) solo comprueba 422. Los tests de servicio de avatar (`test_profile_service.py:163-209`) mockean `save_avatar` y `delete_avatar_file`.
- **U-4 UNCLEAR textos de Pydantic.** Los `msg` de 422 para `username`, `bio` y campo `avatar` se toman de las plantillas de `pydantic_core` (`_pydantic_core.cp311-win_amd64.pyd`). El texto final no se ejecutó; en especial, la plantilla `Field required` y los mensajes de tipo.
- **U-5 UNCLEAR MultipleResultsFound.** Que `scalar_one_or_none` falle en `profile_repository.py:152` depende de que la consulta ILIKE encuentre más de una fila (H-4). Sin ejecutar contra BD.
- **U-6 UNCLEAR Pillow WebP y transparencia.** `convert("RGB")` sin composición sobre fondo (`uploads.py:94`) y el manejo del primer fotograma en GIF/WebP animado son comportamiento de Pillow 11.2.1, no ejecutado.
- **U-7 UNCLEAR orden de dependencias FastAPI.** La conclusión de S.4 (401 antes que 422 sin token) se basa en `fastapi/dependencies/utils.py:628-712`; no ejecutada.
- **NOT FOUND límite de tamaño en la capa HTTP** (`MAX_AVATAR_SIZE` solo se valida después de `file.read()`, `uploads.py:88-89`). No hay configuración de tamaño máximo de cuerpo en `apps/api/app/main.py` ni en `apps/api/app/core/config.py`.
- **NOT FOUND ratelimit en perfil/estadísticas.** Ninguno en `routers/profile.py` ni `routers/stats.py`.
