# Migración de GlyphLog a Rust

Base de comparación: `main` en `91f8cd3`. Alcance acordado: backend, web y extensión por etapas. Este documento describe el primer tramo ejecutable y los hitos posteriores.

## 1. Inventario y comportamiento heredado

OpenAPI registra 34 operaciones de FastAPI. Cubren salud, colección, autenticación, dispositivos, búsqueda, importación, perfil, estadísticas y GlyphAI. El servidor también sirve archivos desde `/uploads`. PostgreSQL guarda los datos y Alembic mantiene el esquema. La web y Companion consumen la misma API. La auditoría de toda `apps/api/app` se registra en [la telemetría](migration_telemetry.json). Las mediciones A/B de rendimiento del primer tramo se limitan a rutas presentes en las dos implementaciones.

El token de dispositivo se renueva en la misma transacción de la solicitud. En el GET la sesión cierra sin confirmar ese cambio. El POST exitoso sí lo confirma. El piloto conserva ambos comportamientos para que un cambio en la política de renovación pueda revisarse con evidencia propia. En progreso, repetir el valor crea historial aunque el `updated_at` de la entrada se mantiene si sus datos siguen iguales.

## 2. Arquitectura y correspondencia

| Python | Rust en el primer tramo | Responsabilidad |
| --- | --- | --- |
| `app/routers/entries.py` | Router y manejadores en `apps/api-rust` | Compatibilidad HTTP y serialización |
| `app/core/security.py` | Autenticación | JWT emitido por FastAPI y token de Companion |
| `app/services/entry_service.py` | Servicio de entradas | Reglas de progreso y alcance transaccional |
| `app/repositories/*` | Repositorios SQLx | Consultas por propietario, bloqueo y persistencia |

Axum encaja con Tokio y ofrece extractores HTTP. SQLx mantiene explícitos el SQL y el bloqueo de PostgreSQL. Un ORM sería una opción para CRUD repetitivo, pero aquí la transacción y el esquema compartido son parte del contrato que hay que poder revisar. Se mantiene una sola autoridad de migraciones, Alembic, mientras conviven ambos servicios. Las crates propias usarán `#![forbid(unsafe_code)]`.

## 3. Contrato y lectura del código Rust

El recorrido es HTTP → autenticación → servicio → repositorio → PostgreSQL → respuesta JSON. Los manejadores adaptan formatos. Un resultado de dominio puede expresar errores recuperables mediante `Result`. `Option` representa campos ausentes o que PostgreSQL guarda como nulos. Las referencias permiten que el repositorio use una misma transacción iniciada por el servicio, sin tomar posesión de ella. Los comentarios del port enlazan lecciones de [Aprende Rust](https://aprenderust.dev/) cuando ayudan a entender estas decisiones.

El piloto expone `GET /health`, `GET /api/v1/entries/{id}` y `POST /api/v1/entries/{id}/progress`. React y Companion conservan sus URL y formatos. El binario del piloto se ejecuta en un puerto independiente.

## 4. Pruebas y paridad

Ejecutar FastAPI y Rust contra bases gemelas creadas con `alembic upgrade head`. Para cada escenario, comparar el código HTTP, el cuerpo JSON y los cambios de historial y de token. Normalizar solo los valores dependientes del reloj y comprobar por separado cuándo deben cambiar. Usar credenciales sintéticas de ambos tipos y comprobar el aislamiento entre usuarios, la validación del progreso, las escrituras repetidas y dos escrituras concurrentes. Los adaptadores futuros hacia proveedores externos usarán respuestas reproducibles para comparar resultados y contratos de streaming.

Ejecutar formato, Clippy, tests unitarios y de documentación. La skill fija el 95 % de ramas como objetivo. Registrar el resultado que se pueda medir con las herramientas del entorno.

## 5. Rendimiento y optimización

Medir las mismas solicitudes de lectura y escritura, con la misma versión de PostgreSQL y un worker asíncrono por servidor. Registrar los percentiles, el tiempo total y el RSS del servidor. Son mediciones locales del tramo, con PostgreSQL incluido en la latencia HTTP y fuera del RSS medido. SoA/SIMD se reserva para un núcleo de cálculo que lo justifique. El piloto mide el efecto de PGO y LTO sobre las mismas rutas cuando LLVM puede generar un perfil utilizable. Para decidir si activar PGO en producción hará falta una carga representativa de la API completa. La infografía etiqueta las etapas medidas.

## 6. Orden de ejecución

1. **API, primer tramo.** Lectura de una entrada y actualización de progreso con historial y credenciales reales de prueba.
2. **API de colección y cuenta.** El [portado de entradas](../tasks/REFACTOR-rust-coleccion.md) cubre CRUD, portadas, historial y reinicio. Quedan autenticación, dispositivos, perfil, importación y estadísticas. Probar compatibilidad de datos existentes antes de transferir la responsabilidad de las migraciones a Rust.
3. **API de integraciones.** Búsqueda externa, recomendaciones, descubrimiento y chat. Conservar esquemas y semántica de streaming. Revalidar los prompts cuando se porten mediante la skill `prompt-engineering`.
4. **Web en Rust/Wasm.** Probar una pantalla de la colección con API real, después migrar rutas y flujos. Verificar accesibilidad, carga inicial y navegación antes de adoptar el framework Rust de UI.
5. **Companion en Rust/Wasm.** Portar adaptadores y después popup, almacenamiento y mensajería. Conservar Manifest V3 y el puente que use las API del navegador. Verificar cada sitio y reinicios del service worker en navegadores soportados.
6. **Cierre.** Comparar paridad y rendimiento de los tres componentes, validar empaquetado y ensayar la transición y la reversión en un entorno aislado.
