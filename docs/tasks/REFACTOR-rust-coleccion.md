# [REFACTOR] Portar las rutas de colección a Rust

> **Estado:** completada
> **Prioridad:** alta
> **Dependencias:** [Piloto de progreso](./REFACTOR-rust-progreso.md), PostgreSQL y el esquema de Alembic

## Contexto

El piloto ya lee entradas y registra progreso con JWT de la web o tokens de Companion. FastAPI aporta la referencia de contrato y sigue atendiendo la aplicación configurada en Docker Compose.

## Objetivo

Ejecutar en Rust las operaciones de colección que cuelgan de `/api/v1/entries/`.

## Especificación

El listado conserva filtros, búsqueda, orden y paginación. Alta y portada aceptan los formularios existentes. La edición parcial distingue omisión de `null` y respeta las restricciones del historial. El borrado elimina los eventos de la entrada. El historial conserva el cursor ISO-8601 de FastAPI y el reinicio registra un evento dentro de la transacción que actualiza la entrada.

Las rutas nuevas conservan el tipo de credencial que acepta FastAPI. Listado y creación usan JWT o token de Companion. Edición, borrado, cambio de portada, historial y reinicio usan JWT. Cada consulta queda limitada al propietario.

## Test design

| Caso | Test ejecutable | Nivel |
| --- | --- | --- |
| TC-01 · Filtros, orden, paginación y visibilidad por propietario | `scripts/migration/collection_parity.py` | HTTP y PostgreSQL |
| TC-02 · Formularios, portadas, errores, credenciales y renovación | `scripts/migration/collection_parity.py` | HTTP, archivos y PostgreSQL |
| TC-03 · Edición parcial, datos existentes, borrado y cascada | `scripts/migration/collection_parity.py` | HTTP y PostgreSQL |
| TC-04 · Páginas de historial, reinicio y rollback | `scripts/migration/collection_parity.py` | HTTP y PostgreSQL |
| TC-05 · Lectura, progreso y escrituras concurrentes del piloto | `scripts/migration/entries_parity.py` | HTTP y PostgreSQL |

## Decisiones técnicas

Axum interpreta las peticiones y delega en los servicios. Los servicios autentican, acotan las transacciones y aplican las reglas de negocio. Los repositorios de SQLx ejecutan consultas parametrizadas sobre el esquema existente. Las portadas usan el prefijo público y el directorio de FastAPI. La [ADR-019](../../memory-bank/decisions.md#adr-019) describe la elección.

## Tareas técnicas

- [x] Obtener una referencia verde con FastAPI, datos sintéticos y catálogo simulado.
- [x] Portar listado, mutaciones, portadas, historial y reinicio.
- [x] Validar las respuestas y la persistencia contra la referencia, junto con la regresión del piloto.

## Criterios de aceptación

- Los casos cubiertos del listado y las mutaciones conservan el contrato de FastAPI.
- La web y Companion solo acceden a entradas del propietario según el tipo de credencial admitido por cada ruta.
- El reinicio persiste el evento junto al cambio de seguimiento. Un fallo preserva la entrada y su historial.
- La comparación y el arranque en bases aisladas son reproducibles.

## Notas técnicas

Pasaron 210 comprobaciones de colección y 117 del piloto sobre tres semillas, 18 pruebas de Rust contando la de documentación y 390 pruebas de FastAPI con PostgreSQL aislado. FastAPI usó credenciales AWS sintéticas en pytest y un catálogo vacío en la comparación HTTP. Las cuentas, los dispositivos, la importación, las estadísticas y el enriquecimiento externo siguen pendientes.

## Archivos relevantes

- [Rutas Rust](../../apps/api-rust/src/http.rs)
- [Servicio de colección](../../apps/api-rust/src/collection_service.rs)
- [Servicio de historial](../../apps/api-rust/src/progress_history.rs)
- [Comparación de colección](../../scripts/migration/collection_parity.py)
- [Instrucciones de ejecución](../migration/README.md#comparar-el-contrato-de-colección)
