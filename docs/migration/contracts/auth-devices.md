# Contrato de comportamiento Python: auth y devices

Fuente: código Python de GlyphLog y sus dependencias instaladas en `apps/api/.venv/Lib/site-packages`. Las citas `ruta:línea` son relativas a la raíz del repositorio. El [arnés de cuenta](../../../scripts/migration/account_parity.py) contrasta los casos cubiertos con ambos servidores y bases gemelas de Alembic.

Rutas documentadas: 7 (3 de auth, 4 de devices).

Convención: "422 (Pydantic)" significa que el cuerpo o los parámetros fallan la validación de FastAPI/Pydantic. El handler global de `apps/api/app/main.py:73-83` devuelve `{"detail": "<msg1>; <msg2>"}` con el campo `msg` de cada error de Pydantic. El arnés verifica el prefijo `Value error, ` de los validadores y el orden de los mensajes.

---

## Shared

### S.1 Configuración (`apps/api/app/core/config.py`)

Pydantic-settings lee variables de entorno sin distinguir mayúsculas (`case_sensitive=False`) y lee `.env` del directorio de trabajo (`config.py:75-78`). Pydantic-settings activa `validate_default=True` (`apps/api/.venv/Lib/site-packages/pydantic_settings/main.py:566`), así que los valores por defecto `""` también se validan.

| Campo | Default | Variable de entorno | Referencia | Uso en auth/devices |
|---|---|---|---|---|
| `database_url` | `""` (debe ser no vacío) | `DATABASE_URL` | `config.py:9`, validador `config.py:80-86` | Conexión |
| `secret_key` | `""` (debe tener >= 32 caracteres) | `SECRET_KEY` | `config.py:12`, validador `config.py:88-98` | Firma JWT HS256 |
| `algorithm` | `"HS256"` | `ALGORITHM` | `config.py:13` | Algoritmo JWT |
| `access_token_expire_minutes` | `60` | `ACCESS_TOKEN_EXPIRE_MINUTES` | `config.py:14` | `exp` del JWT |
| `rate_limit_login` | `"5/minute"` | `RATE_LIMIT_LOGIN` | `config.py:18` | `/login` y `/google` |
| `rate_limit_register` | `"3/minute"` | `RATE_LIMIT_REGISTER` | `config.py:19` | `/register` |
| `google_client_id` | `""` | `GOOGLE_CLIENT_ID` | `config.py:30` | `audience` de la verificación Google; vacío = 503 |
| `debug` | `False` | `DEBUG` | `config.py:22` | Traceback en 500; docs OpenAPI |

Constantes fijas (no configurables):
- `DEVICE_TOKEN_TTL = timedelta(days=90)`: `apps/api/app/services/device_token_service.py:21`
- `_PAIRING_CODE_TTL = timedelta(minutes=5)`: `device_token_service.py:17`
- `_MAX_ACTIVE_DEVICES = 5`: `device_token_service.py:24`
- `DEVICE_TOKEN_PREFIX = "dt_"`: `device_token_service.py:28`
- `_CLOCK_SKEW_SECONDS = 10`: `apps/api/app/core/google_auth.py:25`
- `_BCRYPT_MAX_BYTES = 72`: `apps/api/app/core/security.py:20`

Tests: `apps/api/tests/conftest.py:5-16` define variables de entorno de prueba (`SECRET_KEY`, `RATE_LIMIT_LOGIN=2/minute`, `RATE_LIMIT_REGISTER=2/minute`). Los tests no fijan los valores de producción de los límites. `conftest.py:107-109` resetea el limiter entre tests.

### S.2 Contraseñas (bcrypt)

- Librería: `bcrypt==5.0.0` (`apps/api/requirements.txt:15`).
- Hash: `bcrypt.hashpw(password_bytes, bcrypt.gensalt())` con `password_bytes = password.encode("utf-8")[:72]` (`apps/api/app/core/security.py:30-31`). `gensalt()` sin argumentos: coste 12 y prefijo `2b` (`apps/api/.venv/Lib/site-packages/bcrypt/__init__.pyi`, firma `gensalt(rounds: int = 12, prefix: bytes = b"2b")`). El hash resultante empieza por `$2b$12$`.
- Verificación: `bcrypt.checkpw(plain.encode("utf-8")[:72], hashed.encode("utf-8"))` (`security.py:40-41`). Mismo truncado de 72 bytes que en el hash.
- Truncado: se corta sobre bytes UTF-8, así que puede partir un carácter multibyte. Se hace en el código con `[:72]`, no hay validación previa.
- Hash dummy para prevenir enumeración por tiempo: `_DUMMY_HASH` (`apps/api/app/services/auth_service.py:15`), coste 12.
- Hash bcrypt se ejecuta en hilo aparte: `asyncio.to_thread(hash_password, ...)` y `asyncio.to_thread(verify_password, ...)` (`auth_service.py:51, 93, 96`).
- Longitud de contraseña: validada en `UserCreate` (`apps/api/app/schemas/user.py:17-26`), no en `LoginRequest`.

### S.3 JWT de usuario (`apps/api/app/core/security.py`)

- Librería: PyJWT `2.13.0` (`requirements.txt:14`). El comentario de `security.py:45-48` indica que se usa en lugar de python-jose.
- Creación (`security.py:44-55`): `create_access_token(subject)`.
  - Claims: `sub = str(subject)` (UUID del usuario en texto), `exp = now_utc + access_token_expire_minutes` (60 min por defecto), `iat = now_utc`.
  - No hay claim `type`, `iss`, `aud` ni `jti`.
  - Firma: `jwt.encode(payload, settings.secret_key, algorithm=settings.algorithm)` (HS256).
- Decodificación (`security.py:58-80`): `jwt.decode(token, secret_key, algorithms=[algorithm])`. No se pasan `options`, `audience` ni `issuer`.
  - PyJWT aplica sus validaciones por defecto. `require` está vacío por defecto (`apps/api/.venv/Lib/site-packages/jwt/api_jwt.py:62`), así que la ausencia de `exp` no se rechaza aquí.
  - `jwt.ExpiredSignatureError` -> 401 `"Token expirado"` (`security.py:69-74`).
  - `jwt.InvalidTokenError` -> 401 `"Token inválido"` (`security.py:75-80`).
  - Ambos con `headers={"WWW-Authenticate": "Bearer"}`, pero ver S.6: el handler global no reenvía esos headers.
