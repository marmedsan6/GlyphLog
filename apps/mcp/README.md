# @glyphlog/mcp — servidor MCP de GlyphLog

Servidor [MCP](https://modelcontextprotocol.io) que expone tu colección de
GlyphLog como **tools** para cualquier chat con soporte MCP (Claude Desktop,
Claude Code, Codex, Cursor, …). El chat usa **su propio modelo y su propia
suscripción**: el servidor no tiene ningún modelo ni paga ninguna API externa.
Por debajo, cada tool llama a la API REST de GlyphLog con tu JWT, así que los
roles y permisos de la API aplican exactamente igual.

## Tools disponibles

| Tool              | Descripción                                                              |
| ----------------- | ------------------------------------------------------------------------ |
| `login`           | Inicia sesión con email/contraseña (en stdio guarda el token localmente) |
| `get_profile`     | Perfil del usuario autenticado                                           |
| `list_entries`    | Lista la colección con filtros (tipo, búsqueda, orden, paginación)       |
| `get_entry`       | Detalle de una entrada por UUID                                          |
| `create_entry`    | Añade una entrada (título, tipo, estado, valoración, total de progreso…) |
| `update_entry`    | Edita campos de una entrada                                              |
| `delete_entry`    | Elimina una entrada                                                      |
| `update_progress` | Registra progreso (episodios/capítulos/horas/visionados) y opcionalmente completa |
| `stats_overview`  | Métricas del dashboard                                                   |
| `search_catalog`  | Busca en AniList / IGDB / Trakt                                          |
| `game_playtime`   | Horas aproximadas de un juego                                            |

## Uso local (stdio) — recomendado para un usuario

```bash
pnpm --filter @glyphlog/mcp build
```

Añade el servidor a tu cliente MCP. Ejemplo para Claude Code
(`~/.claude.json` o `.mcp.json` del proyecto):

```json
{
  "mcpServers": {
    "glyphlog": {
      "command": "node",
      "args": ["/ruta/al/repo/GlyphLog/apps/mcp/dist/index.js"]
    }
  }
}
```

Después, dentro del chat, ejecuta la tool `login` con tu email y contraseña
(el token se guarda en `~/.config/glyphlog/config.json`, permisos 600), o
configura `GLYPHLOG_ACCESS_TOKEN` en el entorno del servidor.

## Uso remoto (HTTP streamable) — varios usuarios, un endpoint

```bash
node apps/mcp/dist/index.js --http --port 8787
# → http://127.0.0.1:8787/mcp  (GET /health para healthchecks)
```

Cada petición debe llevar la cabecera `Authorization: Bearer <access_token>`
(el JWT que emite `POST /api/v1/auth/login`), así cada usuario del equipo usa
sus propios permisos.

En producción el servicio `mcp` ya está definido en `docker-compose.prod.yml`
(imagen desde `apps/mcp/Dockerfile`) y nginx publica `https://tu-dominio/mcp`
con TLS; los clientes se conectan con `"type": "http"` + cabecera
`Authorization`. Ver
[docs/mcps/glyphlog.md — Despliegue en producción](../../docs/mcps/glyphlog.md#despliegue-en-producción-https).

## Variables de entorno

| Variable                | Descripción                                          |
| ----------------------- | ---------------------------------------------------- |
| `GLYPHLOG_API_URL`      | URL base de la API (default `http://127.0.0.1:8001`) |
| `GLYPHLOG_ACCESS_TOKEN` | JWT usado en modo stdio si no haces `login`          |

## Desarrollo

```bash
pnpm --filter @glyphlog/mcp dev          # stdio con tsx
pnpm --filter @glyphlog/mcp test
```

Ver también [`docs/mcps/glyphlog.md`](../../docs/mcps/glyphlog.md) para la
documentación completa y ejemplos de configuración por cliente.
