#!/usr/bin/env bash
# Maneja la copia aislada de GlyphLog para las pruebas de la etapa 7.
# Solo toca el proyecto de Compose «glyphlog-auditoria»: nunca producción.
#
#   arriba       levanta la copia (con migraciones) en http://127.0.0.1:8890
#   construir    crea imágenes desde este checkout y levanta la copia con ellas
#   sql "…"      ejecuta SQL en la base de la copia
#   logs [n]     últimas n líneas de la API, la web y el MCP (200 por defecto)
#   medir        CPU y memoria de cada contenedor de la copia
#   reiniciar-api  deja la API recién arrancada (pone a cero su pico de memoria)
#   pico         pico de memoria de la API, reinicios y muertes por falta de memoria
#   reiniciar-falsos  vuelve a leer proveedores-falsos.mjs
#   test …       pasa cargo test con una base limpia, p. ej. test rate_limit
#   abajo        borra la copia con sus datos
set -euo pipefail

here="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
root="$(cd "$here/../.." && pwd)"
marker="$here/.imagenes-propias"

docker_cmd=(docker)
docker version >/dev/null 2>&1 || docker_cmd=(sudo -n docker)

if [ -f "$marker" ]; then
  export API_IMAGE=glyphlog-auditoria-api WEB_IMAGE=glyphlog-auditoria-web MCP_IMAGE=glyphlog-auditoria-mcp
fi

compose() {
  if [ "${docker_cmd[0]}" = sudo ]; then
    sudo -n API_IMAGE="${API_IMAGE:-}" WEB_IMAGE="${WEB_IMAGE:-}" MCP_IMAGE="${MCP_IMAGE:-}" \
      GLYPHAI_DAILY_LIMIT="${GLYPHAI_DAILY_LIMIT:-}" GLYPHAI_MONTHLY_BUDGET="${GLYPHAI_MONTHLY_BUDGET:-}" \
      GLYPHAI_DAILY_BUDGET="${GLYPHAI_DAILY_BUDGET:-}" GLYPHAI_USER_DAILY_BUDGET="${GLYPHAI_USER_DAILY_BUDGET:-}" \
      docker compose -f "$here/compose.yml" "$@"
  else
    docker compose -f "$here/compose.yml" "$@"
  fi
}

case "${1:-}" in
  arriba)
    compose up -d --wait postgres
    compose run --rm migrations
    compose up -d --wait api mcp web proveedores
    ;;
  construir)
    "${docker_cmd[@]}" build -q -t glyphlog-auditoria-api "$root/apps/api-rust"
    "${docker_cmd[@]}" build -q -t glyphlog-auditoria-mcp -f "$root/apps/mcp/Dockerfile" "$root"
    "${docker_cmd[@]}" build -q -t glyphlog-auditoria-web -f "$root/apps/web/Dockerfile" \
      --build-arg VITE_API_URL=/api/v1 --build-arg VITE_API_BASE_URL= --build-arg VITE_ENABLE_GLYPHAI=true "$root"
    touch "$marker"
    exec bash "$0" arriba
    ;;
  sql)
    compose exec -T postgres psql -U glyphlog -d glyphlog -v ON_ERROR_STOP=1 -c "$2"
    ;;
  logs)
    compose logs --no-color --tail "${2:-200}" api web mcp
    ;;
  medir)
    ids="$(compose ps -q)"
    # shellcheck disable=SC2086
    "${docker_cmd[@]}" stats --no-stream --format '{{.Name}}\t{{.CPUPerc}}\t{{.MemUsage}}' $ids
    ;;
  reiniciar-api)
    compose restart api >/dev/null 2>&1
    compose up -d --wait api >/dev/null 2>&1
    ;;
  reiniciar-falsos)
    compose restart proveedores >/dev/null 2>&1
    ;;
  pico)
    id="$(compose ps -a -q api)"
    "${docker_cmd[@]}" inspect -f 'reinicios={{.RestartCount}} sin_memoria={{.State.OOMKilled}} arranque={{.State.StartedAt}}' "$id"
    compose exec -T api sh -c 'echo "pico=$(cat /sys/fs/cgroup/memory.peak) limite=$(cat /sys/fs/cgroup/memory.max)"; grep -E "^(max|oom_kill) " /sys/fs/cgroup/memory.events | tr " " "="'
    ;;
  test)
    shift
    name="prueba_$(date +%s)_$$"
    compose exec -T postgres createdb -U glyphlog "$name"
    trap 'compose exec -T postgres dropdb --force -U glyphlog "$name"' EXIT
    url="postgresql://glyphlog:glyphlog@postgres:5432/$name"
    CARGO_DOCKER_ARGS="--network glyphlog-auditoria_auditoria -e DATABASE_URL=$url -e GLYPHLOG_TEST_DATABASE_URL=$url" \
      bash "$root/scripts/migration/cargo.sh" run --quiet --locked --manifest-path apps/api-rust/Cargo.toml -- --migrate
    CARGO_DOCKER_ARGS="--network glyphlog-auditoria_auditoria -e DATABASE_URL=$url -e GLYPHLOG_TEST_DATABASE_URL=$url" \
      bash "$root/scripts/migration/cargo.sh" test --quiet --locked --manifest-path apps/api-rust/Cargo.toml "$@" -- --include-ignored
    ;;
  abajo)
    compose down -v --remove-orphans
    rm -f "$marker"
    ;;
  *)
    sed -n '2,16p' "${BASH_SOURCE[0]}"
    exit 1
    ;;
esac
