# [REFACTOR] Piloto de colección en Leptos/Wasm

> **Estado:** completada · **Prioridad:** media · **Dependencias:** API Rust de colección y auth

## Contexto y objetivo

T10 del [plan Rust](../migration/plan-ejecucion.md): comprobar si compensa portar la web, usando como referencia la ruta React `/collection` y la API Rust. El piloto conserva filtros de tipo, búsqueda, seis órdenes, parámetros `type`, `search`, `sort_by`, `sort_order`, `page`, el historial del navegador y 15 entradas por página con una ventana de cinco páginas. No porta enlaces a otras rutas, edición, diálogos, sugerencias de búsqueda ni la navegación general de React.

## Especificación y diseño de prueba

Ejecución directa, sin SDD. El [inventario](../migration/contracts/web-companion-inventory.md) y el comportamiento de React son el contrato. Playwright verifica el login real, la clave `glyphlog_access_token`, la URL directa con filtros combinados, búsqueda, vacío y reintento de un error inducido. Solo se intercepta una petición para hacer deterministas los estados de carga y error: el reintento y el benchmark usan Rust y PostgreSQL reales. `cargo test` cubre la ventana de páginas en los extremos; Playwright verifica el filtro, el orden, la página siguiente y Atrás.

## Decisiones técnicas

- **Leptos 0.8.17 estable, CSR.** Prueba señales y componentes tipados sin introducir SSR, otro servidor de aplicación ni una beta. Se fijó un conjunto verificado: Rust 1.99.1, Trunk 0.21.14, `wasm-bindgen` crate y CLI 0.2.114, Binaryen 123 (`wasm-opt -Oz`) y `Cargo.lock`. El build usa Tailwind 3.4.19 del lockfile de React con su configuración y CSS de tokens, escaneando solo las plantillas Rust; las fuentes caen en las familias de respaldo del tema.
- **Flujo:** controles nativos → URL/historial → señales y recurso Leptos → `GET /api/v1/entries` con el JWT de `sessionStorage` → render. Un formulario mínimo obtiene ese JWT de `POST /api/v1/auth/login`; un 401 de colección vuelve a pedir credenciales. No hay un caché compartido de queries.

## Método reproducible

Usar Git Bash, Docker Desktop, Node/pnpm con las dependencias del workspace, Chromium de Playwright y el entorno de Alembic de `apps/api/.venv` (o `PYTHON`).

```bash
bash scripts/migration/web-leptos.sh build-react
bash scripts/migration/web-leptos.sh build
bash scripts/migration/web-leptos.sh check
bash scripts/migration/web-leptos.sh incremental
bash scripts/migration/web-leptos.sh benchmark
# Servido manual contra una API local ya iniciada:
bash scripts/migration/web-leptos.sh serve http://127.0.0.1:8000
```

El benchmark crea una red Docker y PostgreSQL 15 aislados, aplica Alembic fuera del checkout y siembra vía HTTP **210 entradas** (tres tipos, cinco estados, años, progresos y valoraciones variadas; sin portadas externas) de una cuenta sintética. React 18.3.1 se compila con Vite 5.4.21, `envFile: false` y definiciones explícitas; no se usan `.env` reales. Se midió en Windows, i7-13620H, Node 24.19.0, Playwright 1.62.1, Chromium headless 151.0.7922.34 y la API Rust de imagen `sha256:4e7a74a95b69805364833c145140afec341413e258bd08c16f749e47b3c96daa`.

El servidor usa el mismo origen, proxy y gzip para `/collection` y `/leptos/collection`. Se miden los cuerpos JS/Wasm/CSS efectivamente cargados mediante `decodedBodySize` y `encodedBodySize`, sin cabeceras, HTML, fuentes ni JSON. El arranque React comprende los recursos del HTML inicial; la ruta es el grupo adicional descargado al abrir la colección. Se alterna el orden de ambas apps y se toman 10 muestras por app y por perfil de CPU (1× y 4× por CDP), con contexto nuevo, caché desactivada, sin throttling de red y JWT del fixture precargado. El primer render se aproxima al segundo `requestAnimationFrame` tras aparecer la primera tarjeta. «Interactivo» mide hasta que un clic programático en **Manga** actualiza la URL; se confirma después que la lista tiene 70 entradas. No es el TTI estándar ni incluye el login.

## Resultados

