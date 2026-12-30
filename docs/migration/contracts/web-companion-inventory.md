# Inventario de `apps/web` y `apps/extension` (Companion)

> Documento de referencia para la evaluación del port a Rust/WebAssembly.
> Fecha del inventario: 2026-12-02. Rama: `migrate-to-rust`.

## Método y alcance

- Conteos de líneas con `wc -l` sobre los archivos indicados. Las cifras de tests son **aproximadas**: se cuentan líneas que empiezan por `it(` o `test(` con `grep` (no se cuentan `test.each` ni tests generados en bucle).
- Las rutas son relativas a la raíz del repo (`C:/Users/mario/OneDrive/Escritorio/Gestiones/Mias/GlyphLog`).
- **No se ha ejecutado ningún build, install ni test.** Los tamaños de bundle no están medidos; cualquier referencia a tamaño de bundle es una estimación cualitativa y se indica como tal.
- La extensión no está en `apps/companion`: vive en `apps/extension` (nombre de paquete `glyphlog-companion-extension`).

---

## Web

### Paquete y dependencias (`apps/web/package.json`)

Versiones tal como aparecen en `package.json` (rangos, no versiones resueltas).

**dependencies (28)**

| Paquete | Versión (rango) |
| --- | --- |
| `@fontsource-variable/fraunces` | ^5.3.0 |
| `@fontsource-variable/inter` | ^5.3.0 |
| `@fontsource/ibm-plex-mono` | ^5.3.0 |
| `@hookform/resolvers` | ^5.4.0 |
| `@radix-ui/react-alert-dialog` | ^1.1.17 |
| `@radix-ui/react-avatar` | ^1.1.12 |
| `@radix-ui/react-checkbox` | ^1.3.11 |
| `@radix-ui/react-dialog` | ^1.1.14 |
| `@radix-ui/react-dropdown-menu` | ^2.1.17 |
| `@radix-ui/react-label` | ^2.1.9 |
| `@radix-ui/react-popover` | ^1.1.20 |
| `@radix-ui/react-slot` | ^1.2.5 |
| `@radix-ui/react-toast` | ^1.2.16 |
| `@react-oauth/google` | ^0.13.5 (instalada, **sin imports**; ver Auth) |
| `@tanstack/react-query` | ^5.56.2 |
| `axios` | ^1.7.7 |
| `class-variance-authority` | ^0.7.0 |
| `clsx` | ^2.1.1 |
| `lucide-react` | ^0.441.0 |
| `react` | ^18.3.1 |
| `react-dom` | ^18.3.1 |
| `react-easy-crop` | ^6.2.2 |
| `react-hook-form` | ^7.78.0 |
| `react-markdown` | ^10.1.0 |
| `react-router-dom` | ^6.26.2 |
| `recharts` | ^3.10.1 |
| `reicon-react` | ^1.1.2 |
| `remark-gfm` | ^4.0.1 |
| `tailwind-merge` | ^2.5.2 |
| `zod` | ^4.4.3 |
| `zustand` | ^5.0.14 |

(Son 29 líneas de dependencia; la lista incluye todas las del archivo.)

**devDependencies (28)**: `@eslint/js` ^9.9.1, `@tanstack/react-query-devtools` ^5.56.2, `@testing-library/jest-dom` ^6.9.1, `@testing-library/react` ^16.3.2, `@testing-library/user-event` ^14.6.1, `@types/node` ^22.5.4, `@types/react` ^18.3.5, `@types/react-dom` ^18.3.0, `@vitejs/plugin-react` ^4.3.1, `@vitest/coverage-v8` ^2.1.9, `autoprefixer` ^10.4.20, `eslint` ^9.9.1, `eslint-plugin-react-hooks` ^5.1.0-rc.0, `eslint-plugin-react-refresh` ^0.4.11, `globals` ^15.9.0, `happy-dom` ^15.11.6, `jsdom` ^29.1.1, `openapi-typescript` ^7.13.0, `postcss` ^8.4.45, `prettier` ^3.3.3, `prettier-plugin-tailwindcss` ^0.6.6, `rollup-plugin-visualizer` ^7.0.1, `tailwindcss` ^3.4.11, `tailwindcss-animate` ^1.0.7, `typescript` ^5.5.4, `typescript-eslint` ^8.4.0, `vite` ^5.4.4, `vite-tsconfig-paths` ^6.1.1, `vitest` ^2.1.9.

### Build y herramientas

- Bundler: **Vite** ^5.4.4 con `@vitejs/plugin-react` (`apps/web/vite.config.ts`).
- Script `build`: `tsc -b && vite build`. Typecheck: `tsc --noEmit`.
- Lint: ESLint 9 flat config (`apps/web/eslint.config.js`); formato: Prettier + plugin Tailwind.
- Alias `@` → `src` y `vite-tsconfig-paths`.
- `rollup-plugin-visualizer` escribe `dist/stats.html` (gzip y brotli) en cada build.
- Proxy de desarrollo: `/api` y `/uploads` → `http://localhost:8000`.
- Generación de tipos: `generate:openapi` (script Python en `apps/api`) + `openapi-typescript` → `src/types/api.d.ts` (**2838 líneas, generado**).
- Estilos: Tailwind CSS 3.4 (`apps/web/tailwind.config.ts`, 81 líneas, plugin `tailwindcss-animate`), `apps/web/src/index.css` (163 líneas), PostCSS + Autoprefixer.
- shadcn/ui configurado (`apps/web/components.json`: style `default`, baseColor `slate`, CSS variables, `rsc: false`).

### Routing

Librería: **react-router-dom ^6.26.2** con `createBrowserRouter` (`apps/web/src/App.tsx`). Las páginas protegidas van con `React.lazy` + `Suspense` (`PageSkeleton`).

