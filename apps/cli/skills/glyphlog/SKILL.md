---
name: glyphlog
description: >-
  Gestiona la colección personal de anime, manga y videojuegos del usuario en
  GlyphLog desde la terminal con la CLI `glyphlog`. Úsala cuando el usuario
  pida consultar qué está viendo, añadir una entrada, registrar progreso
  (episodios, capítulos u horas), puntuar, completar o ver estadísticas de su
  colección. No pagas ninguna API de modelo: todo pasa por la API de GlyphLog.
---

# GlyphLog (CLI)

La CLI `glyphlog` habla con la API REST de GlyphLog usando el token del usuario.
Úsala con `--json` siempre que vayas a parsear la salida en vez de leerla.

## Requisitos previos

- Tener instalada la CLI: `npm install -g @glyphlog/cli` (o `pnpm add -g`, o
  `npx @glyphlog/cli ...` sin instalar).
- Sesión iniciada una vez: `glyphlog login <email>` (pide la contraseña
  enmascarada y guarda el token en `~/.config/glyphlog/config.json`).
  Alternativa para scripts: exportar `GLYPHLOG_ACCESS_TOKEN=<jwt>`.
- La API debe estar accesible: `GLYPHLOG_API_URL` (default
  `http://127.0.0.1:8001`).

## Flujos paso a paso

### 1. Añadir algo nuevo a la colección

1. Busca el título en los catálogos externos para confirmar datos:
   `glyphlog search "<título>" --type anime --json` (tipos: `anime`, `manga`, `game`).
2. Crea la entrada:
   `glyphlog entries add --title "<título>" --type anime --status plan_to_watch --progress-total 28 --json`
   - `status` puede ser `watching`, `completed`, `on_hold`, `dropped`, `plan_to_watch`.
   - La unidad de progreso es fija por tipo: `episodes` (anime), `chapters` (manga), `hours` (game).
   - Opcionales: `--rating 1-10`, `--year`, `--notes`, `--cover-image-url`.

### 2. Registrar progreso ("he visto el capítulo 12")

1. Localiza la entrada: `glyphlog entries list --search "<título>" --json` y quédate con su `id`.
2. Registra el progreso absoluto (no incremental):
   `glyphlog progress <id> 12 --note "cap 12" --json`
   - El progreso debe ser entero salvo para juegos (`hours` admite decimales).
   - Para marcarla completada al llegar al total: añade `--complete`.
   - Para cambiar solo el estado: `glyphlog entries update <id> --status completed --json`.

### 3. Consultar la colección

- Listar con filtros: `glyphlog entries list --type anime --sort-by rating --sort-order desc --page 1 --limit 20 --json`
- Detalle: `glyphlog entries show <id> --json`
- Estadísticas: `glyphlog stats --json`
- Perfil: `glyphlog whoami`

### 4. Editar o borrar

- `glyphlog entries update <id> --rating 9 --notes "..." --json`
- Para limpiar un campo: `--clear-rating`, `--clear-year`, `--clear-notes`, `--clear-cover`
- Borrar: `glyphlog entries rm <id>` (pide confirmación; `--yes` para scripts)

## Sobre el modelo y el coste

Estas operaciones son simples (una tool/comando = una llamada HTTP con JSON
pequeño). El modelo que ejecuta la CLI es el de tu agente; si tu cliente
permite fijar modelo por proyecto (p. ej. `"model": "claude-haiku-4-5"` en
`.claude/settings.json` o `model = "..."` en `~/.codex/config.toml`), usa el
más económico para esta skill: no hace falta un modelo grande para consultar
o actualizar entradas.

## Reglas importantes

- El progreso es **absoluto**: `glyphlog progress <id> 12` pone el progreso en 12, no suma 12.
- `new_value` no puede superar `progress_total`; si lo iguala y pasas `--complete`, queda `completed`.
- Si la API responde 401, el token expiró: vuelve a hacer `glyphlog login <email>`.
- Todos los comandos aceptan `--json`; úsalo para encadenar llamadas.

## Referencia completa

Ver [references/comandos.md](references/comandos.md).
