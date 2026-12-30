# Referencia de comandos — CLI `glyphlog`

Todas las lecturas y escrituras usan la API de GlyphLog con el token guardado
por `glyphlog login` (o `GLYPHLOG_ACCESS_TOKEN`). Añade `--json` para salida
máquina.

## Sesión

| Comando                                                      | Descripción                                                                        |
| ------------------------------------------------------------ | ---------------------------------------------------------------------------------- |
| `glyphlog login <email> [--password <pw>] [--api-url <url>]` | Inicia sesión y guarda el token en `~/.config/glyphlog/config.json` (permisos 600) |
| `glyphlog logout`                                            | Borra el token local                                                               |
| `glyphlog whoami`                                            | Perfil del usuario autenticado                                                     |
| `glyphlog config-path`                                       | Ruta del archivo de configuración                                                  |

## Entradas

| Comando                                                                                                                                                                                                  | Descripción                                                |
| -------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- | ---------------------------------------------------------- |
| `glyphlog entries list [--type anime\|manga\|game\|series\|movie] [--search <txt>] [--sort-by created_at\|title\|rating] [--sort-order asc\|desc] [--page N] [--limit N] [--json]`                                      | Lista paginada de la colección                             |
| `glyphlog entries show <id> [--json]`                                                                                                                                                                    | Detalle de una entrada                                     |
| `glyphlog entries add --title <t> --type <t> --status <s> [--rating 1-10] [--year N] [--notes <txt>] [--cover-image-url <url>] [--progress-total N] [--json]`                                            | Crea una entrada                                           |
| `glyphlog entries update <id> [--title --type --status --rating --year --notes --cover-image --progress-total --current-progress] [--clear-rating\|--clear-year\|--clear-notes\|--clear-cover] [--json]` | Edita campos (los `--clear-*` ponen `null`)                |
| `glyphlog entries rm <id> [--yes]`                                                                                                                                                                       | Elimina una entrada                                        |
| `glyphlog progress <id> <new_value> [--note <txt>] [--complete] [--json]`                                                                                                                                | Fija el progreso absoluto y opcionalmente marca completada |

## Catálogos y estadísticas

| Comando                                                        | Descripción                             |
| -------------------------------------------------------------- | --------------------------------------- |
| `glyphlog search <query> [--type anime\|manga\|game\|series\|movie] [--json]` | Busca en AniList / IGDB / Trakt         |
| `glyphlog playtime <título> [--json]`                          | Horas aproximadas de un juego (IGDB)    |
| `glyphlog stats [--json]`                                      | Métricas del dashboard                  |

## Valores admitidos

- `type`: `anime`, `manga`, `game`, `series`, `movie`
- `status`: `watching`, `completed`, `on_hold`, `dropped`, `plan_to_watch`
- Unidad de progreso fija por tipo: anime → `episodes`, manga → `chapters`, game → `hours`, series → `episodes`, movie → `views` (0 o 1)
- El progreso de una serie es un solo número: episodios vistos en total, sumando temporadas
- Una película solo admite `plan_to_watch`, `completed` y `dropped`; `completed` la da por vista
- `rating`: de 1 a 10 · `year`: de 1950 a 2100
- `progress_total`: entero salvo `hours` (admite decimales)

## Variables de entorno

| Variable                | Descripción                                          |
| ----------------------- | ---------------------------------------------------- |
| `GLYPHLOG_API_URL`      | URL base de la API (default `http://127.0.0.1:8001`) |
| `GLYPHLOG_ACCESS_TOKEN` | JWT de sesión (prioridad sobre el archivo de config) |
| `XDG_CONFIG_HOME`       | Dónde se guarda `glyphlog/config.json`               |
