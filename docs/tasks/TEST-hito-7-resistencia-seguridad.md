# Hito 7 — Informe de resistencia y seguridad

> **Estado:** completada
> **Fecha de las pruebas:** 1 de enero de 2027, sobre la versión de este mismo cambio
> **Plan:** [PLAN-hitos-glyphlog](./PLAN-hitos-glyphlog.md)

Todo se ejecutó en la copia aislada de `scripts/auditoria`, con cuentas inventadas y proveedores
falsos. A producción solo se le preguntó `GET /health`, para cortar la carga si se resentía.

## Veredicto

Cumple el criterio del hito: no queda ningún fallo grave conocido.

## Pruebas

Antes de los guiones: `bash scripts/auditoria/copia.sh construir` y `pnpm --filter ./apps/cli build`.

| Qué | Comando | Resultado |
|---|---|---|
| Datos ajenos en API, MCP, CLI y extensión | `node scripts/auditoria/datos-ajenos.mjs` | 87 bien, 0 fallos |
| Sesiones, contraseñas y dispositivos | `node scripts/auditoria/sesiones.mjs` | 32 bien, 0 fallos |
| Imágenes, textos, consultas, cabeceras, CORS y registros | `node scripts/auditoria/entradas.mjs` | 98 bien, 0 fallos |
| Gasto de IA y cuotas de terceros | `node scripts/auditoria/gasto-y-terceros.mjs` | 29 bien, 0 fallos, 1 omitida |
| Memoria | `node scripts/auditoria/memoria.mjs` | 0 fallos y 0 reinicios; pico de 522 MiB de 768. En dos tandas, la segunda con `SOLO` |
| Carga | `node scripts/auditoria/carga.mjs --confirmo` | 0 errores 5xx, 0 sin respuesta |
| Navegador (Chromium) | `playwright test --project=chromium` contra la web compilada | 119 bien, 0 fallos, 1 omitida |
| API | `bash scripts/auditoria/copia.sh test` | 368 bien, 0 fallos |
| Web, extensión, MCP, CLI y cliente | `pnpm --filter <paquete> test` | 519, 63, 10, 22 y 19 bien, 0 fallos |
| Dependencias de JavaScript | `pnpm audit` y `pnpm audit --prod` | 0 avisos (antes, 80 y 4) |
| Dependencias de Rust | `cargo audit` (0.23.0) | 3 avisos que no alcanzan a la aplicación |

La omitida de gasto es el tope mensual con peticiones en paralelo, que el guion salta el día 1 de
cada mes. El 30/12/2026 pasó: entraron dos de ocho y el total no superó los 15 USD.

Los tres avisos de Rust: `libsqlite3-sys` figura en el lock pero no se compila, porque solo se usa
PostgreSQL; `rsa` y `crypto-bigint` afectan a operaciones con clave privada, y la API solo verifica
firmas de Google con su clave pública.

## Carga

40 s por escalón, 400 cuentas con 300 entradas cada una, siete rutas a partes iguales.

| Medida | 50 | 200 | 500 | 1.000 | 200, proveedores a 8 s | 1.000, proveedores a 8 s |
|---|---:|---:|---:|---:|---:|---:|
| Peticiones | 1.527 | 6.251 | 15.679 | 31.359 | 3.116 | 18.138 |
| Respuestas 2xx | 1.527 | 6.251 | 15.679 | 31.359 | 3.116 | 18.138 |
| Peticiones por segundo | 38 | 156 | 392 | 784 | 68 | 394 |
| p95 total (ms) | 155 | 8 | 6 | 6 | 6.003 | 6.003 |
| CPU media de la API (100 % = 1 hilo) | 7 % | 16 % | 28 % | 50 % | 12 % | 40 % |
| CPU media de PostgreSQL | 15 % | 41 % | 79 % | 158 % | 22 % | 82 % |
| Memoria máxima de la API (MiB) | 76 | 72 | 73 | 73 | 77 | 117 |
| Conexiones ocupadas, máximo de 15 | 2 | 3 | 4 | 6 | 2 | 5 |

Con los proveedores a 8 s, la búsqueda de catálogo responde a los 6 s sin resultados y las notas
externas esperan 5 s como mucho. El resto de la web no se frena.

**Límites de la medida:** cliente y servidor en la misma máquina, sin pasar por Cloudflare,
proveedores simulados y 40 s por escalón. No dice nada del uso sostenido durante horas.

## Topes de gasto de GlyphAI

| Tope | Valor en producción |
|---|---|
| Peticiones por cuenta | 5 por minuto y 30 en 24 h |
| Gasto por cuenta | 1 USD en 24 h |
| Gasto de toda la aplicación | 2 USD en 24 h y 15 USD al mes |

El gasto se reserva antes de llamar al modelo, así que una ráfaga en paralelo no lo supera. Los
importes salen de los precios configurados, no de la factura del proveedor.

## Corregido en este cierre

- **Búsquedas iguales a la vez:** veinte simultáneas hacían veinte llamadas al proveedor; ahora
  comparten una. Seis tests en `external_search.rs`.
- **Dependencias:** React Router 7, Vite 8 y versiones corregidas de las indirectas (ADR-039).
- **Borrar la cuenta:** con React Router 7 se acababa en `/login` en vez de en la portada. Lo
  detectó `profile/account.spec.ts`.
- **MCP:** el contenedor ya no corre como root.
- **Guiones de auditoría:** el de sesiones no contaba con el límite por correo del ADR-037, y el de
  carga daba por buenos los 503 de «Para ti».
- **Tests de la web:** dos dependían del año en curso.

Los fallos graves encontrados antes se corrigieron en las PR 101, 102 y 103.

## Queda abierto

Nada de esto es grave ni bloquea el cierre.

- Comprobar con una llamada real que el gasto de IA queda registrado: a 1/1/2027 producción no ha
  hecho ninguna desde que existe el registro.
- Las cuotas reales de IGDB, Steam, Trakt y Simkl solo se han probado con proveedores simulados.
- Las imágenes de compilación de la web y la extensión usan Node 20, ya sin soporte. No llega a
  producción: allí solo van los ficheros estáticos.
- Si falla la descarga de una página de la web, sale el error en inglés de React Router.