| Ruta | Componente de página (archivo) | Tipo |
| --- | --- | --- |
| `/` | `HomePage` (`apps/web/src/pages/home/home.page.tsx`) | Pública |
| `/login` | `LoginPage` (`apps/web/src/pages/login/login.page.tsx`) | Pública |
| `/register` | `RegisterPage` (`apps/web/src/pages/register/register.page.tsx`) | Pública |
| `/privacy` | `PrivacyPage` (`apps/web/src/pages/privacy/privacy.page.tsx`) | Pública |
| `/avatar-preview` | `AvatarPreviewPage` (`apps/web/src/pages/avatar-preview/avatar-preview.page.tsx`) | Solo `import.meta.env.DEV` (marcada TEMPORAL en código) |
| `/collection` | `CollectionPage` (`apps/web/src/pages/collection/collection.page.tsx`) | Protegida (lazy) |
| `/entries/new` | `CreateEntryPage` (`apps/web/src/pages/create-entry/create-entry.page.tsx`) | Protegida (lazy) |
| `/entries/:id` | `EntryDetailPage` (`apps/web/src/pages/entry-detail/entry-detail.page.tsx`) | Protegida (lazy) |
| `/import` | `ImportPage` (`apps/web/src/pages/import/import.page.tsx`) | Protegida (lazy) |
| `/recommendations` | `RecommendationsPage` (`apps/web/src/pages/recommendations/recommendations.page.tsx`) | Protegida (lazy) |
| `/chat` | `ChatPage` (`apps/web/src/pages/chat/chat.page.tsx`) | Protegida (lazy) |
| `/discover/youtube` | `YoutubeDiscoveryPage` (`apps/web/src/pages/discover/youtube.tsx`) | Protegida (lazy) |
| `/profile` | `ProfilePage` (`apps/web/src/pages/profile/profile.page.tsx`) | Protegida (lazy) |
| `*` | `NotFoundPage` (`apps/web/src/pages/not-found/not-found.page.tsx`) | Catch-all |

- Rutas definidas: **13 en producción** (4 públicas + 8 protegidas + catch-all) y **14 en desarrollo** (incluye `/avatar-preview`).
- Guard: `ProtectedRoute` (`apps/web/src/components/shared/protected-route.tsx`, 14 líneas) envuelve el `AppLayout` (`apps/web/src/components/shared/app-layout.tsx`, 106 líneas).
- `StatsPage` (`apps/web/src/pages/stats/stats.page.tsx`) **existe pero no tiene ruta** y no se importa en ningún sitio: código muerto o pendiente de enrutar.

### Tamaño del código (`apps/web/src`)

| Conjunto | Archivos | Líneas |
| --- | --- | --- |
| Todos los `.ts`/`.tsx` (incluye tests y `api.d.ts`) | 196 | **20 410** |
| Sin tests (`*.test.*`) | 155 | 14 938 |
| Sin tests y sin `types/api.d.ts` generado | 154 | **12 100** (cálculo: 14 938 − 2 838) |
| Tests (`*.test.*`) | 41 | 5 472 (cálculo: 20 410 − 14 938) |

Además: `src/index.css` 163 líneas. El total no incluye `.css`.

### Páginas (`apps/web/src/pages`, líneas, sin tests)

| Archivo | Líneas |
| --- | --- |
| `avatar-preview/avatar-preview.page.tsx` | 74 |
| `chat/chat.page.tsx` | 163 |
| `chat/conversation-item.tsx` | 73 |
| `chat/conversation-sidebar.tsx` | 97 |
| `chat/welcome-screen.tsx` | 44 |
| `collection/collection.page.tsx` | 129 |
| `create-entry/create-entry.page.tsx` | 143 |
| `discover/youtube.tsx` | 173 |
| `entry-detail/entry-detail.page.tsx` | 272 |
| `entry-detail/entry-detail-skeleton.tsx` | 16 |
| `entry-detail/entry-detail-view.tsx` | 91 |
| `entry-detail/entry-edit-form.tsx` | 135 |
| `home/home.page.tsx` | 50 |
| `import/import.page.tsx` | 246 |
| `import/import-preview.tsx` | 168 |
| `login/login.page.tsx` | 179 |
| `not-found/not-found.page.tsx` | 16 |
| `privacy/privacy.page.tsx` | 50 |
| `profile/profile.page.tsx` | 321 |
| `recommendations/recommendation-card.tsx` | 128 |
| `recommendations/recommendation-metadata.tsx` | 53 |
| `recommendations/recommendations.page.tsx` | 209 |
| `register/register.page.tsx` | 140 |
| `stats/entries-timeline-chart.tsx` | 29 |
| `stats/progress-summary.tsx` | 54 |
| `stats/rating-distribution-chart.tsx` | 28 |
| `stats/stats.page.tsx` (sin ruta) | 103 |
| `stats/stats-by-status-chart.tsx` | 78 |
| `stats/stats-by-type-chart.tsx` | 72 |
| `stats/stats-overview.tsx` | 36 |
| **Total páginas** | **4 380** |

### Componentes compartidos y de dominio (sin tests)

`apps/web/src/components/shared` (compartidos/dominio) y `apps/web/src/components/youtube`:

