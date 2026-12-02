#!/usr/bin/env bash
# Levanta FastAPI (host, venv de apps/api) y Rust (Docker) contra bases gemelas
# creadas con Alembic y ejecuta los scripts de paridad indicados.
# Uso: bash scripts/migration/run_parity.sh [script.py ...]
#      (por defecto: entries_parity.py collection_parity.py)
# Variables opcionales: PYTHON (intérprete con requirements-dev de apps/api).
set -euo pipefail

root="$(cd "$(dirname "${BASH_SOURCE[0]}")/../.." && pwd)"
python_bin="${PYTHON:-$root/apps/api/.venv/Scripts/python.exe}"
[ -x "$python_bin" ] || python_bin="$root/apps/api/.venv/bin/python"
image="glyphlog-rust-dev:1.99"
pg_name="glyphlog-rust-parity"
rust_name="glyphlog-rust-parity-server"
scripts=("$@")
[ ${#scripts[@]} -gt 0 ] || scripts=(entries_parity.py collection_parity.py)

export GLYPHLOG_PARITY_SECRET="glyphlog-parity-fixture-key-only-2026"
work_dir="$(mktemp -d)"
uvicorn_pid=""

cleanup() {
  [ -n "$uvicorn_pid" ] && kill "$uvicorn_pid" 2>/dev/null || true
  docker rm -f "$rust_name" "$pg_name" >/dev/null 2>&1 || true
  rm -rf "$work_dir"
}
trap cleanup EXIT

docker rm -f "$rust_name" "$pg_name" >/dev/null 2>&1 || true
docker run --rm -d --name "$pg_name" \
  -e POSTGRES_USER=glyphlog -e POSTGRES_PASSWORD=glyphlog-parity-local \
  -e POSTGRES_DB=glyphlog_python -p 127.0.0.1::5432 postgres:15-alpine >/dev/null
until docker exec "$pg_name" pg_isready -h 127.0.0.1 -U glyphlog >/dev/null 2>&1; do sleep 1; done
docker exec "$pg_name" createdb -U glyphlog glyphlog_rust
port="$(docker port "$pg_name" 5432/tcp | head -1 | cut -d: -f2)"
creds="glyphlog:glyphlog-parity-local"
export GLYPHLOG_PARITY_PYTHON_DSN="postgresql://${creds}@127.0.0.1:${port}/glyphlog_python"
export GLYPHLOG_PARITY_RUST_DSN="postgresql://${creds}@127.0.0.1:${port}/glyphlog_rust"

for dsn in "$GLYPHLOG_PARITY_PYTHON_DSN" "$GLYPHLOG_PARITY_RUST_DSN"; do
  (cd "$root/apps/api" && DATABASE_URL="postgresql+asyncpg://${dsn#postgresql://}" \
    SECRET_KEY="$GLYPHLOG_PARITY_SECRET" "$python_bin" -m alembic upgrade head >/dev/null)
done

bash "$root/scripts/migration/cargo.sh" build --release --locked \
  --manifest-path apps/api-rust/Cargo.toml

# Rust corre en un contenedor; alcanza Postgres por el puerto publicado en el host.
MSYS_NO_PATHCONV=1 docker run -d --name "$rust_name" \
  -v glyphlog-rust-target:/target -w /tmp \
  -p 127.0.0.1:18452:18452 \
  -e DATABASE_URL="postgresql://${creds}@host.docker.internal:${port}/glyphlog_rust" \
  -e SECRET_KEY="$GLYPHLOG_PARITY_SECRET" -e ALGORITHM=HS256 \
  -e GLYPHLOG_RUST_BIND=0.0.0.0:18452 \
  "$image" /target/release/glyphlog-api-rust >/dev/null

# Catálogo vacío para que la comparación no dependa de proveedores externos.
cat > "$work_dir/reference.py" <<'PY'
from app.core.dependencies import get_catalog_enrichment_service
from app.main import app


class EmptyCatalog:
    async def find_genres(self, title: str, entry_type: object) -> list[str]:
        return []


app.dependency_overrides[get_catalog_enrichment_service] = EmptyCatalog
PY

api_path="$root/apps/api"
command -v cygpath >/dev/null && api_path="$(cygpath -w "$api_path")"
(cd "$work_dir" && PYTHONPATH="$api_path" \
  DATABASE_URL="postgresql+asyncpg://${GLYPHLOG_PARITY_PYTHON_DSN#postgresql://}" \
  SECRET_KEY="$GLYPHLOG_PARITY_SECRET" ALGORITHM=HS256 \
  exec "$python_bin" -m uvicorn reference:app --host 127.0.0.1 --port 18451 \
  --no-access-log >"$work_dir/uvicorn.log" 2>&1) &
uvicorn_pid=$!

for url in http://127.0.0.1:18451/health http://127.0.0.1:18452/health; do
  for _ in $(seq 1 60); do
    curl -fsS "$url" >/dev/null 2>&1 && break
    sleep 1
  done
  curl -fsS "$url" >/dev/null || {
    echo "No responde $url" >&2
    cat "$work_dir/uvicorn.log" >&2
    docker logs "$rust_name" >&2
    exit 1
  }
done

status=0
for script in "${scripts[@]}"; do
  echo "== $script"
  "$python_bin" "$root/scripts/migration/$script" || status=1
done
exit "$status"
