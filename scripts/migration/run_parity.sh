#!/usr/bin/env bash
# Levanta FastAPI (host, venv de apps/api) y Rust (Docker) contra bases gemelas
# creadas con Alembic y ejecuta los scripts de paridad indicados.
# Uso: bash scripts/migration/run_parity.sh [script.py ...]
#      (por defecto: entries_parity.py collection_parity.py)
# Variables opcionales: PYTHON (intérprete con requirements-dev de apps/api),
# GLYPHLOG_PARITY_GOOGLE_MODE=configured (usa un client ID sintético),
# GLYPHLOG_PARITY_LLM_MODE=invalid, no-key o bedrock (según el script).
# GLYPHLOG_PARITY_YOUTUBE_MODE=unconfigured prueba la dependencia sin configurar.
set -euo pipefail

root="$(cd "$(dirname "${BASH_SOURCE[0]}")/../.." && pwd)"
python_bin="${PYTHON:-$root/apps/api/.venv/Scripts/python.exe}"
[ -x "$python_bin" ] || python_bin="$root/apps/api/.venv/bin/python"
image="glyphlog-rust-dev:1.99"
pg_name="glyphlog-rust-parity-$$"
rust_name="glyphlog-rust-parity-server-$$"
scripts=("$@")
[ ${#scripts[@]} -gt 0 ] || scripts=(entries_parity.py collection_parity.py)

export GLYPHLOG_PARITY_SECRET="glyphlog-parity-fixture-key-only-2026"
work_dir="$(mktemp -d)"
mkdir -p "$work_dir/rust"
host_work_dir="$work_dir"
command -v cygpath >/dev/null && host_work_dir="$(cygpath -m "$work_dir")"
export GLYPHLOG_PARITY_PYTHON_UPLOADS="$host_work_dir/uploads"
export GLYPHLOG_PARITY_RUST_UPLOADS="$host_work_dir/rust/uploads"
# Elige una zona en la que la fecha civil difiera de la de los procesos.
read -r rust_tz GLYPHLOG_PARITY_PG_TZ < <("$python_bin" - <<'PY' | tr -d '\r'
from datetime import datetime, timedelta, timezone

local = datetime.now().astimezone()
offset = local.strftime("%z")
rust_tz = "PAR" + ("-" if offset[0] == "+" else "+") + offset[1:3] + ":" + offset[3:5]
pg_zone = "Etc/GMT+12" if local.astimezone(timezone(timedelta(hours=-12))).date() != local.date() \
    else "Pacific/Kiritimati"
print(rust_tz, pg_zone)
PY
)
export GLYPHLOG_PARITY_PG_TZ
uvicorn_pid=""
llm_pid=""
catalog_pid=""

cleanup() {
  [ -n "$uvicorn_pid" ] && kill "$uvicorn_pid" 2>/dev/null || true
  [ -n "$llm_pid" ] && kill "$llm_pid" 2>/dev/null || true
  [ -n "$catalog_pid" ] && kill "$catalog_pid" 2>/dev/null || true
  docker rm -f "$rust_name" "$pg_name" >/dev/null 2>&1 || true
  rm -rf "$work_dir"
}
trap cleanup EXIT

docker run --rm -d --name "$pg_name" \
  -e POSTGRES_USER=glyphlog -e POSTGRES_PASSWORD=glyphlog-parity-local \
  -e POSTGRES_DB=glyphlog_python -p 127.0.0.1::5432 postgres:15-alpine \
  -c "timezone=$GLYPHLOG_PARITY_PG_TZ" >/dev/null
until docker exec "$pg_name" pg_isready -h 127.0.0.1 -U glyphlog >/dev/null 2>&1; do sleep 1; done
docker exec "$pg_name" createdb -U glyphlog glyphlog_rust
port="$(docker port "$pg_name" 5432/tcp | head -1 | cut -d: -f2)"
creds="glyphlog:glyphlog-parity-local"
export GLYPHLOG_PARITY_PYTHON_DSN="postgresql://${creds}@127.0.0.1:${port}/glyphlog_python"
export GLYPHLOG_PARITY_RUST_DSN="postgresql://${creds}@127.0.0.1:${port}/glyphlog_rust"

api_path="$root/apps/api"
command -v cygpath >/dev/null && api_path="$(cygpath -m "$api_path")"
# Alembic y Uvicorn arrancan fuera del checkout, sin cargar su .env.
sed "s|^script_location = alembic$|script_location = $api_path/alembic|" \
  "$root/apps/api/alembic.ini" > "$work_dir/alembic.ini"
for dsn in "$GLYPHLOG_PARITY_PYTHON_DSN" "$GLYPHLOG_PARITY_RUST_DSN"; do
  (cd "$work_dir" && DATABASE_URL="postgresql+asyncpg://${dsn#postgresql://}" \
    SECRET_KEY="$GLYPHLOG_PARITY_SECRET" "$python_bin" -m alembic upgrade head >/dev/null)
done

export GLYPHLOG_PARITY_GOOGLE_CLIENT_ID=""
if [ "${GLYPHLOG_PARITY_GOOGLE_MODE:-}" = "configured" ]; then
  export GLYPHLOG_PARITY_GOOGLE_CLIENT_ID="glyphlog-parity.apps.googleusercontent.com"
fi
export GLYPHLOG_PARITY_QUOTA=12
export AI_COMPLETION_PROVIDER=openai
export OPENAI_API_KEY=glyphlog-parity-llm
unset OPENAI_ADMIN_KEY OPENAI_ORG_ID OPENAI_PROJECT_ID
export OPENAI_MODEL=glyphlog-parity-model
export OPENAI_BASE_URL=http://127.0.0.1:18453/fixture/v1
export GLYPHLOG_OPENAI_READ_TIMEOUT_MS=200
export IGDB_CLIENT_ID=fixture-id
export IGDB_CLIENT_SECRET=fixture-secret
export GLYPHLOG_PARITY_LLM_MODE="${GLYPHLOG_PARITY_LLM_MODE:-openai}"
case "$GLYPHLOG_PARITY_LLM_MODE" in
  openai) ;;
  bedrock) export AI_COMPLETION_PROVIDER=bedrock ;;
  invalid) export AI_COMPLETION_PROVIDER=glyphlog-parity-invalid ;;
  no-key) export OPENAI_API_KEY="" ;;
  *) echo "Modo LLM de paridad desconocido" >&2; exit 1 ;;
