# [REFACTOR] Portar GlyphAI a Rust

> **Estado:** implementada y verificada localmente; paridad estricta pendiente en los casos indicados abajo  
> **Prioridad:** alta  
> **Dependencias:** [Recomendaciones y YouTube](REFACTOR-rust-recomendaciones-youtube.md), [cutover](SETUP-rust-cutover.md).

## Contexto y objetivo

El cutover anterior dejó las seis rutas de `/api/v1/ai/` en FastAPI. T8 mueve el chat, el listado/detalle/borrado de conversaciones, las recomendaciones y el análisis de YouTube a Axum. Alembic sigue siendo la autoridad del esquema y Python queda como imagen para migraciones puntuales y reversión.

## Especificación y test design

El [contrato contrastado con FastAPI](../migration/contracts/glyphai.md) cubre el HTTP público, la persistencia, los prompts y los casos límite. El arnés usa dos bases gemelas y un Bedrock local que codifica tramas AWS event-stream con prelude, cabeceras y ambos CRC32. `reference.py` configura el transporte de FastAPI sin cambiar su aplicación.

| Caso | Test ejecutable | Verifica |
| --- | --- | --- |
| TC-01 · Chat, éxito y varias herramientas | `glyphai_parity.py` · `chat`, `exercise`: `simple`, `one`, `many`, `create` | Cabeceras, marcos SSE exactos, resultado por herramienta, orden del lote en Bedrock y persistencia |
| TC-02 · Fallo, timeout y desconexión | `exercise`: `mid-error`, `timeout`, `disconnect` | Error SSE sin `[DONE]`; parcial si falla el proveedor después de texto; solo `user` si el cliente se desconecta durante la generación |
| TC-03 · Historial y RAG | `exercise`: `wire_settings`, `wire_history`, `wire_context`; `glyphai_prompt::tests::context_preserves_python_cap_and_original_count` | Anthropic Messages, temperatura ausente, 1024 tokens, roles y contexto literal; límite de 12 000 caracteres, incluso con Unicode |
| TC-04 · Contrato HTTP y conversaciones | `exercise`: JWT inválido y token de dispositivo, JSON inválido, listado paginado, acceso ajeno, borrado | Precedencia de errores, `404` ante acceso ajeno, `204` y cascada, exclusión de conversaciones vacías |
| TC-05 · Recomendaciones | `exercise`: mínimo estricto, `content_case("recommendations", ...)` | Mínimo de 5 entradas totales y 1 del tipo; trigger solo en conversación nueva, texto y metadata `recommendations` |
| TC-06 · YouTube | `exercise`: `content_case("youtube", ...)`, `bedrock-error`, `bad-rating` | Trigger en cada petición, metadata `suggestions`, `200` vacío por fallo de Bedrock y `400` por rating inválido |
| TC-07 · H-01 | `exercise`: `update`; `one` y `many` comparan el UUID normalizado | `search_collection` entrega el `entry_id` real; el proveedor local lo usa en `update_entry` y PostgreSQL confirma la mutación |
| TC-08 · H-09 | `exercise`: `infinite` | Con presupuesto 5, tres invocaciones al modelo, dos lotes ejecutados y salida bien delimitada con persistencia |
| TC-09 · Búsqueda y validación de herramientas | `exercise`: `empty`, `invalid-tool`, `unknown-tool` | Búsqueda sin coincidencias propias, argumento obligatorio y nombre desconocido |
| TC-10 · Regresión y reversión | `run_parity.sh` con ocho scripts; Compose prod aislado con/sin `docker-compose.rollback.yml` | API previa intacta y chat SSE por nginx en Rust → FastAPI → Rust sobre el mismo JWT y PostgreSQL |

## Decisiones técnicas

El handler autentica y valida antes de delegar. El servicio guarda el último mensaje como `user`, construye el contexto desde el repositorio y ejecuta modelo → herramientas → modelo sin LangGraph. Configuración de chat: `InvokeModelWithResponseStream`, Anthropic Messages, la misma región/modelo y las credenciales de `ChatBedrock`. Las recomendaciones y YouTube reutilizan `JsonLlm`.

