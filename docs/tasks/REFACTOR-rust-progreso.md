# [REFACTOR] Portar lectura de entradas y progreso a Rust

> **Estado:** completada
> **Prioridad:** alta
> **Dependencias:** PostgreSQL con el esquema aplicado por Alembic

## Contexto

Primer tramo de la [migración de GlyphLog](../migration/rust-blueprint.md). FastAPI sigue siendo la referencia para el contrato y el resto de rutas.

## Objetivo

Ejecutar en Rust la lectura de una entrada y su actualización de progreso con el mismo contrato observable que FastAPI.

## Especificación

El GET y el POST exigen una credencial válida y limitan el acceso al propietario. La respuesta mantiene los campos de `EntryResponse`. El POST valida tipo de unidad y total, conserva el origen de la credencial y guarda el evento junto al progreso. El piloto incluye una ruta de salud y se ejecuta en un puerto independiente.

## Test design

| Caso | Test ejecutable | Nivel |
| --- | --- | --- |
| TC-01 · Acceso, credenciales y límites de propietario | `scripts/migration/entries_parity.py` | Integración HTTP y PostgreSQL |
| TC-02 · Valores, estado, escrituras repetidas e historial | `scripts/migration/entries_parity.py` | Integración HTTP y PostgreSQL |
| TC-03 · Actualizaciones simultáneas | `scripts/migration/entries_parity.py` | Integración HTTP y PostgreSQL |
| TC-04 · Invariantes de tipos y reglas de progreso | `cargo test --manifest-path apps/api-rust/Cargo.toml` | Unitario |

## Decisiones técnicas

Axum recibe HTTP. El servicio define el alcance de la transacción y SQLx ejecuta las consultas en PostgreSQL. Alembic instala el mismo esquema para ambos servidores. El [blueprint](../migration/rust-blueprint.md) detalla las alternativas.

## Tareas técnicas

- [x] Obtener una referencia verde con FastAPI y datos aislados.
- [x] Portar los dos endpoints y sus reglas de progreso.
- [x] Verificar paridad, ejecutar Clippy y registrar la comparación de rendimiento.

## Criterios de aceptación

- Los errores y las respuestas de los casos cubiertos coinciden con la referencia.
- Dos escrituras concurrentes conservan la cadena de valores del historial.
- La referencia y el port tienen instrucciones locales reproducibles.

## Notas técnicas

39 comprobaciones A/B por semilla, con tres semillas. Pasaron 12 pruebas Rust unitarias y de propiedades y una de documentación. Clippy estricto quedó verde. La cobertura de ramas alcanzó 98,48 %. El experimento PGO generó perfiles truncados, por lo que la comparación medida usa Rust release estándar.

## Archivos relevantes

- `apps/api-rust/`
- `scripts/migration/entries_parity.py`
- `docs/migration/`
