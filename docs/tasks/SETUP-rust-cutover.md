# [SETUP] Cutover de la API a Rust

> **Estado:** completada  
> **Prioridad:** alta  
> **Dependencias:** T0–T7

## Contexto

Rust tiene paridad con FastAPI para las rutas ya portadas. GlyphAI y Alembic siguen usando la imagen Python.

Esta tarea registra el cutover original. El port posterior de GlyphAI y la retirada del servicio Python permanente se registran en [T8](REFACTOR-rust-glyphai.md).

## Objetivo

Ejecutar Rust como `api` detrás de nginx en producción y desarrollo, con reversión a FastAPI sobre los mismos datos, JWT y archivos subidos.

## Especificación y test design

Implementación directa de T9 según el [plan de migración](../migration/plan-ejecucion.md). Los comandos de operación y las variables están en la [guía de cutover](../migration/README.md#activar-rust-en-producción).

## Tareas técnicas

- [x] Imagen multi-etapa con Cargo `--locked`, usuario UID/GID `100:101` y healthcheck HTTP del binario.
- [x] Reparto de rutas en nginx, SSE sin buffering y gateway de desarrollo compatible con el proxy Vite.
- [x] Ejecución de Alembic en la imagen Python antes de arrancar la API nueva.
- [x] Cabeceras reenviadas con la semántica de confianza de Uvicorn 0.49 para las cuotas y las redirecciones.
- [x] Reversión con override Compose. Ensayo de ida y vuelta sobre el mismo PostgreSQL y volumen.

## Matriz de comprobaciones

| Comprobación | Ejecución | Resultado |
| --- | --- | --- |
| Pruebas de cabeceras | `cargo.sh test --locked --lib proxy_headers` | Red inicial por los tipos aún ausentes. Cinco casos de proxy en verde con la implementación. |
| Formato y Clippy | `cargo.sh fmt -- --check` y `cargo.sh clippy --locked --all-targets -- -D warnings` | Ambos salieron con código 0. |
| Pruebas Rust | `cargo.sh test --locked --all-targets` y `cargo.sh test --locked --doc` | 33 unitarias, dos de integración y una doctest. Cero fallos. |
| Paridad completa | `run_parity.sh entries_parity.py collection_parity.py account_parity.py profile_stats_parity.py import_parity.py external_search_parity.py recommendations_youtube_parity.py` | 890 comprobaciones declaradas por el arnés. 117 de entradas, 213 de colección, 144 de cuenta, 203 de perfil/estadísticas, 117 de importación, 45 de búsqueda y 51 de recomendaciones/YouTube. |
| Build y arranque prod | `compose build api-python api nginx`, `up -d --wait --no-build`, `nginx -t` y `glyphlog-api-rust --healthcheck` | Los cuatro servicios saludables. Frontend compilado con `tsc -b` y Vite. |
| Esquema | `compose run --rm --no-deps -T api-python alembic upgrade head` y `alembic current` | Base vacía migrada a `b7e2c4d6f8a1 (head)`. Segunda ejecución sin migraciones pendientes. |
| Preparación de subidas | Directorios simulados como `root:root` y bloque de `deploy.sh` | `/app/uploads`, `covers` y `avatars` quedaron con dueño `100:101` y modo 755. |
| Salud y proxy | HTTP y HTTPS al nginx aislado | `/health` y SPA 200, colección anónima 401 y dispositivos 307 con esquema HTTPS y query conservada. |
| Cuenta | Registro y login a través de nginx | 201 y 200. JWT utilizado en Rust y FastAPI. |
| Entrada y portada | Creación multipart, lectura, edición y borrado en Rust | 201, PNG servido por `/uploads` con 200 y bytes idénticos, lectura 200, edición 200, borrado 204 y lectura posterior 404. |
| Avatar | Subida multipart y descarga por nginx | 200 y WebP válido en `/uploads/avatars/` con 200. |
| GlyphAI | `GET /api/v1/ai/conversations` y `POST /api/v1/ai/chat` vía nginx | Conversaciones 200. Chat 200 con SSE, evento de conversación y error esperado de proveedor sin credenciales AWS. |
| Cuotas por IP | Cuatro logins vía nginx con distintos `X-Forwarded-For` | 401, 401, 429 para un cliente y 401 para el siguiente. Los prefijos no confiables de la cadena variaron. |
| Reversión y reactivación | `compose -f docker-compose.prod.yml -f docker-compose.rollback.yml up -d --wait --no-build` y arranque posterior sin override | `api` ejecutó Uvicorn 0.49.0 y luego Rust. Ambos recuperaron el JWT, la entrada editada, la portada, el avatar y GlyphAI. |
| Desarrollo | `compose config --quiet` y arranque con ambos archivos | Vite obtuvo un 307 de Rust con el host público de Vite en ambas variantes. La local devolvió 200 en `/health` a través del gateway. La variante VM también devolvió 401 de GlyphAI vía Vite y WatchFiles recargó Python tras tocar un fichero dentro del contenedor de prueba. |
| Limpieza | `compose down --volumes --remove-orphans` en los proyectos de prueba | Contenedores, redes y volúmenes retirados. |

Todos los comandos de Cargo usaron `bash scripts/migration/cargo.sh` y `--manifest-path apps/api-rust/Cargo.toml` antes del separador `--` cuando correspondía. También pasaron `bash -n scripts/deploy.sh` y `git diff --check`.

## Notas técnicas

- El ensayo usó Docker Desktop con Compose v5.3.1, el proyecto `glyphlog-cutover-test` y archivos de entorno y TLS sintéticos fuera del checkout. Se ejecutaron las fases Compose de `deploy.sh` sin su actualización de Git.
- El primer POST de entrada devolvió 422 porque el fixture omitía `status`, un campo obligatorio del contrato. El primer arranque en desarrollo agotó el periodo de gracia de Python mientras corría Alembic y arrancaba Uvicorn. Con el campo presente y un periodo de gracia de 60 s para Python, pasaron ambos casos.
- En desarrollo, la disponibilidad HTTP de Vite llega después de que Compose arranque el contenedor. El smoke esperó a que Vite terminara la instalación e iniciara el servidor.
- Para producción quedan por verificar la capacidad del builder del VPS, el tráfico por los proxies reales y el acceso a proveedores con credenciales del despliegue. El ensayo local cubrió certificados sintéticos y directorios heredados simulados.

## Archivos relevantes

- [Imagen Rust](../../apps/api-rust/Dockerfile) y [cabeceras reenviadas](../../apps/api-rust/src/proxy_headers.rs).
- [Compose prod](../../docker-compose.prod.yml), [rollback](../../docker-compose.rollback.yml), [Compose local](../../docker-compose.yml) y [Compose VM](../../docker-compose.dev.yml).
- [Nginx prod](../../apps/web/nginx.conf), [gateway dev](../../apps/web/nginx.dev.conf), [Vite](../../apps/web/vite.config.ts) y [despliegue](../../scripts/deploy.sh).
