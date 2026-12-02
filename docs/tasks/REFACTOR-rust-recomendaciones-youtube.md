# [REFACTOR] Portar recomendaciones y descubrimiento de YouTube a Rust

> **Estado:** completada
> **Prioridad:** alta
> **Dependencias:** [Importación](REFACTOR-rust-importacion.md), [catálogo](REFACTOR-rust-busqueda-externa.md), JWT y PostgreSQL.

## Contexto

FastAPI genera recomendaciones a partir de la colección y extrae menciones a partir de vídeos de YouTube. Ambas rutas consumen JSON de un LLM, con configuración distinta por ruta.

## Objetivo

Portar `POST /api/v1/recommendations/generate` y `POST /api/v1/discover/youtube/analyze`. Conservar la respuesta HTTP, las lecturas según el propietario y el comportamiento ante fallos de proveedor.

## Especificación

El [contrato Python](../migration/contracts/recommendations-youtube.md) cita los handlers, servicios, repositorios y SDK instalados. Se corrigieron la precedencia de la decodificación JSON, el discovery estático, los timeouts y el error de construcción de OpenAI con clave vacía.

## Test design

| Caso | Test ejecutable | Nivel |
| --- | --- | --- |
| TC-01 · JWT obligatorio, rechazo de dispositivo y precedencia del JSON roto | `recommendations_youtube_parity.py` · `exercise` | HTTP y PostgreSQL |
| TC-02 · Configuración inválida, clave vacía y validación de cuerpos | `exercise`, `recommendation_cases`, `youtube_cases` | HTTP |
| TC-03 · Métricas, prompts, Unicode, colección vacía, límite antes de validar y filtro de entrada | `recommendation_cases` | HTTP, PostgreSQL y tráfico local |
| TC-04 · Primer match exacto, URL AniList y ambas URL IGDB, fallo parcial y caché de catálogo | `recommendation_cases` | HTTP y tráfico local |
| TC-05 · Fallos OpenAI y Bedrock, elección del modelo y firma con la credencial de cada ruta | `recommendation_cases`, `bedrock_recommendation_cases`, `llm_bedrock.rs` | HTTP y SDK local |
| TC-06 · Canal directo, handle y fallback, username, caché por petición, vacío y 204, JSON inválido, HTTP, cuota y timeout | `youtube_cases` | HTTP y tráfico local |
| TC-07 · Consentimiento, subtítulos manuales sobre generados, corte Unicode y fallback por timeout o XML roto | `youtube_cases`, dos tests de `youtube_transcript.rs` | HTTP y unitaria |
| TC-08 · Fallo Bedrock con 200 vacío, 400 con valores rechazados, URL normalizada, duplicados y primeras 1000 entradas | `youtube_cases` | HTTP y PostgreSQL |
| TC-09 · Lectura sin mutaciones y regresión de las rutas anteriores | `collection_state`, `run_parity.sh` | HTTP, PostgreSQL y disco |

## Decisiones técnicas

Axum decodifica el cuerpo y autentica al usuario antes de resolver los clientes y validar los campos. Recomendaciones lee la colección desde el repositorio, invoca `JsonLlm` y enriquece cada coincidencia con el servicio de catálogo compartido. YouTube obtiene los vídeos y transcripciones, invoca Bedrock, y consulta títulos en PostgreSQL cuando hay menciones válidas. Las dos rutas son de solo lectura.

