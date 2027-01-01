# ─────────────────────────────────────────────────────────────────────────────
# GlyphLog Web — Dockerfile multi-stage para producción
#
# Stage 1 (build):     Compila la app React/Vite con las variables de entorno
#                      de producción (VITE_API_URL, VITE_API_BASE_URL).
# Stage 2 (extension): Compila la extensión con WXT y empaqueta su zip.
#                      No depende del Stage 1.
# Stage 3 (serve):     Imagen mínima con nginx:alpine que sirve los estáticos
#                      y hace proxy_pass a la API.
# ─────────────────────────────────────────────────────────────────────────────

# ── Stage 1: Build ────────────────────────────────────────────────────────────
FROM node:20-alpine AS build
ENV PNPM_HOME="/pnpm"
ENV PATH="$PNPM_HOME:$PATH"
RUN corepack enable

WORKDIR /app

# Copiar archivos de configuración del monorepo para pnpm install
COPY package.json pnpm-lock.yaml pnpm-workspace.yaml ./
COPY apps/web/package.json ./apps/web/
COPY apps/api/package.json ./apps/api/

# Instalar dependencias respetando el lockfile
RUN pnpm install --frozen-lockfile

# Motor y modelos de las notas de voz (35 MB, con suma fijada). Antes que el código para que
# la capa se reutilice mientras no cambie el script.
COPY apps/web/scripts/fetch-voice-model.mjs ./apps/web/scripts/
RUN node apps/web/scripts/fetch-voice-model.mjs

# Copiar código del frontend
COPY apps/web ./apps/web

WORKDIR /app/apps/web

# Variables de entorno inyectadas en tiempo de build.
# VITE_* se empaquetan en el bundle de JS — visibles en el navegador.
ARG VITE_API_URL
ARG VITE_API_BASE_URL
ARG VITE_GOOGLE_CLIENT_ID
ARG VITE_TURNSTILE_SITE_KEY
ARG VITE_SUPPORT_KOFI_URL
ARG VITE_SUPPORT_GITHUB_URL
ARG VITE_ENABLE_GLYPHAI
ENV VITE_API_URL=$VITE_API_URL
ENV VITE_API_BASE_URL=$VITE_API_BASE_URL
ENV VITE_GOOGLE_CLIENT_ID=$VITE_GOOGLE_CLIENT_ID
ENV VITE_TURNSTILE_SITE_KEY=$VITE_TURNSTILE_SITE_KEY
ENV VITE_SUPPORT_KOFI_URL=$VITE_SUPPORT_KOFI_URL
ENV VITE_SUPPORT_GITHUB_URL=$VITE_SUPPORT_GITHUB_URL
ENV VITE_ENABLE_GLYPHAI=$VITE_ENABLE_GLYPHAI

# Build de producción de Vite → dist/
RUN pnpm build

# ── Stage 2: Extensión ───────────────────────────────────────────────────────
# El zip de Companion se genera dentro de la imagen para que lo que se despliega
# lleve siempre la extensión del código actual. El fichero no se versiona: hasta
# ahora lo regeneraba scripts/deploy.sh en la VM antigua y se quedó congelado.
# Esta etapa es independiente del stage de la web: no copia nada de él.
FROM node:20-alpine AS extension
ENV PNPM_HOME="/pnpm"
ENV PATH="$PNPM_HOME:$PATH"
RUN corepack enable && apk add --no-cache zip

WORKDIR /app

# Solo lo que necesita el workspace de la extensión, con el lockfile de la raíz
COPY package.json pnpm-lock.yaml pnpm-workspace.yaml ./
COPY apps/extension/package.json ./apps/extension/

RUN pnpm install --frozen-lockfile --filter glyphlog-companion-extension

COPY apps/extension ./apps/extension

WORKDIR /app/apps/extension

# `pnpm build` → `wxt build`, que compila en modo production (sin localhost en
# host_permissions) y deja el resultado en .output/chrome-mv3.
# El zip se crea desde dentro de esa carpeta para que manifest.json quede en la
# raíz del archivo y no se cuele el directorio padre. -X omite uid/gid.
RUN pnpm build \
    && cd .output/chrome-mv3 \
    && zip -r -X /app/glyphlog-companion.zip . -x '*.map'

# ── Stage 3: Serve con nginx ─────────────────────────────────────────────────
FROM nginx:alpine

# Copiar estáticos compilados desde el stage de build
COPY --from=build /app/apps/web/dist /usr/share/nginx/html

# Zip de la extensión en la ruta que enlaza el botón «Descargar extensión» de
# Perfil → Dispositivos (/extension/glyphlog-companion.zip).
COPY --from=extension /app/glyphlog-companion.zip /usr/share/nginx/html/extension/glyphlog-companion.zip

# Configuración de nginx (SPA routing, proxy a API, gzip, SSL)
COPY apps/web/nginx.conf /etc/nginx/conf.d/default.conf

# Directorio para certificados SSL (se monta como volumen en producción)
RUN mkdir -p /etc/nginx/certs

EXPOSE 80 443

HEALTHCHECK --interval=30s --timeout=5s --start-period=5s --retries=3 \
  CMD wget -q --spider http://127.0.0.1:80/health || exit 1

CMD ["nginx", "-g", "daemon off;"]
