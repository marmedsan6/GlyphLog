# Contrato de comportamiento Python: búsqueda externa y tiempo de juego

Fuente: código Python actual de GlyphLog. Todas las rutas de citas son relativas a la raíz del repo `C:/Users/mario/OneDrive/Escritorio/Gestiones/Mias/GlyphLog`, formato `ruta:línea`. Las librerías se leyeron en `apps/api/.venv/Lib/site-packages` (versiones de `apps/api/requirements.txt`: `httpx==0.27.0`, `cachetools==5.5.0`, `howlongtobeatpy==1.0.22`, FastAPI 0.136.3, Pydantic 2.13.4).

Verificaciones ejecutadas con el venv del proyecto (scripts en el scratchpad, no en el repo):
- Esquemas reales de `app/schemas/external_search.py`: serialización JSON de `Decimal` y redondeo de `_hours_to_decimal`.
- `TestClient` de FastAPI contra `app.main.app` con `get_current_user_flexible` y `get_external_search_service` sustituidos (auth y servicio falsos): códigos y `detail` de las rutas (sección Ruta 1 y Ruta 2), y orden auth frente a validación.
- No se hizo ninguna llamada de red a AniList, IGDB, Twitch ni HowLongToBeat. No se leyó ningún `.env` ni se imprimió ningún secreto. No se ejecutó ningún test.

El port añadió una [comparación HTTP y PostgreSQL con proveedores locales](../../tasks/REFACTOR-rust-busqueda-externa.md). Las 45 comprobaciones del tramo incluyen el `UPDATE` de dispositivo y su rollback.

Rutas documentadas: 2 (`GET /api/v1/external/search` y `GET /api/v1/external/games/playtime`).
Proveedores documentados: 3 (AniList, IGDB con Twitch OAuth, HowLongToBeat).

Convención: "422 (Pydantic)" es un fallo de validación de FastAPI. El handler global `apps/api/app/main.py:73-83` devuelve `{"detail": "<msg1>; <msg2>"}` usando solo el `msg` de cada error.

---

## Shared

### S.1 Montaje y prefijos

- `apps/api/app/routers/external_search.py:9`: `APIRouter(prefix="/external", tags=["external-search"])`.
- `apps/api/app/main.py:105`: `app.include_router(external_search_router, prefix="/api/v1", tags=["external-search"])`.
- Rutas finales: `GET /api/v1/external/search` y `GET /api/v1/external/games/playtime`.
- Ninguna ruta fija `status_code`; éxito = 200 (`external_search.py:12, 32`).
- Ambas rutas son `async def`. Las llamadas a los clientes son `await`; HowLongToBeat se ejecuta en un hilo (`apps/api/app/integrations/hltb_client.py:65`).

### S.2 Autenticación

Ambas rutas usan `auth: AuthenticatedUser = Depends(get_current_user_flexible)` (`external_search.py:18, 35`). **Aceptan JWT y device tokens de Companion.**

- `get_current_user_flexible` (`apps/api/app/core/security.py:143-208`):
  - Si el token no empieza por `dt_` (`security.py:154`; prefijo `DEVICE_TOKEN_PREFIX = "dt_"` en `apps/api/app/services/device_token_service.py:28`): es JWT. Delega en `get_current_user` (`security.py:83-123`) y devuelve `AuthenticatedUser(user, source="web")` (`security.py:157`).
  - Si empieza por `dt_`: hash SHA-256 del token y búsqueda por hash (`security.py:165-167`), y comprobaciones (ver errores S.2.1).
  - Device token válido: ejecuta el `UPDATE` de `update_last_used(device.id, new_expires_at)` con renovación de 90 días (`security.py:204-206`, `apps/api/app/repositories/device_token_repository.py`). El `source="browser_extension"` no se usa en estas rutas. Ninguna confirma la transacción y `get_db` cierra la sesión (`apps/api/app/core/database.py`), por lo que PostgreSQL revierte estos cambios.
- Esquema del token: `OAuth2PasswordBearer(tokenUrl="/api/v1/auth/login")` (`security.py:16`). El token va en `Authorization: Bearer <token>`.
- Sin cabecera: 401 `"Not authenticated"` (librería `apps/api/.venv/Lib/site-packages/fastapi/security/oauth2.py:417-421`).
- Orden: la dependencia de auth se resuelve **antes** de validar los parámetros de query. Sin token, la respuesta es 401 aunque falten `q`/`title` o sean inválidos (`apps/api/.venv/Lib/site-packages/fastapi/dependencies/utils.py:628` sub-dependencias; `:688-689` query params). Verificado con `TestClient`: `GET /api/v1/external/search?q=ab` sin token devuelve 401, no 400.

#### S.2.1 Errores de auth (literal)

| Código | `detail` | Condición | Referencia |
|---|---|---|---|
| 401 | `Not authenticated` | Falta cabecera Bearer | `oauth2.py:419` (librería) |
| 401 | `Token expirado` | JWT expirado | `security.py:72` |
| 401 | `Token inválido` | JWT no válido | `security.py:78` |
| 401 | `Token inválido: falta el subject` | `sub` ausente o vacío | `security.py:100` |
| 401 | `Token inválido: subject no es un UUID válido` | `sub` no es UUID | `security.py:109` |
| 401 | `Usuario no encontrado` | Usuario del JWT no existe | `security.py:119` |
| 401 | `Device token inválido o revocado` | `dt_...` sin registro por hash | `security.py:172` |
| 401 | `Device token expirado. Vuelve a emparejar el dispositivo desde GlyphLog.` | `expires_at` < ahora | `security.py:181` |
| 401 | `Este dispositivo no ha sido activado.` | `pairing_code` no es NULL (pendiente) | `security.py:189` |
| 401 | `Usuario no encontrado` | Usuario del device token no existe | `security.py:200` |

Todas las 401 llevan `headers={"WWW-Authenticate": "Bearer"}`, que el handler global no reenvía (`main.py:51-57` solo devuelve `{"detail": ...}`).

### S.3 Rate limiting

- **Ninguno** en estas rutas. `limiter` (`apps/api/app/core/rate_limiter.py:4-6`) solo se aplica con `@limiter.limit` en `apps/api/app/routers/auth.py:14, 24, 34`. Ni `external_search.py` ni los servicios lo usan.
- Los comentarios de AniList mencionan 90 req/min (`apps/api/app/integrations/anilist_client.py:76`). Ningún código lo aplica; solo reacciona a 429 (S.5 / AniList).

### S.4 Manejo de errores globales (`apps/api/app/main.py`)

- `HTTPException` -> `JSONResponse(status_code=exc.status_code, content={"detail": exc.detail})` (`main.py:51-57`).
- `RequestValidationError` -> 422 `{"detail": "<msg>; <msg>"}` (`main.py:73-83`).
- Cualquier excepción no capturada -> 500 `{"detail": "Internal server error"}` (`main.py:86-92`; con `settings.debug` true, `detail` es el traceback).
- `RateLimitExceeded` tiene handler (`main.py:60-68`) pero no se lanza en estas rutas.

### S.5 Configuración usada por estas rutas

`apps/api/app/core/config.py`:

| Campo | Tipo | Default | Línea | Uso |
|---|---|---|---|---|
| `igdb_client_id` | str | `""` | `config.py:36` | Client ID de Twitch para IGDB. Vacío = IGDB desactivado |
| `igdb_client_secret` | str | `""` | `config.py:37` | Client secret de Twitch para IGDB |