- **H-01:** añade ` — entry_id: <uuid>` en cada resultado de búsqueda y una sola frase a la descripción para explicar su uso; no amplía el conjunto de herramientas.
- **H-09:** aplica el presupuesto de pasos de LangGraph (10 007 por defecto). Al alcanzarlo, Rust envía como `delta` el texto interno `Sorry, need more steps to process this request.`, emite `[DONE]` y guarda ese delta. FastAPI, en el caso probado, solo expuso el error SSE genérico del límite. Desde ADR-022 el tope es de 20 pasos y el texto está en español.
- **ADR-023:** `create_entry` y `update_entry` ya no escriben: preparan una propuesta que el usuario guarda o descarta. El arnés de paridad no cubre esa diferencia con FastAPI.

Los frames son `data: …\n\n`. El primer objeto es `{"conversation_id": ...}`; se siguen `{"delta": ...}` y `{"tool": ...}`. Con el cliente conectado, un fallo durante la generación emite `{"error": "Error interno durante el streaming"}` sin `[DONE]`, y se guarda el texto parcial si ya hubo delta. Una desconexión después del primer delta con el proveedor aún activo deja solo el mensaje `user`. El SSE directo añade `text/event-stream; charset=utf-8`, `Cache-Control: no-cache` y `X-Accel-Buffering: no`.

## Resultados

| Ejecución | Resultado |
| --- | --- |
| `cargo.sh fmt -- --check` y `cargo.sh clippy --locked --all-targets -- -D warnings` | Correcto. |
| `cargo.sh test --locked --all-targets` y `cargo.sh test --locked --doc` | 34 unitarias, dos de integración y una doctest; cero fallos. |
| `run_parity.sh` con los siete scripts previos y `glyphai_parity.py` | Correcto: 890 comprobaciones anteriores, 38 comparaciones de GlyphAI y los casos específicos H-01 y H-09. |
| Smoke con `docker-compose.prod.yml` y `docker-compose.rollback.yml` | Proyecto aislado `glyphai-smoke-86492`, entorno/TLS sintéticos. `build migrations api nginx`, `run --rm --no-deps -T migrations alembic upgrade head` (`b7e2c4d6f8a1`), `up -d --wait --no-build` y `nginx -t` correctos. Solo `api`, `nginx` y `postgres` en ejecución. HTTPS entregó `conversation_id → dos deltas → [DONE]` en Rust, rollback (Uvicorn 0.49.0) y vuelta a Rust. Se reutilizó el JWT y se leyó la conversación del paso anterior en cada cambio. `down --volumes --remove-orphans` retiró contenedores, red y volúmenes del ensayo. |
| `compose config --no-env-resolution --quiet` en ambas variantes de desarrollo | Correcto con entorno sintético; ni `api-python` ni el job `migrations` aparecen como servicios activos por defecto. |

Los comandos de Cargo usaron `bash scripts/migration/cargo.sh` y `--manifest-path apps/api-rust/Cargo.toml`.

Los reintentos de paridad corrigieron el fixture: fechas distintas para el `ORDER BY` sin desempate, restauración de los campos que solo modifica H-01 y normalización de UUID generados en ambas bases. No se modificó el orden SQL de producción.

## Comportamientos conservados y trabajo futuro

El cliente aporta el historial completo (incluidos roles simulados); no se recarga desde PostgreSQL. Las notas del RAG se interpolan literalmente, el widget ignora eventos de herramienta y no hay pings. La búsqueda devuelve como máximo 50 entradas y la herramienta de edición conserva el efecto de los `null` explícitos. Se conservan las conversaciones con solo el turno disparador cuando falla la generación estructurada. El manejo de historial, datos interpolados, exposición de errores de herramientas y medición de consumo merece una revisión fuera de este port.

El arnés pasa, pero no garantiza paridad estricta fuera de los casos cubiertos. FastAPI devolvió `cannot perform operation: another operation is in progress` con búsqueda y escritura compartiendo sesión; Rust da una conexión a cada herramienta y no reproduce esa carrera. Los errores Pydantic de dominio y la política completa de reintentos y backoff de botocore también pueden diferir. El ensayo del prompt confirma lo enviado al proveedor local, no cómo respondería Claude.
