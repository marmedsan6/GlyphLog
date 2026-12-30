# @glyphlog/cli — CLI de GlyphLog

CLI de consola para gestionar tu colección de anime, manga, juegos, series y
películas desde la terminal. **No usa ningún modelo ni API externa**: todos los comandos llaman a
la API REST de GlyphLog (`apps/api-rust`) con tu token JWT, igual que la web.

Forma parte de la estrategia "IA sin pagar API por uso" del proyecto: el
trabajador técnico usa esta CLI (directamente o dentro de un agente con las
skills incluidas), y el no técnico conecta el MCP de `apps/mcp` a su propio
chat.

## Instalación

Desde el monorepo:

```bash
pnpm install
pnpm --filter @glyphlog/cli build
pnpm link --global apps/cli        # deja `glyphlog` en tu PATH
```

O con npm tras publicar el paquete: `npm install -g @glyphlog/cli`.

## Primer uso

```bash
glyphlog login tu@email.com        # pide la contraseña enmascarada
glyphlog whoami
glyphlog entries list --type anime
glyphlog stats
```

El token se guarda en `~/.config/glyphlog/config.json` con permisos 600.

## Comandos

```bash
glyphlog entries list [--type anime|manga|game|series|movie] [--search txt] [--sort-by created_at|title|rating] [--sort-order asc|desc] [--page N] [--limit N] [--json]
glyphlog entries show <id> [--json]
glyphlog entries add --title "Frieren" --type anime --status plan_to_watch --progress-total 28 [--json]
glyphlog entries update <id> [--status completed] [--rating 9] [--clear-notes] [--json]
glyphlog entries rm <id> [--yes]
glyphlog progress <id> 12 --note "cap 12" [--complete] [--json]
glyphlog search "frieren" --type anime [--json]
glyphlog playtime "Hades" [--json]
glyphlog stats [--json]
glyphlog login <email> [--password pw] [--api-url https://tu-api]
glyphlog logout
glyphlog whoami
```

Todos los comandos aceptan `--json` para salida máquina (pensado para agentes
y scripts). La referencia completa está en
[`skills/glyphlog/references/comandos.md`](skills/glyphlog/references/comandos.md).

## Variables de entorno

| Variable                | Descripción                                          |
| ----------------------- | ---------------------------------------------------- |
| `GLYPHLOG_API_URL`      | URL base de la API (default `http://127.0.0.1:8001`) |
| `GLYPHLOG_ACCESS_TOKEN` | JWT de sesión (prioridad sobre el archivo local)     |
| `XDG_CONFIG_HOME`       | Ubicación de `glyphlog/config.json`                  |

## Skills para agentes

En [`skills/glyphlog/SKILL.md`](skills/glyphlog/SKILL.md) hay una skill en
formato Agent Skills que enseña a un agente (Claude Code, Codex, …) el flujo
paso a paso: buscar en catálogos, añadir entradas, registrar progreso,
consultar estadísticas. Cópiala a `~/.claude/skills/glyphlog/` (o el
directorio equivalente de tu agente) para que la use sola.

## Desarrollo

```bash
pnpm --filter @glyphlog/cli dev -- entries list   # con tsx, sin build
pnpm --filter @glyphlog/cli build
pnpm --filter @glyphlog/cli test
```

El cliente HTTP compartido vive en [`packages/api-client`](../../packages/api-client).
