# [REFACTOR] Portar perfil, avatares y estadísticas a Rust

> **Estado:** completada
> **Prioridad:** alta
> **Dependencias:** [Portado de cuenta](REFACTOR-rust-cuenta.md), PostgreSQL y el esquema de Alembic

## Contexto

La API Rust valida JWT de GlyphLog, credenciales de Companion y opera sobre la colección. FastAPI proporciona el contrato de perfil, avatares y métricas del dashboard.

## Objetivo

Atender `GET` y `PATCH /api/v1/users/me`, `POST` y `DELETE /api/v1/users/me/avatar` y `GET /api/v1/stats/overview` desde Rust con el contrato HTTP y los efectos observables de FastAPI.

## Especificación

El [contrato de perfil y estadísticas](../migration/contracts/profile-stats.md) documenta las cinco rutas y los resultados de las pruebas sobre la implementación Python.

## Test design

| Caso | Test ejecutable | Nivel |
| --- | --- | --- |
| TC-01 · JWT, perfil inicial, usuario ausente y precedencia de errores | `profile_stats_parity.py` · `profile` y `avatars` | HTTP y PostgreSQL |
| TC-02 · Normalización, campos nulos, cambios de `updated_at` y colisiones por `ILIKE` | `profile_stats_parity.py` · `profile` | HTTP y PostgreSQL |
| TC-03 · JPEG, PNG y WebP, alfa y animación, formato de salida y límites | `profile_stats_parity.py` · `avatars` | HTTP, PostgreSQL y disco |
| TC-04 · Sustitución, archivo anterior o ausente, referencia rota y borrado repetido | `profile_stats_parity.py` · `avatars` | HTTP, PostgreSQL y disco |
| TC-05 · Colección vacía, métricas, aislamiento y renovación de Companion revertida | `profile_stats_parity.py` · `stats` | HTTP y PostgreSQL |
| TC-06 · Ventana de 365 días, cambio de mes, medianoche y máximo de racha | `profile_stats_parity.py` · `stats` | HTTP y PostgreSQL |
| TC-07 · Progreso, colección y cuenta | `entries_parity.py`, `collection_parity.py` y `account_parity.py` | HTTP y PostgreSQL |

## Decisiones técnicas

