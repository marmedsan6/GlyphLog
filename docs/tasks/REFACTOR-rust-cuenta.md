# [REFACTOR] Portar autenticación y dispositivos a Rust

> **Estado:** completada
> **Prioridad:** alta
> **Dependencias:** [Portado de colección](REFACTOR-rust-coleccion.md), PostgreSQL y el esquema de Alembic

## Contexto

El port de colección ya valida JWT y credenciales de Companion. FastAPI proporciona el contrato de emisión de esas credenciales y de las operaciones sobre dispositivos.

## Objetivo

Atender en Rust las siete operaciones de cuenta con el contrato HTTP y la persistencia de FastAPI.

## Especificación

El [contrato de autenticación y dispositivos](../migration/contracts/auth-devices.md) inventaría las tres rutas de autenticación y las cuatro de dispositivos. Alembic conserva la autoridad del esquema y los consumidores pueden seguir usando sus JWT, hashes bcrypt y tokens de dispositivo.

## Test design

| Caso | Test ejecutable | Nivel |
| --- | --- | --- |
| TC-01 · Alta, normalización, duplicados, login, JWT y persistencia de usuarios | `account_parity.py` · `credentials` | HTTP y PostgreSQL |
| TC-02 · Contraseña UTF-8 truncada a 72 bytes y hash Python | `account_parity.py` · `credentials` y `accepts_python_bcrypt_hash_with_truncated_utf8` | HTTP, PostgreSQL y unitario |
| TC-03 · Google sin configurar, token malformado, firma, caché y claims | `account_parity.py` en ambos modos y tests de `google_auth.rs` | HTTP y unitario con JWKS locales |
| TC-04 · Cuotas independientes, periodo, IP y validación previa | `account_parity.py` · `check_limits` y `isolates_routes_and_ips_and_resets_fixed_windows` | HTTP y unitario |
| TC-05 · Emparejamiento, caducidad, activación y efectos de la transacción | `account_parity.py` · `devices` | HTTP y PostgreSQL |
| TC-06 · Listado, redirección, cuota, propiedad, revocación y uso de credenciales | `account_parity.py` · `devices` | HTTP y PostgreSQL |
| TC-07 · Colección y progreso existentes | `entries_parity.py` y `collection_parity.py` | HTTP y PostgreSQL |

## Decisiones técnicas

Axum adapta el cuerpo y las respuestas. Los servicios verifican credenciales, aplican las reglas de cuenta y deciden cuándo confirmar. Los repositorios de SQLx ejecutan consultas parametrizadas sobre PostgreSQL. `bcrypt` conserva la compatibilidad con los hashes existentes y ejecuta el cálculo en `spawn_blocking` para liberar el runtime HTTP. Se reutiliza `jsonwebtoken` para emitir JWT y verificar firmas de Google, con `reqwest` y Rustls para descargar JWKS. Las ventanas fijas viven en memoria por proceso. [ADR-019](../../memory-bank/decisions.md#adr-019)

## Tareas técnicas

- [x] Obtener el rojo esperado con FastAPI como referencia. Rust respondió 404 en el primer registro.
- [x] Portar registro, login, Google, emparejamiento, activación, listado y revocación.
- [x] Ejecutar la paridad contra bases gemelas, la regresión de entradas y los checks de Rust.

## Criterios de aceptación

- Los casos cubiertos reproducen estados HTTP, JSON, cabeceras relevantes y efectos en PostgreSQL.
- Las contraseñas y JWT son compatibles en ambos sentidos. La activación devuelve una credencial utilizable por las rutas portadas.
- La validación de Google comprueba firma RS256, audiencia, caducidad y emisor con claves locales en las pruebas.

## Resultados

| Comando | Resultado |
| --- | --- |
| `bash scripts/migration/run_parity.sh entries_parity.py collection_parity.py account_parity.py` | 117 de progreso, 210 de colección y 144 de cuenta con Google sin configurar. Tres semillas por script. |
| `GLYPHLOG_PARITY_GOOGLE_MODE=configured bash scripts/migration/run_parity.sh account_parity.py` | 144 de cuenta con Google configurado y token malformado. Tres semillas. |
| `cargo fmt -- --check` | Correcto |
| `cargo clippy --locked --all-targets -- -D warnings` | Correcto |
| `cargo test --locked --all-targets` | 22 aprobadas |
| `cargo test --locked --doc` | 1 aprobada |

Cargo se ejecutó vía `scripts/migration/cargo.sh` con `--manifest-path apps/api-rust/Cargo.toml`.

## Notas técnicas

Compatibilidad conservada para el corte y mejoras candidatas para tareas posteriores.

| Comportamiento | Mejora futura |
| --- | --- |
| `/activate` carece de cuota y conserva los códigos y su vigencia actuales. | Revisar cuota y formato del código con los consumidores. |
| La rama 410 revierte la revocación. `/pair` limpia los pendientes expirados de todos los usuarios dentro de su transacción. | Definir cuándo se confirma la limpieza y si debe ejecutarse fuera de una solicitud de emparejamiento. |
| La cuota de cinco se evalúa al emparejar. Los pendientes pueden acumularse y activarse con la cuota completa. | Evaluar la cuota de forma atómica al activar y definir límites para pendientes. |
| La activación lee primero y escribe por ID, como FastAPI. | Evaluar activación atómica del código para solicitudes concurrentes. |
| Los dispositivos activos expirados se listan y cuentan para la cuota. | Definir el tratamiento de expirados en listado y cuota. |
| Una colisión de código produce 500. Los códigos de filas revocadas siguen ocupando el índice único. | Revisar el ciclo de vida del código y si conviene reintentar colisiones. |
| El nombre se recorta después de validarlo. Una cadena de espacios puede quedar vacía. | Acordar cómo validar nombres tras el recorte. |
| El 429 indica el periodo completo y la IP procede del peer TCP. La cuota se reinicia con el proceso. | Revisar tiempo restante, proxies de confianza y cuota compartida antes de escalar. |
| El 401 conserva el cuerpo y la ausencia de `WWW-Authenticate`. | Revisar el encabezado con los clientes. |

Diferencias deliberadas.

- Una carrera de unicidad local reconoce `ix_users_email` y devuelve el mismo 409 que la comprobación previa. Google puede recargar la cuenta ganadora tras el fallo del INSERT y devolver el conflicto correspondiente. FastAPI busca `users_email_key`; en el esquema de Alembic puede devolver un 409 genérico.
- Rust rechaza un emisor de Google inválido con 401. En FastAPI se propaga una excepción de `google-auth` al handler 500. Rust usa JWKS v3 con caché, valida el emisor una vez y exige un booleano verdadero en `email_verified`.
- La paridad HTTP de Google cubre configuración ausente y token malformado. Las pruebas RS256 usan claves locales sintéticas. Queda fuera de la comparación la creación de cuentas con tokens emitidos por Google.

## Archivos relevantes

- [Adaptación HTTP](../../apps/api-rust/src/http.rs)
- [Servicio de cuenta](../../apps/api-rust/src/account_service.rs) y [verificador de Google](../../apps/api-rust/src/google_auth.rs)
- [Servicio](../../apps/api-rust/src/device_service.rs) y [repositorio](../../apps/api-rust/src/device_repository.rs) de dispositivos
- [Arnés de cuenta](../../scripts/migration/account_parity.py)