| Archivo | Líneas |
| --- | --- |
| `shared/app-layout.tsx` | 106 |
| `shared/cassette-progress.tsx` | 48 |
| `shared/chat/chat-input.tsx` | 212 |
| `shared/chat/chat-message.tsx` | 173 |
| `shared/chat/chat-recommendation-list.tsx` | 130 |
| `shared/chat/chat-widget.tsx` | 78 |
| `shared/chat/chat-youtube-suggestion-list.tsx` | 129 |
| `shared/chat-error-boundary.tsx` | 51 |
| `shared/confirm-completion-dialog.tsx` | 62 |
| `shared/device-manager.tsx` | 351 |
| `shared/entry-card.tsx` | 98 |
| `shared/entry-filters.tsx` | 42 |
| `shared/entry-form/entry-form-fields.tsx` | 58 |
| `shared/entry-form/entry-status-select.tsx` | 37 |
| `shared/entry-form/entry-type-select.tsx` | 58 |
| `shared/entry-form/external-search-autocomplete.tsx` | 296 |
| `shared/entry-form/image-cropper.tsx` | 107 |
| `shared/entry-form/image-uploader.tsx` | 170 |
| `shared/entry-form/optional-fields.tsx` | 105 |
| `shared/entry-form/progress-config-selector.tsx` | 178 |
| `shared/entry-pagination.tsx` | 68 |
| `shared/entry-sort-selector.tsx` | 65 |
| `shared/error-state.tsx` | 30 |
| `shared/forgot-password-modal.tsx` | 90 |
| `shared/google-login-button.tsx` | 73 |
| `shared/inline-progress-editor.tsx` | 242 |
| `shared/page-skeleton.tsx` | 27 |
| `shared/profile-avatar.tsx` | 33 |
| `shared/progress-timeline.tsx` | 149 |
| `shared/protected-route.tsx` | 14 |
| `shared/quick-progress-button.tsx` | 134 |
| `shared/reset-progress-modal.tsx` | 137 |
| `shared/search-bar.tsx` | 187 |
| `shared/status-stamp.tsx` | 27 |
| `shared/theme-provider.tsx` | 27 |
| `shared/theme-toggle.tsx` | 31 |
| `shared/update-progress-modal.tsx` | 228 |
| `youtube/analysis-metadata.tsx` | 82 |
| `youtube/youtube-channel-manager.tsx` | 116 |
| `youtube/youtube-suggestion-card.tsx` | 168 |
| **Total compartidos/dominio** | **4 417** |

Nota: el total de 4 417 líneas se midió solo sobre `.tsx`. Quedan fuera los `.ts` de `components/shared` (`entry-form/entry-form-schema.ts` y `entry-form/index.ts`), que no están medidos.

**Componentes base `components/ui` (shadcn/ui, 16 archivos, 1 084 líneas):** `alert`, `alert-dialog`, `avatar`, `badge`, `button`, `card`, `checkbox`, `dialog`, `dropdown-menu`, `form`, `input`, `label`, `popover`, `textarea`, `toast`, `toaster`.

### Hooks (`apps/web/src/hooks`, 25 archivos sin tests, 1 184 líneas)

`useAIChat.ts` (303), `useAnalyzeChannels.ts` (13), `useAuth.tsx` (11), `useConversations.ts` (42), `useCreateEntry.ts` (17), `useDebounce.ts` (17), `useDeleteEntry.ts` (17), `use-devices.ts` (28), `useEntries.ts` (113), `useEntry.ts` (12), `useExecuteImport.ts` (18), `useExternalSearch.ts` (32), `useGenerateRecommendations.ts` (12), `useGetGamePlaytime.ts` (29), `useParseImport.ts` (12), `useProfile.ts` (46), `useProgressHistory.ts` (15), `useQuickProgress.ts` (83), `useResetProgress.ts` (25), `useSearchEntries.ts` (32), `useStats.ts` (12), `use-toast.ts` (190), `useUpdateEntry.ts` (16), `useUpdateProgress.ts` (19), `useYoutubeChannels.ts` (70).

### Servicios (`apps/web/src/services`, 10 archivos, 696 líneas)

`ai.service.ts` (188), `auth.service.ts` (22), `device.service.ts` (35), `entry.service.ts` (174), `external-search.service.ts` (19), `import.service.ts` (64), `profile.service.ts` (27), `recommendation.service.ts` (50), `stats.service.ts` (29), `youtube-discovery.service.ts` (88).

Todas las llamadas HTTP salvo el stream de chat usan la instancia única de Axios `apiClient` (`apps/web/src/lib/api-client.ts`, baseURL `env.apiUrl`, con `VITE_API_URL`).

#### Endpoints llamados (método y ruta relativa a `/api/v1`)

33 llamadas (en el código, con el archivo de origen):

| # | Método | Ruta | Origen |
| --- | --- | --- | --- |
| 1 | POST | `/auth/register` | `auth.service.ts` |
| 2 | POST | `/auth/login` | `auth.service.ts` |
| 3 | POST | `/auth/google` | `auth.service.ts` (body `id_token`) |
| 4 | GET | `/entries/` | `entry.service.ts` (params de paginación/búsqueda) |
| 5 | GET | `/entries/{id}` | `entry.service.ts` |
| 6 | POST | `/entries` (multipart) | `entry.service.ts` |
| 7 | PUT | `/entries/{id}` | `entry.service.ts` |
| 8 | DELETE | `/entries/{id}` | `entry.service.ts` |
| 9 | POST | `/entries/{id}/cover` (multipart) | `entry.service.ts` |
| 10 | POST | `/entries/{id}/progress/reset` | `entry.service.ts` |
| 11 | POST | `/entries/{id}/progress` | `entry.service.ts` |
| 12 | GET | `/entries/{id}/progress/history` (cursor) | `entry.service.ts` |
| 13 | POST | `/entries/` (con barra final) | `youtube-discovery.service.ts` (duplica la creación, ver nota) |
| 14 | GET | `/users/me` | `profile.service.ts` |
| 15 | PATCH | `/users/me` | `profile.service.ts` |
| 16 | POST | `/users/me/avatar` (multipart) | `profile.service.ts` |
| 17 | DELETE | `/users/me/avatar` | `profile.service.ts` |
| 18 | GET | `/external/search` (`q`, `type`) | `external-search.service.ts` |
| 19 | GET | `/external/games/playtime` (`title`) | `external-search.service.ts` |
| 20 | POST | `/import/parse` | `import.service.ts` |
| 21 | POST | `/import/execute` | `import.service.ts` |
| 22 | POST | `/recommendations/generate` | `recommendation.service.ts` |
| 23 | GET | `/stats/overview` | `stats.service.ts` |
| 24 | POST | `/discover/youtube/analyze` | `youtube-discovery.service.ts` |
| 25 | POST | `/ai/youtube` | `youtube-discovery.service.ts` |
| 26 | POST | `/ai/chat` (SSE, vía `fetch` nativo) | `ai.service.ts` (`streamChat`) |
| 27 | POST | `/ai/recommendations` | `ai.service.ts` |
| 28 | GET | `/ai/conversations` (`page`, `limit`) | `ai.service.ts` |
| 29 | GET | `/ai/conversations/{id}` | `ai.service.ts` |
| 30 | DELETE | `/ai/conversations/{id}` | `ai.service.ts` |
| 31 | POST | `/devices/pair` | `device.service.ts` |
| 32 | GET | `/devices/` | `device.service.ts` |
| 33 | DELETE | `/devices/{device_id}` | `device.service.ts` |