| Recursos | React: bytes crudos / gzip | Leptos: bytes crudos / gzip |
| --- | ---: | ---: |
| JS inicial | 658 980 / 209 268 | 39 598 / 7 247 |
| JS adicional de ruta (5 chunks) | 23 230 / 8 471 | — |
| Wasm | — | 293 522 / 125 630 |
| CSS | 60 525 / 10 862 | 12 701 / 3 717 |
| **Total** | **742 735 / 228 601** | **345 821 / 136 594** |

| Operación | React | Leptos |
| --- | ---: | ---: |
| Primer render con datos, CPU 1× (mediana) | 491,4 ms | 213,6 ms |
| Filtro interactivo, CPU 1× (mediana) | 498,5 ms | 218,1 ms |
| Primer render con datos, CPU 4× (mediana) | 1 984,7 ms | 668,7 ms |
| Filtro interactivo, CPU 4× (mediana) | 2 021,6 ms | 670,8 ms |
| Líneas físicas de vista | 129 | 441 |
| Build release con una modificación y dependencias calientes | No medido | 6,691 s (Cargo: 5,82 s) |

Las líneas cuentan `collection.page.tsx` en React y `screen.rs` en Leptos. Desplegando componentes directos de React (hook de entradas, filtros, orden, paginación, tarjeta, error y barra de búsqueda) son 732 líneas; en Leptos, vista y cliente HTTP suman 518. Los límites no son idénticos: React separa más primitivas y tiene sugerencias/edición, mientras `screen.rs` incluye el login mínimo. El tiempo incremental es una ejecución de Trunk tras tocar `screen.rs`: conserva dependencias de Cargo, recompila el crate y regenera y optimiza el Wasm. No incluye Docker ni la generación de CSS.

## Accesibilidad

| axe-core 4.11.1, tema claro y colección poblada | React | Leptos |
| --- | --- | --- |
| Reglas incumplidas | 2: `color-contrast` (seria, 33 nodos; p. ej., enlace GlyphAI), `heading-order` (moderada, 1 nodo; `h1` → `h3`) | 0 |
| Teclado: `Tab`, filtro con `Espacio`, orden con flechas y paginación con `Enter` | Pasó | Pasó |

Radix proporciona portal y posicionamiento del menú, roles de menú y radios, navegación por flechas, selección, cierre con Escape y devolución del foco. El `<select>` nativo conserva etiqueta, valor y navegación sin reescribir esas piezas, a cambio de perder el popup estilizado y su interacción exacta. Para un menú o diálogo equivalente habría que implementar o adoptar primitivas que gestionen foco, Escape, portales y posicionamiento, y probarlas con lectores de pantalla. El resultado de axe no acredita otras pantallas, estados ni tecnologías de asistencia.

## Riesgos y recomendación

| En React | Qué faltaría demostrar en Rust/Wasm |
| --- | --- |
| Recharts | Gráficas responsivas, tooltips y alternativas accesibles; evaluar SVG propio o un puente JS. |
| `react-markdown` + `remark-gfm` | Parser GFM, render seguro con sanitización, enlaces y tablas; además, coste de actualizaciones durante el streaming. |
| React Hook Form + Zod | Validación tipada y cruzada, campos condicionales, errores accesibles, uploads y mapeo de errores de servidor. |
| TanStack Query | Caché por clave, deduplicación, abortado, invalidación tras escrituras, reintentos, actualización en segundo plano y aislamiento por sesión. |

**Ajustar el enfoque: mantener React para las demás rutas y no iniciar T11.** El piloto funciona, reduce un **40 %** el cuerpo comprimido y muestra datos casi **3 veces antes** con CPU 4×, pero se compara un cliente de una pantalla con el shell completo de la aplicación. La mayor parte de los bytes React se descarga antes del chunk de colección. Lo más directo es reducir ese JS inicial y corregir los dos hallazgos de accesibilidad en React, luego volver a medir con el mismo banco. No hay bloqueo central de Leptos para la colección; la decisión depende del coste y de no extrapolar este resultado a gráficas, formularios, streaming, caché y componentes complejos.

## Archivos relevantes

[`apps/web-leptos`](../../apps/web-leptos), [toolchain Docker](../../scripts/migration/web-dev.Dockerfile), [script](../../scripts/migration/web-leptos.sh), [servidor](../../scripts/migration/web-leptos-server.mjs) y [benchmark](../../scripts/migration/web-leptos-benchmark.mjs).
