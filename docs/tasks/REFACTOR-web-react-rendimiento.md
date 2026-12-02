# [REFACTOR] Rendimiento y accesibilidad de la web React

## Contexto y diagnóstico

El [piloto Leptos](REFACTOR-web-leptos-piloto.md) detectó que el JS inicial de React era mucho mayor que el de la propia ruta `/collection`. Se mantiene React y se toma `ed0cd13` como referencia para la comparación.

El visualizador de Rollup (`apps/web/dist/stats.html`) mostró que `AppLayout` importaba el widget de GlyphAI y este, aun cerrado, traía `ChatMessage`, `react-markdown`, `remark-gfm` y su cadena de dependencias (`micromark`, `mdast`, `hast`, etc.). El build nuevo sitúa el renderizador en un chunk compartido de 176,3 kB crudos / 54,2 kB gzip, ausente de la carga de `/collection`. El otro camino anticipado era el de `App.tsx` a las páginas públicas, que incluía los formularios de autenticación, el componente GSI y las primitivas de recuperación de contraseña en el arranque.

React, el router, TanStack Query, Axios y las primitivas Radix del layout (menú, búsqueda, avisos) siguen siendo dependencias de arranque. No se encontró un barrel que provocara la inclusión de Markdown: la cadena partía de imports directos. El [inventario](../migration/contracts/web-companion-inventory.md) identifica correctamente que `StatsPage` no tiene consumidores y que `@react-oauth/google` no tiene imports: ni `recharts` ni el paquete OAuth aparecen en el build inicial. Dejarlos no afecta al resultado; el login sigue usando GSI directamente y no se cambió el manifiesto.

## Cambios

- Las rutas públicas y el 404 usan `React.lazy`. El `Suspense` de las rutas protegidas queda dentro del layout y mantiene visible el encabezado mientras carga el contenido. Ambos fallbacks anuncian la carga.
- El botón flotante sigue en el layout; el panel se carga al abrirlo por primera vez y conserva su borrador e historial en memoria al cerrarlo. `/chat` y el panel comparten el renderizador Markdown. Vite agrupa las dependencias comunes sin `manualChunks`.
- Se ajustó solo el token claro `--muted-foreground`, se corrigió `h1 → h3` en las tarjetas de colección y se ajustó la semántica del login y del perfil sin alterar su presentación.

## Benchmark de colección

Las dos versiones usaron el mismo procedimiento del piloto: [build React sin `.env`](../../scripts/migration/web-leptos.sh), [servidor gzip con proxy local](../../scripts/migration/web-leptos-server.mjs) y [fixture y mediciones](../../scripts/migration/web-leptos-benchmark.mjs). El adaptador React de la sesión alterna los dos builds contra **una sola instancia** de la API Rust y PostgreSQL 15 aislados, con **210 entradas sintéticas** sembradas vía HTTP, sin portadas externas. Se reutilizó la imagen `sha256:4e7a74a95b69805364833c145140afec341413e258bd08c16f749e47b3c96daa`.

Windows, i7-13620H, Node 24.19.0, Playwright 1.62.1 y Chromium headless 151.0.7922.34. Mediana de **10 ejecuciones por build y perfil de CPU** (1× y 4× por CDP), con contexto nuevo, caché desactivada, sin throttling de red y JWT del fixture precargado. «Datos» mide el segundo frame tras aparecer la primera tarjeta; «filtro» mide el clic programático en Manga hasta el cambio de URL, seguido de una comprobación de las 70 entradas. Los bytes son cuerpos efectivamente descargados antes de pintar datos; se excluyen HTML, cabeceras, fuentes y JSON.

| Métrica en `/collection` | Antes | Después |
| --- | ---: | ---: |
| JS inicial, bytes crudos / gzip | 658 980 / 209 268 | 447 124 / 147 651 |
| JS adicional de ruta, bytes crudos / gzip | 23 230 / 8 471 (5 chunks) | 41 970 / 15 535 (10 chunks) |
| CSS, bytes crudos / gzip | 60 525 / 10 862 | 60 525 / 10 860 |
| **Total hasta datos, bytes crudos / gzip** | **742 735 / 228 601** | **549 619 / 174 046** |
| Datos CPU 1× | 129,3 ms | 123,7 ms |
| Filtro CPU 1× | 131,6 ms | 126,4 ms |
| Datos CPU 4× | 573,5 ms | 557,6 ms |
| Filtro CPU 4× | 585,3 ms | 566,9 ms |