- Origen: `model_config = SettingsConfigDict(env_file=".env", env_file_encoding="utf-8")` (`config.py:75-77`). Los nombres de entorno que usa el proyecto son `IGDB_CLIENT_ID` e `IGDB_CLIENT_SECRET` (`apps/api/.env.example:75-76`).
- No hay settings para AniList, HowLongToBeat ni timeouts/TTL: todo está fijo en código.

### S.6 Inyección de dependencias (`apps/api/app/core/dependencies.py`)

```text
dependencies.py:90   _anilist_client = AniListClient()
dependencies.py:91-94 _igdb_client = IgdbClient(client_id=settings.igdb_client_id, client_secret=settings.igdb_client_secret)
dependencies.py:95   _hltb_client = HltbClient()
dependencies.py:96   _external_search_service = ExternalSearchService(_anilist_client, _igdb_client, _hltb_client)
dependencies.py:99-100 get_external_search_service() -> _external_search_service   (singleton)
dependencies.py:104  _catalog_enrichment_service = CatalogEnrichmentService(_external_search_service)
dependencies.py:107-109 get_catalog_enrichment_service() -> _catalog_enrichment_service
```

- Todos son singletons de proceso. Sus cachés viven en memoria del proceso y no se comparten entre workers uvicorn (`external_search_service.py:21-27` lo describe como thread-safe para varios workers, pero cada worker tiene su propia caché).
- Ninguna dependencia depende de la sesión de BD (`get_db`), salvo la de auth en el device token.

### S.7 Caché del servicio (`apps/api/app/services/external_search_service.py`)

Implementación: `ThreadSafeCache` (`external_search_service.py:21-44`) envuelve `cachetools.TTLCache` (`:32`) con un `threading.Lock` (`:33`). `get` devuelve `None` si no hay entrada y registra `Cache hit` en INFO (`:35-40`).

| Caché | Atributo | maxsize | TTL | Clave | Qué guarda | Referencia |
|---|---|---|---|---|---|---|
| Búsqueda (éxito) | `self.cache` | 1000 | 3600 s | `f"{query.strip().lower()}::{entry_type.value or 'all'}"` (`:69, 73`) | `list[ExternalSearchResult]` ya ordenada | `:58`, `:76-78`, `:124` |
| Búsqueda (fallo) | `self.negative_cache` | 1000 | 60 s | Igual que la anterior | `True` | `:61`, `:82-84`, `:128` |
| Playtime HLTB | `self.game_playtime_cache` | 500 | 3600 s | `title.strip().lower()` (`:139`) | `GamePlaytimeResponse` completo | `:63`, `:140-142`, `:147` |

- La clave de búsqueda es `<query normalizada>::<tipo>` (`:73`): el sufijo es `anime`, `manga` o `game` según el tipo, o `all` si no hay tipo. Ejemplo: `naruto::anime`, `naruto::all`.
- No hay caché en los clientes salvo el token de IGDB (S.9.2, `igdb_client.py:48-49, 60`).

### S.8 Cómo se comparte el servicio

Consumidores de `ExternalSearchService.search` / `get_game_playtime`:

| Consumidor | Llamada | Referencia |
|---|---|---|
| `GET /api/v1/external/search` | `search(stripped_q, entry_type=type)` | `external_search.py:29` |
| `GET /api/v1/external/games/playtime` | `get_game_playtime(stripped_title)` | `external_search.py:55` |
| `CatalogEnrichmentService` (creación de entradas, importación) | `search(title, entry_type=entry_type)` | `catalog_enrichment_service.py:45` |
| `RecommendationService` | `search(rec.title, rec.type)` | `apps/api/app/services/recommendation_service.py:258` |

Ruta de inyección de recomendaciones: `apps/api/app/routers/recommendations.py:32-35` y `apps/api/app/routers/ai.py:79-82`.

### S.9 Contrato de `CatalogEnrichmentService` (compartido)

Archivo: `apps/api/app/services/catalog_enrichment_service.py`.

**¿Comparte clientes? Sí.** Recibe el mismo `ExternalSearchService` singleton (`dependencies.py:104`), así que usa los mismos clientes AniList/IGDB, la misma caché de éxito y la misma caché negativa. **No usa HowLongToBeat** (no llama a `get_game_playtime`).

Dataclass `CatalogEnrichment` (`catalog_enrichment_service.py:19-24`):
- `genres: list[str]`, default `[]` (`:23`).
- `cover_image: str | None`, default `None` (`:24`).

Métodos:

```text
find_enrichment(title: str, entry_type: EntryType) -> CatalogEnrichment   (:33-54)
  response = await search(title, entry_type=entry_type)                  (:45)
  for result in response.results:                                         (:46)
      if result.title.lower() == title.lower() and result.type == entry_type:  (:47)
          return CatalogEnrichment(genres=result.genres, cover_image=result.cover_image)  (:48-51)
  except Exception -> logger.warning(f"Error al enriquecer '{title}': {e}") (:52-53)
  return CatalogEnrichment()                                              (:54)

find_genres(title: str, entry_type: EntryType) -> list[str]               (:56-59)
  return (await find_enrichment(title, entry_type)).genres
```

- Matching: **primer resultado** cuyo título en minúsculas es igual al título pedido en minúsculas y cuyo `type` es igual al tipo pedido. No hace `strip` del título de comparación (`:47`). Solo mira los resultados que devuelve `search` (máximo 5 por proveedor, S.10).
- Sin coincidencia o con excepción: `CatalogEnrichment()` vacío (`:54`).
- Por tipo, `search` consulta solo un proveedor (`external_search_service.py:89-94`): anime y manga, AniList; game, IGDB. El comentario lo dice en `catalog_enrichment_service.py:41-44`.

Llamadores:

| Llamador | Método | Qué escribe | Referencia |
|---|---|---|---|
| `POST /api/v1/entries/` (creación) | `find_genres` en background | Solo `genres`, mediante `EntryUpdate(genres=...)` si la lista no está vacía. No escribe `cover_image` | `apps/api/app/routers/entries.py:41-66` (llamada en `:58`, escritura en `:59-65`); disparo si `not created.genres` en `:126-137`, con `title=created.title` (`:131`) y `entry_type=created.type` (`:132`) |
| Importación (`POST /api/v1/import/execute`) | `find_enrichment` | `genres` y `cover_image` | `apps/api/app/services/import_service.py:236-256` (llamada en `:238-240`, escritura en `:242-251`) |

- En creación, el enriquecimiento es fire-and-forget (`asyncio.create_task`, `entries.py:127`) y cualquier excepción solo genera un warning sin texto de error (`entries.py:66`, `logger.warning(f"No se pudieron auto-poblar géneros para '{title}'")`).

---

## Ruta 1: GET /api/v1/external/search

**Código:** `apps/api/app/routers/external_search.py:12-29`. Servicio: `apps/api/app/services/external_search_service.py:65-130`.

### 1. Método, ruta, auth, rate limit

- Método `GET`, ruta `/api/v1/external/search` (`external_search.py:12`, `main.py:105`, prefijo `external_search.py:9`).
- Auth: **JWT bearer o device token de Companion** (`external_search.py:18`, `security.py:143-208`). Ver S.2.
- Rate limit: **ninguno** (S.3).
- Tag OpenAPI: `external-search` (`external_search.py:9`).

### 2. Query parameters

