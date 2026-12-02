# [REFACTOR] Portar la búsqueda externa y el enriquecimiento a Rust

> **Estado:** completada
> **Prioridad:** alta
> **Dependencias:** [Importación](REFACTOR-rust-importacion.md), cuenta, colección y PostgreSQL

## Contexto

FastAPI consulta AniList e IGDB para el autocompletado y el enriquecimiento de entradas. El tiempo de juego se pide por separado a HowLongToBeat. Rust tenía pendiente la conexión con el catálogo tras insertar una entrada.

## Objetivo

Portar `GET /api/v1/external/search`, `GET /api/v1/external/games/playtime` y el enriquecimiento posterior al alta de colección e importación. Verificar el contrato HTTP, las peticiones a proveedores y los efectos sobre el esquema PostgreSQL compartido.

## Especificación

El [contrato Python](../migration/contracts/external-search.md) referencia el código de las rutas, los clientes y el servicio. Se corrigieron la persistencia de la escritura de dispositivo, el mecanismo de descubrimiento de HowLongToBeat y las referencias de configuración de IGDB.

## Test design

| Caso | Test ejecutable | Nivel |
| --- | --- | --- |
| TC-01 · JWT, dispositivo activo, expirado, pendiente o revocado, precedencia y mensajes 400/401/422 | `external_search_parity.py` · `exercise` | HTTP |
| TC-02 · El token de dispositivo ejecuta la renovación y la sesión revierte la escritura | `external_search_parity.py` · trigger y secuencia | PostgreSQL |
| TC-03 · Búsqueda combinada y filtrada, orden estable, duplicados, mapeo, token y caché positiva | `external_search_parity.py` · `exercise` | HTTP y tráfico local |
| TC-04 · Resultados parciales, caché negativa, sin datos, GraphQL inválido, HTTP 400, 429 y timeout | `external_search_parity.py` · `exercise` | HTTP y tráfico local |
| TC-05 · Descubrimiento en dos pasadas, inicialización, alias, redondeo, fallo y vacío cacheados | `external_search_parity.py` · `exercise` | HTTP y tráfico local |
| TC-06 · Scripts HTML, similitud y empates, datos ausentes e ítems inválidos | `hltb_tests.rs` · tres tests | Unitaria |
| TC-07 · Géneros normalizados en segundo plano, portada original conservada | `collection_parity.py` · alta de colección | HTTP y PostgreSQL |
| TC-08 · Géneros y portada si hay coincidencia exacta en importación, ausencia de eventos | `import_parity.py` · `execute_cases` | HTTP y PostgreSQL |
| TC-09 · Progreso, cuenta, colección, perfil, avatares, estadísticas e importación | `run_parity.sh` · regresión completa | HTTP, PostgreSQL y disco |

## Decisiones técnicas