- `get_current_user` (`security.py:83-123`), dependencia para JWT:
  - Lee el token con `OAuth2PasswordBearer(tokenUrl="/api/v1/auth/login")` (`security.py:16`).
  - `sub` ausente o vacío -> 401 `"Token inválido: falta el subject"` (`security.py:97-102`).
  - `sub` no es UUID -> 401 `"Token inválido: subject no es un UUID válido"` (`security.py:104-111`).
  - Usuario no existe (`db.get(User, uuid)`) -> 401 `"Usuario no encontrado"` (`security.py:113-121`).
  - Si el header falta o el esquema no es `Bearer`, FastAPI responde 401 `"Not authenticated"` (`apps/api/.venv/Lib/site-packages/fastapi/security/oauth2.py:419-420, 539`). Es comportamiento de la librería, no del repo.

### S.4 Device tokens (`apps/api/app/services/device_token_service.py`, `apps/api/app/core/security.py`)

- Código de emparejamiento (`device_token_service.py:36-39`): `secrets.token_hex(3).upper()`.
  - Longitud 6, caracteres `0-9A-F` (solo hexadecimal, no alfanumérico completo). Los docstrings dicen "alfanumérico" (`apps/api/app/routers/devices.py:26`, `device_token_service.py:37`); el código solo genera hex.
  - Espacio efectivo: 16^6 = 16.777.216 valores.
  - Expira 5 minutos después de crearse (`device_token_service.py:17, 83`).
- Device token (`device_token_service.py:42-45`): `"dt_" + secrets.token_hex(32)`. Total 67 caracteres (prefijo de 3 + 64 hex, 256 bits).
- Hash almacenado (`device_token_service.py:31-33`): `hashlib.sha256(token.encode("utf-8")).hexdigest()` (64 caracteres hex). Sin salt. Columna `token_hash String(64) unique` (`apps/api/app/models/device_token.py:40`).
- El token en texto plano solo se devuelve en `POST /devices/activate` y no se persiste.
- Expiración: `expires_at = now + 90 días` al activar, y en cada uso autenticado se renueva a `now + 90 días` (`security.py:204-206`, `repositories/device_token_repository.py:122-133`).
- `get_current_user_flexible` (`security.py:143-208`): acepta JWT o device token (ver S.5). Lo usan `entries.py`, `external_search.py` y `stats.py`. **Los routers de devices NO lo usan**; ver S.5.

### S.5 Dependencias y routers

- `get_current_user` (JWT): usado por `devices.py:21, 51, 64`.
- `get_current_user_flexible` (JWT o device token): usado por `apps/api/app/routers/entries.py:77,101,143,191`, `external_search.py:18,35`, `stats.py:16` (búsqueda con grep en `apps/api/app`). **No aparece en `routers/devices.py` ni `routers/auth.py`.**
- Flujo device token dentro de `get_current_user_flexible` (`security.py:154-208`): si el token no empieza por `dt_`, delega en `get_current_user`. Si empieza por `dt_`:
  1. Hash SHA-256 y búsqueda `find_by_token_hash` (`security.py:165-167`, `device_token_repository.py:50-60`: filtra `is_revoked = false`). Sin fila -> 401 `"Device token inválido o revocado"` (`security.py:169-174`).
  2. `expires_at < now` -> 401 `"Device token expirado. Vuelve a emparejar el dispositivo desde GlyphLog."` (`security.py:176-183`).
  3. `pairing_code is not None` (pendiente de activar) -> 401 `"Este dispositivo no ha sido activado."` (`security.py:185-191`).
  4. Usuario no encontrado -> 401 `"Usuario no encontrado"` (`security.py:193-202`).
  5. Actualiza `last_used_at = now` y `expires_at = now + 90 días` con UPDATE sin flush (`security.py:204-206`, `device_token_repository.py:122-133`).
  6. Devuelve `AuthenticatedUser(source="browser_extension")` (`security.py:208`).
- Un JWT nunca empieza por `dt_`, porque la cabecera de un JWT es `eyJ...` (cadena base64 de `{"alg"...}`). Es una inferencia de la estructura del JWT, no del código del repo.

### S.6 Manejo de errores globales (`apps/api/app/main.py`)

- `HTTPException` (incluidas las de auth/devices) -> `JSONResponse(status_code=exc.status_code, content={"detail": exc.detail})` (`main.py:51-57`). **No se reenvían `exc.headers`**, así que `WWW-Authenticate` no llega al cliente aunque el código lo define (`security.py:72-79` y demás).
- `RequestValidationError` -> 422, `{"detail": "<msg>; <msg>"}` (`main.py:73-83`). Solo se usa `err["msg"]`, sin `loc`.
- Otro `Exception` -> 500, `{"detail": "Internal server error"}`, o traceback si `DEBUG=true` (`main.py:86-93`).
- Límite excedido -> 429 (ver S.7).
- Prefijos de router: `/api/v1/auth` (`main.py:102`), `/api/v1/devices` (`main.py:106`).

### S.7 Rate limiting (`apps/api/app/core/rate_limiter.py`, `apps/api/app/main.py`)