| Nombre | Tipo | Obligatorio | Default | Validadores | Referencia |
|---|---|---|---|---|---|
| `q` | `str` | sí | — (`Query(...)`) | Sin `min_length`/`max_length` en FastAPI. En el cuerpo: `stripped_q = q.strip()` y `len(stripped_q) < 3` -> 400 (ver errores). Sin máximo | `external_search.py:14, 21-27` |
| `type` | `EntryType \| None` | no | `None` | Enum `anime`, `manga`, `game` (sensible a mayúsculas: `ANIME` -> 422). Vacío (`type=`) -> 422 | `external_search.py:15-17`, `apps/api/app/models/entry.py:29-32` |

- `q` se pasa al servicio ya recortado (`external_search.py:29`): `service.search(stripped_q, entry_type=type)`.
- El tipo se pasa como `EntryType` o `None` (`external_search.py:29`).

Verificado con `TestClient`:
- `q=ab` -> 400. `q=%20%20ab%20%20` (cuatro espacios y dos letras) -> 400. `q=%20%20abc%20%20` -> 200.
- Sin `q` -> 422 `Field required`.
- `type=foo`, `type=` y `type=ANIME` -> 422 `Input should be 'anime', 'manga' or 'game'`.

### 3. Response

Status **200**. Modelo `ExternalSearchResponse` (`apps/api/app/schemas/external_search.py:19-20`):

| Campo | Tipo | Obligatorio | Default | Referencia |
|---|---|---|---|---|
| `results` | `list[ExternalSearchResult]` | sí | — | `apps/api/app/schemas/external_search.py:20` |

Cada `ExternalSearchResult` (`apps/api/app/schemas/external_search.py:8-16`):

| Campo | Tipo | Obligatorio | Default | Línea |
|---|---|---|---|---|
| `title` | `str` | sí | — | `:9` |
| `year` | `int \| None` | no | `None` | `:10` |
| `cover_image` | `str \| None` | no | `None` | `:11` |
| `type` | `EntryType` (`"anime" \| "manga" \| "game"`) | sí | — | `:12` |
| `source` | `str` | sí | — | `:13` |
| `progress_total` | `Decimal \| None` | no | `None` | `:14` |
| `slug` | `str \| None` | no | `None` | `:15` |
| `genres` | `list[str]` | no | `[]` | `:16` |

Serialización JSON (verificada): `progress_total` es **cadena** (`"12.5"`), igual que `playtime_hours`. Por defecto Pydantic serializa `Decimal` como string. `genres=[]` aparece como `[]`, y `year`, `cover_image`, `progress_total`, `slug` aparecen como `null` si no hay valor.

Respuesta sin resultados: `{"results": []}` con 200.

#### Mapeo por proveedor (campo a campo)

**AniList, anime** (`apps/api/app/integrations/anilist_client.py:212-226`):

| Campo | Origen | Referencia |
|---|---|---|
| `title` | `title.english` o si es vacío/nulo `title.romaji`, o si no hay ninguno `"Sin título"` | `:213-217` |
| `year` | `seasonYear` (`item.get("seasonYear")`, sin fallback) | `:220` |
| `cover_image` | `coverImage.large` | `:221` |
| `type` | constante `EntryType.anime` | `:222` |
| `source` | constante `"AniList"` | `:223` |
| `progress_total` | `episodes` vía `_to_decimal_or_none` (`None` si es `null` o `0`, si no `Decimal(str(int))`) | `:224`, `:61-68` |
| `genres` | `genres or []` | `:225` |
| `slug` | no se asigna (`None`) | — |

**AniList, manga** (`anilist_client.py:228-247`):

| Campo | Origen | Referencia |
|---|---|---|
| `title` | igual que anime | `:229-233` |
| `year` | `startDate.year` (si `startDate` no es falsy; si no, `None`) | `:234-238`, `:239` |
| `cover_image` | `coverImage.large` | `:242` |
| `type` | constante `EntryType.manga` | `:243` |
| `source` | constante `"AniList"` | `:244` |
| `progress_total` | `chapters` vía `_to_decimal_or_none` | `:245`, `:61-68` |
| `genres` | `genres or []` | `:246` |

**IGDB, game** (`apps/api/app/integrations/igdb_client.py:148-160`):

| Campo | Origen | Referencia |
|---|---|---|
| `title` | `name` o `"Sin título"` | `:143` |
| `year` | `first_release_date` (epoch en segundos) convertido a año UTC; `None` si falsy o error | `:151`, `_epoch_to_year` `:33-40` |
| `cover_image` | `https://images.igdb.com/igdb/image/upload/t_cover_big/{image_id}.jpg` si hay `cover.image_id`; si no `None` | `:145-146, 152-154`, `IGDB_COVER_URL` `:26` |
| `type` | constante `EntryType.game` | `:155` |
| `source` | constante `"IGDB"` | `:156` |
| `progress_total` | no se asigna (`None`). El tiempo de juego se obtiene aparte (Ruta 2) | — |
| `slug` | `slug` | `:157` |
| `genres` | `[g.name for g in genres if g.name]` | `:144, 158` |

#### Combinación, deduplicación, orden y truncado (`external_search_service.py:88-130`)

- Tareas según tipo (`:89-100`):
  - `anime`: solo `anilist_client.search_by_type(client, query, EntryType.anime)` (`:89-90`).
  - `manga`: solo `anilist_client.search_by_type(client, query, EntryType.manga)` (`:91-92`).
  - `game`: solo `igdb_client.search_games(client, query)` (`:93-94`).
  - sin tipo (`None`): `anilist_client.search_anime_manga(client, query)` **e** `igdb_client.search_games(client, query)` (`:95-100`). AniList no se llama dos veces: la consulta combinada trae anime y manga en un solo POST.
- Ejecución: `asyncio.gather(*tasks, return_exceptions=True)` (`:104`). Una excepción de un proveedor no cancela el resto.
- Fusión: los resultados de cada proveedor se concatenan en orden de tarea (AniList primero, luego IGDB) (`:106-117`). Una respuesta `None` o una excepción marca fallo y no aporta resultados (`:108-114`). Una lista vacía no es fallo.
- **Ordenación:** `results.sort(key=lambda x: x.title.lower())` (`:119`), ascendente por título en minúsculas. Python ordena de forma estable, así que empates conservan el orden de concatenación (AniList antes que IGDB).
- **Deduplicación:** ninguna (`:119-130`). Puede haber títulos iguales de distinto tipo, o de la misma fuente.
- **Truncado:** ninguno en el servicio. Los límites vienen de los proveedores: `perPage: 5` por página en AniList (`anilist_client.py:20, 29` para la combinada, `:46` para la tipada), y `limit 5` en IGDB (`igdb_client.py:126`). Máximos efectivos: tipo sin filtro 10 de AniList + 5 de IGDB = 15; `anime` o `manga` 5; `game` 5.

### 4. Errores

| Código | `detail` literal | Condición | Referencia |
|---|---|---|---|
| 400 | `La consulta de búsqueda debe tener al menos 3 caracteres` | `len(q.strip()) < 3` (longitud en caracteres Unicode, sin límite superior) | `external_search.py:23-27` |
| 401 | (ver S.2.1) | Auth | `security.py` |
| 422 | `Field required` | Falta `q` | `main.py:73-83` |
| 422 | `Input should be 'anime', 'manga' or 'game'` | `type` no válido (incl. vacío o mayúsculas) | `main.py:73-83`, `entry.py:29-32` |