Notas: `types/api.d.ts` también define `/devices/activate` (lo usa la extensión, no la web) y `/entries/` con barra final está en uso en el punto 13 y en `/entries` sin barra en el punto 6: es una inconsistencia a vigilar en el port. `youtube-discovery.service.ts` línea 86 crea una entrada con `apiClient.post('/entries/', body)` sin tipado de respuesta.

### Estado

- **Server state**: TanStack Query 5 (`apps/web/src/lib/query-client.ts`); 21 hooks usan `useQuery`/`useMutation`/`useInfiniteQuery`. Devtools solo en `DEV`.
- **Estado global cliente**: Zustand 5 con 2 stores: `apps/web/src/stores/auth.store.ts` (37 líneas) y `apps/web/src/stores/theme.store.ts` (47 líneas).
- **Persistencia en navegador**: ver Auth y APIs del navegador.

### Formularios y validación

- `react-hook-form` ^7.78 en 8 archivos de formularios (`components/shared/entry-form/*`, `pages/create-entry`, `pages/entry-detail/entry-edit-form.tsx`, `components/ui/form.tsx`), con `@hookform/resolvers` ^5.4.
- `zod` ^4.4.3: **un solo archivo** lo importa, `components/shared/entry-form/entry-form-schema.ts`.

### Markdown

- `react-markdown` ^10.1.0 + `remark-gfm` ^4.0.1, en `apps/web/src/components/shared/chat/chat-message.tsx` (con `skipHtml`, `urlTransform={defaultUrlTransform}` y componentes personalizados `MARKDOWN_COMPONENTS`). Es el único uso.

### Gráficos

- `recharts` ^3.10.1 en 4 archivos de `pages/stats`: `entries-timeline-chart.tsx` (LineChart), `rating-distribution-chart.tsx` (BarChart), `stats-by-status-chart.tsx` (PieChart), `stats-by-type-chart.tsx` (BarChart).

### Internacionalización

- **NOT FOUND**: no hay librería de i18n (`react-i18next`, `react-intl`, etc.). Los textos están en español escritos directamente en el código; el formato de fechas/números usa `es-ES` (`toLocaleString`, `Intl.DateTimeFormat`, `Intl.NumberFormat`).

### Autenticación

- **Dónde se guarda el JWT**: `sessionStorage`, clave `glyphlog_access_token` (`apps/web/src/lib/auth-token.ts`). Decisión documentada como ADR-004 en el propio archivo.
- **Cómo se envía**: interceptor de request de Axios (`apps/web/src/lib/api-client.ts`) añade `Authorization: Bearer …`. El cliente de streaming (`streamChat`) lo añade a mano.
- **Respuesta 401**: `clearSession()` (`apps/web/src/lib/session.ts`: borra el token y hace `queryClient.clear()`) y redirección `window.location.href = '/login?sessionExpired=1'`. Hay un flag para evitar redirecciones concurrentes.
- **Refresh token**: **NOT FOUND**. El propio comentario indica que está previsto como evolución post-MVP.
- **Login por contraseña**: `POST /auth/login` y `POST /auth/register`.
- **Google Sign-In**: no usa el SDK. `GoogleLoginButton` (`apps/web/src/components/shared/google-login-button.tsx`) redirige a `https://accounts.google.com/o/oauth2/v2/auth` con `response_type=id_token` (flujo implícito OIDC), `nonce` generado con `Math.random()`, y redirect a `/login`. `LoginPage` lee `id_token` del `location.hash`, limpia el hash y llama a `POST /auth/google`. El `nonce` no se comprueba en el cliente (la verificación queda en backend, no revisada aquí).
- **`@react-oauth/google`**: instalada pero **sin imports**; `App.tsx` comenta por qué no se usa.
- **Tokens de extensión**: la web no guarda tokens de dispositivo; los gestiona vía `/devices/*`.

### Cliente de chat en streaming

- Archivo: `apps/web/src/services/ai.service.ts`, función `streamChat` (async generator).
- Transporte: `fetch` nativo `POST` a `${env.apiUrl}/ai/chat` con body `{messages, conversation_id}`; lectura con `response.body.getReader()` y `TextDecoder` (`{stream: true}`). No usa `EventSource` (solo GET).
- Parseo: buffer por `\n`, se procesan líneas `data: …`; `data: [DONE]` cierra el stream; el JSON puede traer `conversation_id`, `delta` o `error`. Las líneas con JSON inválido se ignoran.
- Errores: 401 limpia sesión y redirige; otros códigos extraen `detail` del body.
- Consumidor: `apps/web/src/hooks/useAIChat.ts` (303 líneas, gestiona mensajes, streaming y errores; genera IDs con `crypto.randomUUID()`).
- Sin reintentos ni cancelación explícita visibles en `streamChat` (no revisado en profundidad el hook).

### Estilos

- Tailwind CSS 3.4.11 + `tailwindcss-animate` + `tailwind-merge` + `class-variance-authority` + `clsx`.
- Iconos: `lucide-react` (40 importaciones) y `reicon-react` (solo `Sun`/`Moon` en `theme-toggle.tsx`).
- Fuentes self-hosted: Fraunces (variable, con cursiva), Inter (variable), IBM Plex Mono (400/500/600/700).
- **Componentes shadcn/ui en uso (16)**: `alert`, `alert-dialog`, `avatar`, `badge`, `button`, `card`, `checkbox`, `dialog`, `dropdown-menu`, `form`, `input`, `label`, `popover`, `textarea`, `toast`, `toaster`. Sobre primitivas Radix: `alert-dialog`, `avatar`, `checkbox`, `dialog`, `dropdown-menu`, `label`, `popover`, `slot`, `toast`.
- Tema claro/oscuro: `theme.store.ts` + `theme-provider.tsx`; la preferencia se guarda en `localStorage` (clave `glyphlog-theme`) y un script inline en `index.html` la aplica antes de cargar React.

