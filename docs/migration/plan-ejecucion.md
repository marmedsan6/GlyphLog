# Plan de ejecución de la migración a Rust

Este plan continúa el [blueprint](rust-blueprint.md) desde el commit `088df2c`, en el que la colección y el progreso ya funcionan en Rust. Cada tramo termina con un commit convencional en `migrate-to-rust` y se publica sin push.

## Decisiones de partida (2026-12-02)

- **Toolchain:** Cargo se ejecuta en Docker con `bash scripts/migration/cargo.sh <args>`. La imagen es `rust:1.99-bookworm` con clippy y rustfmt. El target y el registro de Cargo se guardan en volúmenes de Docker para que no se sincronicen con OneDrive.
- **Alcance:** backend, cutover, web y Companion, que corresponden a las fases 2 a 6 del blueprint.
- **Revisión de alcance (2026-12-02):** tras el piloto Leptos, el usuario decidió mantener la web en React (optimizando su carga inicial y la accesibilidad) y Companion en TypeScript. La migración a Rust termina en el backend.
- **GlyphAI:** el cutover inicial mantuvo FastAPI. T8 añade las rutas a Rust y conserva la imagen Python para Alembic y reversión.
- **Migraciones:** Alembic sigue siendo la única autoridad. Pasar a `sqlx migrate` se tratará en una tarea aparte.

## Reparto de modelos

| Rol | Modelo | Qué hace |
| --- | --- | --- |
| Orquestador | Opus 5.5 | Encarga el trabajo, resuelve las decisiones, revisa cada diff y hace el commit |
| Implementación | GPT-6.2 Sol (Codex, effort high; xhigh en T8) | Porta cada tramo y escribe su script de paridad |
| Apoyo | Haiku 5.5 | Extrae el contrato del tramo siguiente, ejecuta fmt/clippy/test y la paridad, y redacta la documentación mecánica |

Cada tramo tiene un solo escritor, porque todos modifican `http.rs` y `lib.rs`. Mientras Sol implementa un tramo, Haiku extrae el contrato del siguiente.

## Tramos

| # | Tramo | Estado |
| --- | --- | --- |
| T0 | Toolchain en Docker y línea base verde (117 + 210 comprobaciones, 18 tests Rust) | hecho |
| T1 | Auth: register, login, Google, bcrypt, emisión de JWT y rate limit | hecho |
| T2 | Devices: pair, activate, list y delete | hecho (junto a T1) |
| T3 | Perfil y avatar | hecho |
| T4 | Stats overview | hecho (junto a T3) |
| T5 | Import parse/execute | hecho |
| T6 | Búsqueda externa y playtime, con fixtures grabadas | hecho |
| T7 | Recomendaciones y YouTube discovery | hecho |
| T8 | GlyphAI: chat SSE, herramientas, conversaciones, recomendaciones y YouTube | hecho; diferencias aceptadas en la [tarea](../tasks/REFACTOR-rust-glyphai.md) |
| T9 | Cutover: Dockerfile Rust, Compose dev/prod, `/uploads` y reversión | hecho; el ensayo original mantenía GlyphAI en Python ([verificación](../tasks/SETUP-rust-cutover.md)) |
| T10 | Web Wasm: piloto Leptos de la pantalla de colección | hecho ([informe](../tasks/REFACTOR-web-leptos-piloto.md)) |
| T11 | Web Wasm: resto de rutas y flujos | descartado (2026-12-02): la web sigue en React y se optimiza |
| T12 | Companion Wasm: adaptadores de sitios | descartado (2026-12-02): Companion sigue en TypeScript |
| T13 | Companion Wasm: popup, almacenamiento y mensajería (MV3) | descartado; se retiró el código de depuración |
| T14 | Cierre: paridad, rendimiento, empaquetado y ensayo de reversión | pendiente |

## Criterio de terminado por tramo

- `cargo fmt --check`, `cargo clippy -D warnings` y `cargo test` pasan en verde.
- El script de paridad del tramo pasa contra FastAPI con bases gemelas. La paridad de las rutas ya portadas se vuelve a ejecutar.
- El documento de tarea en `docs/tasks/` registra los casos y los resultados.
