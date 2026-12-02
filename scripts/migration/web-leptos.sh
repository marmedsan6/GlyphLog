#!/usr/bin/env bash
set -euo pipefail

root="$(cd "$(dirname "${BASH_SOURCE[0]}")/../.." && pwd)"
cd "$root"
image="glyphlog-web-leptos-dev:1.99.1"
pilot="$root/apps/web-leptos"
pilot_mount="$pilot"
if command -v cygpath >/dev/null; then
  pilot_mount="$(cygpath -m "$pilot")"
fi

in_toolchain() {
  MSYS_NO_PATHCONV=1 docker run --rm \
    --mount "type=bind,source=$pilot_mount,target=/app" \
    --mount type=volume,source=glyphlog-web-leptos-target,target=/target \
    --mount type=volume,source=glyphlog-web-leptos-registry,target=/usr/local/cargo/registry \
    "$image" "$@"
}

build_pilot() {
  docker build --quiet -t "$image" -f scripts/migration/web-dev.Dockerfile scripts/migration
  pnpm --filter @glyphlog/web exec tailwindcss --config tailwind.config.ts -i src/index.css \
    --content '../web-leptos/src/**/*.rs,../web-leptos/index.html' \
    -o ../web-leptos/tailwind.css --minify
  in_toolchain trunk build --release
}

build_react() (
  cd apps/web
  pnpm exec tsc -b
  # Vite no debe leer .env ni incluir valores locales en el piloto.
  node --input-type=module -e '
    import { build } from "vite";
    await build({
      envFile: false,
      define: {
        "import.meta.env.VITE_API_URL": JSON.stringify("/api/v1"),
        "import.meta.env.VITE_API_BASE_URL": JSON.stringify(""),
        "import.meta.env.VITE_GOOGLE_CLIENT_ID": JSON.stringify(""),
        "import.meta.env.VITE_COMPANION_EXTENSION_ID": JSON.stringify(""),
        "import.meta.env.VITE_COMPANION_STORE_URL": JSON.stringify(""),
      },
    });
  '
)

case "${1:-build}" in
  build) build_pilot ;;
  build-react) build_react ;;
  serve)
    node scripts/migration/web-leptos-server.mjs "${2:?Indica el origen de la API local}" "${3:-18455}"
    ;;
  check)
    in_toolchain cargo fmt --check
    in_toolchain cargo test --locked
    in_toolchain cargo clippy --locked --target wasm32-unknown-unknown -- -D warnings
    ;;
  incremental)
    # Cambia la marca del archivo sin editarlo, para volver a compilar el crate con dependencias calientes.
    in_toolchain bash -c 'trunk build --release && touch src/screen.rs && time trunk build --release'
    ;;
  benchmark)
    if [ -z "${GLYPHLOG_PILOT_API_IMAGE:-}" ]; then
      export GLYPHLOG_PILOT_API_IMAGE=glyphlog-web-pilot-api:local
      docker build --quiet -t "$GLYPHLOG_PILOT_API_IMAGE" apps/api-rust
    fi
    axe_dir="$(mktemp -d)"
    trap 'rm -f "$axe_dir/axe-core-4.11.1.tgz" "$axe_dir/package/axe.min.js"; rmdir "$axe_dir/package" "$axe_dir" 2>/dev/null || true' EXIT
    npm pack --quiet --pack-destination "$axe_dir" axe-core@4.11.1 >/dev/null
    tar -xzf "$axe_dir/axe-core-4.11.1.tgz" -C "$axe_dir" package/axe.min.js
    node scripts/migration/web-leptos-benchmark.mjs "$axe_dir/package/axe.min.js"
    ;;
  *)
    echo "Uso: $0 [build|build-react|serve API_ORIGIN [PORT]|check|incremental|benchmark]" >&2
    exit 2
    ;;
esac