- Orden: auth (401) antes que validación de query (422), y la validación de query (422) antes que el 400 del cuerpo. Un `q` de dos caracteres sin token da 401.
- **Fallo de proveedor: no genera error HTTP.** El endpoint siempre devuelve 200 (ver Hallazgos H-1 y H-2). Ver "Comportamiento ante fallo" abajo.
- Error interno no capturado: 500 `"Internal server error"` (`main.py:86-92`). No hay `try` en la ruta.

#### Comportamiento ante fallo de proveedor (`external_search_service.py:104-130`)

- Excepción o `None` de un proveedor: el resto se devuelve (**resultados parciales**, 200). Ej. `test_search_resilient_to_failures` (`tests/services/test_external_search_service.py:142`).
- Si hubo algún fallo: **no** se escribe la caché de éxito (`:123-125`); se escribe la negativa de 60 s (`:128`).
- Durante esos 60 s, cualquier búsqueda con la misma clave devuelve **`{"results": []}`** sin llamar a proveedores (`:82-84`). Ver H-1.
- Los fallos solo se registran en log: `logger.error(...)` (`:109-114`).

### 5. Proveedores usados por esta ruta

| Tipo pedido | Proveedor | Sección |
|---|---|---|
| `anime` | AniList (`search_by_type`) | AniList |
| `manga` | AniList (`search_by_type`) | AniList |
| `game` | IGDB (`search_games`) | IGDB |
| sin tipo | AniList (`search_anime_manga`) + IGDB | AniList, IGDB |

No se consulta HowLongToBeat en esta ruta.

### 6. Caché

S.7: `cache` (1000, 3600 s) y `negative_cache` (1000, 60 s), clave `query.strip().lower()::tipo|all`.

Nota: la clave está en minúsculas, pero los proveedores reciben la consulta con la capitalización original (`external_search.py:29` y `external_search_service.py:89-100`). Ver H-10.

---

## Ruta 2: GET /api/v1/external/games/playtime

> El tiempo de juego del backend Rust ya no coincide, a propósito, con el de la API Python: sale de IGDB y no de HowLongToBeat (ADR-026).

**Código:** `apps/api/app/routers/external_search.py:32-55`. Servicio: `apps/api/app/services/external_search_service.py:132-148`. Cliente: `apps/api/app/integrations/hltb_client.py`.

### 1. Método, ruta, auth, rate limit

- Método `GET`, ruta `/api/v1/external/games/playtime` (`external_search.py:32`, `main.py:105`).
- Auth: **JWT bearer o device token de Companion** (`external_search.py:35`). Ver S.2.
- Rate limit: **ninguno** (S.3).
- Docstring de la ruta (`external_search.py:38-47`): explica el uso desde el frontend (lazy fetch tras seleccionar un juego en el autocompletado de IGDB, para precargar `progress_total` en horas) y que degrada devolviendo `playtime_hours=None`.

### 2. Query parameters

| Nombre | Tipo | Obligatorio | Default | Validadores | Referencia |
|---|---|---|---|---|---|
| `title` | `str` | sí | — (`Query(...)`) | En el cuerpo: `stripped_title = title.strip()`; si es vacío -> 400. Sin mínimo de longitud ni máximo | `external_search.py:34, 48-53` |

- El servicio recibe `stripped_title` (`external_search.py:55`).

Verificado con `TestClient`:
- `title=` y `title=%20%20` -> 400 `El título del juego es obligatorio`.
- Sin `title` -> 422 `Field required`.
- `title=%20Witcher%203%20` -> 200 con `"title": "Witcher 3"` (recortado).

### 3. Response

Status **200**. Modelo `GamePlaytimeResponse` (`apps/api/app/schemas/external_search.py:23-32`):

| Campo | Tipo | Obligatorio | Default | Línea |
|---|---|---|---|---|
| `title` | `str` | sí | — | `:31` |
| `playtime_hours` | `Decimal \| None` | no | `None` | `:32` |

- `playtime_hours`: duración de la historia principal en horas, con 2 decimales, como **cadena JSON** (verificado: `"51.69"`; test `tests/routers/test_external_search.py:116` lo confirma).
- `None` (JSON `null`) si no hay coincidencia, si falla la consulta o si el tiempo es `0` o negativo.
- Respuesta de error: **no existe**. Fallos y no encontrados devuelven 200 con `playtime_hours: null` (`external_search.py:45-46`).

#### Mapeo (campo a campo)

Cadena de llamadas:
1. `ExternalSearchService.get_game_playtime(title)` (`external_search_service.py:132-148`):
   - `normalized_title = title.strip().lower()` (`:139`) y búsqueda en `game_playtime_cache` (`:140-142`); si hay acierto, **devuelve el objeto cacheado tal cual** (`:142`).
   - Si no: `response = await self.hltb_client.get_main_story_hours(title)` (`:144`), con el título sin normalizar.
   - Guarda `response` en caché con la clave normalizada, **también si `playtime_hours` es `None`** (`:147-148`).
2. `HltbClient.get_main_story_hours(title)` (`hltb_client.py:58-70`):
   - `hours = await asyncio.to_thread(self._search_sync, title)` (`:65`). Excepción -> `hours = None` (`:66-68`).
   - Devuelve `GamePlaytimeResponse(title=title, playtime_hours=_hours_to_decimal(hours))` (`:70`).
3. `HltbClient._search_sync(title)` (`hltb_client.py:43-56`):
   - `results = self._get_client().search(title)` (`:46`). Excepción -> `logger.warning` y `None` (`:47-49`).
   - Sin resultados (`if not results`) -> `None` (`:51-52`).
   - `best = max(results, key=lambda entry: entry.similarity)` (`:54`).
   - `main_story = best.main_story`; devuelve `float(main_story)` o `None` si es `None` (`:55-56`).
4. `_hours_to_decimal(hours)` (`hltb_client.py:21-28`): `None` si `hours is None` o `hours <= 0` (`:23-24`). Si no: `Decimal(str(hours)).quantize(Decimal("0.01"))` (`:26`). Verificado: `51.6949 -> 51.69`, `12.0 -> 12.00`, `0.0 -> None`.

Origen de las horas dentro de la librería (`apps/api/.venv/Lib/site-packages/howlongtobeatpy/JSONResultParser.py:76-77`): `main_story = round(comp_main / 3600, 2)` si la clave `comp_main` existe. Por eso el cliente recibe horas ya redondeadas a 2 decimales (lo que el redondeo de la línea 26 de `hltb_client.py` conserva).

### 4. Errores

| Código | `detail` literal | Condición | Referencia |
|---|---|---|---|
| 400 | `El título del juego es obligatorio` | `title.strip()` vacío | `external_search.py:49-53` |
| 401 | (ver S.2.1) | Auth | `security.py` |
| 422 | `Field required` | Falta `title` | `main.py:73-83` |

- Orden: auth (401) antes de la validación de query (422) y del 400 del cuerpo (verificado).
- **Fallo o no encontrado: no hay error HTTP.** Ver "Comportamiento ante fallo".
- Error no capturado: 500 `"Internal server error"` (`main.py:86-92`).

#### Comportamiento ante fallo

- Excepción dentro de `search()` de la librería: `logger.warning` y `None` (`hltb_client.py:47-49`) -> 200 `playtime_hours: null`.
- Excepción inesperada en `to_thread`: `None` (`hltb_client.py:66-68`).
- **El resultado nulo (incluido un fallo) se cachea 1 hora** (`external_search_service.py:147`). Ver H-3.
- **No hay timeout en el cliente.** `asyncio.to_thread` espera a que la librería termine (H-5).

