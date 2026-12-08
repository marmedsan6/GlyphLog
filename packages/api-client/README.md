# @glyphlog/api-client

Cliente HTTP tipado de la API REST de GlyphLog (`apps/api-rust`), compartido por
la CLI (`apps/cli`) y el servidor MCP (`apps/mcp`). Usa `fetch` nativo de Node
(>= 20) y no depende de ningún modelo ni API externa: reenvía las llamadas con
el token JWT del usuario, igual que la web.

```ts
import { GlyphLogClient, resolveConfig, saveToken } from "@glyphlog/api-client";

const { apiUrl, accessToken } = await resolveConfig();
const client = new GlyphLogClient({ apiUrl, accessToken });

const page = await client.listEntries({
  type: "anime",
  sort_by: "rating",
  sort_order: "desc",
});
await client.updateProgress(page.entries[0].id, {
  new_value: 12,
  mark_completed: false,
});
```

## Configuración local

`resolveConfig()` resuelve en este orden:

1. `GLYPHLOG_API_URL` / `GLYPHLOG_ACCESS_TOKEN` (variables de entorno)
2. `~/.config/glyphlog/config.json` (escrito por `saveToken`, permisos 600)
3. `http://127.0.0.1:8001` como URL por defecto

## Desarrollo

```bash
pnpm --filter @glyphlog/api-client build
pnpm --filter @glyphlog/api-client test
```