El JS inicial baja **29,4 % en gzip** y el total transferido antes de datos, **23,9 % en gzip**. A 4×, datos aparecen **15,9 ms antes** (2,8 %) en esta repetición. Es una mejora modesta de latencia, no una estimación de producción: los tiempos absolutos de esta sesión son menores que los del piloto y la comparación válida es la de los dos builds en la misma ejecución. Parte del JS ahora se descarga con la ruta; el coste de Markdown pasa a la primera visita a GlyphAI o apertura del widget.

## Accesibilidad

axe-core 4.11.1 en escritorio, dos temas reales de la app, colección poblada, login por contraseña, perfil cargado y chat en una conversación nueva, con el widget flotante cerrado. El número entre paréntesis indica nodos.

| Ruta | Antes, claro | Antes, oscuro | Después, claro / oscuro |
| --- | --- | --- | --- |
| `/collection` | `color-contrast` (33), `heading-order` (1) | `heading-order` (1) | 0 / 0 |
| `/login` | `color-contrast` (4), `landmark-one-main` (1), `page-has-heading-one` (1), `region` (5) | `landmark-one-main` (1), `page-has-heading-one` (1), `region` (5) | 0 / 0 |
| `/profile` | `color-contrast` (18), `page-has-heading-one` (1) | `page-has-heading-one` (1) | 0 / 0 |
| `/chat` | `color-contrast` (8) | 0 | 0 / 0 |

En `/collection` pasó el recorrido de teclado del piloto en ambos builds: filtro con Espacio, orden con flechas, paginación con Enter y vuelta con Atrás. axe no sustituye pruebas con lectores de pantalla ni cubre estados no auditados (p. ej., resultados generados, diálogos o el widget abierto).

## Verificación

| Comando | Resultado |
| --- | --- |
| `pnpm --filter @glyphlog/web lint` | 0 errores, 4 advertencias preexistentes. |
| `pnpm --filter @glyphlog/web typecheck` | Código de salida 0. |
| `pnpm --filter @glyphlog/web test` | 41 archivos y 249 pruebas pasaron. Incluye la reapertura del widget sin perder la conversación. |
| `pnpm --filter @glyphlog/web build --config vite.perf.config.ts` | `tsc -b` y Vite pasaron. Config temporal con el `envDir` vacío y las mismas definiciones del piloto; no se incluyó en el diff. |
| `playwright test --config <config temporal>` | Chromium: 68 pasaron, 1 se omitió y 1 falló. El config apunta al build y a la API del fixture, sin cargar `.env`. |

La omisión es la importación real, que requiere credenciales del LLM. El [test de Companion](../../apps/e2e/e2e-tests/tests/profile/companion-guide.spec.ts#L16) falla también en el build sin cambios: `expect(locator).toBeVisible() failed` para `getByText(/Nunca copies el JWT/i)` (`Expected: visible`, `Received: hidden`). El texto está dentro de un `<details>` cerrado que el test no abre. No se cambió ese comportamiento ni el test.

Para repetir el benchmark, compilar cada revisión con `bash scripts/migration/web-leptos.sh build-react` y conservar sus carpetas `dist` por separado. Desde la raíz, ejecutar el artefacto de sesión `react-performance.mjs` con `PERF_BASELINE` y `PERF_CURRENT` apuntando a esas carpetas, `GLYPHLOG_PILOT_API_IMAGE=glyphlog-web-pilot-api:local` y la ruta de `axe.min.js` (4.11.1) como argumento. Para Playwright, indicar solo el build que se quiera probar y `PERF_E2E_ONLY=1`; los argumentos adicionales seleccionan casos como en el runner.