### Accesibilidad

Conteo por `grep` en `apps/web/src` (no es una auditoría):

- `aria-label`: 28 ocurrencias; `alt=`: 10; `aria-hidden`: 3; `aria-describedby`: 1; `aria-invalid`: 1; `aria-current`: 1; `aria-pressed`: 1; `role="alert"`: 1; `role="group"`: 1; `role="separator"`: 2; `role="button"`: 1; `sr-only`: 2.
- Base accesible de Radix (diálogos, popovers, menús) por el uso de shadcn/ui.
- **NOT FOUND**: no hay herramienta de auditoría de accesibilidad (axe, etc.) en dependencias ni en scripts.

### Tests

- Framework: **Vitest** ^2.1.9 (`apps/web/vite.config.ts`, bloque `test`), entorno **happy-dom** ^15.11.6, `setupFiles: ./src/test/setup.ts` (importa `@testing-library/jest-dom/vitest`), coverage con `@vitest/coverage-v8`.
- Utilidades: `@testing-library/react` ^16.3.2, `@testing-library/user-event` ^14.6.1, `src/test/query-client-provider.tsx`, `src/test/create-test-query-client.ts`.
- Archivos de test: **41** (`*.test.ts`/`*.test.tsx`). Bloques `it`/`test`: **≈249** (conteo por grep).
- Cobertura por área (muestra): hooks (`useAIChat`, `useEntries`, `useQuickProgress`, etc.), servicios (`entry`, `device`, `recommendation`, `youtube-discovery`), stores (`auth`, `theme`), lib (`api-client`), componentes y páginas (chat, entry-detail, privacy, recommendations).
- Script: `test` = `vitest run`.

### Tests E2E

- **En `apps/web`: NOT FOUND.** Los E2E están en `apps/e2e` (paquete `@glyphlog/e2e`, Playwright `^1.62.1`, Page Object Model).
- `apps/e2e/playwright.config.ts`: `baseURL` `http://localhost:5173` (o `BASE_URL`), `webServer` lanza `pnpm --filter @glyphlog/web dev`.
- `apps/e2e/e2e-tests/tests`: **22** archivos `*.spec.ts` y **≈70** bloques `test`/`it` (conteo por grep). Incluye chat y YouTube discovery, con mocks de LLM en `fixtures/llm-mocks.ts`.

---

## Companion

### Ubicación y paquete

- Directorio: `apps/extension` (`glyphlog-companion-extension`, versión **0.2.0** en `apps/extension/package.json`).
- Framework: **WXT** ^0.19.0 (lock: 0.19.29); TypeScript ^5.3.3; **TypeScript vanilla, sin React** (el popup manipula el DOM a mano).
- Scripts: `dev` (`wxt`), `build` (`wxt build`), `build:profile` (`wxt build --profile`; **incompleto**: el flag no lleva valor, a revisar), `zip` (`wxt zip`), `test` (`vitest run`).
- Configuración: `apps/extension/wxt.config.ts` (`srcDir: 'src'`, manifest generado desde ahí).

### Manifest (generado por `wxt.config.ts`, valores de configuración)

- `name`: `GlyphLog Companion`; `version`: 0.2.0 (desde `package.json`).
- `key`: clave pública RSA fija (ID estable `boehfebkjeecahbomjhbnokjkjnippje`, según `apps/extension/README.md`).
- `permissions`: `["storage"]`. **No** pide `<all_urls>` ni `tabs`/`scripting`.
- `host_permissions`: `https://glyphlog.qzz.io/*`, `https://www.crunchyroll.com/*`, `https://animeflv.net/*`, `https://*.animeflv.net/*`, `https://mangadex.org/*`. En modo no producción añade `http://localhost:8000/*`.
- `externally_connectable.matches`: `http://localhost:5173/*`, `https://glyphlog.qzz.io/*` (permite que la web envíe mensajes a la extensión).
- Background: `service_worker` (MV3) → `src/entrypoints/background.ts`.
- Content script (`src/entrypoints/content.ts`), `matches`: `*://www.crunchyroll.com/*`, `*://crunchyroll.com/*`, `*://animeflv.net/*`, `*://*.animeflv.net/*`, `*://mangadex.org/*`.
- Action: `default_popup` → `popup.html`.

**Discrepancia**: `apps/extension/.output/chrome-mv3/manifest.json` (salida de build existente) tiene `version` **0.1.0**, `name` `glyphlog-companion-extension`, no tiene `key` ni `externally_connectable`. Es una salida antigua; no coincide con el `wxt.config.ts` actual.

### Archivos (sin tests, líneas)

| Archivo | Líneas |
| --- | --- |
| `src/entrypoints/background.ts` | 113 |
| `src/entrypoints/content.ts` | 173 |
| `src/entrypoints/popup/main.ts` | 510 |
| `src/entrypoints/popup/index.html` | 184 |
| `src/entrypoints/popup/popup.css` | 456 |
| `src/overlay/overlay.ts` | 384 |
| `src/overlay/overlay.css` | 169 |
| `src/adapters/index.ts` | 62 |
| `src/adapters/types.ts` | 32 |
| `src/adapters/crunchyroll.ts` | 219 |
| `src/adapters/animeflv.ts` | 125 |
| `src/adapters/mangadex.ts` | 151 |
| `src/api-client.ts` | 171 |
| `src/background-api.ts` | 121 |
| `src/background-request.ts` | 81 |
| `src/popup-status.ts` | 36 |
| `src/config.ts` | 7 |
| `src/chrome.d.ts` | 48 |
| `src/vite-env.d.ts` | 4 |
| **Total fuente sin tests (ts/css/html, 17 archivos excluyendo `.d.ts`)** | **2 994** |
| Solo `.ts` sin tests ni `.d.ts` | 2 185 |

Tests (7 archivos, ≈53 bloques `it`/`test` por grep, Vitest + happy-dom, `vitest.config.ts` incluye `src/**/*.test.ts`):

