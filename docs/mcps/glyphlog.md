# MCP GlyphLog — tu colección en cualquier chat

## ¿Qué es?

`@glyphlog/mcp` (`apps/mcp`) es un servidor [MCP](https://modelcontextprotocol.io)
que expone la colección de GlyphLog como tools. La idea es dar acceso a los
datos **sin pagar una API de modelo por uso**: el chat del usuario (Claude
Desktop, Claude Code, Codex, Cursor…) usa su propio modelo y su propia
suscripción, y solo necesita conectarse al conector.

Por debajo, cada tool llama a la API REST de GlyphLog (`apps/api-rust`) con el
JWT del usuario en la cabecera `Authorization`. No hay ningún método paralelo:
si la API tiene roles y permisos, el MCP los respeta exactamente igual. Una
buena API tiene un buen MCP.

Hay dos formas de usarlo, según el tipo de trabajador:

| Perfil                           | Superficie                           | Transporte                |
| -------------------------------- | ------------------------------------ | ------------------------- |
| No técnico (usa su propio chat)  | MCP en su cliente favorito           | stdio local o HTTP remoto |
| Técnico (usa terminal + agentes) | CLI `glyphlog` + skills (`apps/cli`) | comandos de consola       |

---

## Tools que expone

| Tool              | Endpoint de la API                    | Descripción                                           |
| ----------------- | ------------------------------------- | ----------------------------------------------------- |
| `login`           | `POST /api/v1/auth/login`             | Verifica credenciales; en stdio guarda el token local |
| `get_profile`     | `GET /api/v1/users/me`                | Perfil del usuario                                    |
| `list_entries`    | `GET /api/v1/entries/`                | Colección con filtros y paginación                    |
| `get_entry`       | `GET /api/v1/entries/{id}`            | Detalle de una entrada                                |
| `create_entry`    | `POST /api/v1/entries/`               | Crea una entrada                                      |
| `update_entry`    | `PUT /api/v1/entries/{id}`            | Edita campos (`null` limpia)                          |
| `delete_entry`    | `DELETE /api/v1/entries/{id}`         | Elimina una entrada                                   |
| `update_progress` | `POST /api/v1/entries/{id}/progress`  | Progreso absoluto + nota opcional                     |
| `stats_overview`  | `GET /api/v1/stats/overview`          | Métricas del dashboard                                |
| `search_catalog`  | `GET /api/v1/external/search`         | AniList / IGDB / HLTB                                 |
| `game_playtime`   | `GET /api/v1/external/games/playtime` | Duración de un juego                                  |

## Instalación

```bash
pnpm install
pnpm --filter @glyphlog/mcp build
```

## Configuración por cliente (stdio)

### Claude Code / Claude Desktop

`.mcp.json` del proyecto o `~/.claude.json`:

```json
{
  "mcpServers": {
    "glyphlog": {
      "command": "node",
      "args": ["/ruta/al/repo/GlyphLog/apps/mcp/dist/index.js"],
      "env": {
        "GLYPHLOG_API_URL": "http://127.0.0.1:8001"
      }
    }
  }
}
```

### Codex (`~/.codex/config.toml`)

```toml
[mcp_servers.glyphlog]
command = "node"
args = ["/ruta/al/repo/GlyphLog/apps/mcp/dist/index.js"]
env = { GLYPHLOG_API_URL = "http://127.0.0.1:8001" }
```

### Cursor (`.cursor/mcp.json`)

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

## Sesión

Dos opciones:

1. **Tool `login`**: dentro del chat, llama a `login` con email y contraseña.
   En modo stdio el token se guarda en `~/.config/glyphlog/config.json`
   (permisos 600). Las siguientes llamadas ya van autenticadas.
2. **Variable de entorno**: `GLYPHLOG_ACCESS_TOKEN=<jwt>` (el JWT que devuelve
   `POST /api/v1/auth/login`).

Si el token expira (401), las tools responden con `isError` y la pista de
volver a hacer login.

## Modo remoto (HTTP streamable)

Para que varios usuarios compartan un endpoint (cada uno con su propio JWT):

```bash
node apps/mcp/dist/index.js --http --port 8787
# POST http://127.0.0.1:8787/mcp   (GET /health para healthchecks)
# Header: Authorization: Bearer <access_token>
# Para escuchar en otra interfaz: --host 0.0.0.0 o GLYPHLOG_MCP_BIND=0.0.0.0
# (el Dockerfile de producción ya fija GLYPHLOG_MCP_BIND=0.0.0.0)
```

En clientes que soportan MCP remoto (p. ej. Claude.ai con conectores
personalizados) se configura la URL `http://<host>:8787/mcp` y la cabecera
`Authorization`.

## Despliegue en producción (HTTPS)

En producción el MCP corre como un servicio más del compose y nginx lo
publica con TLS, igual que la API:

- `docker-compose.prod.yml` define el servicio `mcp` (imagen construida desde
  [`apps/mcp/Dockerfile`](../../apps/mcp/Dockerfile)) con
  `GLYPHLOG_API_URL=http://api:8000`, sin exponer puertos al host.
- [`apps/web/nginx.conf`](../../apps/web/nginx.conf) añade `location /mcp`
  con `proxy_pass http://mcp:8787` dentro del server HTTPS (443).

Resultado: `POST https://tu-dominio/mcp` con cabecera
`Authorization: Bearer <access_token>`.

Cómo lo configura el usuario cuando la app ya está en internet:

1. Obtiene un **token de asistente** en la web: menú **GlyphAI** → «Crear token»
   (o `POST /api/v1/devices/assistant` con `{"device_name": "..."}` y su JWT).
   Empieza por `dt_`, dura 90 días, se renueva con cada uso y se revoca en
   Perfil → Dispositivos. Solo se muestra al crearlo. Cuenta para el límite de
   5 dispositivos activos. A diferencia del token de la extensión (`companion`),
   también puede leer el perfil y editar o borrar entradas. No sirve para
   gestionar dispositivos, cambiar el perfil ni usar las funciones de IA.
   El JWT de `POST /api/v1/auth/login` también funciona, pero caduca en 60 min.
2. Registra el conector remoto en su cliente MCP, por ejemplo en Claude Code
   (`.mcp.json`):

   ```json
   {
     "mcpServers": {
       "glyphlog": {
         "type": "http",
         "url": "https://tu-dominio/mcp",
         "headers": { "Authorization": "Bearer <access_token>" }
       }
     }
   }
   ```

   (Claude Desktop: `claude_desktop_config.json` con `type: "http"`, `url` y
   `headers`; Cursor y Codex admiten conectores remotos con cabeceras de
   forma equivalente.)

La autenticación es la de la API: cada petición lleva el JWT del usuario, así
que sus permisos aplican exactamente igual que en la web. No hace falta la
tool `login` en modo remoto.

## ¿Qué modelo usa? ¿Se puede acotar el coste?

El conector **no trae modelo ni puede imponer uno**: el protocolo MCP no lo
contempla. El modelo que razona es siempre el del cliente del usuario (el que
tenga seleccionado en Claude Desktop/Code, Codex, Cursor…), y el coste por
token es de esa suscripción, no de GlyphLog. Las tools devuelven JSON pequeño
y atómico, así que el consumo del modelo es mínimo; lo que pesa es el modelo
elegido.

Para no gastar un modelo caro (Opus/Sonnet) en estas consultas:

- **Fijar un modelo económico en el cliente**, por proyecto o por sesión:
  - Claude Code: `"model": "claude-haiku-4-5"` en `.claude/settings.json`,
    o `/model` dentro de la sesión / `claude --model haiku`.
  - Codex: `model = "gpt-5.1-codex-mini"` en `~/.codex/config.toml`.
  - Cursor / otros: selector de modelo del chat.
- **Si la empresa quiere control total del modelo**: despliega un front mínimo
  propio (p. ej. Ollama en el VPS + cualquier cliente MCP web) apuntando a
  `https://tu-dominio/mcp`. El modelo pasa a ser local: coste fijo del
  servidor, cero por token.

## CLI + skills (perfil técnico)

El perfil técnico no necesita un chat con MCP: usa la CLI
[`apps/cli`](../../apps/cli) y copia la skill
[`apps/cli/skills/glyphlog/SKILL.md`](../../apps/cli/skills/glyphlog/SKILL.md)
a `~/.claude/skills/glyphlog/` (o el equivalente de su agente). La skill
describe el flujo paso a paso (buscar en catálogo → añadir → registrar
progreso → estadísticas) usando `glyphlog ... --json`.

## Desarrollo

```bash
pnpm --filter @glyphlog/mcp dev       # stdio con tsx, sin build
pnpm --filter @glyphlog/mcp test      # tests con transporte in-memory
```

El cliente HTTP compartido con la CLI vive en
[`packages/api-client`](../../packages/api-client).
