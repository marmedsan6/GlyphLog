# @glyphlog/e2e — Agent Instructions

GlyphLog E2E testing suite. Playwright + Page Object Model sobre el monorepo Turborepo.

## Rutas de GlyphLog

| Ruta | Página | Auth |
|------|--------|------|
| `/` | Home (landing) | No |
| `/login` | Login (Google OAuth) | No |
| `/register` | Registro | No |
| `/collection` | Colección | Sí |
| `/entries/new` | Crear entrada | Sí |
| `/entries/:id` | Detalle | Sí |
| `/lists` | Mis listas | Sí |
| `/lists/new` | Crear lista | Sí |
| `/lists/:id` | Una lista (`favorites` es Favoritas) | Sí |
| `/lists/:id/edit` | Editar lista | Sí |
| `/import` | Importar MAL | Sí |
| `/recommendations` | Recomendaciones | Sí |
| `/chat` | Chat IA | Sí |
| `/glyphai/connect` | Conectar GlyphAI con tu asistente (token MCP) | Sí |
| `/discover/youtube` | Lleva a `/chat` | Sí |
| `/feedback` | ¿Echas algo en falta? | Sí |
| `/inbox` | Buzón, solo para quien administra | Sí |
| `/profile` | Perfil | Sí |
| `/profile/simkl` | Conexión con Simkl | Sí |

## Stack

- **Playwright Test** v1.58+ · TypeScript · dotenv
- Frontend: React 18 + Vite (puerto 5173)
- Backend: Rust (`apps/api-rust`, puerto 8000, proxy `/api` vía Vite)
- Auth: Google OAuth (`@react-oauth/google`) y, desde la etapa 4, sesión con
  cookie de refresco `HttpOnly` (ADR-033)

## Entorno local

- La API tiene que estar levantada: la suite crea usuarios y entradas por HTTP
  antes de abrir el navegador.
- `E2E_API_BASE_URL` dice a qué API llama `page.request` (por defecto
  `http://localhost:8000/api/v1`); el frontend lleva la misma en `VITE_API_URL`.
- Sobre http, la API tiene que arrancar con `REFRESH_COOKIE_SECURE=false`. Si la
  cookie sale con `Secure`, el navegador no la guarda, la app no recupera la
  sesión al cargar y todas las páginas protegidas acaban en `/login`.
- `auth-helper.ts` registra el usuario por API y deja la cookie en el contexto:
  el test no inyecta ningún token, la app pide el suyo al arrancar.
- Series y películas necesitan un Trakt al que preguntar. `fake-trakt.mjs` lo
  imita, y sus pruebas (`collection/series-movies.spec.ts`) se saltan solas sin
  `E2E_FAKE_TRAKT=1`:
  `sudo -n docker run -d --name fake-trakt --network <red de la API> -v "$PWD/apps/e2e/fake-trakt.mjs:/fake.mjs:ro" node:22-alpine node /fake.mjs`.
  La API tiene que arrancar con cualquier `TRAKT_CLIENT_ID`,
  `TRAKT_BASE_URL=http://fake-trakt:18999` y `TRAKT_IMAGE_BASE_URL=http://fake-trakt:18999/img`.
- El fichero va montado de solo lectura: tras tocarlo, `sudo -n docker restart
  fake-trakt`. La API guarda las obras un día y las búsquedas una hora,
  así que al cambiar los datos del Trakt falso hay que estrenar ids y títulos.

## Comandos

```bash
pnpm test          # headless, todos los browsers
pnpm test:headed   # navegador visible
pnpm test:debug    # paso a paso
pnpm test:ui       # UI mode
pnpm test:e2e      # solo Chromium
pnpm test:report   # reporte HTML
```

## Convenciones de testing

- **Selector priority**: `data-testid` > `getByRole` > `getByText` > `getByPlaceholder`
- **Page Objects**: una clase por página, hereda `BasePage`
- **Locator getters**: devuelven `Locator` (no booleanos) → `await expect(page.logo).toBeVisible()`
- **Sin `waitForTimeout()`**: usar `waitForURL()`, `toBeVisible()`, etc.
- **Tests independientes**: sin orden de ejecución, sin estado compartido
- **AAA**: Arrange-Act-Assert en cada test
- **Naming**: `should [comportamiento] when [condición]`

## Estructura

```
e2e-tests/
├── page-objects/     # Page Objects (LoginPage, HomePage, CollectionPage...)
├── tests/            # Specs agrupados por feature (home/, auth/, collection/)
├── fixtures/         # Datos de prueba
└── utils/            # Helpers
```

## CI

`playwright.config.ts` lanza `pnpm dev` desde la raíz automáticamente (`webServer`).
En CI: `workers=1`, `retries=2`.