- `limiter = Limiter(key_func=get_remote_address)` (`rate_limiter.py:6`). Librería `slowapi==0.1.10` (`requirements.txt:17`).
- Clave: `get_remote_address(request)` devuelve `request.client.host` o `"127.0.0.1"` si no hay cliente (`apps/api/.venv/Lib/site-packages/slowapi/util.py:20-27`). El limitador toma la dirección del servidor ASGI y no interpreta cabeceras de proxy. El arnés inicia Uvicorn con `--no-proxy-headers` para contrastar la IP TCP con `ConnectInfo` de Axum.
- Almacenamiento: en memoria por proceso (`rate_limiter.py:4`, comentario; no se pasa `storage_uri`, `rate_limiter.py:6`). Se pierde al reiniciar y no se comparte entre instancias.
- `headers_enabled` por defecto `False` (`apps/api/.venv/Lib/site-packages/slowapi/extension.py:136`): no se envían cabeceras `X-RateLimit-*`.
- Orden de comprobación: en el wrapper async, slowapi comprueba el límite antes de llamar a la función del endpoint (`apps/api/.venv/Lib/site-packages/slowapi/extension.py:735-740`). FastAPI valida cuerpo y parámetros antes de llamar a ese wrapper. El arnés confirma que 422 no consume cuota y que sigue devolviéndose con la cuota agotada.
- Una petición que llega a la lógica (incluidas respuestas 401/409) sí consume cuota.
- Handler 429 (`main.py:60-70`):
  - `retry_after = exc.limit.limit.get_expiry()`: duración del periodo en segundos, no el tiempo restante (`apps/api/.venv/Lib/site-packages/limits/limits.py:99-102`). Con `5/minute` o `3/minute` devuelve siempre `60`.
  - Cuerpo: `{"detail": "Demasiadas peticiones. Intenta de nuevo en 60 segundos."}` (`main.py:68`, con `{retry_after}`).
  - Cabecera: `Retry-After: 60` (`main.py:69`).
- Decoradores presentes en `apps/api/app/routers/auth.py` (`:14`, `:24`, `:34`). `devices.py` no tiene ningún decorador de rate limit (NOT FOUND: ninguna coincidencia de `limiter.limit` en `routers/devices.py`).
- `tests/routers/test_rate_limit.py:91` dice "segundos restantes" y el test (`:111`) solo afirma `retry_after > 0`. El código devuelve el periodo completo; el comentario y el código no coinciden.

### S.8 Sesiones y transacciones (`apps/api/app/core/database.py`)

- `AsyncSessionLocal` con `expire_on_commit=False` (`database.py:19-23`) y `pool_pre_ping=True` (`database.py:13-17`).
- `get_db` (`database.py:39-45`): una sesión por petición. **No hace commit.** Si el endpoint lanza excepción, hace `rollback()` y la re-lanza. Si no lanza, la sesión se cierra sin commit, lo que equivale a rollback.
- Los commits son explícitos en el código de servicio/repositorio:
  - `UserRepository.create` (`user_repository.py:38`) y `create_oauth_user` (`user_repository.py:53`): commit dentro del repositorio.
  - `DeviceTokenService.generate_pairing_code` (`device_token_service.py:86`), `activate_device` (`:130`), `revoke_device` (`:156`): commit en el servicio.
- Consecuencia: un cambio que solo hace `flush` y después devuelve un error HTTP no se persiste. Ver `POST /devices/activate`, rama 410.

### S.9 Modelos

**`users`** (`apps/api/app/models/user.py`, tabla en `:31`):

| Columna | Tipo | Nulable | Default / notas | Línea |
|---|---|---|---|---|
| `id` | UUID (PK) | no | `uuid.uuid4` | `:33` |
| `email` | String(255) | no | unique, index | `:34` |
| `hashed_password` | String(255) | sí | NULL para OAuth | `:38` |
| `provider` | String(20) | no | server_default y default `"local"` | `:43-45` |
| `provider_id` | String(255) | sí | `sub` de Google | `:49` |
| `username` | String(20) | sí | | `:54` |
| `avatar_filename` | String(255) | sí | | `:57` |
| `bio` | String(500) | sí | | `:59` |
| `created_at` | timestamptz | no | server_default now() | `models/base.py:14-18` |
| `updated_at` | timestamptz | no | server_default now(), onupdate now() | `models/base.py:19-22` |

- Índice parcial único `ix_users_provider_provider_id` sobre (`provider`, `provider_id`) WHERE `provider_id IS NOT NULL` (`user.py:21-27`).
- Índice único `ix_users_username_lower` (`user.py:78`).
- Relación `device_tokens` con `cascade="all, delete-orphan"` (`user.py:68-71`).

**`device_tokens`** (`apps/api/app/models/device_token.py`, tabla en `:30`):

| Columna | Tipo | Nulable | Notas | Línea |
|---|---|---|---|---|
| `id` | UUID (PK) | no | `uuid.uuid4` | `:32` |
| `user_id` | UUID FK `users.id` | no | `ON DELETE CASCADE` | `:33-36` |
| `device_name` | String(50) | no | | `:38` |
| `token_hash` | String(64) | no | unique; SHA-256 hex | `:40` |
| `last_used_at` | timestamptz | sí | | `:42-44` |
| `expires_at` | timestamptz | no | | `:47-49` |
| `is_revoked` | Boolean | no | default False | `:51` |
| `pairing_code` | String(10) | sí | | `:54` |
| `pairing_expires_at` | timestamptz | sí | | `:56-58` |
| `created_at`, `updated_at` | timestamptz | no | mixin | `models/base.py` |

- Índice `ix_device_tokens_user_id` (`device_token.py:63`).
- Índice único parcial `ix_device_tokens_pairing_code` sobre `pairing_code` WHERE `pairing_code IS NOT NULL` (`device_token.py:66-71`).
- Importante: las filas revocadas conservan `pairing_code` (la revocación solo pone `is_revoked = true`), así que siguen ocupando ese índice único. Ver `POST /devices/pair`.
- Migraciones: `apps/api/alembic/versions/2026_07_18_1745_aff87fa854fe_add_device_tokens_table.py:23-40` crea la tabla, `UniqueConstraint('token_hash')` (`:37`), `ix_device_tokens_pairing_code` (`:39`) e `ix_device_tokens_user_id` (`:40`).

### S.10 Esquemas (Pydantic)

- `UserCreate` (`apps/api/app/schemas/user.py:8-26`): `email: str`, `password: str`, ambos obligatorios, sin default.
- `UserResponse` (`user.py:29-34`): `id: UUID`, `email: str`. `from_attributes=True`. No incluye `hashed_password` (`:32`).
- `LoginRequest` (`apps/api/app/schemas/auth.py:7-14`): `email: str`, `password: str`.
- `TokenResponse` (`auth.py:17-19`): `access_token: str`, `token_type: str = "bearer"`.
- `RegisterResponse` (`auth.py:22-25`): `user: UserResponse`, `access_token: str`, `token_type: str = "bearer"`.
- `GoogleLoginRequest` (`auth.py:28-32`): `id_token: str`.
- `PairingCodeResponse` (`apps/api/app/schemas/device_token.py:7-11`): `pairing_code: str`, `expires_in: int`.
- `ActivateDeviceRequest` (`device_token.py:14-18`): `pairing_code: str` (min 6, max 10), `device_name: str` (min 1, max 50).
- `ActivateDeviceResponse` (`device_token.py:21-26`): `device_token: str`, `device_id: UUID`, `device_name: str`.
- `DeviceResponse` (`device_token.py:29-39`): `id: UUID`, `device_name: str`, `last_used_at: datetime | None`, `is_revoked: bool`, `expires_at: datetime`, `created_at: datetime`. `from_attributes=True`.
- `DeviceListResponse` (`device_token.py:42-45`): `devices: list[DeviceResponse]`.

