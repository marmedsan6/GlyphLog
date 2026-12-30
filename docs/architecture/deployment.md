# Estrategia de Despliegue

## Entornos

| Entorno | Frontend | Backend | Base de datos |
|---|---|---|---|
| **Development** (local) | Vite en `localhost:5173` | Rust en `localhost:8000` a través de nginx | PostgreSQL en Docker (`localhost:5433`) |
| **Production** | nginx sirviendo estáticos + Cloudflare | Rust detrás de nginx | PostgreSQL en Docker, sin puertos |

> La producción corre en el mini PC `pod02` con `docker-compose.minipc.yml` y Cloudflare Tunnel. El detalle operativo está en [docs/deploy/minipc-cloudflare-tunnel.md](../deploy/minipc-cloudflare-tunnel.md).

---

## Desarrollo local

El entorno local está diseñado para arrancar rápido sin configurar infraestructura manualmente.

### Paso 1 — Construir, migrar y arrancar

```bash
# Desde la raíz del monorepo
docker compose build
docker compose run --rm migrations
docker compose up -d
```

Esto levanta PostgreSQL (con volumen `postgres_data`), la API, nginx en el puerto 8000 y Vite en el 5173. El servicio `migrations` usa la misma imagen que `api` y ejecuta `glyphlog-api-rust --migrate`; el servidor no migra al arrancar (ADR-027).

### Paso 2 — Web en el host (opcional)

```bash
docker compose stop web
pnpm --filter web dev
```

Vite proxya `/api` a `GLYPHLOG_DEV_PROXY_TARGET`, que por defecto es `http://localhost:8000`.

### Puertos por defecto

| Servicio | Puerto | URL |
|---|---|---|
| Frontend (Vite) | 5173 | `http://localhost:5173` |
| API (nginx `api-gateway`) | 8000 | `http://localhost:8000` |
| PostgreSQL | 5433 | `localhost:5433` |
| Contrato OpenAPI | — | `glyphlog-api-rust --openapi` |

---

## Producción

### Frontend

- **Build**: `apps/web/Dockerfile` compila los estáticos con Vite y los sirve con nginx.
- **SPA routing**: `apps/web/nginx.minipc.conf` aplica `try_files ... /index.html` para que React Router funcione en navegación directa.
- **HTTPS y CDN**: Cloudflare, con `cloudflared` como túnel desde el mini PC.

### Backend

- **Servidor**: contenedor `api` de `docker-compose.minipc.yml`, sin puertos publicados; nginx le envía `/api/` y `/uploads/` y deja `/api/v1/ai/` sin buffering para el SSE.
- **Imágenes de catálogo**: las portadas y fondos de Trakt se guardan en `uploads/catalog`, dentro del mismo volumen `uploads` que las portadas subidas (ADR-036). Se sirven por `/api/v1/external/images/…`, no por `/uploads/`, y sobreviven a los despliegues con el volumen.
- **Despliegue**: construye la imagen, aplica las migraciones y sustituye los servicios. Si la migración falla, la versión anterior sigue en marcha.

  ```bash
  cd ~/glyphlog-prod
  sudo docker compose --env-file .env.production -f docker-compose.minipc.yml build && \
    sudo docker compose --env-file .env.production -f docker-compose.minipc.yml --profile migrations run --rm migrations && \
    sudo docker compose --env-file .env.production -f docker-compose.minipc.yml up -d
  ```

- **Reversión**: si el esquema cambió, `glyphlog-api-rust --migrate-revert` con la imagen nueva, que es la que contiene la bajada; después, arrancar la imagen anterior de Rust.

### Base de datos

- **Servicio**: contenedor `postgres` sin `ports`; solo es accesible dentro de la red del compose.
- **Persistencia**: volumen `postgres_data`, y copias con `pg_dump` desde `glyphlog-backup.sh`.
- **Esquema**: migraciones SQL embebidas en la imagen de la API (ADR-027).

---

## Consideraciones de CORS

La API solo acepta los orígenes de `ALLOWED_ORIGINS`, una lista JSON que lee `main.rs`; `CorsLayer`, en `http.rs`, la aplica con credenciales y los métodos de la API. Una lista con `*` impide arrancar.

| Entorno | Orígenes permitidos |
|---|---|
| Development | `http://localhost:5173` (valor por defecto en `docker-compose.yml`) |
| Production | el dominio de GlyphLog, declarado en `.env.production` |