### 5. Proveedor usado

HowLongToBeat, vía la librería `howlongtobeatpy==1.0.22` (`apps/api/requirements.txt:29-31`, comentario en `:29-30`). Sin API oficial; scraping según `hltb_client.py:3-5`. Detalles en la sección HowLongToBeat.

### 6. Caché

S.7: `game_playtime_cache` (500 entradas, TTL 3600 s), clave `title.strip().lower()`. Guarda también los nulos (`external_search_service.py:63, 139-147`).

---

## Proveedor: AniList

**Archivo:** `apps/api/app/integrations/anilist_client.py`. Usado por `ExternalSearchService` para anime y manga (ruta 1 y enriquecimiento).

### Endpoint y método

- Base: `BASE_URL = "https://graphql.anilist.co"` (`anilist_client.py:79`).
- Método: `POST` a la base, sin path (`anilist_client.py:94-96`).
- Cuerpo JSON: `{"query": <texto de la consulta>, "variables": <dict>}` (`anilist_client.py:96`).
- Cabeceras: ninguna explícita. El `json=` de httpx establece el `Content-Type`.
- Auth: **ninguna**. AniList no requiere API key (`anilist_client.py:76`).
- Cliente HTTP: `httpx.AsyncClient()` nuevo en cada búsqueda (`external_search_service.py:88`).

### Consultas GraphQL (verbatim)

Consulta combinada, usada cuando no hay tipo (`anilist_client.py:18-39`, `SEARCH_QUERY`):

```graphql
query ($search: String) {
  anime: Page(perPage: 5) {
    media(search: $search, type: ANIME, sort: SEARCH_MATCH) {
      title { english romaji }
      seasonYear
      episodes
      genres
      coverImage { large }
    }
  }
  manga: Page(perPage: 5) {
    media(search: $search, type: MANGA, sort: SEARCH_MATCH) {
      title { english romaji }
      startDate { year }
      chapters
      genres
      coverImage { large }
    }
  }
}
```

Variables: `{"search": query}` (`anilist_client.py:164`).

Consulta por tipo, usada con `anime` o `manga` (`anilist_client.py:44-58`, `SEARCH_BY_TYPE_QUERY`):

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

Variables: `{"search": query, "type": "ANIME"}` o `{"search": query, "type": "MANGA"}` (`anilist_client.py:177-179`).

Campos leídos de la respuesta: `data.anime.media[]` y `data.manga.media[]` (combinada, `anilist_client.py:189-195`), `data.Page.media[]` (tipada, `:204-205`), y dentro de cada `media`: `title.english`, `title.romaji`, `seasonYear`, `episodes`, `chapters`, `startDate.year`, `genres`, `coverImage.large` (ver mapeo en Ruta 1).

Notas de la consulta: `sort: SEARCH_MATCH` (`:21, 30, 47`) y `perPage: 5` (`:20, 29, 46`). La consulta combinada pide `episodes` en anime y `chapters` en manga; la tipada pide ambos y `startDate` para los dos tipos, pero el año de anime sale de `seasonYear` (`:220`).

### Reintentos y timeouts

- Timeout por petición: `timeout=5.0` (`anilist_client.py:97`).
- Reintentos: `max_retries = 2` (`:89`), es decir hasta 3 intentos (`:92`).
- Códigos reintentables: `429, 500, 502, 503, 504` (`:112`).
- Con `Retry-After` (`:116-122`): `server_delay = min(float(retry_after), 120.0)`, espera `max(server_delay, delay)`. Un valor no numérico se ignora y se usa backoff (`:121-122`). **No se parsea la forma de fecha HTTP**.
- Sin `Retry-After`: espera `delay` (inicial `0.5` s, `:90`), que se duplica tras cada reintento (`:130`).
- Jitter: `+ random.uniform(0, 0.5)` en el caso HTTP (`:124`). Las esperas por error de red (`:145`) **no** llevan jitter.
- Error de red o timeout (`httpx.RequestError`, `httpx.TimeoutException`, `:139-149`): reintenta, y al agotar devuelve `None`.
- Cualquier otra excepción (incluido error al decodificar JSON): `None` sin reintento (`:150-152`).
- Código no reintentable (4xx distinto de 429, p. ej. 400) o 5xx tras agotar reintentos: `None` (`:133-137`).

### Interpretación de la respuesta

- Status 200 y `body` con `"errors"` pero sin `"data"`: `None` (`anilist_client.py:104-106`).
- Status 200 con `"errors"` y `"data"`: se acepta `data` y se ignoran los errores (`:108-109`).
- Status 200 sin `data` ni `errors`: devuelve `{}` (`:108-109`), que es un éxito sin resultados (ver H-8).
- `data` no es dict: `{}` (`:109`).

### Conversión de errores de parseo

`_parse_combined_response` y `_build_*` (`:185-247`) están **fuera** del `try` de `_post_query`. Un `null` inesperado (p. ej. `title: null`, `coverImage: null`, `anime: null` o `manga: null`) lanza excepción que sale de `search_anime_manga` / `search_by_type` y `asyncio.gather` la recoge como fallo del proveedor (`external_search_service.py:104, 109-111`). Ver H-7.

### Lo que no hace

- No aplica el límite de 90 req/min (`anilist_client.py:76`): solo reacciona a 429.
- No pide `native`, `description`, `format` ni `status`.

---

## Proveedor: IGDB (con Twitch OAuth)

**Archivo:** `apps/api/app/integrations/igdb_client.py`. Usado por `ExternalSearchService` para videojuegos (ruta 1 y enriquecimiento de `game`). Sustituye a RAWG (`igdb_client.py:3`).

### Credenciales

- `IgdbClient(client_id, client_secret)` (`igdb_client.py:44-46`).
- Origen: `settings.igdb_client_id` e `igdb_client_secret` (`dependencies.py:91-94`; `config.py:36-37`).
- Configurado = ambos no vacíos (`igdb_client.py:53-55`). Si no: `search_games` devuelve `[]` sin hacer peticiones (`:114-116`).

### Token OAuth de Twitch

- Endpoint: `TWITCH_TOKEN_URL = "https://id.twitch.tv/oauth2/token"` (`igdb_client.py:24`).
- Método: `POST` (`igdb_client.py:69-70`).
- Parámetros **en la query string**: `client_id`, `client_secret`, `grant_type=client_credentials` (`igdb_client.py:71-75`). Ver H-6.
- Timeout: `10.0` (`igdb_client.py:76`).
- Respuesta usada: `access_token`, `expires_in` (`igdb_client.py:84-86`).
- Caché del token en memoria del proceso: `_access_token`, `_token_expires_at` (`igdb_client.py:48-49`). Expira en `now + max(expires_in - 3600, 0)` (`:87-89`, margen `TOKEN_EXPIRY_MARGIN_SECONDS = 3600`, `:30`).
- Lock de corrutinas `asyncio.Lock()` para evitar carreras (`:51, 63-66`).
- Status distinto de 200: log `warning` con el cuerpo de la respuesta y `None` (`:78-82`).
- `httpx.RequestError`/`TimeoutException` o cualquier excepción: `None` (`:92-97`).
- Si el token es `None`, `search_games` devuelve `None` (`igdb_client.py:118-120`), es decir, fallo del proveedor.

### Búsqueda