### S.11 Validación de email (`apps/api/app/core/validators.py`)

`normalize_email(email)` (`validators.py:4-12`):
1. `email.strip().lower()` (`:9`).
2. `email_validator.validate_email(email, check_deliverability=False).normalized` (`:11`). Librería `email-validator==2.2.0` (`requirements.txt:12`). No se comprueba que el dominio exista.
3. `EmailNotValidError` -> `ValueError("El formato del email no es válido")` (`:12-13`).

Usado en `UserCreate` (`user.py:12-15`), `LoginRequest` (`auth.py:11-14`) y `_normalize_email` de `auth_service.py:22-36` (para el email de Google). `email_validator/syntax.py` comprueba 64 caracteres de parte local y 254 bytes para la dirección original, la normalizada y la forma con dominio IDNA ASCII. El resultado usa NFC en la parte local y el dominio Unicode. La columna `users.email` es `String(255)` (`user.py:34`).

### S.12 Tests relevantes

- Routers de auth: `apps/api/tests/routers/test_auth_register.py`, `test_auth_google.py`, `test_rate_limit.py`. Servicio mockeado (`AsyncMock(spec=UserRepository)`).
- Servicios de auth: `apps/api/tests/services/test_auth_service_login.py`, `test_auth_service_register.py`, `test_auth_service_google.py`.
- Routers de devices: `apps/api/tests/routers/test_devices.py`. Mockea el servicio (`AsyncMock`).
- No hay tests de `DeviceTokenService` ni de `DeviceTokenRepository` (`apps/api/tests`: ninguna coincidencia para `device_token_service`, `DeviceTokenService` salvo el test de routers). NOT FOUND.
- El docstring de `test_devices.py:1-10` promete autenticación flexible y límite de 5 dispositivos, pero el archivo solo contiene 4 tests (`:30, 56, 92, 126`) de los endpoints. NOT FOUND para esos casos.

---

## Route 1: POST /api/v1/auth/register

**Código:** `apps/api/app/routers/auth.py:13-20` (decorador `:13`, rate limit `:14`, función `:15-20`). Servicio `apps/api/app/services/auth_service.py:43-73`.

1. **Método y ruta:** `POST /api/v1/auth/register`.
2. **Auth:** ninguna.
   **Rate limit:** `settings.rate_limit_register` = `"3/minute"` (`auth.py:14`; `config.py:19`). Clave: IP de la petición (`rate_limiter.py:6`, S.7).
3. **Cuerpo** `UserCreate` (`schemas/user.py:8-26`). Ningún campo tiene default.
   - `email`: `str`, obligatorio. Validador `normalize_email` (S.11): `strip()`, `lower()`, validación con email-validator sin comprobar entregabilidad, se guarda `.normalized`. Error: "El formato del email no es válido".
   - `password`: `str`, obligatorio. Validador `password_length` (`user.py:17-26`), en este orden:
     1. Si `v.strip()` está vacío -> "La contraseña no puede contener solo espacios" (`:20-21`).
     2. Si `len(v) < 8` -> "La contraseña debe tener al menos 8 caracteres" (`:22-23`).
     3. Si `len(v) > 128` -> "La contraseña no puede superar los 128 caracteres" (`:24-25`).
     - `len` cuenta caracteres Unicode, no bytes. No se hace `strip()` del valor guardado.
   - No hay query params ni cabeceras.
4. **Respuesta:** `201 Created`, `RegisterResponse` (`auth.py:13`, `auth.py:22-25`):
   - `user`: `UserResponse` = `{ id: UUID, email: str }`. El `email` es el normalizado.
   - `access_token`: `str` (JWT, S.3).
   - `token_type`: `"bearer"`.
   - No incluye contraseña ni `hashed_password` (`test_auth_register.py:93-96` lo verifica).
5. **Errores:**
   - **422** (Pydantic): cuando falta `email` o `password`, o cuando falla un validador. Mensajes en el `detail` separados por `"; "` (`main.py:73-83`). Campos validados: `email` (formato), `password` (espacios, mínimo 8, máximo 128).
   - **409** `"Ya existe una cuenta con este email"`: el `SELECT` previo encuentra el email (`auth_service.py:44-49`), o hay `IntegrityError` cuyo texto contiene `users_email_key` (`auth_service.py:57-61`). Ver UNCLEAR sobre el nombre de la constraint.
   - **409** `"Error de integridad en los datos"`: `IntegrityError` sin `users_email_key` (`auth_service.py:62-65`).
   - **429**: límite excedido (S.7). `detail = "Demasiadas peticiones. Intenta de nuevo en 60 segundos."`, cabecera `Retry-After: 60`.
   - **500** `"Internal server error"` para cualquier otro fallo (S.6).
6. **Efectos secundarios:**
   - `SELECT` en `users` por `email` (`user_repository.py:17-20`). Si existe, 409 sin escribir.
   - Hash bcrypt (S.2) en hilo aparte (`auth_service.py:51`).
   - `INSERT` en `users`: `email` (normalizado), `hashed_password` (bcrypt). `provider = "local"` por default de modelo (`models/user.py:43-45`). `provider_id` NULL. `created_at` y `updated_at` por `server_default now()` (`models/base.py`).
   - `commit()` y `refresh()` dentro de `UserRepository.create` (`user_repository.py:30-40`).
   - Token: JWT de usuario (S.3): `sub` = UUID del usuario, `exp` = 60 min, `iat`. No se guarda nada del token.
7. **Llamadas externas:** ninguna.

---

## Route 2: POST /api/v1/auth/login

