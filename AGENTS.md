# GlyphLog: guía para agentes

Aplicación web personal de Mario para registrar y seguir animes, mangas y videojuegos. Está en producción. Es también un proyecto formativo y de portfolio, así que importan la claridad y poder aprender del código.

`CLAUDE.md` importa este archivo.

## Dónde está cada cosa

| Ruta | Qué es |
|---|---|
| `apps/api-rust` | **Backend activo**: Rust, Axum, SQLx. Todo endpoint nuevo va aquí |
| `apps/api` | Backend anterior, sin uso. Se borra en la próxima PR. No escribas código nuevo ahí; el esquema es de `apps/api-rust/migrations` |
| `apps/web` | Frontend: React 18, Vite, TypeScript, Tailwind, shadcn/ui |
| `apps/mcp`, `apps/cli`, `packages/api-client` | Servidor MCP, CLI `glyphlog` y cliente HTTP que comparten |
| `apps/extension` | Extensión de navegador (WXT) |
| `apps/web-leptos` | Piloto de interfaz en Leptos. No es la web en uso |
| `apps/e2e` | Tests E2E con Playwright |
| `memory-bank/decisions.md`, `memory-bank/patterns.md` | ADR y patrones. Léelos si tu cambio toca arquitectura |
| `memory-bank/knowledge/` | Problemas resueltos y limitaciones de herramientas |
| `docs/specs`, `docs/test-specs`, `docs/tasks` | Specs, diseños de test, tareas y backlog |
| `docs/migration/rust-blueprint.md` | Orden e invariantes de la migración a Rust (ADR-019) |

El estado del código manda sobre los documentos: si uno lo contradice, dilo.

## Reglas

- **No toques código no relacionado** ni refactorices de paso. Resuelve el problema que existe hoy, sin generalizar antes de tiempo.
- **Pregunta las dudas materiales**, las que cambian resultado, alcance, arquitectura, datos o seguridad, después de mirar el contexto disponible. Comunica siempre las contradicciones importantes, aunque no bloqueen. No te detengas por detalles menores verificables.
- Una tarea termina cuando se cumplen sus criterios de aceptación, comprobados uno a uno.
- Registra en `memory-bank/decisions.md` las decisiones de arquitectura y la elección de librerías.
- Los textos de la interfaz y la documentación van en español.
- Pide una revisión con contexto fresco antes de un commit, push o PR solo si el cambio de código implica riesgo en autenticación, datos, migraciones o seguridad.
- **GitHub:** usa siempre `bash scripts/gh.sh …`, nunca `gh` directamente. El wrapper separa los permisos de los tableros (`GH_PROJECT_TOKEN`) y bloquea `turing-challenge`. El backlog es el proyecto #2 de `marmedsan6`; el #1 es otro proyecto personal.

## Código

**Backend (Rust, `apps/api-rust`).** Las rutas (`http.rs`) validan y delegan en `*_service.rs`, que tiene la lógica de negocio. El SQL va en `*_repository.rs` (única excepción: `ai_quota.rs`). Los errores HTTP dicen qué falló y, si se puede, por qué. Cada ruta se registra con `routes!` en `http.rs`: de ahí salen el contrato y `tests/openapi.rs`. Tras cambiar el contrato, `pnpm --filter web generate-types` regenera `apps/web/openapi.json` y `api.d.ts` (ADR-028). Una migración nueva es `apps/api-rust/migrations/NNNN_nombre.up.sql` con su `.down.sql`; se aplica con `glyphlog-api-rust --migrate` y el servidor no migra al arrancar (ADR-027).

**Frontend (`apps/web/src/`).**
- `components/ui/` es shadcn: no se modifica directamente. Lo del dominio va en `components/shared/`.
- Las llamadas a la API van en `services/`; la lógica reutilizable, en `hooks/`; las funciones puras, en `utils/`.
- Named exports para los componentes. Sin `any`: usa `unknown` y narrowing. `async/await` en lugar de `.then()`.
- Antes de dar por buena una pantalla, repasa [docs/architecture/interfaz.md](docs/architecture/interfaz.md): las diez reglas de interfaz, con lo que ya se cumple y lo que queda pendiente.

