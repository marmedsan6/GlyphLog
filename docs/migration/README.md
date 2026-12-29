# Migración del backend a Rust

El [diseño](rust-blueprint.md) cubre el backend, la web y la extensión. El piloto portó primero la lectura de una entrada y el registro de su progreso, y después el resto de la API. Hoy `apps/api-rust` es el único backend: `apps/api` sigue en el repositorio sin uso y se borra en la próxima PR. Las secciones de comparación describen cómo se validó cada tramo contra el servidor anterior.

El segundo tramo amplió el servidor Rust a las rutas de colección de `/api/v1/entries/`. Cubre listado y filtros, creación, edición, borrado, portadas e historial con reinicio. El [registro de la tarea](../tasks/REFACTOR-rust-coleccion.md) recoge el alcance y las pruebas de este tramo.

## Producción

Nginx mantiene las URL públicas de la web y de Companion. Envía toda la API, incluido GlyphAI, y `/uploads/` a Rust (`api`). El proxy de `/api/` desactiva el buffering y usa timeouts de 300 s para permitir SSE. La misma imagen ejecuta el servidor y las migraciones: `--migrate` antes de sustituir la API, y el servidor no migra al arrancar (ADR-027).

La secuencia de despliegue está en [docs/deploy/minipc-cloudflare-tunnel.md](../deploy/minipc-cloudflare-tunnel.md). Si hay que revertir, si el esquema cambió se deshace la última migración con `glyphlog-api-rust --migrate-revert` desde la imagen nueva, y después se arranca la imagen anterior de Rust.

### Variables

El contrato de entorno de [`.env.production.example`](../../.env.production.example) se puede reutilizar. Rust admite `DATABASE_URL` con `postgresql+asyncpg://`, `SECRET_KEY`, `ALGORITHM` (HS256/384/512), `ACCESS_TOKEN_EXPIRE_MINUTES`, `ALLOWED_ORIGINS` como lista JSON, `RATE_LIMIT_REGISTER`, `RATE_LIMIT_LOGIN` y `GOOGLE_CLIENT_ID`.

| Variable | Uso |
| --- | --- |
| `GLYPHLOG_RUST_BIND` | Compose fija `0.0.0.0:8000`. Fuera de Docker el binario usa `127.0.0.1:8001` por defecto. |
| `FORWARDED_ALLOW_IPS` | Lista de IP/CIDR de proxies de confianza. Producción usa `172.28.0.0/16` por defecto, la subred del compose. Vacío desactiva la confianza en el binario. Si hay otro proxy delante de nginx, valida qué IP llega a la API antes de ajustar la lista. |
| `TZ`, `PGTZ` | Zona del proceso y de la sesión SQLx. Sin `PGTZ`, SQLx inicia la sesión en UTC y las estadísticas agrupan por esa zona. |
| `GOOGLE_JWKS_URL` | Override opcional para el endpoint público de Google. |
| `ANILIST_BASE_URL`, `IGDB_BASE_URL`, `TWITCH_TOKEN_URL` | Overrides opcionales de los catálogos. Se reutilizan `IGDB_CLIENT_ID` e `IGDB_CLIENT_SECRET`. |
| `YOUTUBE_DATA_API_BASE_URL`, `YOUTUBE_TRANSCRIPT_BASE_URL`, `GLYPHLOG_YOUTUBE_DATA_TIMEOUT_MS`, `GLYPHLOG_YOUTUBE_TRANSCRIPT_TIMEOUT_MS` | Overrides opcionales de YouTube discovery. Se reutiliza `YOUTUBE_API_KEY`. |
| `AI_COMPLETION_PROVIDER`, `OPENAI_*`, `BEDROCK_REGION`, `BEDROCK_MODEL_ID`, `AWS_*` | `AI_COMPLETION_PROVIDER` selecciona `bedrock` (por defecto) u `openai` para recomendaciones e importación. El chat SSE y YouTube siempre usan Bedrock; `AI_PROVIDER` no los cambia. `GLYPHLOG_OPENAI_READ_TIMEOUT_MS` ajusta la espera de OpenAI. |
| `LANGGRAPH_DEFAULT_RECURSION_LIMIT`, `GLYPHLOG_BEDROCK_CHAT_READ_TIMEOUT_MS` | Pasos por mensaje de chat: 20 por defecto, que son 10 llamadas al modelo; la variable solo puede bajarlo (ADR-022). El nombre viene de LangGraph, cuyo valor era 10 007. El timeout de lectura del chat es de 60 s por defecto. El arnés reduce ambos valores para reproducir los casos límite. |

### Desarrollo con Compose

Aplica primero el esquema y luego arranca PostgreSQL, Rust, nginx y Vite. Con la variante de VM, añade `-f docker-compose.dev.yml` a ambos comandos.