**Código:** `apps/api/app/routers/auth.py:23-30`. Servicio `auth_service.py:75-103`.

1. **Método y ruta:** `POST /api/v1/auth/login`.
2. **Auth:** ninguna.
   **Rate limit:** `settings.rate_limit_login` = `"5/minute"` (`auth.py:24`; `config.py:18`). Clave: IP.
3. **Cuerpo** `LoginRequest` (`schemas/auth.py:7-14`):
   - `email`: `str`, obligatorio. Mismo validador `normalize_email` que en register (`auth.py:11-14`). Si el formato es inválido, la respuesta es **422**, no 401.
   - `password`: `str`, obligatorio. **No tiene validador**: acepta cadena vacía, espacios y cualquier longitud. No se hace `strip()`.
4. **Respuesta:** `200 OK`, `TokenResponse` (`auth.py:17-19`): `access_token: str` (JWT), `token_type: str = "bearer"`. No incluye datos de usuario.
5. **Errores:**
   - **422** (Pydantic): falta `email` o `password`, o el email no tiene formato válido (`auth.py:11-14`).
   - **401** `"Email o contraseña incorrectos"` (`auth_service.py:78-81`). Se lanza en tres casos, siempre con el mismo texto:
     1. No existe usuario con ese email (`:89-94`).
     2. El usuario tiene `hashed_password` NULL, es decir, cuenta OAuth sin contraseña (`:89`).
     3. La contraseña no coincide (`:96-100`).
     - En los casos 1 y 2 se ejecuta `verify_password` contra `_DUMMY_HASH` antes de lanzar (`:93`).
   - **429**: `"Demasiadas peticiones. Intenta de nuevo en 60 segundos."`.
   - **500**: cualquier otro fallo, incluido un `hashed_password` que bcrypt no pueda interpretar (ver UNCLEAR).
6. **Efectos secundarios:**
   - `SELECT` en `users` por `email` (`user_repository.py:17-20`). Sin `INSERT`, `UPDATE` ni `commit`.
   - Verificación bcrypt en hilo aparte (`auth_service.py:96-98`).
   - Token: JWT de usuario (S.3). No se revisa `provider`: cualquier usuario con `hashed_password` puede entrar por contraseña.
7. **Llamadas externas:** ninguna.

---

## Route 3: POST /api/v1/auth/google

**Código:** `apps/api/app/routers/auth.py:33-42` (decorador `:33`, rate limit `:34`, `return` `:42`). Servicio `auth_service.py:105-193`. Verificación `apps/api/app/core/google_auth.py:42-116`.

1. **Método y ruta:** `POST /api/v1/auth/google`.
2. **Auth:** ninguna cabecera. El `id_token` del cuerpo es la credencial.
   **Rate limit:** `settings.rate_limit_login` = `"5/minute"` (`auth.py:34`; mismo valor que `/login`). El contador de ventana fija se separa por IP y ruta. El arnés comprueba que agotar login permite seguir haciendo peticiones a Google hasta agotar su propia cuota.
3. **Cuerpo** `GoogleLoginRequest` (`schemas/auth.py:28-32`):
   - `id_token`: `str`, obligatorio. Sin validadores. El comentario (`auth.py:29-31`) dice que no se persiste.
4. **Respuesta:** **`200 OK`** (no 201: `auth.py:33` no define `status_code`). Cuerpo `RegisterResponse`: `user` (`{id, email}`), `access_token`, `token_type = "bearer"`. Mismo esquema que register (`auth.py:39`, comentario `:40-41`).
5. **Verificación del token** (`google_auth.py:42-116`), en orden:
   1. Si `settings.google_client_id` está vacío -> `GoogleAuthError(reason="not_configured")` (`google_auth.py:65-69`).
   2. `google.oauth2.id_token.verify_oauth2_token(token, google.auth.transport.requests.Request(), audience=settings.google_client_id, clock_skew_in_seconds=10)` (`google_auth.py:76-81`).
      - Librería `google-auth==2.41.1` (`requirements.txt:23`).
      - Valida firma (certificados de Google), `exp`, `iat` y `aud` (`google_auth.py:72-73`; `apps/api/.venv/Lib/site-packages/google/oauth2/id_token.py:158-189`).
      - La librería también valida `iss` contra `["accounts.google.com", "https://accounts.google.com"]` (`id_token.py:78, 186-189`). Un emisor incorrecto provoca `google.auth.exceptions.GoogleAuthError`, que hereda de `Exception` directamente (`google/auth/exceptions.py:18`). El adaptador solo captura `ValueError`, de modo que la excepción llega al handler general 500.
   3. `ValueError` del verificador -> `GoogleAuthError(reason="invalid_token")` (`google_auth.py:82-88`).
   4. `iss` fuera de `_VALID_ISSUERS` -> `invalid_issuer` (`google_auth.py:91-96`). Inalcanzable si la librería ya lo rechaza.
   5. `email_verified` falsy -> `email_not_verified` (`google_auth.py:101-105`).
   6. `email` o `sub` ausentes -> `missing_claims` (`google_auth.py:107-114`).
   - Claims leídos por la app: `sub`, `email`, `email_verified`, `iss` (y `aud`, `exp`, `iat` solo dentro de la librería).
6. **Mapeo de errores a HTTP** (`auth_service.py:196-205`): `not_configured` -> 503 con el mensaje de la excepción. Cualquier otro `reason` -> 401 con el mensaje (`auth_service.py:198-205`). Mensajes fijos en `google_auth.py`.
7. **Lógica de cuenta** (`auth_service.py:105-193`):
   1. Email normalizado con `_normalize_email` (`auth_service.py:115`, función en `:22-36`). Si falla -> 401 `"Token de Google inválido o expirado"` (`:33-36`).
   2. `sub` -> `provider_id` (`:116`).
   3. Busca por `provider = "google"` y `provider_id = sub` (`:122`, `user_repository.py:22-28`). Si lo encuentra, va al paso 6.
   4. Si no, busca por `email` (`:126`, `user_repository.py:17-20`).
   5. Si no existe ninguno, crea usuario OAuth (`:128-135`; `user_repository.py:42-55`).
      - Si hay `IntegrityError` con `users_email_key` en el texto, recarga por email (`:136-141`). Si sigue sin aparecer -> 409 (`:142-148`).
      - Si hay `IntegrityError` sin esa cadena -> 409 (`:149-153`).
      - Si existe por email con `provider == "local"` -> 409 (`:154-166`), sin vincular automáticamente.
      - Si existe por email con otro `provider` distinto de `"local"` -> 409 (`:167-176`).
   6. Comprobación final: si `user.provider != "google"` o `user.provider_id != sub` -> 409 (`:182-186`).
   7. `create_access_token(user.id)` (`:188`). Respuesta `RegisterResponse` (`:189-193`).