- Endpoint: `f"{IGDB_BASE_URL}/games"` con `IGDB_BASE_URL = "https://api.igdb.com/v4"` (`igdb_client.py:25, 131`). Método `POST`.
- Cabeceras (`igdb_client.py:99-104`): `Client-ID: <client_id>`, `Authorization: Bearer <token>`, `Accept: application/json`. No se fija `Content-Type`.
- Cuerpo: **texto plano** (`content=body`, `:133`), no JSON. Consulta Apicalypse verbatim (`igdb_client.py:124-127`):

```text
fields name,slug,first_release_date,genres.name,cover.image_id; search "{query}"; limit 5; where version_parent = null;
```

  `{query}` es la consulta recortada sin escapar (ver H-16). `where version_parent = null` excluye ediciones (comentario en `:122-123`).
- Timeout: `5.0` (`igdb_client.py:134`).
- Status distinto de 200: `None` (`:136-138`).
- Respuesta: lista JSON. Por cada `item`: `name`, `slug`, `first_release_date`, `genres[].name`, `cover.image_id` (`:140-160`).
- Error de red o cualquier excepción (incluido un JSON que no es lista): `None` (`:163-168`).
- Sin reintentos.

### Lo que no hace

- No pide `summary`, `platforms` ni `rating`.
- No pagina: `limit 5` fijo.

---

## Proveedor: HowLongToBeat (librería howlongtobeatpy)

**Archivos:** `apps/api/app/integrations/hltb_client.py` (cliente propio) y `apps/api/.venv/Lib/site-packages/howlongtobeatpy/` (librería, versión `1.0.22`).

### Uso

- Import diferido: `from howlongtobeatpy import HowLongToBeat` dentro de `_get_client` (`hltb_client.py:36-41`, import en `:38`).
- Instancia perezosa, una sola por proceso: `HowLongToBeat()` sin argumentos (`:40`). Sin credenciales ni API key.
- Llamada: `self._get_client().search(title)` (`hltb_client.py:46`), sin modificadores (`SearchModifiers.NONE` por defecto) y con `similarity_case_sensitive=True` por defecto.

### Qué hace la librería (verificado en el código de la librería)

- `HowLongToBeat.__init__(input_minimum_similarity=0.4, input_auto_filter_times=False)` (`HowLongToBeat.py:23`, valores por defecto). El cliente usa los valores por defecto.
- `search(game_name, search_modifiers=NONE, similarity_case_sensitive=True)` (`HowLongToBeat.py:55-56`):
  - Devuelve `None` si el nombre está vacío (`HowLongToBeat.py:64-65`).
  - Llama a `HTMLRequests.send_web_request(game_name, search_modifiers)` (`HowLongToBeat.py:66`). Si el resultado es `None`, devuelve `None` (`:67-69`).
  - Parsea con `JSONResultParser` (`HowLongToBeat.py:121-131`).
- `send_web_request` (`HTMLRequests.py:189-211`):
  - Genera un User-Agent aleatorio por petición (`:199-200`).
  - Pide la URL de búsqueda del sitio (`send_website_request_getcode(False, ...)`, y si falla, `send_website_request_getcode(True, ...)`, `:202-204`).
  - Obtiene un token de autenticación (`send_website_get_auth_token`, `:207-210`).
  - Busca llamadas `fetch` con método POST en scripts `_app-` primero y en todos los scripts después (`HTMLRequests.py:32-61, 348-370`). El GET a `<endpoint>/init?t=<milisegundos>` extrae el token y los campos cuyo nombre contiene `key` y `val`. Sin endpoint descubierto prueba `api/s/init` (`HTMLRequests.py:64-89, 408-438`).
  - Envía `x-auth-token`, `x-hp-key` y `x-hp-val` cuando la inicialización responde 200, además del campo dinámico en el cuerpo de búsqueda (`HTMLRequests.py:102-183`). Conserva el último endpoint descubierto para el POST (`HTMLRequests.py:211-217`).
  - Todas las peticiones HTTP de la búsqueda por título usan `requests` síncrono con `timeout=60` (`HTMLRequests.py:216, 353, 365, 435`).
- `JSONResultParser` (`JSONResultParser.py:22-60`):
  - Filtra por similitud: `similarity >= minimum_similarity` (0.4 por defecto), salvo que `minimum_similarity == 0` (`:30-34, 51-54`).
  - `similarity = max(similar(título, game_name), similar(título, game_alias))` (`:105-109`). Aplica una penalización de 0.1 si el título pedido contiene números como palabras y el candidato no comparte ninguno (`:130-144`).
  - `similar()` usa `difflib.SequenceMatcher` sobre el texto tal cual si `similarity_case_sensitive` es `True`, o en minúsculas si es `False` (`JSONResultParser.py:114, 126-129`). Con el valor por defecto del cliente, **la comparación distingue mayúsculas**.
  - `main_story = round(comp_main / 3600, 2)` si existe `comp_main` (`:76-77`).
- `HowLongToBeatEntry` tiene `similarity = -1` por defecto y `main_story = None` (`HowLongToBeatEntry.py:32, 39`).

### Lo que lee el cliente

- `results` (lista de `HowLongToBeatEntry`), `entry.similarity`, `entry.main_story` (`hltb_client.py:51-56`).
- No lee `main_extra`, `completionist`, `game_id`, `game_name` ni otros campos.

### Timeouts y reintentos

- Cliente: ninguno. `asyncio.to_thread` no tiene límite y el hilo no se cancela.
- Librería: `timeout=60` por petición HTTP (`HTMLRequests.py:216, 318, 353, 365, 435`). Hay reintento de la URL de búsqueda con el otro modo (`HTMLRequests.py:203-204`). No hay bucle de reintentos.
- Errores de la librería: el cliente captura cualquier excepción en `_search_sync` (`hltb_client.py:47-49`) y en `get_main_story_hours` (`:66-68`).

### Respuesta sin coincidencia

- `search` devuelve `None` o lista vacía. Ambos casos dan `None` (`hltb_client.py:51-52`).

---

## Pruebas y fixtures

Archivos de test relevantes: `apps/api/tests/routers/test_external_search.py`, `apps/api/tests/services/test_external_search_service.py`, `apps/api/tests/services/test_catalog_enrichment_service.py`, y `apps/api/tests/routers/test_extension_auth.py` (un caso de playtime con device token).

- **Fixtures grabados (cassettes, JSON, YAML, HAR): NOT FOUND.** `find tests -name "*.json" -o -name "*.yaml" -o -name "*cassette*" -o -name "*.har"` no devolvió nada.
- **Mocks de clientes:** `AsyncMock(spec=AniListClient)`, `AsyncMock(spec=IgdbClient)`, `AsyncMock(spec=HltbClient)` (`tests/routers/test_external_search.py:13-36`, `tests/services/test_external_search_service.py:15-32`). Los resultados son objetos `ExternalSearchResult` construidos a mano.
- **Respuestas HTTP simuladas en línea:** `AsyncMock(spec=httpx.AsyncClient)` y `AsyncMock(spec=httpx.Response)` con `status_code` y `json.return_value` como dict literal (`test_external_search_service.py:181-240` para AniList, `:384-441` para IGDB con `@patch("app.integrations.igdb_client.IgdbClient._get_access_token")` en `:396, 408, 441`).
- **`asyncio.sleep` parcheado** en los tests de reintento: `@patch("asyncio.sleep", return_value=None)` (`:181, 198, 241, 272`).
- **Caché de playtime:** el test usa un objeto falso `type("Resp", (), {...})()` en lugar de `GamePlaytimeResponse` (`test_external_search_service.py:457-472`).

