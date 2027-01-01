# syntax=docker/dockerfile:1
# Imagen del servidor MCP de GlyphLog para producción.
# Sirve HTTP streamable en /mcp (puerto 8787) dentro de la red de compose;
# nginx publica /mcp con TLS hacia fuera.

FROM node:26-alpine AS build
# Node 26 ya no trae corepack; pnpm se instala como paquete global.
RUN npm install -g pnpm@9.0.0
WORKDIR /build
COPY package.json pnpm-workspace.yaml pnpm-lock.yaml .npmrc ./
COPY packages/api-client/package.json packages/api-client/
COPY apps/mcp/package.json apps/mcp/
RUN --mount=type=cache,target=/root/.local/share/pnpm/store \
    pnpm install --frozen-lockfile --filter @glyphlog/mcp...
COPY packages/api-client packages/api-client
COPY apps/mcp apps/mcp
# `...` incluye las dependencias del workspace: api-client compila antes que mcp.
RUN pnpm --filter @glyphlog/mcp... build

FROM node:26-alpine
WORKDIR /app
ENV NODE_ENV=production
# Estructura mínima que conservan los symlinks de pnpm: el store raíz y los
# node_modules de cada paquete del workspace.
COPY --from=build /build/node_modules ./node_modules
COPY --from=build /build/packages/api-client ./packages/api-client
COPY --from=build /build/apps/mcp/dist ./apps/mcp/dist
COPY --from=build /build/apps/mcp/package.json ./apps/mcp/package.json
COPY --from=build /build/apps/mcp/node_modules ./apps/mcp/node_modules
ENV GLYPHLOG_API_URL=http://api:8000
# Dentro del contenedor hay que escuchar en 0.0.0.0 para que el mapeo de
# puertos del compose sea alcanzable desde fuera.
ENV GLYPHLOG_MCP_BIND=0.0.0.0
EXPOSE 8787
USER node
HEALTHCHECK --interval=10s --timeout=3s --start-period=5s --retries=3 \
    CMD ["node", "-e", "fetch('http://127.0.0.1:8787/health').then(r=>process.exit(r.ok?0:1)).catch(()=>process.exit(1))"]
CMD ["node", "apps/mcp/dist/index.js", "--http", "--port", "8787"]