8. **Errores:**
   - **422** (Pydantic): falta `id_token`. Test: `test_auth_google.py:222-224`.
   - **503** `"Login con Google no está disponible en este momento"`: `GOOGLE_CLIENT_ID` vacío (`google_auth.py:66-69`; `config.py:27-29`, comentario de modo degradado).
   - **401** `"Token de Google inválido o expirado"`: token mal formado, firma inválida, `aud` distinto, expirado (ValueError de la librería, `google_auth.py:82-88`), `sub` o `email` ausentes (`google_auth.py:107-114`) o email que no normaliza (`auth_service.py:33-36`).
   - **401** `"El email de la cuenta Google no está verificado"` (`google_auth.py:101-105`).
   - **409** `"Ya existe una cuenta con este email. Inicia sesión con tu contraseña y vincula Google desde tu perfil."`: existe cuenta local con ese email (`auth_service.py:160-166`).
   - **409** `"Email ya vinculado a otra cuenta de Google"`: existe cuenta con ese email y `provider != "local"` con otro `provider_id` (`auth_service.py:173-176`), o la comprobación final falla (`:182-186`).
   - **409** `"Error al crear la cuenta con Google. Inténtalo de nuevo."`: `IntegrityError` de email y la recarga no encuentra usuario (`auth_service.py:142-148`).
   - **409** `"Error de integridad al crear la cuenta"`: `IntegrityError` sin `users_email_key` al crear (`auth_service.py:150-153`).
   - **429**: límite excedido.
   - **500**: errores no controlados, entre ellos un emisor incorrecto o un fallo de transporte al obtener certificados.
9. **Efectos secundarios:**
   - Lecturas: `SELECT` por `(provider, provider_id)` y, si no hay, por `email`.
   - Escritura solo si el usuario no existe: `INSERT` en `users` con `email` normalizado, `hashed_password = NULL`, `provider = "google"`, `provider_id = sub`. `commit()` y `refresh()` en `user_repository.py:42-55`.
   - No se actualiza ningún usuario existente (ni email ni nombre).
   - Token: JWT de usuario (S.3).
10. **Llamadas externas:**
    - `google.auth.transport.requests.Request()` obtiene certificados en `https://www.googleapis.com/oauth2/v1/certs` (`google/oauth2/id_token.py:69,182`). El arnés sustituye solo esa descarga. Rust usa la URL JWKS v3 por defecto y permite configurar `GOOGLE_JWKS_URL`.
    - Verificación de firma local con esos certificados.

---

## Route 4: POST /api/v1/devices/pair

**Código:** `apps/api/app/routers/devices.py:19-29`. Servicio `apps/api/app/services/device_token_service.py:53-91`. Repositorio `apps/api/app/repositories/device_token_repository.py:75-88, 15-36, 135-149`.

1. **Método y ruta:** `POST /api/v1/devices/pair`.
2. **Auth:** **JWT bearer** (`devices.py:21`, dependencia `get_current_user`, S.3). No acepta device tokens (`get_current_user_flexible` no se usa aquí; S.5).
   **Rate limit:** ninguno (NOT FOUND: sin `@limiter.limit` en `devices.py`).
3. **Cuerpo / query:** ninguno.
4. **Respuesta:** `201 Created`, `PairingCodeResponse` (`schemas/device_token.py:7-11`):
   - `pairing_code`: `str`, 6 caracteres `0-9A-F` (S.4).
   - `expires_in`: `int`, `300`. Se calcula como `int(timedelta(minutes=5).total_seconds())` (`device_token_service.py:90`).
5. **Errores:**
   - **401** del JWT (S.3): `"Token expirado"`, `"Token inválido"`, `"Token inválido: falta el subject"`, `"Token inválido: subject no es un UUID válido"`, `"Usuario no encontrado"`. Sin cabecera de auth: `"Not authenticated"` (FastAPI, S.3).
   - **409** `"Has alcanzado el límite de 5 dispositivos activos. Revoca un dispositivo existente antes de emparejar uno nuevo."` (`device_token_service.py:59-67`). Se lanza si `count_active_by_user >= 5`. Cuenta solo filas no revocadas con `pairing_code IS NULL` (activadas), `device_token_repository.py:75-88`.
   - **500**: error de base de datos, incluida colisión de `pairing_code` (ver efectos).
6. **Efectos secundarios**, en este orden (`device_token_service.py:59-91`):
   1. `COUNT` de dispositivos activos del usuario (`device_token_repository.py:75-88`). Los pendientes no cuentan.
   2. Si `>= 5` -> 409. No hay escritura.
   3. `UPDATE device_tokens SET is_revoked = true WHERE pairing_code IS NOT NULL AND pairing_expires_at < now AND is_revoked = false` (`device_token_repository.py:135-149`). **Es global: afecta a todos los usuarios**, no solo al del request. Solo hace `flush`.
   4. Se genera `pairing_code` (S.4) y un token temporal `dt_...` cuyo hash SHA-256 se guarda como `token_hash`. El token temporal **no se devuelve ni se guarda en claro** (`device_token_service.py:72-77`).
   5. `INSERT` en `device_tokens` (`device_token_repository.py:15-36`):
      - `user_id` = usuario del JWT.
      - `device_name = "Pendiente de activación"` (`:26`).
      - `token_hash` = hash del token temporal.
      - `pairing_code` = código generado.
      - `pairing_expires_at` = `now + 5 min`.
      - `expires_at` = `now + 90 días` (`device_token_service.py:84`).
      - `is_revoked = false`.
      - `flush()` y `refresh()`.
   6. `commit()` (`device_token_service.py:86`).
   - No se revoca ningún pendiente del usuario salvo los expirados (paso 3). Los pendientes no expirados se acumulan.
   - Colisión de `pairing_code`: índice único parcial (`device_token.py:66-71`). No hay reintento ni captura de `IntegrityError`, así que una colisión produce 500. Las filas revocadas conservan `pairing_code`, así que también ocupan el índice. **UNCLEAR:** no está probado; la conclusión sale de leer el código.