Casos por archivo (nombres de test y línea):

`tests/routers/test_external_search.py`:
- `:65` sin auth -> 401.
- `:70` `q=ab` -> 400 con substring `al menos 3 caracteres` (no compara el `detail` completo).
- `:82` búsqueda válida con resultado mock.
- `:113` `type=manga` propaga a `search_by_type`.
- `:138` `type=foo` -> 422 (solo código, no `detail`).
- `:155` playtime sin auth -> 401.
- `:160` playtime con éxito: `playtime_hours == "51.69"` (`:116`, cadena).
- `:184` playtime no encontrado -> 200 con `null`.
- `:208` `title=` -> 400 (solo código).

`tests/services/test_external_search_service.py`:
- `:51` llama a los clientes en paralelo (con el tipo sin filtro).
- `:71` caché de memoria: segunda búsqueda no llama a clientes.
- `:88`, `:107` anime solo AniList; game solo IGDB.
- `:126` la clave de caché incluye el tipo.
- `:142` fallo parcial devuelve el resto.
- `:159` los fallos no van a la caché positiva, sí a la negativa (la segunda búsqueda no llama a AniList).
- `:182`, `:199` AniList reintenta con 429 (3 intentos, 2 esperas).
- `:242` `Retry-After: 3` como espera mínima.
- `:273` GraphQL errors sin `data` -> `None`.
- `:289` parseo combinado anime + manga.
- `:350` error de red -> `None`.
- `:361` parseo tipado (`search_by_type`).
- `:397` IGDB sin credenciales -> `[]` sin HTTP.
- `:409` parseo de IGDB (name, year, cover, genres, slug).
- `:442` error de red IGDB -> `None`.
- `:457` caché de playtime: una sola llamada a HLTB.
- `:475` playtime nulo.

`tests/services/test_catalog_enrichment_service.py`:
- `:17` genres por título y tipo.
- `:33` `find_genres` pasa `entry_type` a `search` (`:50`). Comentario del test menciona RAWG (`:34`), que ya no se usa.
- `:52` `find_enrichment` devuelve cover.
- `:73` sin match -> vacío.
- `:84` sin match con `find_genres` -> `[]`.
- `:100` excepción en `search` -> vacío.

`tests/routers/test_extension_auth.py:211-216`: playtime con device token (`Authorization: Bearer dt_...`) y servicio falso.

**Cobertura ausente:**
- **No hay test del cliente real de HowLongToBeat.** Solo se usa `AsyncMock(spec=HltbClient)`. `_search_sync`, `_hours_to_decimal` y `get_main_story_hours` no tienen test unitario.
- No hay test de `_build_anime_result` / `_build_manga_result` con campos `null`.
- No hay test de que `search` ignore minúsculas/mayúsculas en la clave (H-10).
- No hay test de que el 400 del `title` y el 422 coincidan literalmente con `detail` (los tests de ruta comparan solo el código, salvo `:70`).

---

## UNCLEAR / NOT FOUND

- **U-1 NOT FOUND:** proveedores Jikan/MAL, RAWG, Kitsu, Steam en código activo. RAWG aparece solo en un `__pycache__` huérfano (`apps/api/app/services/external_clients/__pycache__/rawg_client.cpython-311.pyc`) y en comentarios (`igdb_client.py:3`, `test_catalog_enrichment_service.py:34`). El directorio `apps/api/app/services/external_clients/` no contiene ningún `.py`.
- **U-2 NOT FOUND:** configuración de logging de la aplicación (`logging.basicConfig`, `dictConfig` o `setLevel`) en `apps/api/app`. Esto importa para H-6, porque el nivel del logger `httpx` determina si la URL con secretos aparece en los logs.
- **U-3 UNCLEAR:** comportamiento real de AniList, IGDB, Twitch y HowLongToBeat. No se hizo ninguna llamada de red y no hay fixtures grabados. Las formas de respuesta vienen de los tests con mocks y del código.
- **U-4 UNCLEAR:** límite real de AniList. El código solo reacciona a 429 (`anilist_client.py:112`). No se sabe si AniList devuelve `Retry-After` en formato fecha.
- **U-5 UNCLEAR:** comportamiento de HowLongToBeat cuando el sitio bloquea (Cloudflare, según `hltb_client.py:7-8`). El comentario dice que `async_search()` "se cuelga"; no se comprobó.
- **U-6 RESUELTO:** `ANIME` da 422. El enum es sensible a mayúsculas.
- **U-7 RESUELTO:** `EntryCreate` recorta el título antes de insertarlo (`apps/api/app/schemas/entry.py:70-78`). El background recibe `created.title` (`apps/api/app/routers/entries.py:126-137`).
- **U-8 NOT FOUND:** límite de tiempo global para `/external/search` y `/external/games/playtime` (ni en ruta ni en servicio).
- **U-9 NOT FOUND:** variables de entorno de AniList, HowLongToBeat o timeouts configurables.
- **U-10 RESUELTO:** `apps/api/.env.example:75-76` confirma `IGDB_CLIENT_ID` e `IGDB_CLIENT_SECRET`. El arnés los configura con valores sintéticos.

---

## Hallazgos

Comportamiento que parece un error o un riesgo. No son cambios de contrato, pero el port debe decidir si los replica o los corrige. Todo se basa en lectura de código y en las verificaciones indicadas.

