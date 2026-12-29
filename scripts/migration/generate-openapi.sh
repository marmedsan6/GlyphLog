#!/usr/bin/env bash
# Usa Cargo local si está instalado y, en su defecto, Docker mediante cargo.sh.
set -euo pipefail
cd "$(dirname "${BASH_SOURCE[0]}")/../.."
cargo_cmd=(cargo)
if ! command -v cargo >/dev/null; then
  cargo_cmd=(bash scripts/migration/cargo.sh)
fi

# No truncar el contrato versionado si falla la compilación.
output="$(mktemp apps/web/openapi.json.XXXXXX)"
trap 'rm -f "$output"' EXIT
"${cargo_cmd[@]}" run --quiet --locked --manifest-path apps/api-rust/Cargo.toml -- --openapi > "$output"
chmod 644 "$output"
mv "$output" apps/web/openapi.json