```bash
docker compose run --rm --build migrations
docker compose up -d --build --remove-orphans
```

La API pública sigue en el puerto 8000, Vite en el 5173 y PostgreSQL en el 5433. Vite usa `GLYPHLOG_DEV_PROXY_TARGET` en los contenedores y `http://localhost:8000` al ejecutarse directamente en el host. El gateway de desarrollo sobrescribe las cabeceras reenviadas antes de enviarlas a Rust.

Tras editar Rust, reconstruye con `docker compose up -d --build api`. Cuando cambie el esquema, repite `docker compose run --rm --build migrations` con el archivo Compose del entorno correspondiente.

## Ejecutar la comparación

Desde la raíz del checkout, prepara un entorno Python 3.11 con `python -m pip install -r apps/api/requirements-dev.txt` y ten Docker y Cargo disponibles. Los valores de ejemplo son exclusivos de las bases de prueba.

```bash
export GLYPHLOG_PARITY_SECRET=glyphlog-parity-fixture-key-only-2026

docker run --rm -d --name glyphlog-rust-parity \
  -e POSTGRES_USER=glyphlog -e POSTGRES_PASSWORD=glyphlog-parity-local \
  -e POSTGRES_DB=glyphlog_python -p 127.0.0.1::5432 postgres:15-alpine
until docker exec glyphlog-rust-parity pg_isready -h 127.0.0.1 -U glyphlog; do sleep 1; done
docker exec glyphlog-rust-parity createdb -U glyphlog glyphlog_rust
port=$(docker port glyphlog-rust-parity 5432/tcp | cut -d: -f2)
export GLYPHLOG_PARITY_PYTHON_DSN="postgresql://glyphlog:glyphlog-parity-local@127.0.0.1:${port}/glyphlog_python"
export GLYPHLOG_PARITY_RUST_DSN="postgresql://glyphlog:glyphlog-parity-local@127.0.0.1:${port}/glyphlog_rust"

for dsn in "$GLYPHLOG_PARITY_PYTHON_DSN" "$GLYPHLOG_PARITY_RUST_DSN"; do
  (cd apps/api && DATABASE_URL="postgresql+asyncpg://${dsn#postgresql://}" \
    SECRET_KEY="$GLYPHLOG_PARITY_SECRET" python -m alembic upgrade head)
done
```

Arranca cada servidor desde la raíz en un terminal con el mismo entorno. FastAPI lee su esquema configurado por Alembic y Rust abre una conexión al segundo esquema, creado por las mismas migraciones.

```bash
(cd apps/api && DATABASE_URL="postgresql+asyncpg://${GLYPHLOG_PARITY_PYTHON_DSN#postgresql://}" \
  SECRET_KEY="$GLYPHLOG_PARITY_SECRET" ALGORITHM=HS256 \
  python -m uvicorn app.main:app --host 127.0.0.1 --port 18451 --no-access-log)
```

```bash
DATABASE_URL="$GLYPHLOG_PARITY_RUST_DSN" SECRET_KEY="$GLYPHLOG_PARITY_SECRET" \
  ALGORITHM=HS256 GLYPHLOG_RUST_BIND=127.0.0.1:18452 \
  cargo run --release --locked --manifest-path apps/api-rust/Cargo.toml
```

Compara las respuestas y sus efectos en las bases de prueba. El script crea y borra sus propios usuarios sintéticos en cada ejecución.

```bash
python scripts/migration/entries_parity.py
cargo fmt --manifest-path apps/api-rust/Cargo.toml -- --check
cargo clippy --locked --manifest-path apps/api-rust/Cargo.toml --all-targets -- -D warnings
cargo test --locked --manifest-path apps/api-rust/Cargo.toml --all-targets
cargo test --locked --manifest-path apps/api-rust/Cargo.toml --doc
```

Para repetir la medición Linux, pasa `--backend python --benchmark-pid PID` o `--backend rust --benchmark-pid PID`. Especifica el PID del servidor HTTP correspondiente. Detén los dos servidores y ejecuta `docker stop glyphlog-rust-parity` cuando termines.

## Comparar el contrato de colección

Para que las portadas de prueba queden fuera del checkout, arranca cada servidor desde un directorio temporal distinto. Tras aplicar las migraciones a ambas bases, usa estos arranques en lugar de los del piloto.

```bash
project_dir="$PWD"
python_parity_dir=$(mktemp -d)

cat > "$python_parity_dir/reference.py" <<'PY'
from app.core.dependencies import get_catalog_enrichment_service
from app.main import app

class EmptyCatalog:
    async def find_genres(self, title: str, entry_type: object) -> list[str]:
        return []

app.dependency_overrides[get_catalog_enrichment_service] = EmptyCatalog
PY

(cd "$python_parity_dir" && PYTHONPATH="$project_dir/apps/api" \
  DATABASE_URL="postgresql+asyncpg://${GLYPHLOG_PARITY_PYTHON_DSN#postgresql://}" \
  SECRET_KEY="$GLYPHLOG_PARITY_SECRET" ALGORITHM=HS256 \
  python -m uvicorn reference:app --host 127.0.0.1 --port 18451 --no-access-log)
```