Axum autentica con el verificador flexible y valida la query antes de llamar al servicio. El servicio comparte cachés acotadas por proceso y combina resultados de los clientes HTTP. Para enriquecer, busca por tipo y contrasta el título antes de pasar un `EntryUpdate` al repositorio. El alta confirma primero y enriquece mediante una tarea independiente. La importación confirma cada inserción y espera el enriquecimiento antes de pasar a la siguiente. [ADR-019](../../memory-bank/decisions.md#adr-019)

HowLongToBeat sigue el flujo síncrono de `howlongtobeatpy` 1.0.22 con I/O asíncrona en Rust. Usa `scraper` para leer el HTML y la misma forma de búsqueda de llamadas POST en JavaScript. El arnés aplica a FastAPI las URLs de prueba y usa clientes reales en ambos servidores.

## Tareas técnicas

- [x] Contrastar el inventario con el código Python y la librería instalada.
- [x] Portar los handlers, el servicio, los clientes y el enriquecimiento.
- [x] Añadir fixtures locales para los cuatro endpoints de proveedor y pruebas del parser.
- [x] Verificar la paridad del tramo y la regresión completa.

## Criterios de aceptación

- Las respuestas HTTP conservan los estados, mensajes y campos de FastAPI.
- La comparación comprueba el enriquecimiento en PostgreSQL y las peticiones hechas a proveedores.
- La regresión y las comprobaciones de formato, linter y tests pasan en Docker.

## Resultados

| Comando | Resultado |
| --- | --- |
| `bash scripts/migration/run_parity.sh entries_parity.py collection_parity.py account_parity.py profile_stats_parity.py import_parity.py external_search_parity.py` | 839 comprobaciones. Progreso 117, colección 213, cuenta 144, perfil y estadísticas 203, importación 117 y búsqueda externa 45. |
| `cargo test --lib hltb` | Actualizó el lockfile y pasaron los 3 tests de HowLongToBeat. |
| `cargo fmt -- --check` | Correcto. |
| `cargo clippy --locked --all-targets -- -D warnings` | Correcto. |
| `cargo test --locked --all-targets` | 28 aprobados, incluidos 2 de Bedrock. |
| `cargo test --locked --doc` | 1 aprobado. |

Cargo se ejecutó vía `scripts/migration/cargo.sh` con `--manifest-path apps/api-rust/Cargo.toml`.

## Notas técnicas

| Hallazgo | Comportamiento del port |
| --- | --- |
| H-1 y H-2 | La primera respuesta ante un fallo parcial conserva los resultados disponibles con 200. Las siguientes devuelven vacío durante 60 s para la misma clave. |
| H-3, H-4 y H-14 | La caché de playtime guarda durante una hora también los fallos y los resultados vacíos. Conserva el título de la primera petición. |
| H-5 | Rust añade un presupuesto total de 30 s para el flujo HTTP. Usa un User-Agent fijo de navegador y peticiones asíncronas. |
| H-6 | Twitch recibe las credenciales en la query. Rust solo registra el proveedor cuando falla una búsqueda. |
| H-7 | Un ítem inválido descarta todos los resultados de ese proveedor. |
| H-8 y H-9 | AniList sin datos ni errores se trata como éxito vacío y con datos acepta errores GraphQL. Un 400 se trata como fallo sin reintentos. |
| H-10 | La caché normaliza la clave y la petición conserva la capitalización original. |
| H-11 y H-12 | Se conservan la ausencia de longitud máxima, la ausencia de cuota por usuario y el número de intentos por proveedor. |
| H-13 | Se ejecuta el `UPDATE` y se revierte al cerrar la transacción, como en FastAPI. |
| H-15 | Se usa el mayor valor de similitud por nombre o alias, con umbral de 0.4 y desempate por orden del proveedor. |
| H-16 y H-17 | IGDB conserva Apicalypse literal. Con `expires_in` ausente se usa el token para la petición actual y se vuelve a pedir en la siguiente. |
| H-18 | Se crea un cliente HTTP por búsqueda sin caché y se comparte en la llamada combinada. |
| H-19 | Rust omite las claves y los textos de búsqueda en los logs de caché. |
| H-20 | Rust crea el cliente de HowLongToBeat junto al servicio y sincroniza el endpoint de búsqueda descubierto. |
| H-21 y H-22 | Se usa el primer título idéntico ignorando mayúsculas, dentro del resultado del proveedor y del tipo pedido. El alta escribe géneros. El importador escribe géneros y portada. |
| H-23 y H-24 | El arnés captura `detail` y los errores de dispositivo. El parser de HowLongToBeat tiene tests de HTML y JSON. |
| H-25 | Los restos históricos no participan en el port. |

U-6 queda resuelto por el 422 para `ANIME`. U-7 se verifica al crear con espacios y enriquecer el título recortado. U-10 queda resuelto por `apps/api/.env.example` y las credenciales sintéticas del arnés. U-3, U-4 y U-5 siguen abiertos para proveedores reales. AniList interpreta valores numéricos de `Retry-After` y usa el backoff ante fechas HTTP. U-1, U-2, U-8 y U-9 describen la ausencia de esos componentes en FastAPI.

HowLongToBeat depende del HTML, del JavaScript, de los campos de inicialización y de las protecciones del sitio. El arnés caracteriza respuestas locales. Los timeouts de 5 s y 10 s de Rust son por petición completa, mientras que HTTPX aplica esos valores por operación de red. Ante errores de infraestructura, Rust devuelve el `500` JSON controlado de `ApiError`. El valor PostgreSQL de géneros se compara como JSON deserializado porque los serializadores eligen representaciones diferentes para los caracteres Unicode.