- `src/adapters/__tests__/animeflv.test.ts` (175), `crunchyroll.test.ts` (260), `mangadex.test.ts` (195), con fixtures HTML `animeflv-episode.html` (39), `crunchyroll-watch.html` (21), `mangadex-chapter.html` (16).
- `src/background-api.test.ts` (80), `src/background-request.test.ts` (71), `src/overlay/overlay.test.ts` (117), `src/popup-status.test.ts` (39).

Icons: `icons/` (16, 48, 128 px PNG).

### Adaptadores de sitio (3)

Registro en `src/adapters/index.ts` (`getAdapter(url)` recorre la lista y devuelve el primero que hace match). Interfaz `SiteAdapter` en `src/adapters/types.ts`: `matches(url)` y `detect(document, url)` (devuelve `DetectedMedia` o `null`, fallo silencioso).

| Sitio | Adaptador (archivo) | Match de URL | Cómo detecta el progreso |
| --- | --- | --- | --- |
| Crunchyroll | `src/adapters/crunchyroll.ts` | Regex `crunchyroll\.com\/.*(watch\|ver)\/` (con o sin locale) | Título: `og:title`, `twitter:title`, `h1.title`, `data-qa`… con fallbacks; nombre de serie desde varios selectores; número de episodio desde `data-qa="episode-number"`, `.episode-number`, `meta[property="episodenumber"]` y regex. Tipo `anime`. |
| AnimeFLV | `src/adapters/animeflv.ts` | Host `animeflv.net` o subdominio y ruta `/ver/` | Título: `og:title`, `h1.Title`, `h2.SubTitle`…; **episodio desde la URL**. Tipo `anime`. |
| MangaDex | `src/adapters/mangadex.ts` | Host `mangadex.org` y ruta `/chapter/{uuid}` | Título: `a.reader--header-manga`; capítulo: `.reader--meta.chapter` (badge "Ch. N" u "Oneshot"). Tipo `manga`. |

Qué hace con el dato: el content script (`content.ts`) detecta al cargar (`DOMContentLoaded`) y tras navegación SPA (monkey-patch de `history.pushState` y evento `popstate`, con 100 ms de espera). Si hay media, `overlay/overlay.ts` (Shadow DOM abierto) muestra "¿Agregar a tu lista?". Al confirmar, busca por título con `backgroundAPI.searchEntries` y, si existe, actualiza progreso; si no, busca en catálogo externo (`searchExternal`), crea la entrada y fija el progreso (`createEntry` + `updateProgress`). Descartar se guarda en `sessionStorage` por URL (`glyphlog-dismissed-{url}`).

### Popup UI

- `src/entrypoints/popup/index.html` (184 líneas, 36 `id`, 11 `<button>`), `main.ts` (510 líneas, vanilla TS, `document.getElementById` tipado), `popup.css` (456 líneas).
- Pantallas: `pairing` (código de 6 caracteres), `main` (lista de entradas con búsqueda con debounce de 300 ms), `detail` (progreso con incremento/decremento, nota y guardado), `settings` (URL de la API editable, desvincular), y aviso de API no disponible con reintento.
- Render por `innerHTML` con `escapeHtml` (`main.ts`, función `escapeHtml`).

### Almacenamiento

- `chrome.storage.local` (únicas claves de la extensión):
  - `device_token`: token de dispositivo (independiente del JWT).
  - `device_name`: nombre del dispositivo (`"Extensión Chrome"` por defecto).
  - `api_base_url`: URL base de la API (editable en el popup).
- `sessionStorage` (en el contexto de la página de destino): `glyphlog-dismissed-{pageUrl}`.
- `localStorage` del popup: `__glyphlog_debug_token`, bandera de depuración que inyecta un token de prueba si no hay emparejamiento (`main.ts`, ~línea 481). Está en código de producción.
- No usa `chrome.storage.sync` ni `IndexedDB`.

### Mensajería

| Mensaje | Dirección | Dónde | Propósito |
| --- | --- | --- | --- |
| `GLYPHLOG_PING` | web → extensión (`onMessageExternal`) | `web/src/utils/companion-extension.ts` → `background.ts` | Detección de instalación y estado `paired`; devuelve versión |
| `GLYPHLOG_CLEAR_TOKEN` | web → extensión (`onMessageExternal`) | igual | Borra `device_token` y `device_name` |
| `GET_DEVICE_TOKEN` | content/popup → background (`onMessage`) | `api-client.ts`, `background.ts` | Devuelve el token a **cualquier emisor** |
| `API_REQUEST` | content → background | `background-api.ts` → `background.ts` | Proxy de la API (el service worker añade el token y hace `fetch`) |
| `MEDIA_DETECTED` | content → background | `content.ts` | Solo registra en consola |
| `LOG` | cualquiera → background | `background.ts` | Solo registra en consola |
| `DEBUG_GET_STORAGE` | cualquiera → background | `background.ts` | Devuelve **todo** `chrome.storage.local` (incluye el token) |

El popup no pasa por el service worker: hace `fetch` directo con `host_permissions`.

### Emparejamiento con la API (device token)

1. En la web, `POST /devices/pair` (`apps/web/src/services/device.service.ts`) genera un código de 6 caracteres (caduca en 5 minutos, según `apps/extension/README.md`).
2. El popup envía `POST /api/v1/devices/activate` con `{pairing_code, device_name: "Extensión Chrome"}` (`popup/main.ts`, ~línea 199).
3. Respuesta: `device_token` y `device_name`; se guardan en `chrome.storage.local` junto con `api_base_url`.
4. Uso: `Authorization: Bearer <device_token>` en las llamadas de popup y background.
5. Caducidad: 90 días sin uso (según README). Revocación desde la web (`DELETE /devices/{id}`). Un 401 pide volver a emparejar.

### Endpoints que usa la extensión

