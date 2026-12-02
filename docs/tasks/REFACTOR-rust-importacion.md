# [REFACTOR] Portar la importación de listas a Rust

> **Estado:** completada
> **Prioridad:** alta
> **Dependencias:** [Cuenta](REFACTOR-rust-cuenta.md), PostgreSQL y el esquema de Alembic

## Contexto

FastAPI analiza listas externas con un LLM, muestra una previsualización y guarda las entradas seleccionadas. La migración conserva el mismo esquema PostgreSQL.

## Objetivo

Atender `POST /api/v1/import/parse` y `POST /api/v1/import/execute` desde Rust con el contrato HTTP y los efectos observables de FastAPI.

## Especificación

El [contrato de importación](../migration/contracts/import.md) documenta el orden de validación, los mensajes, el formato de los prompts y las escrituras.

## Test design

| Caso | Test ejecutable | Nivel |
| --- | --- | --- |
| TC-01 · JWT, rechazo de device tokens, tipos, JSON malformado y límites de cuerpo | `import_parity.py` · `run` | HTTP |
| TC-02 · Cinco fuentes, JSON parcial, bloques MAL, corte Unicode y texto sin normalizar | `import_parity.py` · `parse_cases` | HTTP y tráfico LLM |
| TC-03 · JSON inválido, error HTTP, timeout, número de reintentos y mensajes del proveedor OpenAI | `import_parity.py` · `parse_cases` | HTTP y tráfico LLM |
| TC-04 · Errores Pydantic, duplicados por título entre tipos, varias coincidencias y lotes vacíos | `import_parity.py` · `execute_cases` | HTTP y PostgreSQL |
| TC-05 · Guardado parcial, progreso cero, unidades, géneros vacíos y ausencia de eventos | `import_parity.py` · `execute_cases` | HTTP y PostgreSQL |
| TC-06 · Fallos PostgreSQL en búsqueda e inserción, errores del resto del lote | `import_parity.py` · `execute_cases` | HTTP y PostgreSQL |
| TC-07 · Firma, cuerpo de Anthropic, primer bloque, tres intentos y timeout Bedrock | `llm_bedrock.rs` · dos pruebas con endpoint local | SDK y HTTP |
| TC-08 · Progreso, colección, cuenta, perfil, avatares y estadísticas | `entries_parity.py`, `collection_parity.py`, `account_parity.py`, `profile_stats_parity.py` | HTTP, PostgreSQL y disco |
| TC-09 · Proveedor inválido, clave vacía y precedencia sobre auth y JSON | `import_parity.py` · `config_error_cases` | HTTP |

## Decisiones técnicas