esac
export AWS_ACCESS_KEY_ID=glyphlog-parity-aws
export AWS_SECRET_ACCESS_KEY=glyphlog-parity-aws
export AWS_SESSION_TOKEN=glyphlog-parity-aws
export AWS_EC2_METADATA_DISABLED=true
export AWS_ENDPOINT_URL_BEDROCK_RUNTIME=http://127.0.0.1:18454
export BEDROCK_MODEL_ID=us.anthropic.claude-haiku-4-5-fixture-v1:0
export BEDROCK_REGION=us-east-1
export LANGGRAPH_DEFAULT_RECURSION_LIMIT=5
export YOUTUBE_API_KEY=glyphlog-parity-youtube
if [ "${GLYPHLOG_PARITY_YOUTUBE_MODE:-}" = "unconfigured" ]; then
  export YOUTUBE_API_KEY=""
fi
export GLYPHLOG_YOUTUBE_DATA_TIMEOUT_MS=400
export GLYPHLOG_YOUTUBE_TRANSCRIPT_TIMEOUT_MS=400
unset AWS_PROFILE AWS_DEFAULT_PROFILE AWS_BEARER_TOKEN_BEDROCK
export AWS_CONFIG_FILE="$host_work_dir/aws-config-fixture"
export AWS_SHARED_CREDENTIALS_FILE="$host_work_dir/aws-credentials-fixture"

"$python_bin" "$root/scripts/migration/import_parity.py" --serve >"$work_dir/llm.log" 2>&1 &
llm_pid=$!
for _ in $(seq 1 10); do
  curl -fsS http://127.0.0.1:18453/requests >/dev/null 2>&1 && break
  sleep 1
done
curl -fsS http://127.0.0.1:18453/requests >/dev/null || {
  cat "$work_dir/llm.log" >&2
  exit 1
}

"$python_bin" "$root/scripts/migration/external_search_parity.py" --serve >"$work_dir/catalog.log" 2>&1 &
catalog_pid=$!
for _ in $(seq 1 10); do
  curl -fsS http://127.0.0.1:18454/requests >/dev/null 2>&1 && break
  sleep 1