En un segundo terminal desde la raíz, con las variables de la prueba exportadas, arranca Rust.

```bash
project_dir="$PWD"
rust_parity_dir=$(mktemp -d)
(cd "$rust_parity_dir" && DATABASE_URL="$GLYPHLOG_PARITY_RUST_DSN" \
  SECRET_KEY="$GLYPHLOG_PARITY_SECRET" ALGORITHM=HS256 \
  GLYPHLOG_RUST_BIND=127.0.0.1:18452 \
  cargo run --release --locked --manifest-path "$project_dir/apps/api-rust/Cargo.toml")
```

```bash
python scripts/migration/entries_parity.py
python scripts/migration/collection_parity.py
```

El arnés compara respuestas HTTP y estado en PostgreSQL. Las portadas persisten en `uploads/covers` dentro del directorio de trabajo de cada servidor. Para comprobar también los géneros en segundo plano, usa `run_parity.sh` con los proveedores locales.

## Comparar el contrato de cuenta

El arnés inicia dos servidores sobre bases gemelas y usa credenciales sintéticas. Ejecuta las regresiones de progreso y colección junto con las siete rutas de cuenta.

```bash
bash scripts/migration/run_parity.sh entries_parity.py collection_parity.py account_parity.py
GLYPHLOG_PARITY_GOOGLE_MODE=configured bash scripts/migration/run_parity.sh account_parity.py
```

La primera ejecución prueba Google sin configurar y la segunda comprueba el rechazo de un token malformado sin salir a Internet. Cada ejecución arranca procesos nuevos para reiniciar las cuotas. Los tests de Rust prueban firma, claims y caché contra un servidor JWKS local.

Rust lee `ACCESS_TOKEN_EXPIRE_MINUTES`, `RATE_LIMIT_REGISTER`, `RATE_LIMIT_LOGIN` y `GOOGLE_CLIENT_ID`. `GOOGLE_JWKS_URL` permite sustituir la URL pública por un servidor de pruebas. Los resultados y diferencias están registrados en la [tarea de cuenta](../tasks/REFACTOR-rust-cuenta.md).

## Comparar perfil, avatares y estadísticas

```bash
bash scripts/migration/run_parity.sh entries_parity.py collection_parity.py account_parity.py profile_stats_parity.py
```

La comparación decodifica avatares en directorios temporales separados y siembra entradas y eventos alrededor de los cambios de día y mes. El corte de 365 días y «hoy» usan la zona del proceso. PostgreSQL agrupa los meses y las fechas de eventos con la zona de sesión. Configura `TZ` y `PGTZ` para que Rust mantenga esos valores. [Tarea de perfil y estadísticas](../tasks/REFACTOR-rust-perfil-stats.md)

## Comparar la importación de listas

```bash
bash scripts/migration/run_parity.sh entries_parity.py collection_parity.py account_parity.py profile_stats_parity.py import_parity.py
```

El arnés configura ambos servidores con el proveedor `openai`, un endpoint local y credenciales sintéticas. Compara los cuerpos HTTP, las peticiones al LLM y el estado de PostgreSQL. El endpoint falso responde con JSON válido, JSON truncado, errores HTTP y demoras que superan el timeout de prueba. Bedrock se prueba por separado con el SDK y un endpoint local. [Tarea de importación](../tasks/REFACTOR-rust-importacion.md)

## Comparar búsqueda externa, tiempo de juego y enriquecimiento

```bash
bash scripts/migration/run_parity.sh entries_parity.py collection_parity.py account_parity.py profile_stats_parity.py import_parity.py external_search_parity.py
```

El arnés dirige AniList, IGDB, Twitch OAuth y HowLongToBeat a un servidor local con credenciales sintéticas. Comprueba fallos parciales, cachés, reintentos y los géneros y portadas que llegan a PostgreSQL. Rust lee `ANILIST_BASE_URL`, `IGDB_BASE_URL`, `TWITCH_TOKEN_URL` y `HLTB_BASE_URL` con los endpoints públicos por defecto. IGDB usa `IGDB_CLIENT_ID` e `IGDB_CLIENT_SECRET`. [Tarea de búsqueda externa](../tasks/REFACTOR-rust-busqueda-externa.md)

## Comparar recomendaciones y descubrimiento de YouTube