7. **Llamadas externas:** ninguna.

---

## Route 5: POST /api/v1/devices/activate

**Código:** `apps/api/app/routers/devices.py:32-46`. Servicio `device_token_service.py:93-136`. Repositorio `device_token_repository.py:38-48, 107-120, 90-105`.

1. **Método y ruta:** `POST /api/v1/devices/activate`.
2. **Auth:** **ninguna**. El código de emparejamiento es la única credencial (`devices.py:38-39`).
   **Rate limit:** **ninguno**. NOT FOUND: no hay `@limiter.limit` en `devices.py` ni en el servicio. Es el único endpoint de auth sin límite.
3. **Cuerpo** `ActivateDeviceRequest` (`schemas/device_token.py:14-18`):
   - `pairing_code`: `str`, obligatorio, `min_length=6`, `max_length=10`. Sin patrón. Sin `strip()`. El servicio hace `pairing_code.upper()` antes de buscar (`device_token_service.py:103`), así que el código es insensible a mayúsculas, pero no a espacios.
   - `device_name`: `str`, obligatorio, `min_length=1`, `max_length=50`. Sin `strip()` en el esquema. El servicio guarda `device_name.strip()` (`device_token_service.py:126`). Un nombre formado solo por espacios pasa el esquema (longitud >= 1), se convierte en `""` y se guarda así. No hay comprobación posterior (observado en el código).
4. **Respuesta:** `200 OK`, `ActivateDeviceResponse` (`schemas/device_token.py:21-26`):
   - `device_token`: `str`, `"dt_" + 64 hex`, en claro. **Solo se devuelve aquí.**
   - `device_id`: `UUID` (id de la fila).
   - `device_name`: `str`, el nombre ya recortado.
5. **Errores:**
   - **422** (Pydantic): `pairing_code` con menos de 6 o más de 10 caracteres; `device_name` vacío (`0` caracteres) o de más de 50 (`device_token.py:17-18`).
   - **404** `"Código de emparejamiento no encontrado o ya utilizado."` (`device_token_service.py:105-109`). Se lanza si no hay fila con `pairing_code = upper(input)` y `is_revoked = false` (`device_token_repository.py:38-48`). Cubre código inexistente, ya activado (el campo `pairing_code` pasa a NULL) y revocado.
   - **410** `"El código de emparejamiento ha expirado. Genera uno nuevo desde GlyphLog."` (`device_token_service.py:111-118`). Se lanza si la fila existe y `pairing_expires_at < now`. Antes llama a `repo.revoke(...)` (`:114`), que no se persiste (ver efectos).
   - **500**: error de base de datos o de otro tipo.
6. **Efectos secundarios:**
   - `SELECT` en `device_tokens` con `pairing_code = <código en mayúsculas>` y `is_revoked = false` (`device_token_repository.py:38-48`).
   - **Rama 410:** `UPDATE ... SET is_revoked = true` (`device_token_repository.py:107-120`), con `flush()`. **No hay commit** (el servicio lanza antes de `commit()`, `device_token_service.py:130`). `get_db` hace `rollback()` (`database.py:39-45`). Por tanto, **la revocación no se persiste**: la fila queda con `is_revoked = false` y `pairing_code` no nulo hasta que `cleanup_expired_pairing_codes` la revoque en un `POST /devices/pair` posterior de cualquier usuario.
   - **Rama éxito:**
     1. `real_token = "dt_" + secrets.token_hex(32)` y `real_hash = sha256(real_token)` (`device_token_service.py:121-122`).
     2. `UPDATE` de la fila (`device_token_repository.py:90-105`): `device_name` = nombre recortado, `token_hash` = hash definitivo, `pairing_code = NULL`, `pairing_expires_at = NULL`, `expires_at = now + 90 días` (`device_token_service.py:124-129`). `flush()` y `refresh()`.
     3. `commit()` (`device_token_service.py:130`).
     - `last_used_at` queda NULL.
     - **No se comprueba el límite de 5 dispositivos.** La cuota se aplica solo en `POST /devices/pair`. Un usuario con varios códigos pendientes generados cuando tenía menos de 5 activos puede terminar con más de 5 activos (observado en el código).
   - Comprobación de expiración: `device.pairing_expires_at < now` (`device_token_service.py:112`), con `now` en UTC.
7. **Llamadas externas:** ninguna.
8. **Seguridad observada:** un código de 6 hex (24 bits) sin límite de peticiones, válido 5 minutos. La probabilidad de acierto por intento es aproximadamente `(códigos pendientes) / 16.777.216`. Es un hallazgo del código, no un test.

---

## Route 6: GET /api/v1/devices/

**Código:** `apps/api/app/routers/devices.py:49-58`. Servicio `device_token_service.py:138-146`. Repositorio `device_token_repository.py:62-73`.

1. **Método y ruta:** `GET /api/v1/devices/`. La ruta del router es `"/"` con prefijo `/api/v1/devices` (`devices.py:49`, `main.py:106`). El arnés verifica el 307 de Starlette hacia la ruta con barra final, incluida la cadena de consulta.
2. **Auth:** **JWT bearer** (`devices.py:51`, `get_current_user`, S.3). No acepta device tokens.
   **Rate limit:** ninguno.
3. **Cuerpo / query:** ninguno.
4. **Respuesta:** `200 OK`, `DeviceListResponse` (`schemas/device_token.py:42-45`): `devices: list[DeviceResponse]`. Cada elemento (`device_token.py:29-39`):
   - `id`: `UUID`.
   - `device_name`: `str`.
   - `last_used_at`: `datetime | None`.
   - `is_revoked`: `bool` (siempre `false` en esta respuesta: el repositorio solo devuelve no revocados).
   - `expires_at`: `datetime`.
   - `created_at`: `datetime`.
   - No incluye `token_hash`, `pairing_code`, `pairing_expires_at` ni `user_id`.
   - Serialización de `datetime`: la hace Pydantic/FastAPI (formato ISO 8601, comportamiento de la librería).