done
curl -fsS http://127.0.0.1:18454/requests >/dev/null || {
  cat "$work_dir/catalog.log" >&2
  exit 1
}

urls=(http://127.0.0.1:18451/health)
if [ "${GLYPHLOG_PARITY_REFERENCE_ONLY:-0}" != "1" ]; then
  bash "$root/scripts/migration/cargo.sh" build --release --locked \
    --manifest-path apps/api-rust/Cargo.toml
  urls+=(http://127.0.0.1:18452/health)
# Rust corre en un contenedor; alcanza Postgres por el puerto publicado en el host.
MSYS_NO_PATHCONV=1 docker run -d --name "$rust_name" \
  -v glyphlog-rust-target:/target -v "$host_work_dir/rust:/parity" -w /parity \
  -p 127.0.0.1:18452:18452 \
  -e DATABASE_URL="postgresql://${creds}@host.docker.internal:${port}/glyphlog_rust" \
  -e SECRET_KEY="$GLYPHLOG_PARITY_SECRET" -e ALGORITHM=HS256 \
  -e ACCESS_TOKEN_EXPIRE_MINUTES=42 -e RATE_LIMIT_REGISTER=12/minute -e RATE_LIMIT_LOGIN=12/minute \
  -e GOOGLE_CLIENT_ID="$GLYPHLOG_PARITY_GOOGLE_CLIENT_ID" \
  -e AI_COMPLETION_PROVIDER -e OPENAI_API_KEY -e OPENAI_MODEL \
  -e OPENAI_BASE_URL=http://host.docker.internal:18453/fixture/v1 \
  -e GLYPHLOG_OPENAI_READ_TIMEOUT_MS \
  -e AWS_ACCESS_KEY_ID -e AWS_SECRET_ACCESS_KEY -e AWS_SESSION_TOKEN -e AWS_EC2_METADATA_DISABLED \
  -e AWS_ENDPOINT_URL_BEDROCK_RUNTIME=http://host.docker.internal:18454 \
  -e BEDROCK_MODEL_ID -e BEDROCK_REGION \
  -e GLYPHLOG_BEDROCK_CHAT_READ_TIMEOUT_MS=900 -e LANGGRAPH_DEFAULT_RECURSION_LIMIT \
  -e YOUTUBE_API_KEY -e GLYPHLOG_YOUTUBE_DATA_TIMEOUT_MS -e GLYPHLOG_YOUTUBE_TRANSCRIPT_TIMEOUT_MS \
  -e YOUTUBE_DATA_API_BASE_URL=http://host.docker.internal:18454/youtube/v3/ \
  -e YOUTUBE_TRANSCRIPT_BASE_URL=http://host.docker.internal:18454/transcript/ \
  -e IGDB_CLIENT_ID -e IGDB_CLIENT_SECRET \
  -e ANILIST_BASE_URL=http://host.docker.internal:18454/anilist \
  -e IGDB_BASE_URL=http://host.docker.internal:18454/igdb \
  -e TWITCH_TOKEN_URL=http://host.docker.internal:18454/oauth2/token \
  -e HLTB_BASE_URL=http://host.docker.internal:18454/hltb/ \
  -e GLYPHLOG_RUST_BIND=0.0.0.0:18452 -e TZ="$rust_tz" -e PGTZ="$GLYPHLOG_PARITY_PG_TZ" \
  "$image" /target/release/glyphlog-api-rust >/dev/null
fi

# El catálogo real de FastAPI y el de Rust reciben los mismos fixtures locales.
cat > "$work_dir/reference.py" <<'PY'
import os
import json
from types import SimpleNamespace
from typing import Any
from unittest.mock import patch

import httplib2
import boto3
import httpx
import requests
from botocore.config import Config
from googleapiclient.discovery import Resource, build_from_document
from googleapiclient.discovery_cache import get_static_doc
from howlongtobeatpy.HTMLRequests import HTMLRequests
from openai import OpenAI
from youtube_transcript_api import _api as transcript_api, _transcripts

from app.core.dependencies import get_chat_model
from app.integrations import igdb_client, llm
from app.integrations.anilist_client import AniListClient
from app.integrations.youtube import client as youtube_client
from app.main import app


class FixtureOpenAI(OpenAI):
    def __init__(self, **kwargs: str) -> None:
        seconds = int(os.environ["GLYPHLOG_OPENAI_READ_TIMEOUT_MS"]) / 1000
        super().__init__(timeout=httpx.Timeout(600, connect=5, read=seconds), **kwargs)


base = "http://127.0.0.1:18454"

get_chat_model().client = boto3.client(
    "bedrock-runtime", endpoint_url=base, region_name=os.environ["BEDROCK_REGION"],
    aws_access_key_id=os.environ["AWS_ACCESS_KEY_ID"],
    aws_secret_access_key=os.environ["AWS_SECRET_ACCESS_KEY"],
    config=Config(read_timeout=0.9),
)


def build_youtube(service: str, version: str, *, developerKey: str) -> Resource:
    doc = json.loads(get_static_doc(service, version))
    doc["rootUrl"] = base + "/"
    timeout = int(os.environ["GLYPHLOG_YOUTUBE_DATA_TIMEOUT_MS"]) / 1000
    return build_from_document(doc, http=httplib2.Http(timeout=timeout), developerKey=developerKey)


class FixtureTranscriptSession(requests.Session):
    def request(self, method: str, url: str, **kwargs: Any) -> requests.Response:
        timeout = int(os.environ["GLYPHLOG_YOUTUBE_TRANSCRIPT_TIMEOUT_MS"]) / 1000
        # La librería ata la cookie de consentimiento al dominio youtube.com.
        if self.cookies.get("CONSENT", domain=".youtube.com"):
            self.cookies.set("CONSENT", self.cookies.get("CONSENT", domain=".youtube.com"),
                             domain="127.0.0.1")
        return super().request(method, url, timeout=timeout, **kwargs)


youtube_client.build = build_youtube
_transcripts.WATCH_URL = base + "/transcript/watch?v={video_id}"
transcript_api.requests = SimpleNamespace(Session=FixtureTranscriptSession)
AniListClient.BASE_URL = base + "/anilist"
igdb_client.IGDB_BASE_URL = base + "/igdb"
igdb_client.TWITCH_TOKEN_URL = base + "/oauth2/token"
HTMLRequests.BASE_URL = base + "/hltb/"
HTMLRequests.REFERER_HEADER = HTMLRequests.BASE_URL
HTMLRequests.SEARCH_URL = HTMLRequests.BASE_URL + "api/s/"
llm.OpenAI = FixtureOpenAI
# Google descarga certificados antes de parsear el JWT. Solo se sustituye el I/O.
patch("google.oauth2.id_token._fetch_certs", return_value={}).start()
PY

(cd "$work_dir" && PYTHONPATH="$api_path" \
  DATABASE_URL="postgresql+asyncpg://${GLYPHLOG_PARITY_PYTHON_DSN#postgresql://}" \
  SECRET_KEY="$GLYPHLOG_PARITY_SECRET" ALGORITHM=HS256 \
  ACCESS_TOKEN_EXPIRE_MINUTES=42 RATE_LIMIT_REGISTER=12/minute RATE_LIMIT_LOGIN=12/minute \
  GOOGLE_CLIENT_ID="$GLYPHLOG_PARITY_GOOGLE_CLIENT_ID" DEBUG=false \
  exec "$python_bin" -m uvicorn reference:app --host 127.0.0.1 --port 18451 --no-proxy-headers \
  --no-access-log >"$work_dir/uvicorn.log" 2>&1) &
uvicorn_pid=$!

for url in "${urls[@]}"; do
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
  if ! "$python_bin" "$root/scripts/migration/$script"; then
    status=1
    if [ "$script" = import_parity.py ]; then
      tail -n 25 "$work_dir/uvicorn.log" "$work_dir/llm.log" >&2
    fi
    if [ "$script" = external_search_parity.py ] || [ "$script" = recommendations_youtube_parity.py ] || [ "$script" = glyphai_parity.py ]; then
      tail -n 25 "$work_dir/uvicorn.log" "$work_dir/catalog.log" >&2
      docker logs --tail 25 "$rust_name" >&2 || true
    fi
  fi
done
exit "$status"