| Método | Ruta | Origen |
| --- | --- | --- |
| POST | `/devices/activate` | `popup/main.ts` |
| GET | `/entries/?limit=10` y `/entries/?search=…&limit=…` | `popup/main.ts`, `background-api.ts` |
| POST | `/entries/` (multipart) | `background-api.ts` (vía `API_REQUEST`) |
| POST | `/entries/{id}/progress` | `popup/main.ts`, `background-api.ts` |
| GET | `/external/search?q=…` | `background-api.ts` |

`src/api-client.ts` (171 líneas) define además `getEntry` (`/entries/{id}`) y `getGameDetail` (`/external/games/{slug}`) y `getAPIClient()`, pero **ningún módulo importa `api-client.ts`**: código muerto (a confirmar antes de borrar).

### Tests de la extensión

- Vitest ^2.1.8 (lock 2.1.9), entorno happy-dom, 7 archivos, ≈53 bloques (ver arriba). Sin tests E2E para la extensión.

### Build y empaquetado

- `wxt build` genera `apps/extension/.output/chrome-mv3/` (MV3).
- La etapa `extension` de `apps/web/Dockerfile` ejecuta `pnpm build` en `apps/extension` y comprime `.output/chrome-mv3` (`zip -r -X … -x '*.map'`) dentro de la imagen. La imagen de la web lo sirve en `/extension/glyphlog-companion.zip`, que es lo que descarga el botón de Perfil → Dispositivos.
- El zip ya no se versiona ni lo genera `scripts/deploy.sh`: la etapa se construye con el código de la rama que se despliega, así que el fichero publicado no se queda atrás. `.gitignore` y `.dockerignore` excluyen `apps/web/public/extension/`, `.output/` y `.wxt/`.
- Publicación en Chrome Web Store: documentación en `docs/store/companion-chrome-web-store.md`; `README.md` menciona un `companion-private.pem` que no se versiona (**no leído ni impreso**; se menciona solo su nombre).
- No hay un Dockerfile propio de la extensión en `apps/extension` ni CI específico: el empaquetado vive en la etapa `extension` de `apps/web/Dockerfile`, independiente de la etapa que compila la web.

---

## APIs del navegador

Qué API del navegador usa cada parte, y si requeriría interop JS desde Wasm (siempre se necesita algún puente con `wasm-bindgen`/`web-sys`; la columna indica el tipo de superficie).

### Web (`apps/web/src`)

| API | Archivos | Uso |
| --- | --- | --- |
| `fetch` + `ReadableStream` + `TextDecoder` | `services/ai.service.ts` | Stream SSE del chat |
| `sessionStorage` | `lib/auth-token.ts`, `stores/auth.store.ts` (vía `auth-token`) | JWT (`glyphlog_access_token`) |
| `localStorage` | `stores/theme.store.ts`, `hooks/useYoutubeChannels.ts` | Tema (`glyphlog-theme`) y canales de YouTube (`glyphlog_youtube_channels`) |
| `window.location` (href, hash, origin) | `lib/api-client.ts`, `lib/session.ts`, `services/ai.service.ts`, `components/shared/google-login-button.tsx`, `pages/login/login.page.tsx` | Redirecciones a `/login`, OAuth de Google, lectura de `id_token` en el hash |
| `window.history.replaceState` | `pages/login/login.page.tsx` | Limpia el `id_token` del hash tras el login con Google |
| `document.startViewTransition` | solo tipado en `types/view-transitions.d.ts`; **no usado** | — |
| `classList` (clase de tema) | `components/shared/theme-provider.tsx`, `components/shared/theme-toggle.tsx` | Aplicar tema claro/oscuro |
| `window.chrome.runtime.sendMessage` / `onMessage` (externo) | `utils/companion-extension.ts` | Ping y borrado de token a la extensión |
| `Canvas` (`createElement('canvas')`, `getContext`, `toBlob`) | `utils/crop-image.ts` | Recorte de imágenes de avatar/portada |
| `new Image()` | `utils/crop-image.ts` | Carga de imagen para recorte |
| `URL.createObjectURL` | `components/shared/entry-form/image-uploader.tsx`, `pages/profile/profile.page.tsx` | Previsualización de imágenes |
| `FormData` / `File` | `services/entry.service.ts`, `services/profile.service.ts`, `services/youtube-discovery.service.ts` y 1 más | Subida multipart |
| `crypto.randomUUID()` | `hooks/useAIChat.ts` | IDs de mensajes |
| `Intl.DateTimeFormat`, `Intl.NumberFormat`, `toLocaleString/DateString` | `utils/progress-history-labels.ts`, `components/youtube/analysis-metadata.tsx`, `pages/chat/conversation-item.tsx`, `components/shared/device-manager.tsx`, `pages/stats/progress-summary.tsx`, `pages/recommendations/recommendation-metadata.tsx` | Formato `es-ES` |
| `setTimeout` / `addEventListener` | varios hooks y componentes | Debounce, timers |
| `innerHTML` | **0** en `apps/web/src` | — |
| `window.matchMedia`, `IntersectionObserver`, `ResizeObserver`, `MutationObserver`, `navigator.*` | **0** | No se usan |

### Extensión (`apps/extension/src`)

| API | Archivos | Uso |
| --- | --- | --- |
| `chrome.runtime.sendMessage` / `onMessage` / `onMessageExternal` / `lastError` / `getManifest` / `onInstalled` | `entrypoints/background.ts`, `entrypoints/content.ts`, `api-client.ts`, `background-api.ts`, `entrypoints/popup/main.ts` | Mensajería entre scripts y con la web |
| `chrome.storage.local` (`get`, `set`, `remove`) | `entrypoints/background.ts`, `entrypoints/popup/main.ts` | Token y configuración |
| `fetch` (desde popup y background) | `entrypoints/popup/main.ts`, `background.ts`, `api-client.ts`, `background-request.ts` | Llamadas a la API |
| `FormData` | `api-client.ts`, `background-request.ts`, `background-api.ts` | Creación de entrada multipart |
| `document.querySelector` / `getElementById` / `addEventListener` | adaptadores, `content.ts`, `overlay.ts`, `popup/main.ts` | DOM scraping y UI |
| `Element.attachShadow({mode:'open'})` | `overlay/overlay.ts` | Overlay aislado del CSS de la página |
| `history.pushState` (monkey-patch) y evento `popstate` | `entrypoints/content.ts` | Detección de navegación SPA |
| `sessionStorage` | `overlay/overlay.ts` | Descartes por URL |
| `localStorage` | `entrypoints/popup/main.ts` | Token de depuración |
| `innerHTML` | `entrypoints/popup/main.ts`, `overlay/overlay.ts` | Render de listas y overlay (con `escapeHtml`) |
| `setTimeout` | `content.ts`, `overlay.ts`, `popup/main.ts` | Temporizadores |
| `console.*` | todos | Logs |