```bash
bash scripts/migration/run_parity.sh entries_parity.py collection_parity.py account_parity.py profile_stats_parity.py import_parity.py external_search_parity.py recommendations_youtube_parity.py
GLYPHLOG_PARITY_LLM_MODE=bedrock bash scripts/migration/run_parity.sh recommendations_youtube_parity.py
GLYPHLOG_PARITY_YOUTUBE_MODE=unconfigured bash scripts/migration/run_parity.sh recommendations_youtube_parity.py
```

Los proveedores están simulados. La paridad compara los prompts, las respuestas HTTP y la ausencia de escrituras en PostgreSQL. Rust lee `YOUTUBE_API_KEY`, `YOUTUBE_DATA_API_BASE_URL` y `YOUTUBE_TRANSCRIPT_BASE_URL`. Las URLs predeterminadas apuntan a YouTube. `GLYPHLOG_YOUTUBE_DATA_TIMEOUT_MS` y `GLYPHLOG_YOUTUBE_TRANSCRIPT_TIMEOUT_MS` permiten ajustar los presupuestos de 60 s por GET y 15 s por transcripción. [Tarea de recomendaciones y YouTube](../tasks/REFACTOR-rust-recomendaciones-youtube.md)

## Comparar GlyphAI

```bash
bash scripts/migration/run_parity.sh entries_parity.py collection_parity.py account_parity.py profile_stats_parity.py import_parity.py external_search_parity.py recommendations_youtube_parity.py glyphai_parity.py
```

El arnés dirige ambos servidores a un Bedrock local, que emite tramas AWS event-stream con CRC32. Compara SSE, mensajes enviados al proveedor y efectos en PostgreSQL, incluida la desconexión del cliente. El [contrato](contracts/glyphai.md) y la [matriz de T8](../tasks/REFACTOR-rust-glyphai.md) registran las correcciones y los límites.

## Leer el código con Aprende Rust

- Sigue cómo se propaga un error de dominio hasta la respuesta HTTP. [Result y `?`](https://aprenderust.dev/manejo-de-errores)
- Sigue los datos opcionales de la entrada desde PostgreSQL hasta JSON y la decisión de completar. [Option](https://aprenderust.dev/option)
- Sigue el préstamo mutable que permite bloquear, insertar y actualizar dentro de la misma transacción. [Referencias y préstamos](https://aprenderust.dev/referencias-y-prestamos)

La telemetría y la infografía se generan con la revisión `91bc87d616a1c2b4a807f49a41ae0717c10f2fbe` de la skill. [Script de Google](https://github.com/google/skills/blob/91bc87d616a1c2b4a807f49a41ae0717c10f2fbe/skills/developers/migrate-to-rust/scripts/telemetry.py)

## Resultados del piloto

- **Contrato HTTP y PostgreSQL.** 39 comprobaciones por cada una de tres semillas. Incluyen JWT, Companion, validación de cuerpos, propiedad, historial, renovación, rollback y escrituras concurrentes.
- **Rust.** 12 pruebas unitarias y de propiedades, una de documentación y Clippy con `-D warnings`. Cobertura instrumentada de 65/66 ramas y 637/658 líneas. La rama pendiente es la comprobación adicional del segundo exacto de expiración del JWT. El caso habitual de JWT expirado está cubierto.
- **FastAPI.** La selección ligada al piloto pasó 24 pruebas. La suite completa dio 387 aprobadas y tres casos de Bedrock que requieren variables AWS aunque sus clientes están simulados. Al ejecutar solo esos tres con valores sintéticos, pasaron los tres.

La cobertura combina perfiles de `cargo test --lib`, la ejecución del arnés contra el binario instrumentado y dos arranques rechazados por configuración inválida. El entorno de medición usó Rust 1.99.1 y LLVM 23.1.4. La instrumentación de ramas fue local y experimental mediante `RUSTC_BOOTSTRAP=1` y `RUSTFLAGS='-C instrument-coverage -C llvm-args=-runtime-counter-relocation -Z coverage-options=branch'`, con un directorio de compilación independiente y el target nativo explícito. Para unir el perfil del binario y el de las pruebas se usaron `llvm-profdata merge -sparse` y `llvm-cov report`. Estas opciones quedan fuera de la configuración habitual de Cargo.

El censo de Python en la infografía cubre la API completa. El censo de Rust y su RSS cubren el piloto de tres rutas. La comparación de latencia ejecuta las mismas rutas de negocio en ambos servidores. Los resultados describen las mediciones de una máquina y un PostgreSQL local.

[Infografía del piloto](migration_infographic.html) · [Telemetría](migration_telemetry.json)

La compilación instrumentada para PGO ejecutó las 39 comprobaciones por semilla. LLVM 23.1.4 rechazó los perfiles continuos por estar truncados, incluso tras variar el patrón de volcado. El piloto publica los resultados de `cargo build --release` estándar. SoA/SIMD se reserva para un tramo con cálculo intensivo.