- **H-1 (caché negativa devuelve vacío durante 60 s).** Tras un fallo parcial, la primera búsqueda devuelve los resultados de los proveedores que sí respondieron (`external_search_service.py:117-130`). Las búsquedas siguientes con la misma clave, durante 60 s, devuelven `{"results": []}` sin consultar proveedores (`:82-84`). Un fallo de AniList hace que una búsqueda de anime desaparezca durante un minuto. Lo mismo afecta al enriquecimiento de creación e importación, que recibe `[]` y no crea géneros ni portada (S.9). Está confirmado por `test_search_failures_are_not_cached` (`tests/services/test_external_search_service.py:159-180`).
- **H-2 (fallos invisibles para el cliente).** `ExternalSearchResponse` no tiene campo de avisos ni de estado por proveedor (`schemas/external_search.py:19-20`). Un timeout de AniList devuelve 200 con resultados parciales o vacíos, indistinguibles de "sin resultados". El importador sí devuelve `warnings`; esta ruta no.
- **H-3 (fallo de HowLongToBeat cacheado 1 hora).** `get_main_story_hours` nunca lanza (`hltb_client.py:58-70`), así que un fallo transitorio devuelve `None` y `get_game_playtime` lo guarda 1 hora (`external_search_service.py:147-148`). La búsqueda de proveedores tiene negativa de 60 s; el playtime no tiene equivalente. El comentario de `:146` dice que la intención es no repetir peticiones vacías, pero no distingue fallo de "no encontrado".
- **H-4 (clave de playtime sin distinguir mayúsculas, pero la librería sí distingue).** La clave es `title.strip().lower()` (`external_search_service.py:139`). El cliente llama a `search(title)` con `similarity_case_sensitive=True` por defecto (`hltb_client.py:46`, `HowLongToBeat.py:55-56`), y la similitud de `difflib` es sensible a mayúsculas (`JSONResultParser.py:114, 126-129`). "witcher 3" y "Witcher 3" pueden dar resultados distintos, pero comparten entrada de caché. Además, el cache hit devuelve el objeto guardado (`:142`), así que el `title` de la respuesta es el de la primera petición, no el de la actual.
- **H-5 (HowLongToBeat sin timeout propio y bloqueante).** `asyncio.to_thread` no tiene timeout (`hltb_client.py:65`). La librería usa `requests` con `timeout=60` por petición y hace varias peticiones secuenciales (`HTMLRequests.py:202-211, 216`). La petición HTTP del usuario puede tardar minutos sin cortarse, y el hilo sigue ejecutándose aunque el cliente se desconecte.
- **H-6 (IGDB: secreto en la query string del token).** `client_id` y `client_secret` van como parámetros de URL en `POST https://id.twitch.tv/oauth2/token` (`igdb_client.py:69-75`). Si algún día el logger `httpx` pasa a INFO, cada petición de token registra la URL con el secreto. No hay configuración de logging en la app (U-2). Mover las credenciales al cuerpo `application/x-www-form-urlencoded` lo evitaría.
- **H-7 (un parseo inesperado tira todo el proveedor).** `_build_anime_result` y `_build_manga_result` llaman `item.get("title", {}).get(...)` y `item.get("coverImage", {}).get("large")` (`anilist_client.py:213-221, 229-242`). Si AniList devuelve `"title": null` o `"coverImage": null`, lanza `AttributeError`. Esa excepción no pasa por el `try` de `_post_query` (`:81-152`), sale de `search_anime_manga` y `asyncio.gather` la trata como fallo del proveedor (`external_search_service.py:104, 109-111`). Resultado: se pierden todos los resultados de AniList y se activa la caché negativa de H-1. Es un riesgo de lectura (no se probó con respuestas reales).
- **H-8 (éxito sin datos en AniList).** Si la respuesta es 200 sin `data` ni `errors`, `_post_query` devuelve `{}` (`anilist_client.py:108-109`). Esto cuenta como éxito con cero resultados y se guarda en la caché positiva durante 1 hora (`external_search_service.py:123-124`). Los errores GraphQL con `data` presente se aceptan en silencio (`anilist_client.py:104-109`).
- **H-9 (4xx de AniList sin reintento y sin error visible).** Un 400 por consulta inválida devuelve `None` sin reintento (`anilist_client.py:133-137`) y se trata como fallo. Lo mismo sucede si la consulta cambia en el proveedor. El fallo no llega al cliente (H-2).
- **H-10 (capitalización: clave en minúsculas, proveedores con el original).** La clave de caché usa `query.strip().lower()` (`external_search_service.py:69, 73`), pero los clientes reciben `query` sin normalizar (`:89-100`). Si AniList o IGDB devuelven resultados distintos según la capitalización, el primero que llegue fija el resultado de todas las variantes durante 1 hora.
- **H-11 (sin límite de longitud en `q` ni en `title`).** Solo hay mínimo de 3 caracteres en `q` (`external_search.py:21-27`). Ni `q` ni `title` tienen máximo (`:14, 34`). La cadena llega al cuerpo JSON de AniList, al cuerpo de texto plano de IGDB y a la librería de HowLongToBeat.
- **H-12 (sin rate limit y con amplificación).** Ninguna de las dos rutas tiene límite (S.3). Una búsqueda sin tipo que no está en caché hace hasta 3 POST a AniList (con reintentos), más IGDB (token y búsqueda). La playtime hace scraping HTTP de varias peticiones. La caché negativa de 60 s limita algo los reintentos, pero las búsquedas nuevas siguen siendo salidas externas sin límite por usuario.
- **H-13 (device token: lectura con escritura revertida).** Cada petición autenticada con device token ejecuta `update_last_used` y calcula una expiración a 90 días (`security.py:204-206`). La sesión de estas rutas se cierra sin confirmar el `UPDATE`.
- **H-14 (playtime: "no encontrado" y "error" son lo mismo).** La ruta devuelve 200 con `null` en ambos casos (`external_search.py:45-46`). El frontend no puede distinguir "no existe en HLTB" de "HLTB caído". Es un diseño deliberado según el docstring, pero el port debe conservarlo para no cambiar el contrato.
- **H-15 (la similitud la decide la librería).** El cliente toma el mayor `similarity` (`hltb_client.py:54`), pero la librería ya filtra por 0.4 (`JSONResultParser.py:54`). Un juego con nombre parecido pero distinto (p. ej. secuela) puede devolver las horas de otro título si supera 0.4. No hay control del cliente sobre ese umbral.
- **H-16 (IGDB: consulta Apicalypse sin escapar).** El título va dentro de comillas sin escapar: `search "{query}";` (`igdb_client.py:126`). Una comilla doble rompe la consulta, la respuesta no es 200 y `search_games` devuelve `None` (`:136-138`), que se trata como fallo (H-1). Un `;` también altera la consulta (cláusulas adicionales).
- **H-17 (token de IGDB que caduca al instante).** Si Twitch no devuelve `expires_in`, `int(body.get("expires_in", 0))` da `0` y `_token_expires_at = now + max(0 - 3600, 0) = now` (`igdb_client.py:86-89`). El token se pide otra vez en cada búsqueda. No es un fallo de Twitch, pero multiplica las peticiones al token.
- **H-18 (cliente HTTP nuevo por búsqueda).** `httpx.AsyncClient()` se crea en cada llamada a `search` (`external_search_service.py:88`), sin reutilizar conexiones entre búsquedas.
- **H-19 (log con texto de búsqueda).** `ThreadSafeCache.get` registra `Cache hit: '<clave>'` en INFO, y la clave contiene el texto que escribió el usuario (`external_search_service.py:39`). También se registra `Negative cache hit` (`:83`).
- **H-20 (inicialización perezosa no segura en hilos).** `HltbClient._get_client` crea la instancia sin lock (`hltb_client.py:36-41`). Dos hilos pueden crear dos instancias. Es inocuo (la librería no guarda estado relevante entre llamadas), pero no es lo que sugiere el comentario de hilos de `external_search_service.py:21-27`.
- **H-21 (enriquecimiento: coincidencia exacta solo entre los 5 primeros).** `find_enrichment` exige igualdad de título en minúsculas (`catalog_enrichment_service.py:47`) y solo mira los resultados que devuelve `search`, que son como mucho 5 por proveedor (Ruta 1, sección 3). Una obra cuyo título exacto no está entre los primeros 5 no recibe géneros ni portada. Es un diseño, pero conviene conservarlo tal cual.
- **H-22 (diferencia de alcance del enriquecimiento entre creación e importación).** La creación (`entries.py:58`) usa `find_genres` y solo guarda géneros. La importación (`import_service.py:238-245`) usa `find_enrichment` y guarda géneros y portada. Así, una entrada creada a mano no recibe portada automática.
- **H-23 (tests que no fijan el contrato de error).** Los tests de ruta comparan solo el código en los casos 400 y 422 (`tests/routers/test_external_search.py:138-153, 208`), salvo el substring de `:70`. No hay test del `detail` completo ni del 401 de device token inválido (salvo los casos de `test_extension_auth.py`).
- **H-24 (cobertura del cliente de HowLongToBeat).** No hay test unitario de `hltb_client.py` (ver "Cobertura ausente"). Un cambio en la librería (p. ej. el nombre de `main_story` o `similarity`) no lo detectaría ningún test.
- **H-25 (restos sin código fuente).** `apps/api/app/services/external_clients/__pycache__/` tiene `anilist_client.cpython-311.pyc` y `rawg_client.cpython-311.pyc` sin fuente. No afecta al runtime, pero puede confundir a quien busque el código del cliente AniList en esa ruta.