---

## Observaciones

Riesgos para un port a Rust/Wasm, con referencias a archivos.

### Web

1. **Ecosistema JS sin equivalente directo en Rust**. Componentes shadcn/ui sobre Radix (16 archivos `components/ui`, 9 primitivas Radix), `react-markdown` + `remark-gfm` (solo chat), `recharts` 3 (4 gráficos), `react-hook-form` + `zod` 4, `react-easy-crop`, TanStack Query y Zustand. El riesgo está en la accesibilidad y el comportamiento de Radix (foco, portales, teclado) más que en el tamaño. Requiere un framework Rust con componentes accesibles o reimplementarlos.
2. **Muchas fronteras JS** para lo que hace la web. `streamChat` (`services/ai.service.ts`), canvas de recorte (`utils/crop-image.ts`), `FormData`/`File`, `sessionStorage`/`localStorage`, `window.location` y `window.chrome`. Cada cruce `wasm-bindgen`/`web-sys` añade código de glue y coste de llamada. El SPA es mayormente CRUD y render; un Wasm grande aporta poco aquí.
3. **Tamaño del bundle (a medir, no estimado aquí)**. El riesgo principal es que el binario Wasm más el glue más el framework quede por encima del bundle JS actual. Las partes más pesadas en JS son `recharts` (solo en `/stats`, que hoy ni siquiera tiene ruta), `react-markdown`, `react-hook-form`/`zod`, y `@tanstack/react-query-devtools` (solo DEV). El código ya usa `lazy` por ruta (`App.tsx`), lo que ayuda a dividir Wasm por página.
4. **Código muerto y deuda que conviene resolver antes**: `pages/stats/stats.page.tsx` sin ruta; `@react-oauth/google` sin uso; `api-client.ts` de la extensión sin importadores; `/avatar-preview` temporal (marcado para borrar en `App.tsx`); inconsistencia `POST /entries/` vs `POST /entries`. Portar código muerto encarece la migración.
5. **Pruebas**: 41 archivos de tests Vitest + Testing Library (≈249 bloques) acoplados a React y happy-dom. No se portan tal cual; hay que decidir la estrategia de tests antes del port. Los E2E (`apps/e2e`, Playwright) sí son reutilizables porque son black-box.
6. **Seguridad a conservar**: JWT en `sessionStorage` (ADR-004, vulnerable a XSS como cualquier almacenamiento de navegador); el nonce de Google no se valida en cliente; el flujo implícito de Google (`response_type=id_token`) está obsoleto frente a Authorization Code + PKCE. Un port no debe cambiar la política de tokens sin decisión explícita.

### Extensión (Companion)

1. **MV3 y Wasm**: el service worker (`src/entrypoints/background.ts`) es efímero, así que el estado en memoria no es fiable. La carga de Wasm exige CSP compatible (en MV3, `WebAssembly.compile` requiere `'wasm-unsafe-eval'` en `content_security_policy.extension_pages`; **verificar contra la documentación actual de Chrome**; no hay ninguna declaración de CSP en `wxt.config.ts` hoy). Todo el código y el `.wasm` deben ir dentro del paquete (no hay código remoto).
2. **Content scripts y tamaño**: `content.ts` se inyecta en Crunchyroll, AnimeFLV y MangaDex en cada página. Un módulo Wasm en la página aumenta el coste de carga y de memoria en sitios de terceros; los scripts de contenido viven en un mundo aislado con DOM compartido, y la comunicación con la página solo por `postMessage`/DOM. **Recomendación**: mantener los adaptadores en JS (son DOM scraping puro, ~589 líneas) y mover a Wasm solo la lógica de negocio si compensa.
3. **Adaptadores frágiles**: 3 sitios con selectores CSS que cambian (los propios comentarios lo advierten, `crunchyroll.ts`, `animeflv.ts`). Los tests usan fixtures HTML congelados (`__tests__/fixtures`). Portar a Rust no resuelve esta fragilidad; sí obliga a reescribir fixtures si se cambia de parser.
4. **Seguridad y privacidad**: `GET_DEVICE_TOKEN` devuelve el token a cualquier emisor (incluidos content scripts), `DEBUG_GET_STORAGE` vuelca todo el storage con el token, y `localStorage.__glyphlog_debug_token` permite inyectar un token en producción (`entrypoints/popup/main.ts`). Antes del port conviene eliminar o proteger estos caminos; si no, se trasladan a la nueva implementación.
5. **Build y empaquetado**: `build:profile` está incompleto (`wxt build --profile` sin valor); `.output/chrome-mv3/manifest.json` está desactualizado (versión 0.1.0, sin `key`); el zip lo arma la etapa `extension` de `apps/web/Dockerfile` sobre una imagen Linux, con `zip -X` y sin ruta temporal. Hay que fijar el pipeline antes de cambiar de toolchain (WXT es JS).

### Cifras clave

- Web: 12 100 líneas de fuente sin tests ni `api.d.ts` (14 938 sin tests; 20 410 con tests y generado), 13 rutas en producción (14 en dev), 33 llamadas HTTP, 25 hooks, 10 servicios, 16 componentes shadcn/ui, 41 archivos de test.
- Extensión: 2 994 líneas de fuente (ts/css/html, sin tests ni `.d.ts`), 3 adaptadores, 7 archivos de test.
- Tamaño de bundle y tiempos de build: **no medidos** (no se ejecutó build).