**Nombres.** Archivos TS en kebab-case, componentes en PascalCase, hooks `useX`, constantes en UPPER_SNAKE_CASE. Rutas de API en kebab-case (`/api/v1/home/for-you`). Tablas en snake_case plural y columnas en snake_case.

**Comentarios.** Explican el porqué, no lo que ya dice el código.

## Comprobar

| Qué | Comando |
|---|---|
| Web | `pnpm --filter web lint`, `pnpm --filter web typecheck` |
| Tests de la web | `NODE_OPTIONS=--no-experimental-webstorage pnpm --filter web test` (Node 26 rompe jsdom sin esa opción) |
| Backend Rust | `cd apps/api-rust && cargo test --quiet`, o en Docker `bash scripts/migration/cargo.sh test --locked --manifest-path apps/api-rust/Cargo.toml` |
| MCP y CLI | `pnpm --filter ./apps/mcp typecheck`, `pnpm --filter ./apps/mcp test`, `pnpm --filter ./apps/cli test` |
| Stack local | `docker compose build && docker compose run --rm migrations && docker compose up -d` |

Prioridad al escribir tests: lógica de negocio, luego hooks, componentes y E2E. En el backend: services, repositories y `http.rs`. No hacen falta tests de componentes sin lógica, del código generado ni de constantes.

## Producción (`pod02`)

https://glyphlog.qzz.io corre en el mini PC `pod02`, desde `~/glyphlog-prod`. Detalles en [docs/deploy/minipc-cloudflare-tunnel.md](docs/deploy/minipc-cloudflare-tunnel.md).

- Pide confirmación antes de desplegar, migrar o parar servicios.
- Usa siempre `sudo docker compose --env-file .env.production -f docker-compose.minipc.yml`. En esa carpeta, `docker compose` sin `-f` usa los mismos contenedores y el mismo volumen que producción, así que los comandos de «Stack local» la romperían.
- No uses `down -v`: borra la base de datos. Haz una copia con `pg_dump` antes de migrar.
- No muestres el contenido de `.env.production`.
- `scripts/deploy.sh`, `docker-compose.prod.yml`, el workflow `deploy-production.yml` y la skill `deploy-to-prod` son de la antigua VM de Oracle y no sirven aquí.

## SDD: opcional

Propón SDD si hay ambigüedad sustancial. Solo si Mario lo pide o acepta la propuesta, sigue [.opencode/skills/sdd/SKILL.md](.opencode/skills/sdd/SKILL.md) (ADR-017).

## Mentoría técnica

Explica las decisiones técnicas para que Mario aprenda del código:

1. **El porqué.** Antes de un cambio arquitectónico o un patrón nuevo, explica las alternativas evaluadas (por ejemplo, Zustand o Context, Decimal o Float) y por qué eliges una.
2. **El flujo.** Explica de forma concisa cómo viajan los datos por las capas (ruta → service → repository → BD).
3. **La calidad.** Explica cómo se usan en la industria los tests y los informes de calidad (Vitest, `cargo test`, SonarQube) para reducir riesgos en producción.

## Herramientas

- `codebase-memory-mcp`: para saber quién llama a qué, trazar dependencias o medir el impacto de un cambio (`search_graph`, `trace_path`, `get_code_snippet`). Para textos, configuración o archivos que no son código, usa la búsqueda normal.
- Playwright para comprobar flujos en el navegador y Context7 para documentación actual de librerías, si están conectados.
- Las skills y los comandos de `.opencode/` son de OpenCode. Desde otro harness, lee su `SKILL.md` si te hace falta.

## Glosario

| Término | Definición |
|---|---|
| **Entry / Entrada** | Ítem de la colección: un anime, manga o videojuego concreto |
| **Entry Type** | `anime \| manga \| game` |
| **Status / Estado** | `watching \| completed \| on_hold \| dropped \| plan_to_watch` |
| **Collection** | Todas las entradas de un usuario |
| **Workspace** | Cada app o paquete del monorepo |