Axum adapta la petición y conserva el orden de validación. Los servicios deciden qué cambios persistir y cuándo confirmar la transacción. Los repositorios de SQLx ejecutan consultas parametrizadas sobre PostgreSQL. `image` habilita los códecs JPEG, PNG y WebP y genera un WebP RGB en un hilo de bloqueo. Se reutiliza Tower HTTP para servirlo. Estadísticas agrupa meses y días en PostgreSQL y calcula las demás métricas en Rust. [ADR-019](../../memory-bank/decisions.md#adr-019)

## Tareas técnicas

- [x] Ejecutar FastAPI como referencia y observar el rojo de Rust en la primera lectura de perfil (404).
- [x] Portar las cinco rutas y el servido estático.
- [x] Resolver las dudas del inventario con peticiones HTTP, siembra en PostgreSQL y decodificación con Pillow.
- [x] Repetir la verificación tras cubrir los límites de campos multipart y dimensiones WebP.

## Criterios de aceptación

- Las rutas cubiertas reproducen los estados HTTP, JSON, cabeceras relevantes y cambios en PostgreSQL.
- La comparación de avatares comprueba que la URL sirve el archivo almacenado y decodifica el formato, las dimensiones y la pérdida de alfa.
- Las métricas coinciden con datos de varios usuarios, fechas a ambos lados de los límites y fechas civiles distintas entre proceso y sesión SQL.

## Resultados

| Comando | Resultado |
| --- | --- |
| `bash scripts/migration/run_parity.sh entries_parity.py collection_parity.py account_parity.py profile_stats_parity.py` | 117 de progreso, 210 de colección, 144 de cuenta y 203 de perfil y estadísticas. Tres semillas por script. |
| `GLYPHLOG_PARITY_GOOGLE_MODE=configured bash scripts/migration/run_parity.sh account_parity.py` | 144 de cuenta con identificador de Google sintético. Tres semillas. |
| `cargo fmt -- --check` | Correcto |
| `cargo check --locked` | Correcto |
| `cargo clippy --locked --all-targets -- -D warnings` | Correcto |
| `cargo test --locked --all-targets` | 22 aprobadas |
| `cargo test --locked --doc` | 1 aprobada |

Cargo se ejecutó vía `scripts/migration/cargo.sh` con `--manifest-path apps/api-rust/Cargo.toml`. `cargo check` sin `--locked` actualizó el lockfile.

## Notas técnicas

| Comportamiento conservado | Mejora futura |
| --- | --- |
| H-1 y H-2. Bio vacía, campos omitidos y nulos conservan los valores existentes. | Definir una operación explícita para borrar datos del perfil. |
| H-3 y H-4. `ILIKE` interpreta `_` como comodín. Una coincidencia produce 409 y varias, 500. | Comparar nombres por igualdad case-insensitive y usar el índice único para arbitrar conflictos. |
| H-5. El índice único puede resolver una carrera con 500. | Traducir esa violación a 409 una vez acordado el contrato. |
| H-6. La imagen anterior se borra antes de validar la nueva. Un 422 puede dejar una referencia rota. | Validar primero y coordinar la sustitución en disco con el cambio en la BD. |
| H-7. Se valida la firma antes de los 2 MiB y se aceptan las dimensiones que soporta el códec. | Acordar límites HTTP globales, de píxeles y de trabajo concurrente. |
| H-8. La racha debe empezar hoy y se trunca a 100 días. Un evento futuro puede interrumpirla. | Acordar cómo se muestra la racha de quien registró progreso ayer y cómo se tratan los eventos futuros. |
| H-9. La distribución vacía es `{}`, la no vacía lleva los diez valores y los géneros siguen vacíos. | Unificar la distribución y definir un cálculo de géneros. |
| H-10. El usuario ausente recibe 401 desde autenticación. El 404 del servicio queda para una desaparición durante la petición. | Acordar un único estado para este caso. |
| H-11. El redondeo de empates es hacia el par. Los ratings fuera de la distribución entran en el promedio. | Definir el tratamiento de los ratings legados fuera del rango. |
| H-12 y H-17. La autenticación Companion ejecuta la renovación y el GET la revierte. | Acordar y probar cuándo debe persistir la renovación. |
| H-13 y H-14. Meses y días de eventos usan la zona SQL. «Hoy» y el corte de 365 días usan la del proceso. Solo se devuelven meses con entradas. | Acordar una zona de negocio y elegir entre ventana móvil y meses de calendario. |
| H-15. Las métricas cargan las filas de la colección. | Medir el coste con colecciones grandes antes de mover agregaciones a SQL. |
| H-16. El progreso suma saldos actuales agrupados por unidad. | Diferenciar el progreso actual de una métrica basada en eventos. |

Diferencias deliberadas y límites de la verificación.

- Rust devuelve los 500 equivalentes mediante `ApiError`. El caso de varias coincidencias se verifica por HTTP. La carrera del índice se conserva mediante la propagación de SQLx y queda sin ensayo concurrente.
- El 500 de Pillow al codificar 16384 × 1 queda controlado en Rust. El rechazo conserva la referencia en BD y deja el archivo ausente tras el borrado previo.
- Rust genera WebP sin pérdida. Pillow usa calidad 85 con pérdida. La verificación compara formato, dimensiones y color con tolerancia para las diferencias de compresión. [WebPEncoder](https://docs.rs/image/0.25.10/image/codecs/webp/struct.WebPEncoder.html)
- Rust consume el multipart antes de autenticar y retiene como máximo 2 MiB + 1 byte del archivo `avatar`. El nombre en BD se valida como nombre de archivo. El bloqueo en PostgreSQL serializa las mutaciones de avatar por usuario entre procesos Rust.
- `PGTZ` configura la zona de sesión Rust. SQLx abre sesiones en UTC cuando la variable está ausente. La paridad de fechas requiere igualar `TZ` del proceso y `PGTZ` de la sesión a los valores usados por FastAPI. Quedan por ensayar las transiciones de horario de verano y los límites de los decodificadores con imágenes extremas.

## Archivos relevantes

- [Adaptación HTTP](../../apps/api-rust/src/http.rs)
- [Servicio](../../apps/api-rust/src/profile_service.rs), [repositorio](../../apps/api-rust/src/profile_repository.rs) y [avatares](../../apps/api-rust/src/avatar.rs)
- [Servicio](../../apps/api-rust/src/stats_service.rs) y [repositorio](../../apps/api-rust/src/stats_repository.rs) de estadísticas
- [Arnés de paridad](../../scripts/migration/profile_stats_parity.py)