`JsonLlm::invoke_json` mantiene su firma y el parseo de delimitadores Markdown. El constructor de YouTube usa la cadena AWS y el modelo Bedrock compartido. El constructor usado por recomendaciones e importación aplica primero el par de credenciales explícitas y omite el token de sesión en ese caso, como el singleton de Python. El error conserva el código de servicio Bedrock para reproducir los 503 de recomendaciones. [ADR-019](../../memory-bank/decisions.md#adr-019)

Data API usa un timeout total por GET de 60 s. El flujo de transcripción tiene 15 s por vídeo, incluidos el diálogo de consentimiento y la descarga de la pista. Los clientes usan I/O asíncrona y el orden secuencial de FastAPI. El parser XML usa `roxmltree`. `html-escape` decodifica entidades HTML en la página y en el texto XML.

## Tareas técnicas

- [x] Contrastar el inventario con el código Python y las librerías instaladas.
- [x] Portar handlers, servicios, lecturas y clientes.
- [x] Extender los proveedores simulados y escribir los casos de paridad y los tests del parser.
- [x] Completar la regresión y las comprobaciones de configuración alternativa.

## Criterios de aceptación

- Las rutas conservan sus respuestas y el aislamiento de las lecturas por usuario.
- Los fixtures comprueban el contenido de las llamadas al LLM y el tráfico de YouTube y del catálogo.
- El tramo y las regresiones pasan junto a fmt, clippy y los tests de Rust en Docker.

## Resultados

Los comandos de Cargo se ejecutan con `scripts/migration/cargo.sh` y `--manifest-path apps/api-rust/Cargo.toml`.

| Comando | Resultado |
| --- | --- |
| `run_parity.sh recommendations_youtube_parity.py` sobre el código previo al port | Rojo, 404 en el primer POST de recomendaciones en Rust. |
| `run_parity.sh recommendations_youtube_parity.py` con los casos extra de Data API | Rojo inicial, Rust devolvía 400 ante un 204 que FastAPI interpreta como vacío. |
| `run_parity.sh recommendations_youtube_parity.py` | 49 comprobaciones iniciales aprobadas. |
| `run_parity.sh entries_parity.py collection_parity.py account_parity.py profile_stats_parity.py import_parity.py external_search_parity.py recommendations_youtube_parity.py` | 890 comprobaciones. Progreso 117, colección 213, cuenta 144, perfil y estadísticas 203, importación 117, catálogo 45 y recomendaciones y YouTube 51. |
| `GLYPHLOG_PARITY_LLM_MODE=bedrock run_parity.sh recommendations_youtube_parity.py` | 35 comprobaciones aprobadas. Incluye la diferencia de firma AWS entre las rutas, throttling, rechazo y código de servicio desconocido. |
| `GLYPHLOG_PARITY_LLM_MODE=invalid run_parity.sh recommendations_youtube_parity.py` | 29 comprobaciones aprobadas. Incluye el 500 de configuración de recomendaciones y las respuestas de YouTube con Bedrock. |
| `GLYPHLOG_PARITY_LLM_MODE=no-key GLYPHLOG_PARITY_YOUTUBE_MODE=unconfigured run_parity.sh recommendations_youtube_parity.py` | 9 comprobaciones aprobadas. Incluye el 500 de OpenAI y el 503 de YouTube antes de validar el esquema. |
| `cargo test --lib youtube_transcript` | Actualizó el lockfile. La repetición con `--locked` aprobó los dos casos de HTML/XML. |
| `cargo fmt -- --check` | Correcto. |
| `cargo clippy --locked --all-targets -- -D warnings` | Correcto. |
| `cargo test --locked --all-targets` | 30 aprobados, incluidos dos con Bedrock local. |
| `cargo test --locked --doc` | 1 aprobado. |

Una ejecución con comprobaciones de Cargo simultáneas registró `AssertionError: 23` en la aserción de 19 llamadas del fixture de importación. En esa misma ejecución pasaron las 51 comprobaciones del tramo ampliado. La repetición aislada aprobó las 890 comprobaciones.

## Notas técnicas

| Hallazgo | Comportamiento del port | Mejora futura |
| --- | --- | --- |
| H-01 | Usa las primeras 1000 entradas por fecha ascendente. | Cruzar títulos sobre toda la colección. |
| H-02 | Un fallo de Bedrock, JSON roto o respuesta con otro tipo produce 200 vacío. | Señalar el fallo del proveedor al cliente. |
| H-03 | Un error HTTP de Data API, incluida la cuota, omite ese canal. | Identificar cuotas y estados recuperables. |
| H-04 | Existe caché de listados de vídeos dentro de la petición. | Compartir la caché con TTL y tamaño acotados entre peticiones. |
| H-05 | Recomendaciones usa credenciales explícitas si hay un par completo, y YouTube usa la cadena AWS. Comparten modelo y región. | Unificar la política de credenciales. |
| H-06 | YouTube usa Bedrock con cualquier `AI_COMPLETION_PROVIDER`. | Configurar el proveedor de esta ruta. |
| H-07 | Se conserva el orden de llamadas con I/O asíncrona. | Medir y acotar el fan-out de la extracción. |
| H-08 | Un rating inválido causa el 400 de toda la petición. | Validar y descartar la mención individual. |
| H-09 | Un fallo de dependencia genera el 500 controlado `Internal server error`. | Dar un diagnóstico de disponibilidad fuera de la respuesta pública. |
| H-10 | El 400 de YouTube incluye los valores rechazados del JSON del LLM. El 503 de Bedrock puede incluir el código de AWS. | Definir un formato de error sin valores de entrada ni mensajes del proveedor. |
| H-11 | Valida después de cortar a `limit`, con resultado potencialmente más corto. | Validar antes del corte. |
| H-12 | Filtra el contexto por tipo y conserva los tipos válidos devueltos por el LLM. | Aplicar el tipo pedido a las recomendaciones. |
| H-13 | Invoca el LLM incluso con colección vacía. | Fijar y comunicar un mínimo de entradas. |
| H-14 | Usa el UUID autenticado, sin exponer procedencia en la respuesta. | Alinear en Python la anotación con el valor que entrega la dependencia. |
| H-15 | Mantiene la consulta IGDB y los slugs literales del catálogo. | Escapar Apicalypse y codificar segmentos de URL. |
| H-16 | Los prompts interpolan títulos, géneros y transcripciones como en Python. | Delimitar datos de terceros y evaluar entradas adversariales. |
| H-17 | Mantiene JWT como única barrera de petición. | Definir límites de consumo por usuario. |
| H-18 | Enriquece cada recomendación en serie y carece de timeout global. | Presupuestar la latencia del enriquecimiento. |
| H-19 | `metadata.model` proviene de Bedrock con cualquier proveedor y `tokens_used` es nulo. | Informar del proveedor efectivo y los tokens usados. |
| H-20 | YouTube devuelve cero tokens y URLs de catálogo nulas. | Incorporar las métricas y el enriquecimiento cuando se definan. |
| H-21 | `publishedAfter` acaba en `Z`. `analyzed_at` expresa UTC en ISO 8601 sin zona. | Adoptar timestamps con zona en una revisión del contrato. |
| H-22 | Conserva menciones duplicadas y las cuenta individualmente. | Definir agrupación de menciones por obra. |
| H-23 | Cruza títulos por minúsculas, independientemente del tipo. | Comparar tipo e identidad de catálogo. |
| H-24 | Trunca a 10 000 caracteres al leer y a 2000 al construir el prompt. | Consolidar los límites con los requisitos de consumo. |
| H-25 | Ambas rutas requieren JWT y rechazan el token de dispositivo antes de consultar proveedores. | Revisar el acceso de Companion si lo requiere el producto. |

U-01, U-03, U-04, U-05, U-07 y U-10 quedan caracterizados por la librería y el arnés. U-06, U-08 y U-09 documentan la ausencia de timeout global y de medición de cuota y el default Bedrock. U-02 conserva la diferencia potencial de políticas y backoff entre botocore y el SDK Rust.

FastAPI construye un cliente OpenAI por petición. Rust reutiliza el cliente de importación y recomendaciones para la configuración del proceso. Rust también puede diferir en los diagnósticos de parsers para entradas malformadas exóticas y en los errores no modelados del SDK. El parser de transcripciones depende de los delimitadores del HTML, de la pista con URL utilizable, del formato XML y de las protecciones de acceso de YouTube. Las pruebas usan páginas representativas locales. Quedan fuera las variantes de entidades HTML que decodifica `html.unescape` y las cookies auxiliares que el navegador o el sitio puedan requerir además de `CONSENT`.