5. **Errores:**
   - **401** del JWT (S.3).
   - **500**: error de base de datos.
6. **Consulta y filtrado:**
   - `SELECT` en `device_tokens` con `user_id = <uid>` y `is_revoked = false`, ordenado por `created_at DESC` (`device_token_repository.py:62-73`).
   - Filtro en Python: se descartan filas con `pairing_code` no nulo (pendientes) (`device_token_service.py:142`).
   - **No se filtran por `expires_at`**: los dispositivos expirados (`expires_at < now`) sí aparecen en la lista.
   - Sin `commit`, sin escritura.
7. **Efectos secundarios:** ninguno.
8. **Llamadas externas:** ninguna.

---

## Route 7: DELETE /api/v1/devices/{device_id}

**Código:** `apps/api/app/routers/devices.py:61-71`. Servicio `device_token_service.py:148-156`. Repositorio `device_token_repository.py:107-120`.

1. **Método y ruta:** `DELETE /api/v1/devices/{device_id}`, con `device_id: UUID` en la ruta (`devices.py:63`).
2. **Auth:** **JWT bearer** (`devices.py:64`, `get_current_user`, S.3). No acepta device tokens.
   **Rate limit:** ninguno.
3. **Parámetros:** `device_id` en la ruta, tipo `UUID`. Un valor que no sea UUID -> 422 (Pydantic, mensaje de la librería, `main.py:73-83`).
4. **Respuesta:** `204 No Content`, sin cuerpo (`devices.py:61`, la función devuelve `None`).
5. **Errores:**
   - **422** (Pydantic): `device_id` no es UUID válido.
   - **401** del JWT (S.3).
   - **404** `"Dispositivo no encontrado o ya revocado."` (`device_token_service.py:152-155`). Se lanza si `repo.revoke(device_id, user_id)` no afecta a ninguna fila. Esto cubre: id inexistente, dispositivo de otro usuario, y dispositivo ya revocado.
   - **500**: error de base de datos.
6. **Efectos secundarios:**
   - `UPDATE device_tokens SET is_revoked = true WHERE id = <device_id> AND user_id = <uid> AND is_revoked = false` (`device_token_repository.py:107-120`). `flush()`. Devuelve `rowcount > 0`.
   - `commit()` solo si se revocó (`device_token_service.py:156`).
   - La revocación **no** borra `token_hash`, `pairing_code` ni `expires_at`.
   - La consulta no filtra por `pairing_code`: un dispositivo **pendiente** también puede revocarse si se conoce su `id` (observado en el código; el `id` no se muestra en el listado, así que es poco probable).
   - Efecto en el token: `find_by_token_hash` ignora filas revocadas (`device_token_repository.py:50-60`). En el siguiente uso del device token en `entries`, `stats` o `external_search`, la respuesta es 401 `"Device token inválido o revocado"` (S.5). El cambio es inmediato, sin caché.
7. **Llamadas externas:** ninguna.

---

## Hallazgos que el port debe replicar o decidir (del código, no ejecutados)

1. **`/devices/activate` sin rate limit**, con código de 24 bits y 5 minutos de vida (`devices.py:32-46`, S.4). Replicar tal cual o añadir límite es decisión de producto.
2. **Rama 410 no persiste la revocación** (`device_token_service.py:114-118`, S.8). El comentario "Marcar como revocado para limpiar" (`:113`) no se cumple.
3. **La cuota de 5 solo se valida en `/pair`**, no en `/activate` (`device_token_service.py:59-67` frente a `:93-136`).
4. **`cleanup_expired_pairing_codes` es global** (`device_token_repository.py:135-149`).
5. **Detección de email duplicado por cadena:** `"users_email_key"` (`auth_service.py:57`, `:140`). Las migraciones crean un índice único llamado `ix_users_email` (`apps/api/alembic/versions/2026_06_10_1022_bff6f11d7171_create_users_and_entries_tables.py:41`), no una constraint `users_email_key`. Si PostgreSQL nombra la violación por el índice, la rama de "ya existe" no se activará en la carrera y caerá en el 409 genérico. Ver UNCLEAR.
6. **`Retry-After` es el periodo completo, no el tiempo restante** (`main.py:65`, S.7), y el test dice otra cosa (`test_rate_limit.py:91`).
7. **`WWW-Authenticate` no se envía** en las respuestas 401 de `HTTPException` (S.6).
8. **Emisor de Google inválido:** FastAPI acaba en 500 porque la segunda comprobación es inalcanzable (`google_auth.py:90-96` y `google/oauth2/id_token.py:186-189`). Rust devuelve 401 al rechazar el token firmado.
9. **Sin lectura de cabeceras de proxy** para el rate limit (S.7).
10. **Los dispositivos expirados aparecen en `GET /devices/`** (S.6, ruta 6).

---

## UNCLEAR / NOT FOUND (resumen)

- En una base de paridad recién migrada, `pg_indexes` confirma `ix_users_email` como índice único de email. FastAPI busca `users_email_key` (`auth_service.py:57,140`). Rust reconoce ambos nombres al tratar la violación de unicidad.
- **UNCLEAR** rama de carrera de Google (`auth_service.py:136-148`): tras el `commit()` fallido de `user_repository.py:53`, no hay `rollback()` antes de la consulta de recuperación. Con SQLAlchemy 2.x la sesión puede quedar inutilizable; los tests mockean el repositorio y no lo cubren.
- **UNCLEAR** `bcrypt.checkpw` con un `hashed_password` malformado: no hay `try`, el comportamiento exacto no está verificado.
- **UNCLEAR** colisión de `pairing_code` (índice único parcial): produce `IntegrityError` no capturado; no hay test ni código de reintento.
- **NOT FOUND** configuración de proxy o túnel que determine la IP vista por slowapi: no hay nada en el repo que lo defina.
- **NOT FOUND** tests de `DeviceTokenService`, `DeviceTokenRepository`, rate limit de `/devices/activate`, ni de las ramas 404/409/410 de devices. `test_devices.py` solo prueba los cuatro endpoints con servicio mockeado; su docstring menciona autenticación flexible y límite de 5 que no están implementados como test.
