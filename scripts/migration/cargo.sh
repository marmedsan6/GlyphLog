#!/usr/bin/env bash
# Ejecuta cargo dentro de Docker con el checkout montado en /work.
# El target y el registro viven en volúmenes de Docker: fuera de OneDrive y
# reutilizables entre ejecuciones.
# Uso: bash scripts/migration/cargo.sh test --locked --manifest-path apps/api-rust/Cargo.toml
# Variables opcionales: CARGO_DOCKER_ARGS (p. ej. "-p 18452:18452 -e DATABASE_URL=...").
set -euo pipefail

image="glyphlog-rust-dev:1.99"
root="$(cd "$(dirname "${BASH_SOURCE[0]}")/../.." && pwd)"

docker_cmd=(docker)
if ! docker version >/dev/null 2>&1 && sudo -n docker version >/dev/null 2>&1; then
  docker_cmd=(sudo -n docker)
fi

if ! "${docker_cmd[@]}" image inspect "$image" >/dev/null 2>&1; then
  "${docker_cmd[@]}" build -q -t "$image" -f "$root/scripts/migration/rust-dev.Dockerfile" "$root/scripts/migration" >/dev/null
fi

tty_flag=()
[ -t 1 ] && tty_flag=(-t)

# MSYS_NO_PATHCONV evita que Git Bash reescriba /work como ruta de Windows.
# shellcheck disable=SC2086
MSYS_NO_PATHCONV=1 exec "${docker_cmd[@]}" run --rm -i "${tty_flag[@]}" \
  -v "$root:/work" \
  -v glyphlog-cargo-registry:/usr/local/cargo/registry \
  -v "${CARGO_TARGET_VOLUME:-glyphlog-rust-target}:/target" \
  -e CARGO_TARGET_DIR=/target \
  -w /work \
  ${CARGO_DOCKER_ARGS:-} \
  "$image" cargo "$@"