Axum valida el cuerpo y el JWT y llama al servicio de importación. El servicio divide la entrada en bloques y valida cada resultado del LLM. El repositorio SQLx busca por propietario y confirma cada inserción en PostgreSQL. [ADR-019](../../memory-bank/decisions.md#adr-019)

`JsonLlm::from_env().await` selecciona el proveedor una vez por router. `invoke_json(&self, prompt, temperature, system).await` recibe el texto y devuelve `Result<serde_json::Value, LlmError>`. Bedrock usa `aws-sdk-bedrockruntime` con `InvokeModel` y la cadena estándar de AWS. El cliente compatible con OpenAI reutiliza `reqwest`. El servicio conserva el prompt, los límites y la validación del dominio.

## Tareas técnicas

- [x] Contrastar el inventario con el código Python y las pruebas sobre sus rutas.
- [x] Portar los handlers, el servicio, las consultas y ambos proveedores.
- [x] Comparar los servidores con PostgreSQL gemelo y un proveedor local determinista.
- [x] Cubrir Bedrock mediante un endpoint local configurado en el SDK.

## Criterios de aceptación

- Las rutas cubiertas reproducen los estados HTTP, JSON, prompts y cambios en PostgreSQL.
- El arnés compara también las rutas portadas en los tramos anteriores.
- Las comprobaciones de formato, linter y tests de Rust pasan con el toolchain de Docker.

## Resultados

| Comando | Resultado |
| --- | --- |
| `bash scripts/migration/run_parity.sh entries_parity.py collection_parity.py account_parity.py profile_stats_parity.py import_parity.py` | 791 comprobaciones en tres semillas. Progreso 117, colección 210, cuenta 144, perfil y estadísticas 203, importación 117. |
| `GLYPHLOG_PARITY_LLM_MODE=no-key bash scripts/migration/run_parity.sh import_parity.py` | 18 comprobaciones del 500 por clave vacía y precedencia de errores. |
| `GLYPHLOG_PARITY_LLM_MODE=invalid bash scripts/migration/run_parity.sh import_parity.py` | 18 comprobaciones del 500 por proveedor inválido y precedencia de errores. |
| `cargo fmt -- --check` | Correcto |
| `cargo check` | Correcto. Actualizó `Cargo.lock`. |
| `cargo clippy --locked --all-targets -- -D warnings` | Correcto |
| `cargo test --locked --all-targets` | 25 aprobadas, incluidas 2 de Bedrock |
| `cargo test --locked --doc` | 1 aprobada |

Cargo se ejecutó vía `scripts/migration/cargo.sh` con `--manifest-path apps/api-rust/Cargo.toml`.

## Notas técnicas

| Hallazgo y comportamiento conservado | Mejora futura |
| --- | --- |
| H-1 y H-2. Los fallos del LLM devuelven 200 con aviso por bloque. Los elementos inválidos se descartan con un log. | Distinguir fallos de proveedor, formato y validación de entradas. |
| H-3 y H-20. Cada inserción se confirma por separado. Los errores se devuelven por entrada y un fallo SQL puede abortar las siguientes del lote. | Acordar atomicidad y recuperación por tipo de error. |
| H-4. `current_progress` se valida al recibirlo y se guarda como cero. | Definir cómo importar progreso y si debe emitir eventos. |
| H-5 y H-6. La deduplicación ignora el tipo. Varias coincidencias se devuelven como error de entrada en HTTP 200. | Alinear la clave de importación y la restricción de PostgreSQL. |
| H-7 y H-8. La vista previa acepta años desde 1900 y títulos de cualquier longitud. El alta exige 1950 y 500 caracteres como máximo. | Aplicar el mismo criterio en ambos pasos. |
| H-9, H-10 y H-16. Se conserva el punto de enriquecimiento posterior al INSERT. Los catálogos externos siguen pendientes del tramo T6. | Portar el catálogo con errores recuperables, concurrencia acotada y escape de títulos para IGDB. |
| H-11. Los bloques siguen siendo secuenciales. Las llamadas Rust ceden el hilo mientras esperan I/O. | Medir el rendimiento con varias importaciones simultáneas. |
| H-12 y H-13. Solo JWT de usuario. Las rutas carecen de cuota. | Definir quién puede importar y qué cuota aplica al proveedor. |
| H-14, H-15 y H-23. El contenido llega sin normalizar. El límite de 120 000 caracteres por bloque es silencioso y el JSON multilínea se corta por líneas. | Trocear cada formato por registros y avisar cuando se recorte. |
| H-17. El backend sigue limitando `content` a 1 000 000 de caracteres. | Alinear el límite de fichero de la web. |
| H-18 y H-19. Se conservan los errores multilínea verificados de `EntryCreate` y PostgreSQL. El 422 del cuerpo reúne mensajes sin ubicaciones de campo. | Publicar errores estructurados con campo, índice y código estables. |
| H-21. Ambas rutas resuelven el proveedor aunque solo `parse` lo use. Los dos modos de error de configuración reproducen el 500 de FastAPI mediante `ApiError`. | Resolver el LLM únicamente en las operaciones que lo invocan. |
| H-22 y H-25. Se cuentan duplicados contra la colección y se devuelve un aviso textual agregado. Los avisos de bloque mantienen su orden. | Marcar duplicados por entrada y dar códigos estables a los avisos. |
| H-24. El port incorpora comparación HTTP y de persistencia con fixtures. | Ampliar el corpus de exportaciones cuando se habiliten pruebas con proveedores reales. |

Las pruebas usan respuestas sintéticas. Quedan fuera la calidad de la extracción de modelos reales, el catálogo externo y las carreras de inserción. Los errores PostgreSQL con SQLSTATE no contemplado conservan el mensaje del driver Rust. `reqwest` aplica los límites de conexión y lectura de OpenAI, con gestión propia de escritura y pool. El SDK de AWS aplica el límite de lectura al primer byte y gestiona por separado las interrupciones del cuerpo. El arnés acorta la espera de OpenAI mediante `GLYPHLOG_OPENAI_READ_TIMEOUT_MS`. El valor por defecto es 600 s.

## Archivos relevantes

- [Handlers](../../apps/api-rust/src/http.rs), [servicio](../../apps/api-rust/src/import_service.rs) y [validación](../../apps/api-rust/src/import_input.rs).
- [Repositorio](../../apps/api-rust/src/entry_repository.rs), [compatibilidad de errores SQL](../../apps/api-rust/src/import_db_error.rs) y [cliente LLM](../../apps/api-rust/src/llm.rs).
- [Arnés de paridad](../../scripts/migration/import_parity.py) y [pruebas locales de Bedrock](../../apps/api-rust/tests/llm_bedrock.rs).
