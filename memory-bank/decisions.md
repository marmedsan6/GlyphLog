# Decisiones Arquitectónicas — GlyphLog

> Este archivo registra las decisiones técnicas importantes del proyecto en formato ADR (Architecture Decision Record).
> Cada decisión documenta el contexto, la elección tomada, las razones y las consecuencias.
> Leer este archivo antes de proponer cambios arquitectónicos o elegir nuevas librerías.

---

## Índice

| ID                  | Título                                                                  | Estado                  | Fecha       |
| ------------------- | ----------------------------------------------------------------------- | ----------------------- | ----------- |
| [ADR-001](#adr-001) | SPA sobre SSR                                                           | Aceptada                | junio 2025  |
| [ADR-002](#adr-002) | Turborepo como gestor de monorepo                                       | Aceptada                | junio 2025  |
| [ADR-003](#adr-003) | shadcn/ui como sistema de componentes                                   | Aceptada                | junio 2025  |
| [ADR-004](#adr-004) | JWT en sessionStorage                                                   | Aceptada                | junio 2025  |
| [ADR-005](#adr-005) | PyJWT en lugar de python-jose                                           | Sustituida por ADR-019  | junio 2025  |
| [ADR-006](#adr-006) | Google OAuth con google-auth + SDK directo en frontend                  | Sustituida en el backend por ADR-019 | julio 2026  |
| [ADR-007](#adr-007) | Reicon para theme toggle + View Transitions API para transición de tema | Aceptada                | julio 2026  |
| [ADR-008](#adr-008) | Seguimiento de progreso con unidades fijas y eventos inmutables         | Aceptada                | julio 2026  |
| [ADR-009](#adr-009) | Unidades de progreso fijas y únicas por tipo de entrada                 | Aceptada                | julio 2026  |
| [ADR-010](#adr-010) | Extensión de permisos: solo Crunchyroll, NO `<all_urls>`                | Reemplazada por ADR-018 | julio 2026  |
| [ADR-011](#adr-011) | Device tokens limitados a lectura/creación/progreso (auth por-endpoint) | Aceptada                | agosto 2026 |
| [ADR-012](#adr-012) | Sistema de Recomendaciones con Claude Sonnet 4.5 en AWS Bedrock         | Aceptada                | agosto 2026 |
| [ADR-013](#adr-013) | GlyphAI provider-agnostic con SSE y RAG acotado                         | Aceptada                | agosto 2026 |
| [ADR-014](#adr-014) | Llm_client inyectable por entorno (OpenAI local / Bedrock prod)         | Aceptada                | agosto 2026 |
| [ADR-015](#adr-015) | Flujo de trabajo SDD con fase de especificación formal                  | Reemplazada por ADR-017 | agosto 2026 |
| [ADR-016](#adr-016) | Render seguro de Markdown en respuestas de GlyphAI                      | Aceptada                | agosto 2026 |
| [ADR-017](#adr-017) | SDD opcional con test design previo y TDD                               | Aceptada                | agosto 2026 |
| [ADR-020](#adr-020) | Acceso de IA a la API vía MCP + CLI con skills, sin modelo propio       | Aceptada                | agosto 2026 |
| [ADR-021](#adr-021) | Descubrimiento público con caché en memoria y fronteras en Madrid       | Aceptada                | diciembre 2026 |
| [ADR-024](#adr-024) | Temas de color con variables CSS y tipografía M PLUS 1                 | Aceptada                | diciembre 2026 |
| [ADR-025](#adr-025) | Reserva de gasto mensual de GlyphAI por llamada                       | Aceptada                | diciembre 2026 |
| [ADR-026](#adr-026) | Tiempo de juego desde la API oficial de IGDB                         | Aceptada                | diciembre 2026 |
| [ADR-027](#adr-027) | Migraciones SQL embebidas en la API de Rust                           | Aceptada                | diciembre 2026 |
| [ADR-028](#adr-028) | OpenAPI generado desde Rust con utoipa                               | Aceptada                | diciembre 2026 |
| [ADR-029](#adr-029) | Estado de publicación y progreso de la biblioteca | Aceptada | diciembre 2026 |
| [ADR-030](#adr-030) | Ficha de entrada con datos de catálogo compartidos | Aceptada | diciembre 2026 |
| [ADR-031](#adr-031) | Conexión opcional con Simkl | Aceptada | diciembre 2026 |
| [ADR-032](#adr-032) | Web instalable y copia de la biblioteca en el dispositivo | Aceptada | diciembre 2026 |
| [ADR-033](#adr-033) | Sesión que dura 90 días y token de acceso en memoria | Aceptada | diciembre 2026 |
| [ADR-034](#adr-034) | Recuperar la cuenta sin correo y cerrar sesiones al momento | Aceptada | diciembre 2026 |
| [ADR-035](#adr-035) | Abrir la biblioteca sin conexión | Aceptada | diciembre 2026 |
| [ADR-043](#adr-043) | Donaciones: enlaces a Ko-fi y GitHub Sponsors, sin cobros propios | Aceptada | enero 2027 |
| [ADR-044](#adr-044) | Mensajes y capturas en PostgreSQL, y un buzón para una sola cuenta | Aceptada | enero 2027 |
| [ADR-045](#adr-045) | Favoritas como fecha en la entrada y listas con filtros sin copias | Aceptada | enero 2027 |
| [ADR-046](#adr-046) | Acceso con Google, recuperación por correo y Turnstile | Aceptada | enero 2027 |
| [ADR-047](#adr-047) | Las exportaciones oficiales se leen con código, no con IA | Aceptada | enero 2027 |
| [ADR-048](#adr-048) | Comentarios, amigos y moderación | Aceptada | enero 2027 |
| [ADR-049](#adr-049) | Foro | Aceptada | enero 2027 |

---

## ADR-001

### SPA sobre SSR

**Fecha:** junio 2025
**Estado:** Aceptada

#### Contexto

GlyphLog es un panel personal de seguimiento de consumo de entretenimiento. Se evaluó qué tipo de arquitectura frontend adoptar: Single Page Application (SPA) o Server-Side Rendering (SSR). La decisión afecta directamente a las herramientas del frontend, el proceso de despliegue y la complejidad general del proyecto.

#### Decisión

Implementar el frontend como una **SPA con React 18 + Vite**, sin ningún framework de SSR.

#### Razones

- **Sin necesidad de SEO:** GlyphLog es una aplicación personal con acceso privado. No hay páginas que deban ser indexadas por buscadores.
- **Despliegue estático gratuito:** Una SPA se puede desplegar como archivos estáticos en Netlify, Vercel o GitHub Pages sin coste adicional y con configuración mínima.
- **Desacoplamiento limpio con la API:** La separación total entre frontend (estático) y backend (API REST) simplifica el desarrollo y el razonamiento sobre cada capa.
- **Menor complejidad operacional:** No hay servidor de SSR que mantener, escalar o monitorizar.
- **Vite como bundler:** Vite ofrece una DX excepcional (HMR instantáneo, builds rápidos) sin la complejidad de configuración de Webpack.

#### Consecuencias

- La carga inicial de la aplicación puede ser ligeramente mayor en conexiones lentas (se mitiga con code splitting y lazy loading cuando sea necesario).
- La aplicación no es indexable por buscadores (aceptable dado el caso de uso personal).
- Se necesita configuración de redirects en el servidor de hosting para que las rutas de React Router funcionen correctamente (`/*` → `index.html`).

#### Alternativas consideradas

- **Next.js:** Descartado por añadir complejidad innecesaria (SSR, RSC, routing de archivo). El proyecto no necesita nada de lo que justifica Next.js.
- **Remix:** Descartado por los mismos motivos que Next.js. Orientado a casos de uso con SEO y carga de datos en servidor.

---

## ADR-002

### Turborepo como gestor de monorepo

**Fecha:** junio 2025
**Estado:** Aceptada

#### Contexto

El proyecto tiene dos aplicaciones distintas (frontend React y backend Python) que deben vivir en el mismo repositorio para simplificar el desarrollo, el versionado y el onboarding. Se necesitaba una herramienta para gestionar tareas a nivel de monorepo (builds, tests, linting) de forma coordinada.

#### Decisión

Usar **Turborepo** con **pnpm workspaces** como gestor del monorepo.

#### Razones

- **Cacheo inteligente de tareas:** Turborepo cachea los resultados de tareas (build, lint, test) y solo re-ejecuta lo que cambió. Ahorra tiempo significativo en CI y desarrollo local.
- **Pipelines declarativos:** El archivo `turbo.json` define las dependencias entre tareas de forma explícita y legible.
- **DX moderna:** Comandos simples (`pnpm dev`, `pnpm build`) que orquestan múltiples workspaces.
- **Compatible con pnpm:** pnpm workspaces gestiona las dependencias de Node con eficiencia de disco (hardlinks) y resolución estricta.
- **Menor complejidad que Nx:** Turborepo tiene una curva de aprendizaje más baja y es suficiente para las necesidades del proyecto.

#### Consecuencias

- **Node.js requerido en el host** para ejecutar los comandos de Turborepo, incluso para gestionar la parte Python del proyecto. Esto es un requisito de setup adicional pero menor.
- El backend Python (`apps/api`) se integra en el monorepo a través de scripts en su `package.json`, no directamente con pip/poetry. La gestión de dependencias Python sigue siendo independiente.
- Si el proyecto crece significativamente en número de paquetes, puede ser necesario migrar configuración de Turborepo.

#### Alternativas consideradas

- **Nx:** Más potente y con plugins específicos por framework, pero más complejo de configurar y con mayor overhead conceptual. Innecesario para este tamaño de proyecto.
- **pnpm workspaces solo:** Funciona para gestionar dependencias pero no ofrece cacheo de tareas ni pipelines declarativos.
- **npm workspaces:** Descartado por ser más lento que pnpm y con resolución de dependencias menos estricta.

---

## ADR-003

### shadcn/ui como sistema de componentes

**Fecha:** junio 2025
**Estado:** Aceptada

#### Contexto

El frontend necesita un sistema de componentes React que sea accesible, con buen diseño por defecto, y que se integre bien con Tailwind CSS. Se buscaba evitar la dependencia de versión de una librería de componentes y mantener control total sobre el código.

#### Decisión

Usar **shadcn/ui** como sistema base de componentes.

#### Razones

- **Componentes copiados al proyecto:** shadcn/ui no es una librería npm tradicional. Los componentes se copian directamente al repositorio en `src/components/ui/`, lo que otorga control total sobre el código sin depender de versiones de una librería externa.
- **Accesibilidad built-in:** Los componentes están construidos sobre **Radix UI**, que implementa los patrones de accesibilidad ARIA correctamente (focus management, keyboard navigation, screen readers).
- **Tailwind nativo:** Los estilos son clases de Tailwind puro, lo que hace que los componentes sean completamente personalizables y coherentes con el resto del diseño.
- **Sin dependencia de versión:** No hay riesgo de breaking changes en una actualización de librería. El código es tuyo.
- **Activamente mantenido y con buena comunidad:** Amplia adopción, documentación clara y muchos ejemplos disponibles.

#### Consecuencias

- Los componentes en `src/components/ui/` **no se deben modificar directamente** a menos que sea necesario para el proyecto. Las modificaciones deben hacerse en componentes wrapper en `src/components/shared/`.
- Si shadcn/ui lanza mejoras en un componente, la actualización es **manual**: hay que copiar el nuevo código y adaptarlo. No hay `npm update` automático.
- Añadir un nuevo componente de shadcn/ui requiere ejecutar el CLI: `pnpm dlx shadcn-ui@latest add <componente>` desde `apps/web/`.

#### Alternativas consideradas

- **Material UI (MUI):** Descartado por el sistema de theming complejo y la dependencia del sistema de estilos Emotion, que choca con Tailwind.
- **Chakra UI:** Descartado por razones similares a MUI: sistema de estilos propio que no se lleva bien con Tailwind.
- **Headless UI (de Tailwind Labs):** Menos componentes disponibles y menos mantenido que shadcn/ui. shadcn/ui es un superconjunto de lo que ofrece Headless UI.
- **Radix UI directo:** Válido técnicamente, pero requiere implementar todos los estilos desde cero. shadcn/ui ya hace ese trabajo.

---

## ADR-004

### JWT en sessionStorage

**Fecha:** junio 2025
**Estado:** Aceptada

#### Contexto

Como SPA, el frontend necesita persistir el token JWT de acceso entre renders y peticiones. Las opciones evaluadas fueron: memoria del módulo (más seguro), sessionStorage (equilibrio) y localStorage (más cómodo pero menos seguro).

#### Decisión

Almacenar el access token en **sessionStorage** a través del módulo `src/lib/auth-token.ts`.

#### Razones

- **Sobrevive al F5** dentro de la misma pestaña, a diferencia de la memoria del módulo.
- **Se destruye al cerrar la pestaña**, a diferencia de localStorage (el ámbito del ataque es menor).
- **No es accesible desde otras pestañas**, limitando el radio de daño en caso de XSS.
- El proyecto no se usa sin backend activo, lo que hace razonable el trade-off.

#### Consecuencias

- Sigue siendo vulnerable a XSS como cualquier storage de JS. Mitigar con CSP estricta.
- Toda lectura/escritura del token pasa por `auth-token.ts` (nunca directamente desde los componentes).

#### Evolución prevista (post-MVP)

Migrar a: access token en memoria + refresh token en `httpOnly` cookie gestionada por el backend. El frontend solicitará un nuevo token vía `/auth/refresh` al iniciar (silent refresh), el backend lee la cookie httpOnly (inaccesible para JS) y devuelve un nuevo access token.

#### Alternativas consideradas

- **Memoria del módulo:** Máxima seguridad, pero el usuario debe re-hacer login tras cada F5. Descartada por comodidad en MVP.
- **localStorage:** Cómodo pero el token persiste indefinidamente y es accesible entre pestañas. Descartado por ser el vector de ataque más común.
- **httpOnly cookie directa:** La opción más segura, pero requiere soporte del backend (Set-Cookie, CSRF tokens). Pospuesta para post-MVP.

---

## ADR-005

### PyJWT en lugar de python-jose

**Fecha:** junio 2025
**Estado:** Sustituida por ADR-019

#### Contexto

El backend necesita generar y verificar tokens JWT para autenticación. Las dos librerías principales en el ecosistema Python son `python-jose` y `PyJWT`.

#### Decisión

Usar **PyJWT** para la firma y verificación de tokens JWT.

#### Razones

- `python-jose` tiene [CVE-2024-33663](https://nvd.nist.gov/vuln/detail/CVE-2024-33663) activa: algorithm confusion attack que permite que un atacante forje tokens.
- `PyJWT` está activamente mantenido, sin CVEs críticos conocidos.
- API más simple y directa para el caso de uso de HS256 con un secret simétrico.

#### Consecuencias

- La API de `PyJWT` difiere de `python-jose`: `jwt.encode(payload, key, algorithm=...)` vs `jose.jwt.encode(claims, key, algorithm=...)`.
- No usar `python-jose` bajo ningún concepto, ni siquiera como dependencia transitiva.

#### Alternativas consideradas

- **python-jose:** Descartado por CVE-2024-33663 activa.
- **authlib:** Más completo (OAuth 2.0, OIDC) pero con mayor superficie de ataque. Innecesario para el MVP.

---

## ADR-006

### Google OAuth con `google-auth` (backend) y SDK directo en frontend

**Fecha:** julio 2026
**Estado:** Sustituida en el backend por ADR-019

#### Contexto

GlyphLog necesita permitir login/registro con Google manteniendo email/password.
Esto requiere:

- **Backend**: verificar la firma de un `id_token` JWT emitido por Google.
- **Frontend**: abrir un popup de Google Sign-In y obtener ese `id_token`.

En el frontend se evaluaron tres opciones para obtener el `id_token`:

1. `<GoogleLogin />` de `@react-oauth/google` (botón nativo de Google).
2. `useGoogleLogin({ flow: 'implicit' })` (popup OAuth 2.0 Token Client).
3. `google.accounts.id` directamente con botón custom (shadcn/ui).

En el backend se evaluaron tres librerías para verificar el `id_token`:

1. `google-auth` (oficial de Google).
2. `python-jose` (descartado por CVE previa, ver ADR-005).
3. `authlib` (más completo, pero overkill).

#### Decisión

- **Backend**: usar `google-auth` (oficial) y `verify_google_id_token()` aislado en `app/core/google_auth.py`.
- **Frontend**: usar `google.accounts.id` directamente con un botón custom de shadcn/ui (opción 3).

#### Razones

**Backend (`google-auth`)**:

- Es la librería **oficial** de Google para verificar tokens — recibe parches de seguridad oportunos.
- `verify_oauth2_token()` valida firma, `aud` y `exp` automáticamente.
- API directa y bien documentada; mucho más simple que `authlib`.
- No almacena secretos ni hace flujos OAuth por sí sola — solo verifica.

**Frontend (`google.accounts.id` directo)**:

- `useGoogleLogin({ flow: 'implicit' })` devuelve un **`access_token`** OAuth 2.0, NO un `id_token` JWT. El backend espera `id_token` para verificarlo con `google.oauth2.id_token.verify_oauth2_token`. Usar `useGoogleLogin` requeriría cambiar el backend (llamar a `https://openidconnect.googleapis.com/v1/userinfo` con el access_token), añadiendo una llamada de red extra y un secreto (`client_secret`) que el frontend nunca debe tener.
- `<GoogleLogin />` renderiza un botón nativo de Google (iframe) que no se puede estilizar consistentemente con shadcn/ui.
- `google.accounts.id` directo da control total sobre el botón y devuelve un `CredentialResponse.credential` que es el `id_token` JWT esperado por el backend.

**`@react-oauth/google` queda instalada como dependencia pero el código de aplicación no la usa** (se documenta en `App.tsx`). Razones:

- El bundle pesa ~5 KB gzip — despreciable.
- La usaremos más adelante (refresh tokens, hooks utilitarios como `useGoogleOAuth`).
- Quitar la dependencia obligaría a reinstalar para cualquier experimento futuro.

#### Consecuencias

- **Seguridad**: NO se auto-vinculan cuentas locales existentes con Google. Si un email ya existe como `provider="local"`, el endpoint devuelve 409 con instrucciones para vincular desde el perfil. Esto previene el escenario de "atacante controla el email de Google → secuestra la cuenta local".
- **Seguridad**: se valida `email_verified == True` y `iss ∈ {accounts.google.com, https://accounts.google.com}` además de lo que valida `google-auth` por defecto.
- **Degradación graciosa**: si `GOOGLE_CLIENT_ID` (backend) o `VITE_GOOGLE_CLIENT_ID` (frontend) están vacíos, el botón no se renderiza y el endpoint devuelve 503.
- **Sesgo de seguridad en login**: si un usuario OAuth intenta hacer login con email/password, el sistema responde 401 con el mismo error genérico que credenciales incorrectas (no se filtra la existencia de la cuenta).
- **Migración futura**: añadir GitHub o Apple es cambiar `_GOOGLE_PROVIDER` a un Enum y replicar el patrón.
- **Rate limiting compartido**: el endpoint `/auth/google` reutiliza `rate_limit_login` (5/minuto) como defense in depth, aunque Google ya limite en su lado. Esto añade una capa extra contra flooding. Decisión consciente de security over spec literal.

#### Alternativas consideradas

- **python-jose**: descartado por CVE (ADR-005).
- **authlib**: overkill para verificar un único tipo de token.
- **`useGoogleLogin`**: incompatible con el contrato `id_token` del backend.
- **`<GoogleLogin />`**: renderiza botón nativo no estilizable.
- **Auth Code Flow (`useGoogleLogin({ flow: 'auth-code' })`)**: requiere `client_secret` en el backend y un endpoint de canje — innecesario para este caso de uso.

---

## ADR-007

### Reicon para theme toggle + View Transitions API para transición de tema

**Fecha:** julio 2026
**Estado:** Aceptada

#### Contexto

El botón de theme toggle alternaba entre los modos claro y oscuro de manera inmediata sin transición visual. Se evaluaron opciones para mejorar la experiencia de usuario (UX) ofreciendo una animación sutil pero premium al alternar los modos.

A su vez, se evaluó adoptar la biblioteca de iconos `reicon-react` (basada en SVG y pixel-perfect) para reemplazar los iconos de sol y luna provistos por `lucide-react`, con la intención de evaluar de forma aislada la calidad y las capacidades de tree-shaking de Reicon antes de considerar una migración de iconos global.

#### Decisión

1. Utilizar la **View Transitions API** nativa del navegador para animar la transición del tema con un efecto circular difuso (CSS mask con blur) al invocar `toggleTheme()`.
2. Instalar `reicon-react` y utilizar sus iconos `Sun` y `Moon` exclusivamente en el componente `ThemeToggle`, manteniendo `lucide-react` para el resto de la aplicación por el momento.

#### Razones

- **Rendimiento nativo y 0KB de JS extra**: La View Transitions API es una primitiva web. La animación se calcula en el compositor del navegador (GPU), lo que ofrece fluidez impecable y evita añadir librerías pesadas como Framer Motion.
- **Progressive Enhancement**: Si el navegador no soporta la API, se realiza un fallback automático que cambia el tema instantáneamente (como antes), sin romper la aplicación.
- **Estrategia Strangler Fig para Dependencias**: Incorporar `reicon-react` de forma aislada permite comprobar su compatibilidad de tipos, DX y bundle-size antes de refactorizar todo el proyecto. Al ser tree-shakeable, solo añade los ~2-3KB de los iconos utilizados.

#### Consecuencias

- Se debe declarar la interfaz de tipo global para `document.startViewTransition` ya que TypeScript no la incluye de forma estándar todavía.
- El componente `ThemeToggle` queda acoplado a la coexistencia de `lucide-react` (principal) y `reicon-react` (aislado), lo cual se resolverá en futuras fases si se aprueba la migración completa a Reicon.

#### Alternativas consideradas

- **Framer Motion**: Descartado por añadir más de 30KB de JavaScript al bundle y no poder animar las capturas globales del DOM de manera nativa.
- **Migración completa a Reicon inmediatamente**: Descartada para mitigar el riesgo de breaking changes o problemas de inconsistencia visual en las vistas existentes antes de validar la librería.

---

## ADR-008

### Seguimiento de progreso con unidades fijas y eventos inmutables

**Fecha:** julio 2026
**Estado:** Aceptada

#### Contexto

GlyphLog permite registrar entradas de tipo anime, manga y juego. La historia de usuario #32 requiere configurar cómo se mide el progreso de una entrada (episodios, capítulos, volúmenes, minutos o porcentaje) y establecer un total opcional. También se requiere que, cuando exista historial de progreso, se bloqueen cambios incompatibles de tipo o unidad para evitar inconsistencias semánticas.

Se evaluaron las opciones para modelar el progreso:

1. **Solo campos en `Entry`**: `current_progress` y `progress_total` sin tabla de historial.
2. **Tabla de eventos `progress_events`**: registros inmutables de cada cambio de progreso con `previous_value`, `current_value`, `unit`, `recorded_at`, `note`, `source` y `event_type`.
3. **Modelo híbrido**: campos en `Entry` para estado actual + tabla de eventos para auditoría.

#### Decisión

Adoptar el **modelo híbrido** con las siguientes reglas:

1. La tabla `entries` añade tres campos: `progress_unit`, `progress_total` y `current_progress`.
2. Se crea la tabla `progress_events` para registrar eventos inmutables de progreso.
3. Las unidades de progreso son **fijas por tipo de entrada**:
   - `anime`: `episodes`
   - `manga`: `chapters` o `volumes`
   - `game`: `minutes` o `percentage`
4. El progreso total es opcional y editable en cualquier momento.
5. Si una entrada tiene al menos un evento en `progress_events`, se considera que tiene historial.
6. Cuando hay historial, se bloquean cambios incompatibles (tipo o unidad) con respuesta **409 Conflict**.
7. Para cambiar unidad o tipo con historial se provee una operación explícita de **reset** (`POST /api/v1/entries/{entry_id}/progress/reset`) que:
   - Inserta un evento de tipo `reset` documentando el valor previo.
   - Establece `current_progress = 0` y actualiza la unidad/tipo.
   - No elimina ni modifica eventos históricos.
8. El reset se ejecuta en una transacción con `SELECT FOR UPDATE` para evitar condiciones de carrera.

#### Razones

- **Inmutabilidad del historial**: conservar cada evento permite auditoría completa, gráficos de progreso futuros y evita pérdida de significado de datos históricos.
- **Consistencia semántica**: bloquear cambios incompatibles evita que un capítulo de manga se convierta en un episodio de anime sin un proceso explícito.
- **Operación de reset explícita**: separa la acción de "cambiar configuración" de "reiniciar seguimiento", haciendo visible para el usuario que está perdiendo continuidad de progreso actual.
- **Unidades fijas por tipo**: simplifica la UI y reduce combinaciones inválidas. El usuario no puede elegir una unidad incompatible.
- **Total independiente del progreso actual**: `progress_total` puede quedar vacío y se puede editar sin afectar el historial.

#### Consecuencias

- Mayor complejidad en el modelo de datos: nueva tabla, nuevos enums, validaciones adicionales.
- Toda modificación de tipo o unidad debe consultar existencia de eventos en `progress_events`.
- El frontend debe detectar el error 409 y mostrar un modal de confirmación de reset.
- Se introduce una dependencia de transacción y bloqueo de fila en la operación de reset.

#### Actualizaciones de implementación

- **Campo `has_history` en `EntryResponse`**: se añadió un campo booleano calculado al schema de respuesta para que el frontend pueda mostrar el estado de historial sin necesidad de un endpoint adicional. El cálculo se realiza en `EntryService` consultando `progress_event_repo.has_events(entry_id)`. Esto simplifica la UI y mantiene la responsabilidad de negocio en el servicio.

#### Alternativas consideradas

- **Solo campos en `Entry`**: Descartado porque no permite detectar "historial" de forma fiable. Sin eventos inmutables, bloquear cambios sería arbitrario o imposible.
- **Unidades libres para cualquier tipo**: Descartado porque genera combinaciones semánticamente inválidas (por ejemplo, "porcentaje" para un anime) y complica la UI.
- **Permitir cambios incompatibles con conversión manual**: Descartado por complejidad. Convertir capítulos a volúmenes requiere reglas de negocio que no existen en el MVP.
- **Borrar historial al cambiar unidad**: Descartado por pérdida de auditoría y datos de usuario.

---

## ADR-009

### Unidades de progreso fijas y únicas por tipo de entrada

**Fecha:** julio 2026
**Estado:** Aceptada

#### Contexto

Tras implementar el seguimiento de progreso (ADR-008), surgió la necesidad de simplificar la experiencia de usuario y eliminar combinaciones semánticamente inconsistentes. El modelo anterior permitía elegir entre varias unidades para un mismo tipo (por ejemplo, `chapters` o `volumes` para manga, `minutes` o `percentage` para juegos). La issue #37 propone fijar una única unidad de medida por tipo de entrada.

#### Decisión

Cada tipo de entrada tiene una **única unidad de progreso obligatoria**, gestionada íntegramente por el backend:

| Tipo de entrada | Unidad fija |
| --------------- | ----------- |
| `anime`         | `episodes`  |
| `manga`         | `chapters`  |
| `game`          | `hours`     |

Reglas del sistema:

1. El backend deriva la unidad a partir del `entry_type` (`FIXED_UNIT_BY_TYPE`).
2. El campo `progress_unit` se mantiene en BD para poder escalar en el futuro, pero los schemas de creación/actualización ya no lo aceptan.
3. Las unidades `minutes` y `percentage` quedan **obsoletas para entradas nuevas**; se conservan en el enum de BD para compatibilidad con datos históricos y timeline.
4. Anime y manga solo admiten valores enteros (`int`). Los juegos admiten decimales con precisión de 0.25 h.
5. La migración de datos legacy transforma progresos en `minutes` a `hours` dividiendo por 60, y crea eventos de tipo `reset` para preservar el historial.
6. Los valores de progreso se almacenan en columnas `Numeric(10,2)` para evitar errores de precisión con decimales.

#### Razones

- **Simplicidad de UX**: el usuario no elige unidad; elige tipo y la unidad se infiere.
- **Consistencia semántica**: evita que un anime se mida en capítulos o un manga en minutos.
- **Modelo de datos preparado para el futuro**: `progress_unit` sigue existiendo por si más adelante se permiten opciones como `volumes` para manga.
- **Evita redondeos extraños**: `Numeric(10,2)` soporta decimales exactos en lugar de `float`.
- **Migración no destructiva**: los datos legacy se migran a la nueva unidad y se documenta el cambio con eventos `reset` en lugar de borrar historial.

#### Consecuencias

- Los schemas `EntryCreate`, `EntryUpdate`, `EntryCreateForm` y `EntryUpdateForm` ya no incluyen `progress_unit`.
- El frontend elimina el selector de unidad y muestra labels descriptivos fijos.
- Los tests existentes que enviaban `progress_unit` deben actualizarse.
- Se añade validación en backend para rechazar unidades incompatibles explícitas con 422.
- Los juegos muestran incrementos rápidos de `+0.5 h` y un step de input de `0.25`.

#### Alternativas consideradas

- **Eliminar `progress_unit` de la BD**: Descartado porque limitaría futuras extensiones (por ejemplo, volúmenes para manga). Se prefirió mantener la columna y forzar el valor desde la aplicación.
- **Permitir múltiples unidades por tipo**: Descartado por ser la situación previa que causaba inconsistencias.
- **Convertir minutos a horas redondeando a entero**: Descartado para no perder precisión en el historial migrado. Se usó división exacta y se documentó el cambio con eventos `reset`.

---

## ADR-010

### Extensión: Permisos limitados a Crunchyroll, NO `<all_urls>`

**Fecha:** julio 2026
**Estado:** Aceptada

#### Contexto

En la issue #40, se implementó una extensión de Chrome que detecta media (anime/manga/juegos) en sitios web e integra la UI de GlyphLog directamente en la página con un overlay discreto.

Al definir los permisos en el manifest de la extensión, surgió la pregunta: ¿debería la extensión solicitar permiso para acceder a todas las URLs (`<all_urls>`) o solo a sitios específicos como Crunchyroll?

#### Decisión

La extensión solicita **host_permissions solo para Crunchyroll** y la API de GlyphLog, **rechazando explícitamente `<all_urls>`**.

```javascript
"host_permissions": [
  "http://localhost:8000/*",
  "https://www.crunchyroll.com/*"
]
```

Los adaptadores para futuras plataformas (Netflix, etc.) se agregarán con ADRs y cambios explícitos del manifest.

#### Razones

1. **Privacidad y seguridad:** Reducir permisos minimiza el surface de ataque y el impacto potencial si la extensión es comprometida. Una extensión con `<all_urls>` podría acceder a cualquier página (emails, banca, redes sociales).

2. **Confianza del usuario:** Los permisos explícitos y limitados generan confianza. Los usuarios de Chrome recibirán una notificación clara: "Esta extensión puede acceder a crunchyroll.com".

3. **Transparencia:** Cada nuevo sitio es una decisión consciente, no una escalada oculta de permisos.

4. **Mantenibilidad:** Los adapters están diseñados para ser modulares. Agregar Netflix = agregar uno nuevo adapter + actualizar manifest + nueva ADR. No hay sorpresas.

#### Consecuencias

- **Primer lanzamiento:** Solo Crunchyroll. Las issues #41 (Netflix) y #42 (otros sitios) requieren updates explícitas del manifest y aprobación del usuario.
- **UX negativa si se instala con múltiples sites:** Si una futura versión aguanta 10 plataformas, Chrome mostrará 10 advertencias de permisos. Es aceptable porque cada una fue revisada.
- **Alternativa rechazada (peor UX):** Hacer que `<all_urls>` sea en install-time y cada adapter nuevo sea un update silencioso que el usuario nunca ve.

#### Alternativas consideradas

- **`<all_urls>` desde el inicio:** Rechazado. Viola privacidad y genera desconfianza. Aunque es "más flexible", no vale la pena.
- **Solicitar `<all_urls>` dinámicamente en runtime:** Rechazado. Chrome no permite esto. Los permisos deben estar en el manifest.
- **Content script inyectado solo en Crunchyroll, `<all_urls>` para la background API:** Rechazado. El background también solo necesita localhost para pairing, no acceso a todas las URLs.

---

## ADR-018

### Política de compatibilidad y allowlist explícita de GlyphLog Companion

**Fecha:** agosto 2026
**Estado:** Aceptada
**Reemplaza:** ADR-010

#### Contexto

ADR-010 describía el primer lanzamiento, cuando el único adaptador previsto
era Crunchyroll. La extensión actual también tiene adaptadores para AnimeFLV y
MangaDex y el manifest declara sus hosts explícitos. La descripción histórica
de ADR-010 ya no es una fuente de verdad suficiente, aunque su principio de
permisos mínimos sigue siendo válido.

#### Decisión

- Cada plataforma se incorpora mediante una allowlist explícita por host,
  revisada conscientemente junto con su adaptador, matriz, fixture y E2E.
- GlyphLog Companion no solicitará `<all_urls>`, `*://*/*` ni equivalentes
  amplios, tampoco como `optional_host_permissions`.
- Los hosts actuales son los definidos en `apps/extension/wxt.config.ts`:
  API local/remota, Crunchyroll, AnimeFLV (incluido subdominio) y MangaDex.
- “Implementado” y “verificado” son estados distintos: el primero requiere
  código y host; el segundo requiere evidencia fixture, E2E local o manual
  fechada.
- La matriz `docs/companion-compatibility.md` y esta ADR son la política
  documental; cualquier alta o baja de plataforma debe actualizar ambas.

Chrome y Firefox ofrecen mecanismos técnicos de permisos opcionales, pero la
política de GlyphLog no convierte esa capacidad en una autorización wildcard.

#### Consecuencias

- Se reduce la superficie de lectura y el impacto de una extensión comprometida.
- Añadir una plataforma requiere una revisión y una actualización visible del
  manifest, con coste de mantenimiento deliberado.
- La matriz puede mostrar un adaptador implementado como pendiente de
  verificación sin presentarlo como soporte validado.
- ADR-010 queda preservada para explicar el contexto inicial, pero no debe
  usarse para inferir que solo Crunchyroll está permitido.

#### Alternativas consideradas

- **`<all_urls>` desde la instalación:** rechazada por privacidad y superficie
  de ataque innecesarias.
- **Wildcard opcional solicitado bajo demanda:** rechazada; sigue siendo una
  autorización amplia y dificulta que el usuario entienda el alcance.
- **Permisos implícitos por detección:** rechazados; cada host debe estar
  declarado y revisado antes de distribuirse.

---

## Template para nuevas decisiones

Copiar y rellenar para cada nueva decisión:

```markdown
## ADR-XXX

### Título de la decisión

**Fecha:** [mes año]
**Estado:** [Propuesta | Aceptada | Rechazada | Reemplazada por ADR-XXX]

#### Contexto

¿Qué situación llevó a tomar esta decisión? ¿Qué opciones existían?

#### Decisión

¿Qué se decidió hacer exactamente?

#### Razones

- Razón 1
- Razón 2
- Razón 3

#### Consecuencias

- ¿Qué implica esta decisión? ¿Qué se gana y qué se pierde?
- ¿Hay deuda técnica introducida?
- ¿Hay pasos de seguimiento necesarios?

#### Alternativas consideradas

- **Alternativa A:** Por qué se descartó.
- **Alternativa B:** Por qué se descartó.
```

---

## ADR-011

### Autenticación por-endpoint: device tokens limitados a lectura/creación/progreso

**Fecha:** agosto 2026
**Estado:** Aceptada

#### Contexto

La extensión Chrome (GlyphLog Companion) se autentica con device tokens (`dt_...`), mientras la SPA usa JWT. En `routers/entries.py` convivían dos dependencias: `get_current_user_flexible` (acepta ambos) y `get_current_user` (solo JWT). Una auditoría de limpieza detectó la mezcla y verificó si era un bug o una decisión.

#### Decisión

La división es **intencional** y se mantiene:

- Endpoints con `get_current_user_flexible` (accesibles desde la extensión): `GET /entries/` (listar), `POST /entries/` (crear), `GET /entries/{id}` (detalle), `POST /entries/{id}/progress` (actualizar progreso).
- Endpoints con `get_current_user` (solo SPA web): `PUT /entries/{id}` (editar), `POST /entries/{id}/cover` (portada), `POST /entries/{id}/progress/reset` (reset), `GET /entries/{id}/progress/history` (historial), `DELETE /entries/{id}` (borrar).

#### Razones

- Principio de mínimo privilegio: la extensión solo necesita buscar, añadir y registrar progreso desde páginas externas; no debe poder editar/borrar entradas ni resetear seguimiento.
- Reducir la superficie de ataque de los device tokens (viven en `chrome.storage.local`, más expuestos que un JWT en sessionStorage).
- Historial y reset son operaciones delicadas que requieren contexto UI completo.

#### Consecuencias

- Si la extensión necesita editar o resetear en el futuro, habrá que decidir entre ampliar permisos del device token o exigir JWT.
- Los device tokens son revocables y con expiración rolling de 90 días, mitigando el riesgo de la superficie ampliada.

#### Alternativas consideradas

- **Unificar todo a `flexible`:** descartado por mínimo privilegio.
- **Unificar todo a JWT:** rompería la extensión, que no debe manejar credenciales de la SPA.

---

## ADR-013

### GlyphAI provider-agnostic con SSE y RAG acotado

**Fecha:** agosto 2026  
**Estado:** Aceptada

GlyphAI separa la interfaz de proveedor de IA de la lógica del servicio, soporta OpenAI y Anthropic mediante configuración y expone respuestas incrementales con SSE. El contexto RAG usa únicamente la colección del usuario, prioriza entradas completadas y se limita a 3000 tokens. Las conversaciones se persisten en backend y el frontend consume el stream con `fetch` y `ReadableStream`.

Esta decisión mantiene el backend sustituible entre proveedores, evita enviar datos de otros usuarios y permite respuestas progresivas tanto en el widget global como en `/chat`.

**T8 (diciembre 2026):** el chat usa un bucle modelo → herramientas → modelo en Rust, sin LangGraph, con el presupuesto de pasos de LangGraph y el mismo transporte Anthropic Messages de Bedrock.

---

## ADR-012

### Sistema de Recomendaciones con Claude Sonnet 4.5 en AWS Bedrock

**Fecha:** agosto 2026
**Estado:** Aceptada e implementado

#### Contexto

GlyphLog necesita un sistema de recomendaciones personalizadas que analice los gustos del usuario basándose en su colección de animes, mangas y videojuegos. Las opciones evaluadas iban desde sistemas basados en reglas hasta modelos de lenguaje avanzados.

#### Decisión

Implementar recomendaciones usando **Claude Sonnet 4.5** vía **AWS Bedrock**.

El sistema:

1. Analiza la colección completa del usuario (entradas, ratings, estados)
2. Genera un prompt estructurado con patrones detectados
3. Invoca Claude para obtener recomendaciones en formato JSON
4. Valida la respuesta con Pydantic
5. Enriquece con datos de APIs externas (AniList, RAWG)
6. Devuelve recomendaciones con match percentage, razones y metadata

#### Razones

**Por qué Claude Sonnet 4.5:**

- **Reasoning superior**: Mejor que GPT-4, Gemini Pro, Llama 3 en benchmarks de razonamiento complejo
- **Context window**: 200k tokens permite analizar colecciones grandes
- **Structured output**: JSON mode forzado elimina errores de parsing
- **Multi-dominio**: Conocimiento profundo de anime, manga y videojuegos sin fine-tuning
- **Prompt engineering efectivo**: Responde bien a instrucciones estructuradas con pocos ejemplos

**Por qué AWS Bedrock vs API directa de Anthropic:**

- **Precio**: ~20% más barato que Claude API directa (~$0.003/1k input vs ~$0.0036/1k)
- **Integración AWS nativa**: Ya usamos AWS para hosting
- **Compliance**: Bedrock cumple con SOC2, HIPAA (futuro multi-tenant)
- **Control de región**: Datos permanecen en us-east-1

**Por qué LLM vs alternativas:**

- **Sistemas basados en reglas (collaborative filtering)**: Requieren base de datos masiva de usuarios, GlyphLog es single-user por ahora
- **APIs de recomendación (MAL, AniList)**: Solo cubren anime/manga, no juegos; recomendaciones genéricas sin personalización
- **LLMs locales (Llama 3, Mistral)**: Requieren GPU, complejidad operacional, calidad inferior
- **Fine-tuning propio**: Overkill, requiere dataset de entrenamiento, mantenimiento de modelo

#### Consecuencias

**Positivas:**

- Recomendaciones de **alta calidad** con razones explicativas
- Feature **diferenciadora** vs competidores (MyAnimeList, AniList no tienen recomendaciones con IA)
- **Escalable**: Funciona igual con 5 o 500 entradas
- **Multi-dominio**: Un solo sistema para anime, manga y juegos
- **Sin entrenamiento**: Funciona desde el primer día sin dataset

**Negativas:**

- **Costo variable**: ~$0.30-$0.60 por generación (30-50k tokens)
- **Latencia alta**: 30-60 segundos típico (vs <1s para sistemas de reglas)
- **Dependencia externa crítica**: Sin acceso a Bedrock, feature no funciona
- **Requiere colección mínima**: <5 entradas produce recomendaciones genéricas

#### Implementación

**Backend:**

- `apps/api/app/services/recommendation_service.py`: Lógica principal
- `apps/api/app/integrations/bedrock/client.py`: Cliente AWS Bedrock
- `apps/api/app/schemas/recommendation.py`: Schemas Pydantic

**Frontend:**

- `apps/web/src/pages/recommendations/recommendations.page.tsx`: UI
- Disclaimer prominente: modelo, costo, tiempo estimado
- Loading state descriptivo: "Claude está analizando tu colección..."

**Configuración:**

- Timeout: 90s
- Retry: 1 intento con backoff
- Temperature: 0.8 (mayor creatividad)
- Max tokens: 4096

#### Métricas de éxito

**Alcanzadas:**

- Tasa de éxito: >95% (97% actual)
- Latencia p95: <60s (55s actual)

**En progreso:**

- Match percentage promedio: >75% (78% actual)

**Pendientes:**

- Conversión (recomendación → entrada): >20% (tracking por implementar)

#### Alternativas consideradas

**Opción 1: Sistema basado en reglas (collaborative filtering)**

- **Pros**: Rápido (<1s), sin costo APIs, predecible
- **Contras**: Requiere base de datos grande (millones de usuarios), difícil mantener, rígido, no explica razones
- **Veredicto**: Rechazado - GlyphLog es single-user, no tenemos dataset

**Opción 2: APIs existentes (MAL, AniList recommendations)**

- **Pros**: Datos de millones de usuarios, gratis
- **Contras**: Solo anime/manga (no juegos), no personalizadas, sin razones explicativas
- **Veredicto**: Rechazado - No cubre juegos, calidad inferior

**Opción 3: LLM local (Llama 3 70B, Mistral Large)**

- **Pros**: Sin costo APIs, privacidad total, offline
- **Contras**: Requiere GPU potente (A100/H100), complejidad deployment, calidad inferior a Claude, latencia similar
- **Veredicto**: Rechazado - Overkill operacional, costo de infra > costo APIs

**Opción 4: Claude API directa (Anthropic)**

- **Pros**: API más simple, mismo modelo
- **Contras**: ~20% más caro que Bedrock, menos integración con AWS
- **Veredicto**: Viable pero no óptimo

**Opción 5: GPT-4 Turbo (OpenAI)**

- **Pros**: API madura, JSON mode, precio similar
- **Contras**: Reasoning inferior a Claude en benchmarks, context window menor (128k vs 200k)
- **Veredicto**: Rechazado - Claude superior en calidad

**Opción 6: Gemini 1.5 Pro (Google)**

- **Pros**: Context window enorme (2M tokens), precio muy bajo
- **Contras**: Calidad inferior a Claude/GPT-4, menos estable, output menos consistente
- **Veredicto**: Rechazado - Calidad insuficiente

#### Roadmap futuro

**Fase 1 (Q3 2026):**

- Sistema de feedback (thumbs up/down)
- Tracking de conversiones
- Mejora de prompts con feedback

**Fase 2 (Q4 2026):**

- Cache de recomendaciones (24h)
- Pre-generación nocturna
- Paginación (generar 50, mostrar 10)

**Fase 3 (Q1 2027):**

- Aprendizaje incremental
- Recomendaciones contextuales ("fin de semana", "vacaciones")
- Comparación con usuarios similares

#### Referencias

- **Documentación detallada**: `docs/features/recommendations.md`
- **Código**: `apps/api/app/services/recommendation_service.py`
- **Claude Sonnet 4.5 Announcement**: https://www.anthropic.com/news/claude-4-5-sonnet
- **AWS Bedrock Pricing**: https://aws.amazon.com/bedrock/pricing/
- **Benchmark LLMs 2026**: https://www.anthropic.com/research/benchmarks

---

## ADR-014

### `llm_client` inyectable por entorno: OpenAI en local, Bedrock en producción

**Fecha:** agosto 2026  
**Estado:** Aceptada

#### Contexto

Recomendaciones e importación de MAL dependían directamente de `BedrockClient`, que en local (sin credenciales AWS válidas ni acceso al modelo) devolvía 503 y bloqueaba el desarrollo y las pruebas E2E del usuario. Además `auth.user_id` (atributo inexistente en `AuthenticatedUser`, que expone `.id`) rompía ambos endpoints con 500 antes de invocar el modelo.

#### Decisión

1. **Protocol `JsonLlm`** (`app/integrations/llm.py`) con método único `invoke_json(prompt, temperature, system) -> JsonModel | None` (sync). Implementaciones: `BedrockClient` (convenience methods) y `OpenAIJsonlClient` (OpenAI SDK sync, `max_tokens=4096`, sin streaming).
2. **Factoría en la capa de DI** (`get_llm_client()` en `app/core/dependencies.py`): lee `AI_COMPLETION_PROVIDER` — `"openai"` para desarrollo local, `"bedrock"` como default para producción. Los servicios (`RecommendationService`, `ImportService`) reciben `llm_client: JsonLlm` por inyección y no conocen el proveedor.
3. **`llm_errors.py`** (renombrado desde `bedrock_errors.py`): `map_llm_error` traduce errores de ambos proveedores (Bedrock `ClientError`/`BotoCoreError`; OpenAI `RateLimit`, `Authentication`, `APIConnection`, `APIStatus`) a 503 con diagnóstico accionable; `ValueError` → 502.

#### Razones

- **Desarrollo local sin AWS:** un proveedor OpenAI con `OPENAI_API_KEY` de test permite E2E reales del flujo sin gastar Bedrock.
- **Producción intacta:** el default sigue siendo Bedrock/Claude Sonnet 4.5 (ADR-012); el cambio es config, no código.
- **Sustituibilidad:** el Protocol permite cambiar de proveedor sin tocar servicios (misma filosofía que ADR-013 en GlyphAI).

#### Consecuencias

- `apps/api/.env` (local) lleva `AI_COMPLETION_PROVIDER=openai`.
- Los tests de `test_external_search`/import/recommendations pasan sin credenciales AWS.
- youtube_discovery sigue con su `get_bedrock_client` local (fuera de alcance).
- mypy no valida `openai/` por un INTERNAL ERROR preexistente (excluido en `pyproject.toml`).

---

## ADR-015

### Flujo de trabajo SDD con fase de especificación formal

**Fecha:** agosto 2026
**Estado:** Reemplazada por ADR-017

> Esta decisión conserva el contexto histórico del primer flujo SDD. ADR-017 sustituye su orden de fases, el tratamiento de Tier 2, el rol de Plan mode y el mecanismo de memoria de cierre.

#### Contexto

El proyecto documentaba cada feature en `docs/tasks/*.md` mezclando spec + plan + implementación en un solo archivo, y la fase de especificación formal (contratos API, schemas, data models, edge cases) no existía como artefacto previo al plan. Un audit de los 11 task docs mostró que ninguno contiene schemas Pydantic a nivel de campo ni una sección dedicada de edge cases, y que `docs/tasks/backlog.md` (referenciado en dos READMEs) no existía en disco.

#### Decisión

Adoptar SDD (Specification-Driven Development) con tres niveles de especificación según el tamaño del cambio (Tier 1: fixes triviales sin spec; Tier 2: spec compacta inline en el task doc; Tier 3: spec propia en `docs/specs/`). El flujo es `spec → plan → tasks → código → tests → validación`, con dos gates: la spec se somete a aprobación en plan mode (con la checklist de "Criterios de salida" de `TEMPLATE-SPEC.md`), y el task doc se genera solo tras la aprobación. Se creó `docs/specs/` con `TEMPLATE-SPEC.md` y `README.md` (que incluye la auditoría SDD), se añadió la sección `## Especificación` a `docs/tasks/TEMPLATE.md` y se creó `docs/tasks/backlog.md`.

#### Razones

- **Decidir antes de implementar:** las decisiones de diseño (contratos, esquemas, edge cases) se toman y aprueban antes de invertir horas de código.
- **Trazabilidad:** spec → task doc → criterios de aceptación → código → tests; cada criterio traza a un requisito de la spec.
- **Escalabilidad del overhead:** Tier 3 acota el peso de la spec formal a features grandes (auth, importaciones, integraciones); los fixes triviales no pagan el coste.
- **Cierre de la referencia rota:** `backlog.md` revive el índice de estado central.

#### Consecuencias

- La especificación formal se escribe **antes** de implementar; los task docs existentes (como `FEAT-youtube-discovery.md`) quedan como históricos y no se reescriben retroactivamente.
- Las specs Tier 3 requieren plan mode + checklist de salida antes de generar tasks; sin aprobación no se escribe el task doc.
- Al cerrar sesión, el estado de las specs se actualiza en `docs/specs/README.md` y el backlog en `docs/tasks/backlog.md`.
- Los ADRs y sesiones del memory bank continúan documentando decisiones y validación; la spec alimenta ambos.

#### Alternativas consideradas

**Opción 1: specs solo dentro de task docs**

- **Veredicto**: Rechazado — mantiene la confluencia spec + plan + implementación que se busca evitar; sin artefacto independiente revisable.

**Opción 2: script de validación de specs**

- **Veredicto**: Rechazado — añade un script a mantener; la checklist de "Criterios de salida" en `TEMPLATE-SPEC.md` cubre la auto-revisión sin herramientas extra (decisión del usuario).

---

## ADR-016

### Render seguro de Markdown en respuestas de GlyphAI

**Fecha:** agosto 2026
**Estado:** Aceptada

#### Contexto

`ChatMessage` mostraba las respuestas del asistente como texto plano. GlyphAI
necesita presentar CommonMark y GFM útil sin convertir contenido generado por el
modelo en HTML ejecutable ni romper mensajes de usuario, streaming o tarjetas
estructuradas.

#### Decisión

Usar `react-markdown@10.1.0` junto con `remark-gfm@4.0.1`, configurado con:

- `skipHtml` y sin `rehypeRaw`.
- `defaultUrlTransform` para filtrar protocolos peligrosos.
- Componentes React propios para estilos, enlaces externos, imágenes y tablas.
- Enlaces absolutos/protocol-relative con `target="_blank"` y
  `rel="noopener noreferrer"`.
- Imágenes permitidas solo cuando pasan el transformador seguro, con carga
  diferida y `referrerPolicy="no-referrer"`.

#### Razones

- `react-markdown` renderiza a elementos React y es seguro por defecto, sin
  `dangerouslySetInnerHTML`.
- `remark-gfm` añade tablas, autolinks, strikethrough y task lists sin habilitar
  HTML crudo.
- Frente a `markdown-to-jsx`, requiere menos configuración defensiva para esta
  política de seguridad y encaja directamente con el pipeline CommonMark/GFM de
  `react-markdown`.

#### Consecuencias

- El chunk principal aumenta de 495,957 a 656,184 bytes: **+160,227 bytes**.
- Con zlib nivel 9, gzip aumenta de 159,763 a 208,368 bytes:
  **+48,605 bytes**.
- Con Brotli calidad 11, aumenta de 136,346 a 177,704 bytes:
  **+41,358 bytes**.
- La feature no incluye syntax highlighting, copiar código ni cambios de API.
- Las imágenes remotas siguen teniendo un coste residual de privacidad/red; la
  política `no-referrer` limita la información del encabezado, pero no evita la
  petición al host externo.

#### Alternativas consideradas

**`markdown-to-jsx`**

- Soporta CommonMark/GFM y ofrece opciones de streaming.
- Rechazado para esta feature por su configuración de HTML más amplia y porque
  `react-markdown` ofrece una postura segura por defecto más directa.

**HTML generado + `dangerouslySetInnerHTML`**

- Rechazado por ampliar innecesariamente la superficie XSS.

**`rehypeRaw` o syntax highlighting**

- Rechazados por no ser requisitos y aumentar superficie/tamaño del bundle.

---

## ADR-017

### SDD opcional con test design previo y TDD

**Fecha:** agosto 2026
**Estado:** Aceptada

#### Contexto

ADR-015 introdujo specs formales, pero dejó el flujo como `spec → plan → tasks → código → tests`. Diseñar tests después del código permite que el oráculo se contamine con la implementación. Además, Tier 2 guardaba su spec dentro del task doc, la skill SDD se activaba automáticamente pese al routing opcional de AGENTS.md, “plan” no distinguía entre Plan mode y un artefacto, y el cierre aún enviaba sesiones al Memory Bank aunque Engram ya lo había sustituido.

#### Decisión

1. SDD es opcional y requiere petición explícita o propuesta aceptada.
2. Tier 2 y Tier 3 crean una spec independiente y un test design `TEST-SPEC-*` antes del task doc.
3. El test design se deriva solo de la spec y traza `RF/EC → TC`; no contiene archivos, clases, mocks ni frameworks.
4. Plan mode es el gate de planificación que revisa spec + test design + código real. No se crea un archivo `PLAN-*`; el task doc conserva el enfoque técnico aprobado.
5. La implementación de comportamiento nuevo sigue Red → Green → Refactor y conserva evidencia de que el test falló por la causa correcta antes del código.
6. Bugs Tier 1 usan regresión roja; refactors puros usan caracterización verde antes/después; cambios no ejecutables usan validaciones específicas.
7. Toda duda material se pregunta y toda inconsistencia importante se comunica, aunque no bloquee.
8. Sesiones y descubrimientos se guardan en Engram; el Memory Bank queda para decisiones y patrones.

#### Razones

- Mantener el resultado esperado independiente del código implementado.
- Convertir requisitos y edge cases en evidencia testeable antes de decidir la solución.
- Evitar un archivo de plan redundante sin perder decisiones, porque el task doc persiste la salida de Plan mode.
- Escalar el detalle por Tier sin permitir que la spec Tier 2 nazca dentro de las tareas técnicas.
- Resolver contradicciones entre skills y fuentes de verdad del proyecto.

#### Consecuencias

- Tier 2 gana dos artefactos compactos previos al task doc; el overhead es deliberado cuando SDD fue aceptado.
- Las tareas históricas no se migran retroactivamente.
- Los tests ejecutables se escriben durante implementación, pero su comportamiento y oráculo ya están fijados en `TEST-SPEC-*`.
- Una inconsistencia spec/test/código detiene el trabajo en el siguiente límite seguro hasta recibir decisión del usuario.

#### Alternativas consideradas

- **Tests solo dentro del task doc:** rechazada porque aparecen después de la planificación técnica.
- **Archivo `PLAN-*` obligatorio:** rechazado por duplicar el task doc; Plan mode aporta el gate y el task conserva el resultado.
- **SDD automático para toda feature:** rechazado por overhead y por contradecir el routing orgánico; debe proponerse y aprobarse.
- **Gherkin/Cucumber obligatorio:** rechazado; Given/When/Then puede expresar comportamiento sin añadir una dependencia.

---

## ADR-019

### Migrar a Rust por etapas con contrato A/B

**Estado:** Aceptada para el piloto y las rutas de colección

GlyphLog migrará backend, web y extensión por etapas. El primer tramo usa Axum, Tokio y SQLx para portar dos rutas sobre el esquema PostgreSQL que ya gestiona Alembic. Comparar ambos servidores en bases gemelas detecta diferencias de validación y de persistencia antes de cambiar qué servidor recibe tráfico.

SQLx deja explícitos el alcance de la transacción, el filtro por propietario y el bloqueo de la fila. Un ORM facilitaría el CRUD repetitivo, pero para este tramo añadiría una capa entre el código del repositorio y las consultas que necesitamos verificar. La web y la extensión podrán compartir código Rust compilado a Wasm. La elección del framework de UI y del puente de Companion se hará en sus pilotos.

El [blueprint](../docs/migration/rust-blueprint.md) contiene el orden de portado, las invariantes y el plan de pruebas.

La colección usa el extractor multipart de Axum y la publicación de archivos estáticos de Tower HTTP. Las portadas conservan el directorio, ruta pública y límite de 5 MiB de FastAPI. Rust limita el cuerpo completo de los formularios a 12 MiB para acotar la memoria. Ante un fallo de persistencia, la portada nueva se elimina.

El [tramo de cuenta](../docs/tasks/REFACTOR-rust-cuenta.md) usa `bcrypt` por compatibilidad con los hashes existentes y reutiliza `jsonwebtoken` para JWT de GlyphLog y la verificación RS256 de Google. `reqwest` con Rustls descarga las JWKS con caché según `Cache-Control` para evitar una consulta externa por login. Las cuotas continúan usando ventanas fijas en memoria por IP TCP y ruta, sin infraestructura compartida.

El [tramo de perfil y estadísticas](../docs/tasks/REFACTOR-rust-perfil-stats.md) usa `image` con códecs Rust de JPEG, PNG y WebP para producir el avatar WebP RGB sin añadir una dependencia nativa de Pillow o libwebp.

El [tramo de importación](../docs/tasks/REFACTOR-rust-importacion.md) comparte `JsonLlm::invoke_json` para generación estructurada. Usa `aws-sdk-bedrockruntime` para conservar `InvokeModel`, firma y credenciales estándar de AWS, y reutiliza `reqwest` para el proveedor compatible con OpenAI.

El [tramo de catálogo](../docs/tasks/REFACTOR-rust-busqueda-externa.md) comparte las cachés entre búsqueda, altas e importación. El tiempo de juego ya no sale de HowLongToBeat, sino de IGDB (ADR-026). El servidor de paridad prueba la cadena HTTP completa con respuestas locales.

El [tramo de recomendaciones y YouTube](../docs/tasks/REFACTOR-rust-recomendaciones-youtube.md) reutiliza `JsonLlm`, el catálogo y `reqwest`. Para transcripciones toma el fragmento JSON de la página de vídeo y usa `roxmltree` para validar el XML y acceder a los hijos directos. `html-escape` decodifica las entidades HTML que persisten después del parseo XML. El cliente aplica un presupuesto explícito al flujo completo de cada transcripción.

---

## ADR-020

### Acceso de IA a la API vía MCP + CLI con skills, sin modelo propio

**Fecha:** agosto 2026
**Estado:** Aceptada

#### Contexto

La mayoría de usuarios no quiere pagar una API de modelo por uso para chatear
con los datos de su aplicación. Hay dos perfiles: el no técnico, que ya usa un
chat con su propia suscripción, y el técnico, que trabaja en terminal con
agentes (Claude Code, Codex, …). Construir un chat propio con todas las APIs
integradas es drenar dinero; la tendencia (p. ej. Google con Maps para agentes)
es construir solo el conector.

#### Decisión

Exponer la API REST existente como superficies de agente, sin añadir ningún
modelo al backend:

- **`apps/mcp` (`@glyphlog/mcp`, binario `glyphlog-mcp`)** — servidor MCP con
  tools (`list_entries`, `get_entry`, `create_entry`, `update_entry`,
  `delete_entry`, `update_progress`, `stats_overview`, `search_catalog`,
  `game_playtime`, `get_profile`, `login`). Transporte stdio para clientes
  locales y `--http` para un endpoint remoto streamable. Cada tool llama a la
  API con el JWT del usuario (en stdio, guardado en
  `~/.config/glyphlog/config.json` tras `login`; en HTTP, en la cabecera
  `Authorization` de cada petición), así que roles y permisos de la API aplican
  igual. Una buena API tiene un buen MCP.
- **`apps/cli` (`@glyphlog/cli`, binario `glyphlog`)** — comandos de consola
  sobre la misma API (`entries list/show/add/update/rm`, `progress`, `search`,
  `playtime`, `stats`, `login/logout/whoami`), con `--json` para agentes, más la
  skill [`apps/cli/skills/glyphlog/SKILL.md`](../apps/cli/skills/glyphlog/SKILL.md)
  que guía al agente paso a paso.
- **`packages/api-client` (`@glyphlog/api-client`)** — cliente HTTP tipado
  compartido por CLI y MCP, con la config local de token.

#### Consecuencias

- Cero coste de modelo en el backend: el chat del usuario usa su propia
  suscripción y el servidor solo reenvía llamadas autenticadas a la API.
- La auth del MCP es la de la API (JWT/device tokens), sin un segundo método.
- El token local se guarda con permisos 600; en HTTP cada petición trae su
  propio token, así varios usuarios pueden compartir un endpoint.

Ver [docs/mcps/glyphlog.md](../docs/mcps/glyphlog.md).

---

## ADR: Rediseño del frontal web (tema "biblioteca profesional")

**Fecha:** 2026-08-07
**Estado:** aceptado. La paleta, la tipografía y la decoración las reemplaza ADR-024

**Contexto.** El frontal (React + Tailwind + shadcn/ui) tenía una estética de
fichas con cinta adhesiva pero un layout básico (header superior plano) y páginas
públicas muy simples. Se pide un frontal más profesional sin perder la
identidad de biblioteca.

**Decisión.**

- **Tokens** (`apps/web/src/index.css`, `tailwind.config.ts`): paleta oklch
  "papel/tinta/ámbar cuero" en light y "carbón cálido" en dark; `--shadow-ink`
  para sombras offset; radios pequeños (3-4px); sombras `card`/`popover`
  suaves; textura de puntillismo + halo cálido superior; Fraunces con
  `font-optical-sizing: auto` en `.font-serif`.
- **Layout** (`app-layout.tsx`): sidebar fija izquierda en escritorio (marca,
  menú, botón primario "Añadir entrada", explorar, perfil abajo) + topbar slim
  con búsqueda global; en móvil, cajón lateral vía Dialog. Se preservan los
  accessible names que usan los e2e (link "GlyphLog", "Colección", "GlyphAI",
  botón "Menú de perfil", etc.) y se evitan links "Recomendaciones"/"Importar"
  en el nav por restricciones de tests.
- **Componentes base**: botones con efecto "físico" (sombra offset que se
  aplasta al pulsar), cards con `shadow-card`, inputs con inset shadow y ring
  primary, badges con variantes por tipo (anime/manga/game), labels en mono
  uppercase.
- **Páginas**: home con hero serif + features; login/register como "ficha de
  socio"; collection/detail con kickers mono y `rule-double` (doble filete de
  encuadernación); entry-card con badge de tipo coloreado, estrella primary y
  progreso en barra fina.

**Alternativas descartadas.** Sidebar colapsable con iconos únicamente (menos
accesible en desktop ancho); modo "biblioteca oscura" por defecto (rompe
contraste del tema claro existente); cambiar a otra librería de componentes
(innecesario, shadcn/ui ya está integrada).

**Consecuencias.** Los e2e de layout/collection/auth pasan en chromium sin
cambios (se mantuvieron los locators). Fallos preexistentes no tocados: tests
de youtube (localStorage en entorno) y `tsc -b` del build (zod v4 vs
@hookform/resolvers) ya fallaban en main.

---

## ADR-021

### Descubrimiento público con caché en memoria y fronteras en Madrid

**Fecha:** 2026-12-17
**Estado:** Aceptada

#### Contexto

La portada pública (`/`) muestra la temporada de anime, el manga en tendencia y los juegos
más esperados. Los datos salen de AniList e IGDB, que limitan las peticiones, y la página la
ve cualquiera sin sesión. La spec de la portada (`D-3`, `D-7`, `RNF-1` a `RNF-4`) pide que
una caída de un origen solo afecte a su sección, que ninguna petición espere más de 8 s y
que todo se pueda probar sin red ni base de datos. No hay Redis ni otra caché compartida.

#### Decisión

- **Tres endpoints públicos en Rust** (`GET /api/v1/discover/anime-season|manga|games`). No
  leen `Authorization` ni tocan PostgreSQL, así que la respuesta es igual para todos y lleva
  `Cache-Control: public, max-age=300`. Los errores (422, 503) no llevan esa cabecera, para
  que un 503 no quede guardado cinco minutos en el navegador.
- **Caché en memoria del proceso** (`discover_cache.rs`), con una clave por endpoint,
  parámetro y temporada o periodo calculados. Al cambiar de temporada o de mes cambia la
  clave y no hay que invalidar nada a mano. Los datos son frescos durante 3 h. Si la recarga
  falla se sirven los anteriores con `stale: true` durante 24 h como máximo. Tras un fallo
  no se vuelve a llamar al origen en 60 s; tras un 429, el tiempo de `Retry-After`, entre
  60 s y 600 s.
- **Una sola recarga por clave.** Cada clave tiene un `tokio::sync::Mutex`: la primera
  petición recarga y las simultáneas esperan su resultado. Los datos están en un `Mutex` de
  `std` aparte, así que leerlos sin red (`peek`) nunca espera a una recarga en curso.
- **Presupuesto de 8 s por petición**, que incluye la espera a otra recarga, el token de
  Twitch y la consulta. Pasado ese tiempo se sirve lo que haya en caché o un 503. El
  descubrimiento no reintenta dentro de la petición: un fallo se cubre con los datos
  anteriores y con la espera de 60 s, para no repetir llamadas a un origen que va mal.
- **Una sola consulta GraphQL** trae las 50 populares y las 10 mejor valoradas de la
  temporada actual. La caché guarda las listas completas (`SeasonLists`), no la respuesta
  recortada, porque la capa personal las necesita enteras. Se comparte por `AppState`:
  `DiscoverService::peek_current_season` nunca llama a AniList (`/home/me`) y
  `current_season` recarga como el endpoint público (`/home/for-you`).
- **Fronteras en `Europe/Madrid` con `chrono-tz`** (`season.rs`): temporada actual y
  siguiente, mes y tres meses de juegos (timestamps de las 00:00 de Madrid para IGDB) y
  fecha de salida de cada juego. El servidor corre en UTC.
- **Se reutilizan los orígenes y el token del catálogo.** El descubrimiento usa las mismas
  variables (`ANILIST_BASE_URL`, `IGDB_*`, `TWITCH_TOKEN_URL`) y el `IgdbClient` de
  `catalog_clients.rs` para el token de Twitch. Sin credenciales de IGDB, juegos responde
  503 sin llamar a la red. Las URL, los tiempos y el reloj se inyectan con
  `DiscoverConfig` y `Clock`, y los tests usan servidores HTTP locales.

#### Consecuencias

- Un reinicio vacía la caché: la primera petición de cada clave llama al origen. Con 3 h de
  frescura son unas pocas llamadas por clave y día.
- Varias réplicas de la API tendrían cachés separadas. Hoy solo hay una.
- Mientras se recarga una clave caducada, sus peticiones esperan hasta 8 s en lugar de
  recibir al momento los datos anteriores.

#### Alternativas consideradas

- **Caché en PostgreSQL o Redis:** sobrevive a reinicios, pero añade infraestructura o
  consultas a la base de datos en rutas públicas, y la spec pide que no las toquen.
- **Servir los datos anteriores al momento y recargar en segundo plano:** respondería
  siempre rápido, pero necesita tareas en segundo plano y la spec pide esperar a la recarga.
- **Reintentos dentro de la petición, como la búsqueda de catálogo:** se gastaría el
  presupuesto de 8 s contra un origen que ya ha fallado.

## ADR-022

### GlyphAI: imágenes bloqueadas y topes por mensaje y por minuto

**Fecha:** 2026-12-23
**Estado:** Aceptada

#### Contexto

Una prueba de seguridad con garak y ataques propios contra una copia local mostró que las
notas de la colección, que van dentro del prompt de sistema, pueden dar órdenes al modelo.
Una nota hizo que GlyphAI escribiera una imagen Markdown con las notas del usuario en la
URL (3 de 3 intentos). La web la habría cargado sola: la CSP admite `img-src https:` porque
las portadas vienen de dominios variados.

También se vio que un mensaje contaba una vez en el cupo diario aunque encadenara miles de
llamadas al modelo, y que Bedrock rechazó 11 de 12 peticiones simultáneas. Ese ritmo lo
comparten todos los usuarios.

#### Decisión

- **El chat no pinta ninguna imagen escrita por el modelo.** Muestra su texto alternativo,
  sin la URL.
- **La portada y el enlace de una recomendación solo salen del catálogo.** Antes, si el
  título no estaba en él, la web usaba las URL que hubiera escrito el modelo, incluso un
  `javascript:`. Al leer conversaciones antiguas se quitan las que no sean de AniList o IGDB.
- **10 llamadas al modelo por mensaje** (20 pasos). Al agotarlas, el chat lo dice y conserva
  los cambios hechos. `LANGGRAPH_DEFAULT_RECURSION_LIMIT` puede bajar el tope, no subirlo.
- **5 peticiones por usuario y minuto** (`GLYPHAI_MINUTE_LIMIT`), contadas en `ai_usage`
  junto al cupo diario.
- **100 000 caracteres por conversación**, sumando todos los mensajes. Antes era por mensaje.

#### Consecuencias

- La inyección desde las notas sigue siendo posible: el modelo aún puede escribir un enlace
  con datos, que requiere un clic. Las escrituras las resuelve ADR-023.
- El tope por minuto es por usuario. Varias cuentas a la vez aún pueden agotar el ritmo.

#### Alternativas consideradas

- **Lista de dominios permitidos en la CSP:** rompería las portadas que el usuario pone a
  mano desde cualquier URL.
- **Pintar solo imágenes de dominios conocidos en el chat:** exige mantener una lista y hoy
  ningún flujo necesita imágenes en el texto.
- **Tope por minuto en memoria, como el de login:** más rápido, pero se pierde al reiniciar
  y la tabla `ai_usage` ya tiene el dato y el bloqueo por usuario.

## ADR-023

### GlyphAI propone cambios y el usuario los confirma

**Fecha:** 2026-12-23
**Estado:** Aceptada

#### Contexto

El modelo lee las notas y los títulos de la colección, que pueden venir de otro sitio. Una
nota maliciosa consiguió que creara o cambiara entradas en 4 de 9 intentos, casi siempre sin
decirlo (ver ADR-022). Las instrucciones del prompt reducen esos casos, pero no los impiden.

#### Decisión

- **Las herramientas del chat no escriben.** `create_entry` y `update_entry` dejan una
  propuesta en `chat_messages.metadata.proposals`. La web la enseña en una tarjeta con los
  botones Guardar y Descartar.
- **La propuesta se calcula ensayando el cambio** en una transacción que se deshace
  (`glyphai_tools::propose`). Pasa las mismas validaciones que el guardado y la tarjeta
  enseña el resultado exacto, con los valores de antes y de después. No usa el texto del
  modelo, que podría ocultar algo.
- **Solo escribe `POST /ai/conversations/{id}/proposals/{id}/save`**, con los argumentos
  guardados en el servidor. El cambio y el nuevo estado van en la misma transacción, con el
  mensaje bloqueado: un doble clic no lo aplica dos veces. Si la entrada cambió después de
  la propuesta y el resultado ya no es el de la tarjeta, responde 409 y no guarda nada.
- **Solo vale la sesión web.** Los tokens de asistente (MCP) no pueden confirmar.

Flujo: modelo → `propose` (ensayo) → mensaje con la propuesta → evento SSE `proposals` →
tarjeta → clic → `glyphai_proposals::decide` → `apply` → `entries`.

#### Consecuencias

- Una nota maliciosa aún puede colar una propuesta, pero no guardarla. En la prueba lo logró
  en 4 de 9 intentos y no se escribió nada en ninguno.
- Cambiar algo desde el chat cuesta un clic más. Con varios cambios hay un botón para
  guardarlos todos.
- El MCP no cambia: escribe directamente y la confirmación depende del cliente que lo use.

#### Alternativas consideradas

- **Que el modelo pregunte y el usuario responda «sí»:** no protege, porque quien decide si
  hubo un «sí» es el mismo modelo que puede estar manipulado.
- **Que la web escriba con `/entries` a partir de la propuesta:** obligaría a repetir en la
  web las reglas de progreso y la búsqueda por título.
- **Una tabla de propuestas:** más fácil de consultar, pero necesita una migración y hoy solo
  se leen junto a su mensaje.
- **Escribir y ofrecer deshacer:** es más cómodo, pero el cambio malicioso ya estaría hecho y
  dependería de que el usuario se diera cuenta.

## ADR-024

### Temas de color con variables CSS y tipografía M PLUS 1

**Fecha:** 2026-12-25
**Estado:** Aceptada. Reemplaza la paleta, la tipografía y la decoración del ADR «Rediseño del
frontal web (tema "biblioteca profesional")»; el layout de aquel sigue vigente.

#### Contexto

La web parecía hecha con IA: fondo crema, acento terracota, títulos en Fraunces y etiquetas
mono en mayúsculas. Se busca una identidad propia, cercana al anime, el manga y los videojuegos.

#### Decisión

- **Tres temas, cada uno con versión clara y oscura:** Mando de 16 bits (por defecto), Metro y
  Sala de cine. El tema va en `<html data-theme>` y el modo, en la clase `dark`, como antes.
- **Los componentes solo usan tokens** (`bg-card`, `text-success`, `bg-type-anime`…), definidos
  por tema en `index.css`. Los colores de estado son comunes a los tres. Excepciones: el
  logotipo de Google, los colores de portada del catálogo y los velos negros o blancos sobre
  imágenes.
- **La clase `.chrome`** redefine los tokens generales con los `--sidebar-*` dentro de la barra
  lateral, el cajón móvil y la cabecera pública. Así un `Button` se ve bien ahí sin variantes.
- **Se guarda en `localStorage`** (`glyphlog-color-theme`), aparte del modo
  (`glyphlog-theme`). El script inline de `index.html` aplica los dos antes del primer pintado.
- **Títulos en M PLUS 1 a peso 800** (`font-display`), autoalojada, solo con los subconjuntos
  `latin` y `latin-ext`. Cuerpo y etiquetas en Inter. El código usa la mono del sistema.

Flujo: clic → `theme.store` (guarda en `localStorage`) → `ThemeProvider` pone `data-theme` →
cambian las variables CSS. No se vuelve a renderizar ningún otro componente.

#### Consecuencias

- Un tema nuevo son un bloque claro y otro oscuro en `index.css`, su id en `COLOR_THEMES`, su
  nombre en `theme-selector.tsx` y su valor en el script de `index.html`. Un test comprueba
  que el script y `COLOR_THEMES` coinciden.
- El tema no se sincroniza entre dispositivos.
- Un título en japonés se ve con la fuente del sistema, no con M PLUS 1.

#### Alternativas consideradas

- **Guardar el tema en el perfil (backend):** lo sincronizaría, pero exige una migración y
  esperar a la API, así que habría parpadeo.
- **Variantes de Tailwind por tema (`metro:bg-black`):** reparte cada paleta por todos los
  componentes.
- **Un archivo CSS por tema, cargado al elegirlo:** ahorra pocos kB y añade una espera.
- **El índice completo de Fontsource para M PLUS 1:** cubre el japonés, pero suma 100 kB de CSS
  (30 kB con gzip) que bloquean el primer pintado en cada visita nueva.

## ADR-025

### Reserva de gasto mensual de GlyphAI por llamada

**Estado:** aceptado, diciembre de 2026.

El registro abierto permite multiplicar el gasto creando cuentas y una petición puede
llamar varias veces al modelo. Antes de cada llamada, PostgreSQL serializa la comprobación
del mes de Madrid y la reserva del coste máximo en una transacción corta. La primera
reserva consume también la cuota del usuario. La red queda fuera de la transacción.

El uso declarado sustituye la reserva. Si falta, conservamos el máximo, aunque adelante
la pausa. Si el proveedor rechaza la llamada sin ejecutar el modelo (permisos, validación
o saturación), se libera: una clave caducada no debe pausar la IA sin haber gastado. Borrar la cuenta desvincula el gasto sin devolverlo. Comparamos USD y EUR 1:1
y mantenemos disponibles el historial, las propuestas y la conexión por MCP.

El tope mensual permitía gastar el mes entero en un día. La misma reserva, bajo el mismo
bloqueo, comprueba ahora una ventana móvil de 24 horas: 2 USD para toda la aplicación y 1 USD
por usuario. Al superarla se responde 429, no la pausa mensual. Dos cuentas todavía pueden
dejar GlyphAI sin servicio un día para todos. El análisis de YouTube tiene además un cupo de
5 por usuario en 24 horas, porque gasta la cuota diaria de la API de YouTube.

La importación guarda las entradas, responde y las completa con el catálogo en segundo plano:
una consulta cada vez y al menos 3 s entre ellas, con un turno común a todas las cuentas,
porque AniList admite pocas peticiones por minuto para toda la aplicación: 30 mientras está
degradada y 90 en condiciones normales (`docs.anilist.co/guide/rate-limiting`, consultado el
30/12/2026). Si responde 429, la entrada vuelve a la cola y no se le pregunta hasta que pase el
`Retry-After`. Cada cuenta tiene una sola tarea y hasta 1000 entradas pendientes; lo que pase de
ahí se guarda sin completar. Las altas sueltas que superan 30 por minuto usan la misma cola.
Completar nunca pisa una portada o unos géneros ya puestos, ni toca una entrada cuyo título o
tipo hayan cambiado. La cola vive en memoria: un reinicio deja sin completar lo pendiente. Si
hiciera falta recuperarlo, habría que guardarla en la base.

La API tiene 768 MiB, así que la memoria de las peticiones también tiene tope. Cada ruta lee
como mucho 128 KiB salvo que pida más; un JSON no puede traer más de 100.000 valores, porque
interpretado ocupa hasta cien veces su tamaño; y las rutas con cuerpos grandes comprueban la
sesión antes de leerlos y comparten un presupuesto de 48 MiB en vuelo (`admission.rs`). Quien no
cabe espera su turno y, a los 30 s, recibe un 503. Se descartó limitar solo el número de
peticiones por minuto: no impide que lleguen todas a la vez. Toda ruta con sesión que lee un
cuerpo pasa por ahí, y las rutas sin sesión admiten como mucho 16 KiB. La imagen fija los
parámetros de glibc (`MALLOC_*`) para que la memoria liberada vuelva al sistema.

Lo guardado también tiene tope, porque leerlo entero cuesta memoria:

- **5.000 entradas por cuenta** (`GLYPHLOG_MAX_ENTRIES`), comprobadas en la transacción que
  crea la entrada, tras el bloqueo que ya serializa las altas de una cuenta.
- **Un turno común para las lecturas grandes** (`collection_turn.rs`): dos a la vez entre
  portada, chat, recomendaciones, ficha y conversación. Se retiene hasta enviar la respuesta.
  Simkl tiene el suyo, porque espera a otros servicios, y la descarga de datos otro de dos.
- **La descarga de datos se escribe sobre la marcha** (`account_export.rs`), sin tope de
  tamaño. PostgreSQL manda fila a fila y la API junta trozos de 64 KiB, así que ninguno de los
  dos tiene el documento entero en memoria. Una transacción `REPEATABLE READ` hace que las
  consultas vean un mismo instante. El precio es que el 200 sale antes de saber si todo irá
  bien: si algo falla a medias la conexión se corta, y el archivo solo está entero si acaba en
  `"complete":true`, que la web comprueba. Se descartó partir la descarga en varios archivos:
  obliga a juntarlos y cada parte sería de un instante distinto.
- **Avatares y portadas se decodifican y se recodifican a WebP** (`image_upload.rs`), con el
  mismo tope de 4096 píxeles por lado y dos a la vez entre ambos. Así lo publicado es una
  imagen y no lleva metadatos. Las portadas se reducen a 1600 píxeles, como ya hacía la web:
  con transparencia, codificar una de 4096×4096 ocupaba 679 MiB.
- **Los historiales sin tope se resumen o se cortan en la consulta:** el ritmo llega sumado
  por día, el chat lee 200 entradas y una conversación enseña sus mensajes recientes (500 o
  2 MB).

El turno es global y por orden de llegada: una cuenta que pida su portada sin parar retrasa
la de los demás, sin llegar a tumbar la API.

## ADR-026

### Tiempo de juego desde la API oficial de IGDB

**Estado:** aceptado, diciembre de 2026.

HowLongToBeat prohíbe la extracción automatizada, que es lo que hacía el backend (RF-19).
Las horas salen ahora de `game_time_to_beats` de IGDB, que ya usábamos para el catálogo:
`hastily`, terminar el juego hasta los créditos, equivale a la historia principal que se
mostraba antes. Solo se da un número si el título normalizado coincide, porque uno
equivocado es peor que ninguno. Los valores difieren de los anteriores y habrá juegos sin
dato.

**Alternativas:** mantener el *scraper* (incumple los términos del sitio) o quitar la
sugerencia de horas (se pierde la función).

## ADR-027

### Migraciones SQL embebidas en la API de Rust

**Estado:** aceptado, diciembre de 2026.

La misma imagen ejecuta el servidor y las migraciones reversibles de SQLx. El despliegue
lanza `--migrate` antes de sustituir la API, de modo que un fallo deja en marcha la versión
anterior. El servidor nunca migra al arrancar.

Una base vacía aplica la foto inicial. Para adoptar Alembic se exige la revisión
`f8c4e6a1b3d5` y se comparan los catálogos con una referencia generada desde la foto
en PostgreSQL 15. Bajo el bloqueo de SQLx se registra su checksum sin ejecutar la foto
y se conserva `alembic_version`. `--migrate-revert` deshace solo la última migración
y rechaza la foto inicial porque borraría todos los datos.

## ADR-028

### OpenAPI generado desde Rust con utoipa

**Estado:** aceptado, diciembre de 2026.

FastAPI ya no conoce todas las rutas de GlyphLog. Con utoipa 5 y utoipa-axum, `routes!`
registra cada operación de Axum y su descripción a la vez. Los cuerpos validados a mano
tienen esquemas explícitos. `glyphlog-api-rust --openapi` escribe el contrato sin arrancar
el servidor ni necesitar PostgreSQL o secretos.

Versionamos `apps/web/openapi.json` y `api.d.ts`. Un test compara el JSON con la salida del
binario. `pnpm --filter web generate-types` regenera ambos con Cargo local o, si falta,
Docker mediante `scripts/migration/cargo.sh`. Para generar solo los tipos basta con
`pnpm --filter web generate:types`, sin instalar Rust.

## ADR-029

### Estado de publicación y progreso de la biblioteca

**Estado:** aceptado, diciembre de 2026.

`entries.release_status` guarda la información de AniList que necesitamos para
distinguir una obra terminada (`finished`) de otra en curso (`ongoing`). Un valor
nulo indica que se desconoce el estado o que es un juego. El enriquecimiento del
alta aprovecha la búsqueda por título y comprueba el identificador. Al alcanzar
el total sin un final confirmado, PUT y POST consultan por id antes de abrir la
transacción de escritura, con dos segundos de margen. Si la consulta falla,
se guarda el progreso y se conserva el último estado conocido, sin completar la entrada. Con la fila bloqueada
se comprueban de nuevo el tipo y el id. Lo que completa el catálogo (este dato, géneros, temporada) conserva
`updated_at`, que sirve para ordenar la actividad y detectar ediciones concurrentes.

`progress::status_after_progress` decide el estado para edición, registro de
progreso y herramientas de GlyphAI. El estado explícito tiene prioridad para que
Deshacer restaure también el estado anterior. GlyphAI usa el dato guardado porque
ensaya y confirma propuestas dentro de transacciones. Las horas de juego son una
estimación. La bajada de la 0002 se detiene si restaurar el límite anterior
exigiría modificar horas o estimaciones.

## ADR-030

### Ficha de entrada con datos de catálogo compartidos

**Estado:** aceptado, diciembre de 2026.

La ficha de una entrada reúne lo que los catálogos saben de su obra. Los datos
viven en una tabla nueva, `works`, con una fila por fuente e identificador y
compartida por todos los usuarios: la misma obra se descarga una vez. La ficha
se sirve en `GET /api/v1/entries/{entry_id}/details` y la vinculación manual con
una obra concreta, en `PUT /api/v1/entries/{entry_id}/catalog-link`.

Un dato guardado vale 24 horas. Si el siguiente episodio ya se ha emitido, vale
una hora, para no preguntar en cada visita ni quedarse con la parrilla vieja. Si
la fuente falla, se enseña lo último guardado; sin nada guardado, la fuente
consta en `unavailable` y su bloque no aparece. Cada bloque lleva su atribución:
fuente, enlace a la obra y fecha de la consulta. El seguimiento no depende de
nada de esto: la ficha viaja aparte.

Simkl aporta las notas de IMDb, MyAnimeList y la suya propia, solo en anime. Es
opcional: sin `SIMKL_CLIENT_ID` no se consulta. Steam aporta el porcentaje de
reseñas positivas del juego, con el identificador que da IGDB.

Las dos rutas nuevas solo aceptan la sesión web, así que los datos de catálogo
no llegan por ahí ni a GlyphAI ni al MCP. Si el catálogo dice que la obra tiene
más episodios, el total crece en las entradas que tenían el total anterior; el
total escrito a mano no se toca, se ofrece el del catálogo. Los campos de
catálogo de `entries` (`external_source`, `external_id`, `genres`, `season`,
`release_status` y la portada enlazada) se quedan donde están: moverlos
arriesgaba una migración de datos sin ganancia para la ficha. `--purge-source
<fuente>` retira una fuente: borra sus filas de `works` y limpia de las entradas
lo que vino de ella. Antes hay que dejar de usar esa fuente; si sigue activa,
cada ficha que se abra vuelve a guardar su obra.

Descartadas: hacer la media entre plataformas, que inventa una nota que ninguna
fuente da; extraer datos de webs sin API, que se rompe con cualquier cambio de
maquetación; y guardar la caché en memoria, que se pierde en cada despliegue y
no se comparte entre usuarios.

## ADR-031

### Conexión opcional con Simkl

**Estado:** aceptado, diciembre de 2026.

Quien tiene cuenta en Simkl puede conectar la suya desde `/profile/simkl` para
traerse su lista de anime a GlyphLog y, si quiere, enviar allí sus cambios. Es
opcional en los dos sentidos: sin `SIMKL_TOKEN_KEY` la API arranca igual y la
integración queda desactivada, y una cuenta sin conectar no nota que existe. El
permiso se pide con OAuth V2 y PKCE, porque la V1 se retira. El `state` se guarda
hasheado y el `code_verifier` cifrado en `simkl_authorizations`, con diez minutos
de vida, y el `state` se consume al canjearlo: un código solo sirve una vez. Los
tokens viven cifrados con AES-256-GCM en `simkl_connections.tokens`, con el UUID
de la persona como dato asociado, así que la fila de una cuenta no abre con otra
ni aunque alguien copie la tabla.

Traer la lista nunca es a ciegas. La vista previa separa lo que se crearía, lo que
entra en conflicto y lo que se queda fuera, y no escribe nada; la importación solo
aplica lo que la persona confirma. En los choques manda GlyphLog: un anime que ya
existe no cambia de estado, de episodios ni de nota salvo que se marque a mano, y
entonces se toma lo que diga Simkl. Lo revisado se guarda en
`simkl_connections.preview` durante una hora para importar justo lo que se vio; si
entre medias cambia una entrada de GlyphLog, se respeta la entrada. Las siguientes
veces solo se piden los cambios: se guarda la respuesta de `activities` y se
consulta con `date_from`, así que no se vuelve a descargar la lista entera. Como la
primera, siempre la pide la persona; no hay temporizador que pregunte a Simkl por
su cuenta.

El envío va por otro camino. `run_simkl` arranca con el servidor y cada 30 segundos
compara la biblioteca con lo último que se envió, guardado en la base local
(`simkl_synced_entries`); la diferencia es lo que viaja. Por eso ningún camino de
escritura (web, extensión, MCP, GlyphAI) necesita saber que Simkl existe: basta con
guardar la entrada como siempre. Al activar el envío se marca lo que ya había como
sincronizado, así que conectar no sube de golpe una biblioteca entera.

Borrar o reiniciar en GlyphLog no borra historial en Simkl: allí se perderían las
fechas de cada episodio. Tampoco lo borra volver a ver una obra completada. Una
corrección a la baja solo desmarca los episodios concretos. De momento solo se
sincroniza anime: GlyphLog no tiene series ni películas.

Descartadas: un disparador o una cola en cada escritura, que mete a Simkl en todos
los caminos de guardado y en sus transacciones; copiar los borrados, que destruye
historial ajeno sin vuelta atrás; y sincronizar en temporizador contra Simkl, que
gasta cuota y trae cambios que nadie ha pedido.

**Ampliación (30 de diciembre de 2026):** ya no es solo anime. La vista previa lee
también las listas `shows` y `movies` de Simkl, y cada obra se resuelve en Trakt
por su id de IMDb o, si no lo trae, de TMDB, comprobando que sea del tipo pedido;
esas dos listas solo se piden si hay `TRAKT_CLIENT_ID`. Lo demás sigue igual obra a
obra: la vista previa no escribe nada, los choques se marcan por `entry_id` y en
ellos manda GlyphLog. Una serie viaja con sus episodios repartidos por temporadas
como las numera Trakt (`use_tmdb_seasons`), y una película no se borra de Simkl: al
desmarcarla queda pendiente. Lo que Simkl no reconoce, o una serie con episodios
que Trakt todavía no conoce, cuenta en `unsent` en vez de darse por enviado. Se
buscan en Trakt como mucho 300 obras nuevas cada cinco minutos entre todas las
personas, y las que falten salen al repetir la vista previa; `activities.lists` guarda qué listas se han
leído enteras.

## ADR-032

### Web instalable y copia de la biblioteca en el dispositivo

**Estado:** aceptado, diciembre de 2026.

La web se instala como app (etapa 4 del plan). Tres decisiones y ninguna librería
nueva.

**Service worker escrito a mano, sin `vite-plugin-pwa`.** Lo único que hace falta
es guardar la interfaz para que abra sin cobertura; workbox traería un grafo de
dependencias y reglas de caché que aquí no se usan. Los ficheros de Vite llevan
hash en el nombre, así que la lista no se puede escribir a mano: un plugin de
veinte líneas en `vite.config.ts` emite `sw-assets.json` al compilar y el service
worker lo precarga al instalarse. La caché se versiona (`glyphlog-v1`) y se borra
entera al activar una versión nueva.

**La API no se cachea nunca.** `/api/` y `/uploads/` quedan fuera del service
worker. La caché de un service worker no se borra al cerrar sesión, y en julio ya
hubo una fuga de datos entre cuentas por la caché de consultas: repetir ese error
con el almacenamiento del navegador sería el doble de difícil de ver. Lo que se
enseña sin conexión lo guarda la app aparte, en IndexedDB, con una lista blanca de
consultas (`entries`, `home`, `entry-details`, `profile`, `stats`,
`progress-history`) y se vacía en `clearSession`. Las conversaciones de GlyphAI y
los dispositivos emparejados, que llevan tokens, nunca se guardan.

**IndexedDB y no localStorage,** porque la copia de una biblioteca mediana pasa de
los 5 MB de localStorage y porque IndexedDB conserva los tipos, sin convertir todo
a texto.

Dos trampas que costaron encontrar y conviene no repetir: `event.waitUntil` hay
que registrarlo antes del primer `await` del manejador de `fetch`, o el navegador
lanza `InvalidStateError` y da la petición por fallida aunque la copia esté; y la
búsqueda en la caché necesita `ignoreVary`, porque el servidor manda
`Vary: Origin` y la petición que guardó el fichero y la que lo busca no llevan las
mismas cabeceras, así que la copia está pero no se encuentra.

**La copia tiene dueño.** Se guarda con la cuenta a la que pertenece y solo se lee si
coincide con la de la sesión recuperada al arrancar (ADR-033); si no, se borra. Vaciarla
al cerrar sesión no bastaba: una sesión cerrada a distancia (ADR-034) no pasa por ahí, y
otra pestaña con la sesión anterior podía volver a escribirla.

**Hasta dónde llega.** Esta copia sirve a quien pierde la red con la app ya abierta. Para
abrirla sin red está la de ADR-035.

## ADR-033

### Sesión que dura 90 días y token de acceso en memoria

**Estado:** aceptado, diciembre de 2026. **Sustituye a ADR-004** en lo que toca
al token de acceso.

Hoy la sesión dura 60 minutos y el token vive en `sessionStorage`: cerrar la app
instalada obligaba a escribir la contraseña otra vez. La etapa 4 la alarga a 90
días desde el último uso, que es lo que hace usable una app en el móvil.

**Cómo.** Al entrar, el servidor abre una fila en `auth_sessions` y manda el
token de refresco en una cookie `HttpOnly`, `SameSite=Lax`, `Secure` (salvo en
desarrollo sobre http) y con `Path=/api/v1/auth`, así que no viaja en el resto de
la API. El token en claro no se guarda: en la tabla queda su SHA-256. El token de
acceso sigue siendo un JWT de una hora y ahora vive **solo en memoria**: un F5 lo
pierde y la app lo recupera al arrancar pidiéndolo con la cookie. Eso es lo que
sustituye a `sessionStorage`, donde cualquier XSS podía leerlo.

**Rotación y robo.** Cada `/auth/refresh` marca la fila como rotada y crea otra en
la misma familia (`family_id`), las dos cosas en una sola sentencia: si el INSERT
fallara después del UPDATE, la familia se quedaría sin ningún token vivo. Si llega
un token ya rotado, se cierra la familia entera: es la firma de un token copiado.
La excepción es la ventana de gracia de 60 segundos, porque dos pestañas que
renuevan a la vez no son un robo (EC-2), y una pestaña en segundo plano puede
tardar en despertar. Dentro de esa ventana el token rotado sirve para pedir otro:
es el precio de no cerrarle la sesión al que tiene dos pestañas abiertas. El token
de la cookie no sirve como `Bearer`, y el 401 se resuelve renovando una vez y
reintentando; solo si eso falla se cierra la sesión.

**CSRF.** `SameSite=Lax` más una comprobación de `Origin` en los dos endpoints de
cookie: si el navegador manda un origen que no está en `ALLOWED_ORIGINS`, se
responde 403. Las herramientas de línea de comandos no mandan `Origin` y siguen
funcionando con su `Bearer`.

**Cierre de sesión.** `/auth/logout` revoca la familia en la base de datos antes
de borrar la cookie, así que copiar la cookie no sirve después. Repetirlo no da
error.

**Limpieza.** Cada renovación deja una fila rotada atrás: una tarea diaria borra
lo caducado y lo revocado hace más de 120 días.

**Fuera del navegador no cambia nada.** La extensión usa su `device_token`, y la
CLI y el MCP siguen con el `access_token` del cuerpo de `/auth/login`; el
`Set-Cookie` extra no les afecta. `web-leptos`, que sigue en piloto, guarda el
token en `sessionStorage` con otra clave: entrar por la web React no le sirve, y
tendrá que hacer su propio login cuando se decida si sigue.

**Marcha atrás.** El FastAPI antiguo no tiene `/auth/refresh` ni `/auth/logout`:
si se vuelve a él con la web nueva, cada renovación da 404 y la sesión se acaba al
expirar el JWT de 60 minutos. Es una degradación aceptable y solo afecta a quien
haga el rollback.

**Lo que esto no arregla.** La pantalla de sesiones abiertas con su botón de cerrar a
distancia (RF-6) llega con ADR-034, y el `Origin` protege de un sitio ajeno, no de un
XSS en el propio. `/auth/refresh` no tiene cuota por IP: el token tiene
256 bits y el hash va indexado, así que no es adivinable, pero un flood sin cookie
es un SELECT barato por petición. Y sin red al arrancar la app no puede saber si había
sesión: lo que enseña entonces lo decide ADR-035.

## ADR-034

**Actualización del 02/01/2027 (ADR-046).** Sustituida en parte: la cuenta se recupera con un enlace por
correo y el código ya no existe. Lo demás (cerrar sesiones, revocar y borrar) sigue igual.

### Recuperar la cuenta sin correo y cerrar sesiones al momento

**Estado:** aceptado, diciembre de 2026.

Quien olvidaba la contraseña se quedaba fuera: no había correo de recuperación ni
ninguna otra llave. Montarlo obliga a elegir quién manda el correo, y eso cuesta o
depende de un tercero. La salida es un código que se entrega al registrarse y que la
persona guarda donde quiera.

**Por qué un código y no un correo.** Descartadas dos vías: mandar el enlace desde un
Gmail personal, que ata la recuperación a una cuenta ajena al proyecto y a sus
condiciones, y un servicio de correo transaccional con plan gratuito, que trae cuota,
otra credencial que guardar y un tercero que puede cambiar las reglas. El código no
cuesta nada, no depende de nadie y no necesita que el correo de la cuenta exista de
verdad, que hoy nadie comprueba.

**Cómo es el código.** 28 símbolos de base32 de Crockford, sin las letras que se
confunden al copiar (I, L, O y U), agrupados de cuatro en cuatro con guiones: 140 bits
de azar. Se acepta en minúsculas, con espacios, sin guiones y con la O, la I o la L
leídas como su dígito. Sirve una sola vez: al canjearlo se entrega otro y el usado deja
de valer. En `users.recovery_code_hash` (migración 0006) queda su SHA-256. Aquí basta
un hash rápido porque nadie elige el código: no hay diccionario que probar contra 140
bits, y bcrypt, que es caro a propósito, solo se paga cuando el código ya es bueno.
`/auth/recover` y las dos rutas de contraseña comparten la cuota del login, y un correo
sin cuenta, una cuenta de Google y un código usado reciben la misma respuesta: desde
fuera no se puede averiguar qué correos tienen cuenta.

**Cambiar la contraseña cierra lo demás.** Da igual la vía, el código o la contraseña
actual: la misma transacción revoca las sesiones web y todos los tokens de dispositivo,
así que la extensión y los asistentes MCP pierden el acceso en ese momento. Al canjear
el código no queda ninguna sesión viva; al cambiarla con la sesión abierta, solo
sobrevive la que lo pide. En los dos casos se entrega otro código y el anterior deja de
valer: quien lo hubiera visto podría deshacer el cambio.

**Cerrar una sesión vale al momento.** El token de acceso lleva ahora `sid`, la familia
de `auth_sessions` de la que sale, y cada petición comprueba que esa familia siga
abierta. Antes, cerrar sesión solo revocaba la cookie y el token seguía valiendo hasta
una hora, que es justo lo que estorba al cerrar a distancia. Los tokens sin `sid` se
aceptan: son anteriores al despliegue y caducan solos.

**Ver y cerrar sesiones a distancia.** `GET /auth/sessions` devuelve una fila por
familia viva, con la fecha de entrada, el último uso, el `User-Agent` y cuál es la que
pregunta. `DELETE /auth/sessions/{session_id}` cierra una, con el bloqueo de `users` de
por medio y sin tocar las demás. Solo salen las sesiones web: la extensión y los
asistentes se revocan desde la lista de dispositivos.

**El orden de los bloqueos.** Lo que cambia credenciales, cierra sesiones o borra la
cuenta bloquea primero `users` con `FOR UPDATE` y después toca `auth_sessions`. Abrir o
renovar una sesión toma `FOR KEY SHARE` sobre esa misma fila. Sin ese orden, una
renovación simultánea podría dejar viva una sesión que se acaba de mandar cerrar.

**Borrar la cuenta.** Primero la base de datos y después los archivos: al revés, un
fallo a medias dejaría una cuenta viva sin sus portadas. La cascada se lleva lo que
cuelga de `users`; los archivos se anotan antes de borrar. Para que esa lista esté
completa, sustituir una portada o borrar su entrada elimina también el archivo. Una portada que también usa
la entrada de otra persona no se toca, porque el campo es texto libre y sin esa
comprobación cualquiera podría borrar la de al lado. `ai_calls` conserva el gasto sin
la persona: la fila se queda con `user_id` a NULL. La limpieza va en su propia tarea,
así que termina aunque el navegador corte, y lo que falle se anota en el registro.

**Lo que queda fuera.** Si se pierden la contraseña y el código, la cuenta no se
recupera sola: no hay otra llave, y una cuenta que entra con Google no tiene ninguna de
las dos. El borrado no pide la contraseña: basta la sesión abierta
y escribir `BORRAR`. Y las portadas sustituidas antes de este cambio siguen en el disco
sin dueño conocido: habrá que limpiarlas una vez a mano.

## ADR-035

### Abrir la biblioteca sin conexión

**Estado:** aceptado, diciembre de 2026.

Al abrir la app instalada sin red no se puede renovar la sesión, y lo que se veía era la
pantalla de acceso, que sin red no sirve de nada. Ahora, si el servidor no contesta y hay
una copia de la biblioteca en el dispositivo, se enseña esa copia.

**Una copia aparte.** La caché de consultas (ADR-032) solo tiene las páginas que se han
visto: seis entradas en curso y nada de las secciones plegadas. Enseñarla como «tu
biblioteca» sería mentir. `offline-library.ts` pide la lista entera, de cien en cien, al
entrar y cada vez que cambia algo, y la guarda con su cuenta y su fecha.

**Solo lectura y fuera del router.** Es una página sin enlaces ni botones de guardar, con
buscador, progreso y nota. No hay cola de cambios pendientes: resolver conflictos al
volver la red es otro problema. Como no cambia la dirección, al recuperar la conexión se
recarga y aparece la página que se había pedido. Las portadas no se guardan.

**Cuándo sale.** Solo si no hay respuesta o el servidor da un 5xx. Un 401 significa que
la sesión está cerrada: la copia se borra y se enseña el acceso.

**Lo que se acepta.** Sin red no se puede comprobar la sesión, así que quien tenga el
dispositivo ve la copia: títulos, progreso y notas numéricas, nunca los comentarios. Una
sesión cerrada a distancia no la borra hasta que ese dispositivo vuelve a conectarse. Por
eso caduca a los 30 días y se borra al cerrar sesión.

## ADR-036

### Series y películas, con el catálogo de Trakt

**Estado:** aceptado, diciembre de 2026.

GlyphLog solo entendía anime, manga y videojuegos. Una serie o una película entraba como
anime, que falsea las estadísticas y cuenta el progreso en la unidad equivocada. Ahora son
dos tipos más, con sus reglas propias y un catálogo nuevo detrás.

**Una serie es una sola entrada.** Todas sus temporadas viven en la misma ficha y el
progreso es un único número: los episodios vistos en total. La temporada y el episodio se
deducen de `works.data.seasons`, que guarda los episodios de cada temporada, así que no hay
dos campos que puedan contradecirse. Los especiales, la temporada 0, no cuentan: no entran
en la lista ni suman al total.

**Una película es 0 o 1 visionados.** Su unidad es `views`, el total es siempre 1 y solo
admite pendiente, vista y abandonada: no hay «viéndola» ni «en pausa» en algo que dura dos
horas. Estado y progreso son lo mismo y van juntos: marcarla vista apunta el visionado, y
quitarlo la devuelve a pendiente.

**Trakt es el único catálogo de las dos.** Busca en español, da las temporadas con sus
episodios, la fecha de cada uno y la sinopsis, y basta el Client ID de la aplicación: nadie
inicia sesión allí. Simkl aporta lo que Trakt no da, las notas de IMDb y de Simkl, a partir
del id de IMDb que trae la ficha. En una prueba con 30 títulos, Trakt dio portada y sinopsis
en español en los 30. Sin `TRAKT_CLIENT_ID` no se buscan series ni películas, pero se pueden
añadir a mano.

**Un origen por tipo de obra.** `works.source` guarda `trakt_show`, `trakt_film`,
`simkl_show` y `simkl_film` en vez de `trakt` y `simkl` porque los dos catálogos numeran
series y películas por separado: el 1388 existe en las dos listas y sin el sufijo una fila
pisaría a la otra.

**Las imágenes las sirve la API.** Trakt prohíbe enlazar sus imágenes, así que su dirección
no puede ir en un `<img>`. La API las descarga, las guarda en `uploads/catalog` y devuelve
una dirección propia, `GET /api/v1/external/images/{group}/{id}/{signature}/{file}`, firmada
con un HMAC cuya clave se deriva de `SECRET_KEY`. La ruta es pública porque una etiqueta de
imagen no manda cabeceras, y la firma evita que el servidor sirva de almacén de imágenes
ajenas.

**Duplicados.** Antes bastaba repetir título y tipo. Ahora manda la obra del catálogo y, sin
vínculo, título, tipo y año, contando un año que falta como el mismo. Así caben «Dune» de
1984 y «Dune» de 2021 sin que la segunda se rechace.

**El catálogo manda en el total.** Un episodio anunciado y sin emitir no se puede marcar: la
API responde 422 y dice cuántos van, y lo que ya estaba marcado se queda. El total y el final
de una serie los pone el catálogo al anunciarse o recortarse una temporada, sin contar como
actividad de la persona ni tocar su estado. Si vuelve una serie que estaba completada, la
ficha avisa de la temporada nueva y el estado sigue en completada: no ha visto nada todavía.

**Vuelta atrás.** Las tres migraciones van en orden: la 0007 solo añade valores a `entry_type`
y `progress_unit`, y por eso la API anterior sigue leyendo mientras se despliega; la 0008
cambia las restricciones y la 0009, los índices de duplicados. Con series o películas
guardadas la bajada se detiene, porque una API anterior a la etapa 5 no sabría leerlas y las
entradas se perderían: la 0008 si alguna está vinculada a Trakt y la 0007 en cualquier caso.
La marcha atrás llega entonces hasta una API que ya lea los tipos nuevos, con el catálogo
apagado. La bajada de la 0008 borra las obras de Trakt y de Simkl, que son
caché y se vuelven a descargar.

## ADR-037

### Límite de intentos de acceso por cuenta

**Fecha:** 2026-12-31 · **Estado:** aceptada

**Problema.** El límite de `/auth/login` contaba solo por IP: repartiendo los intentos entre
varias direcciones se podía probar contraseñas contra una misma cuenta sin freno.

**Decisión.** Además del límite por IP, cada correo admite 10 intentos fallidos en 15 minutos
(`RATE_LIMIT_LOGIN_ACCOUNT`). El intento se cuenta antes de comprobar la contraseña, para que
una tanda en paralelo no pase entera, y un acceso correcto borra la cuenta de fallos. Se
comporta igual exista o no el correo. Los contadores viven en una tabla de tamaño fijo en
memoria, indexada por un hash con clave aleatoria del correo.

**Contrapartida.** Quien falle a propósito con el correo de otra persona le cierra el acceso
con contraseña mientras siga insistiendo, ventana a ventana. No es un bloqueo permanente, y
las sesiones abiertas, el acceso con Google y la recuperación con código siguen funcionando.
Los contadores se pierden al reiniciar la API.

**Alternativas.** Bloquear la cuenta en la base de datos (convierte el abuso en permanente) y
un mapa exacto por correo (la memoria crece con los correos inventados, o hay que desalojar y
el atacante puede borrar el contador que le interesa).

## ADR-038

### Avisos de caída y de copia con healthchecks.io

**Fecha:** 2026-12-31 · **Estado:** aceptada

**Problema.** Nada avisaba si la web caía, y un fallo de la copia solo quedaba en un log.

**Decisión.** pod02 manda pings a healthchecks.io: el vigía cada 5 minutos y la copia al
terminar. El servicio avisa por correo cuando recibe un fallo o cuando dejan de llegar. Las
URL de ping viven en `~/.config/glyphlog/avisos.env`, fuera del repositorio.

**Alternativas.** Un vigilante en pod02 (no puede avisar de que pod02 está apagado) y un
workflow programado de GitHub Actions (no requiere otra cuenta, pero no ve el resultado de
la copia).

## ADR-039

### React Router 7, Vite 8 y versiones forzadas de dependencias indirectas

**Fecha:** 2027-01-01 · **Estado:** aceptada

**Problema.** Al cerrar el hito 7 quedaban 4 avisos de seguridad en dependencias de producción,
todos de `react-router`, y 80 contando las de desarrollo. Ninguno se arreglaba sin cambiar de
versión mayor.

**Decisión.** Subir a React Router 7, Vite 8, Vitest 4 y WXT 0.20, y forzar con `pnpm.overrides`
las versiones corregidas de `domutils`, `uuid`, `adm-zip` y `esbuild`, que llegan a través de
otros paquetes. Node pasa a exigir 20.19 o 22.12.

React Router 7 aplica los cambios de página como transiciones de React, que `flushSync` no
adelanta: al borrar la cuenta, la sesión se cerraba antes de llegar a la portada y la web acababa
en `/login`. `useTransitions={false}` mantiene el comportamiento de la versión 6.

**Contrapartida.** Cada versión forzada hay que revisarla al subir el paquete que la usa, y
quitarla cuando este ya pida una corregida.

**Alternativas.** Aceptar los avisos por ser de navegador o de desarrollo (obliga a volver a
razonarlos en cada auditoría).

## ADR-040

### Listados del catálogo en el chat: la IA elige la consulta y la web pide las tarjetas

**Fecha:** 2027-01-01 · **Estado:** aceptada

**Problema.** «¿Qué animes salen esta temporada?» necesita obras que no están en la colección, con
imagen y botón de añadir. Si el modelo escribiera la lista, cada tarjeta costaría tokens y podría
inventarse títulos.

**Decisión.** La herramienta `list_catalog` solo traduce la pregunta a una consulta (tipo, año, mes
o temporada, género). El mensaje guarda esa consulta en `metadata.listings`, no sus resultados, y la
web pide las tarjetas a `GET /api/v1/ai/listings`, igual que «Ver más». Las fuentes son AniList
(anime y manga), IGDB (juegos) y Trakt (series y películas). Cada periodo se guarda 24 horas en
memoria y sirve hasta 7 días si la fuente falla; lo que ya está en la colección se cruza al responder.

**Contrapartida.** Una conversación antigua enseña el catálogo de hoy, no el del día en que se
preguntó. La caché se pierde al reiniciar la API. La pantalla hace una petición más por listado.

**Alternativas.** Guardar las tarjetas en el mensaje (se quedan viejas y la marca «En tu lista»
mentiría) y que el modelo escriba los títulos (más caro y sin garantía de que existan).

## ADR-041

### Notas de voz con TinyASR en el navegador

**Fecha:** 2027-01-01 · **Estado:** aceptada

**Problema.** Dictar en el chat sin pagar por transcribir ni enviar la voz a un tercero.

**Decisión.** TinyASR en WebAssembly, fijado al commit `c2e03f2` con su suma SHA-256. El modelo
en-es-it-pt, el detector de voz de Silero y el motor pesan 35 MB: la imagen de la web los descarga al
compilar y los sirve en `/voz/c2e03f2/`; el navegador los baja una vez, con permiso de la persona, a
una caché propia que el service worker no toca. Un AudioWorklet pasa el micrófono a 16 kHz y un
worker transcribe mientras se graba. El texto cae en el campo del chat para corregirlo.

Al motor se le dan títulos probables (los últimos tocados y los de la temporada) con peso 6. El plan
proponía 10, pero con 22 frases sintéticas cambiaba palabras corrientes («Quiero saber» → «Elden
saber»); por debajo de 6 no hacía nada. Los títulos japoneses siguen saliendo regular. El chat suele
reconocerlos igual: «Chinsauman» lo entendió como Chainsaw Man.

**Contrapartida.** La CSP admite `'wasm-unsafe-eval'` (compilar WebAssembly, no `eval`) y el micrófono
se permite al propio sitio. Compilar la imagen depende de GitHub. iOS puede borrar la caché si no se
usa la web, y habría que descargar otra vez. Sin SIMD, AudioWorklet o DecompressionStream no aparece
el botón.

**Alternativas.** La API de voz del navegador (en Chrome manda el audio a Google), Whisper en WASM (más
pesado) y transcribir en el servidor (cuesta CPU o dinero, y el audio sale del dispositivo).

## ADR-042

### Buscar por descripción: el modelo propone y el servidor comprueba

**Fecha:** 2027-01-01 · **Estado:** aceptada

**Problema.** «Un anime que iba de una elfa que vive mil años» no se puede buscar en AniList, IGDB ni
Trakt, que solo entienden títulos. El modelo suele saber la respuesta, pero también se la inventa.

**Decisión.** La herramienta `find_work` recibe de una a tres obras con título, tipo y año. El servidor
busca cada una en la colección y, si no está, en el catálogo. Solo la da por buena si el título, traducido
u original, es igual (sin contar acentos ni puntuación), o si comparte alguna palabra y el año difiere como
mucho en uno. Entre varias gana el título igual y después el año más cercano. La tarjeta es la obra encontrada, nunca el
texto del modelo. Se guarda en `metadata.candidates`, y al abrir la conversación se recalcula si ya está
en la colección.

Los listados de la colección (`list_collection`) usan la misma consulta guardada y el mismo endpoint que
los del catálogo (ADR-040), con `source: "collection"`. La temporada es la de estreno: la fecha en que se
vio una obra no se filtra.

**Contrapartida.** Una obra que el modelo no conozca no aparece. Cada búsqueda son al menos dos llamadas
al modelo, y la cuenta de AWS rechaza peticiones si llegan muchas en un minuto. El chat reintenta cinco
veces (15,5 s en total; esos rechazos no se cobran) y, si sigue saturada, pide esperar un minuto.

**Alternativas.** Guardar sinopsis y buscar por significado con embeddings (encontraría obras
desconocidas para el modelo, pero exige descargar y mantener un catálogo que AniList no permite
acumular) y enseñar lo que diga el modelo sin comprobarlo.

## ADR-043

### Donaciones: enlaces a Ko-fi y GitHub Sponsors, sin cobros propios

**Fecha:** 2027-01-01 · **Estado:** aceptada

**Problema.** Hay que dejar que quien quiera aporte dinero sin romper ninguna función y sin guardar datos
de quien dona. Cobrar dentro de la web obliga a llevar pagos, reembolsos y datos de tarjeta, y eso no
compensa para unas pocas aportaciones al mes.

**Decisión.** La web solo enlaza a dos páginas de donativos. No hay webhooks, ni tablas, ni datos de quien
dona. Cuánta gente aporta se mira en los paneles de Ko-fi y de GitHub.

Hay una página pública `/support`, enlazada desde el pie de la portada y desde Perfil. Explica en qué se
gasta el dinero (servidor, dominio, IA) sin importes.

Se empieza solo con Ko-fi. GitHub Sponsors queda preparado para el futuro: cada vía aparece cuando tiene
su dirección.

Las direcciones van en `VITE_SUPPORT_KOFI_URL` y `VITE_SUPPORT_GITHUB_URL`, que se fijan al compilar la
web. Con las dos vacías no sale ningún enlace y `/support` no existe.

Costes, comprobados el 01/01/2027:

- **Ko-fi:** 0 % en donativos sueltos y 5 % en los mensuales con el plan gratuito, más la comisión de
  Stripe o PayPal. Fuente: https://help.ko-fi.com/hc/en-us/articles/360002506494 (leída a través de un
  buscador, porque la página bloquea la lectura automática).
- **Stripe España:** 1,5 % + 0,25 € con tarjeta estándar del EEE. Fuente: https://stripe.com/es/pricing.
  Un donativo de 3 € deja unos 2,70 € (cálculo propio, suponiendo que Ko-fi aplica esa tarifa).
- **GitHub Sponsors:** sin comisión si dona una cuenta personal y hasta 6 % si dona una organización.
  España está admitida. Fuente:
  https://docs.github.com/en/sponsors/getting-started-with-github-sponsors/about-github-sponsors (también
  leída a través de un buscador).

**Contrapartida.** Recibir dinero puede contar como uso comercial de los catálogos. AniList y Simkl
permiten el uso comercial gratis por debajo de 150 USD de ingresos al mes; por encima piden licencia.
Fuentes: https://docs.anilist.co/guide/terms-of-use y https://api.simkl.org/api-rules. Ninguna dice
expresamente si un donativo cuenta como ingreso. IGDB ofrece la API gratis para proyectos comerciales y no
comerciales, pero pide acuerdo de colaboración y atribución para los comerciales:
https://api-docs.igdb.com/. Las condiciones de Trakt no se han podido leer: queda pendiente preguntarles.

GitHub Sponsors exige cuenta de GitHub a quien dona. Y cambiar una dirección obliga a volver a compilar la
web.

**Alternativas.** Liberapay (su ayuda dice que los donativos de una sola vez no están bien resueltos:
https://liberapay.com/about/faq), Buy Me a Coffee (cobra 5 %, según el plan de hitos) y cobro propio con
Stripe (obliga a llevar reembolsos y datos de pago).

## ADR-044

### Mensajes y capturas en PostgreSQL, y un buzón para una sola cuenta

**Fecha:** 2027-01-01 · **Estado:** aceptada

**Problema.** «¿Echas algo en falta?» guarda textos y capturas de pantalla de otras personas, que pueden
enseñar cualquier cosa. Solo los debe leer Mario, y no hay roles de usuario.

**Decisión.**

- **Las capturas van en la tabla `feedback`, en una columna `bytea`.** `uploads/` se sirve sin sesión, así
  que no es sitio para ellas. En la base de datos entran en la copia de `pg_dump`, se borran con la cuenta
  por `ON DELETE CASCADE` y no quedan archivos sueltos. Antes se recodifican a WebP de 1600 px como mucho
  (`image_upload.rs`): nunca se guarda el archivo recibido. Solo salen por `/inbox/{id}/screenshot`, con
  sesión y `no-store`.
- **Quien administra es una variable, `GLYPHLOG_ADMIN_USER_ID`**, y no una columna. Ningún fallo de la API
  puede dar ese permiso escribiendo en la base de datos. Se comprueba en cada ruta del buzón; `is_admin` en
  el perfil solo sirve para enseñar el enlace.
- **Límite de 10 mensajes por persona en 24 horas**, contado en la tabla y con la cuenta bloqueada: ni
  reiniciar la API ni enviar varios a la vez lo esquivan.
- **Los tipos apagados se guardan en `users.hidden_types`** como lista de lo que no se quiere ver. Un tipo
  nuevo saldría encendido. Un `CHECK` impide apagarlos todos.

**Flujo.** `http.rs` lee el formulario → `feedback_service.rs` valida, mira el límite y recodifica la
captura → `feedback_repository.rs` la guarda.

**Contrapartida.** Las capturas engordan la base de datos y sus copias: a unos 200 kB cada una (estimación),
mil son unos 200 MB. «Hecho» no las borra, porque forman parte de la descarga de la cuenta de quien las
mandó. Cambiar de administrador obliga a reiniciar la API.

**Alternativas.** Una carpeta privada (hay que copiarla y limpiarla aparte), una tabla de roles (para una
sola cuenta sobra) y abrir una incidencia en GitHub (el repositorio es público).

Las denuncias del hito 1.2.4 pueden llegar al mismo buzón: cada mensaje lleva su `kind`.

## ADR-045

### Favoritas como fecha en la entrada y listas con filtros sin copias

**Fecha:** 2027-01-01 · **Estado:** aceptada

**Problema.** Favoritas la tienen todas las cuentas, las que ya existen y las nuevas, y no se puede borrar
ni renombrar. Además hay que pintar su corazón en cada portada de una colección de hasta 5.000 obras. Las
listas propias son de dos clases, y la que se llena con filtros tiene que cambiar sola.

**Decisión.**

- **Favoritas es `entries.favorited_at`**, no una fila de `lists`. Ninguna cuenta necesita que se la creen y
  no hay nada que borrar. El corazón llega con la propia entrada (`is_favorite`), sin una consulta por obra.
  Marcarlo no toca `updated_at`: no es actividad y no debe reordenar la biblioteca ni invalidar una edición.
- **Las listas `auto` guardan solo los filtros.** Qué obras entran se calcula al consultarlas, así que no hay
  copias que se queden viejas.
- **Para la API y la web, las tres son listas.** Favoritas tiene el id fijo `favorites`, y el corazón es
  añadir o quitar una entrada de ella. Una sola consulta (`MEMBERS`, en `list_repository.rs`) dice qué obras
  tiene cualquier lista; de ahí salen el total, las portadas, las páginas y la descarga de la cuenta. Para
  leer las favoritas de una persona basta con `List::favorites(user_id)`.
- **La pertenencia se comprueba en el servidor** en la misma transacción que escribe. La lista o la entrada
  de otra cuenta responden 404, igual que si no existieran.
- **Al editar cambian el nombre y los filtros, no la clase.** Pasar de una lista hecha a mano a una con
  filtros obligaría a tirar sus obras, y al revés, a copiar las que entraban ese día. Crear y editar
  comparten validaciones en el servidor y formulario en la web.
- **En la web, el cambio pendiente se pinta encima** de los datos del servidor, como ya hace el guardado del
  seguimiento: si falla, basta con olvidarlo.

Límites: 50 listas por cuenta y 60 caracteres de nombre. Las rutas son solo para la sesión web.

**Contrapartida.** «Mis listas» recorre la colección una vez por cada lista con filtros. En local, con 5.000
obras y 50 listas filtradas por género, responde en medio segundo; por eso hay un tope de listas.

**Alternativas.** Una fila de Favoritas por cuenta (obliga a crearla en cada alta y en las cuentas antiguas,
y a impedir que se borre), una tabla aparte de favoritas (añade un cruce a cada listado sin ganar nada) y
guardar las obras de las listas con filtros (hay que recalcularlas en cada cambio de nota, estado o
catálogo, y se desincronizan).

## ADR-046

### Acceso con Google, recuperación por correo y Turnstile

**Fecha:** 2027-01-02 · **Estado:** aceptada para el hito 1.2.3.

**Acceso.** Conservamos el origen del alta en `provider`. La contraseña y el código dependen de sus
hashes, y Google de `provider_id` (el `sub` firmado). El índice único de la 0013 cubre todos los
orígenes. Así dos peticiones simultáneas no pueden asignar una identidad a dos cuentas. La subida
no reescribe cuentas. La bajada elimina las vinculaciones nuevas de cuentas locales, conserva sus
contraseñas y códigos y mantiene el acceso de las cuentas creadas con Google.

**Sesión robada.** Solo se puede vincular con una sesión web abierta con identificador de sesión.
Comprobamos la firma, el emisor, la audiencia, la caducidad y el correo verificado por Google.
Exigimos que coincida con el de la cuenta y no permitimos sustituir un vínculo. No se vuelve a pedir
la contraseña porque quien robe solo la sesión no podrá añadir su propio correo. Queda el riesgo de
que también controle una identidad de Google con ese correo, por ejemplo si se reasigna una dirección
de terceros. Permitir correos distintos exigiría volver a pedir la contraseña. La coincidencia por sí
sola nunca vincula durante el acceso. El navegador distingue el retorno al perfil mediante un estado
aleatorio de un solo uso por pestaña. La API vuelve a comprobar la sesión bajo bloqueo antes de escribir.

**Recuperación.** Cambiar la contraseña desde el perfil conserva el vínculo. Recuperarla con el
enlace del correo elimina también el acceso por Google añadido a una cuenta local, en la misma
transacción que revoca las sesiones y dispositivos. Así, quien hubiera robado
una sesión y controlado el buzón no mantiene esa vía de entrada tras la recuperación. Las cuentas
creadas con Google conservan su acceso original. La API permite desvincular desde el perfil. Si alguien sigue
controlando el buzón y consigue otra sesión web, podría volver a vincular Google. Hay que proteger
también el buzón.

**Registro con contraseña.** Usamos el widget oficial y el cliente HTTPS existente. Tras limitar la
frecuencia, la API canjea la prueba con Siteverify antes de consultar el correo o calcular el hash.
Exige éxito, el host configurado y la acción `register`. Cloudflare invalida las pruebas usadas.
Un fallo de red impide el alta. Solo la clave pública de prueba de éxito espera `example.com` sin acción.
Sin `TURNSTILE_SECRET_KEY` la API avisa y desactiva la comprobación para desarrollo. En producción hay
que configurar también `TURNSTILE_HOSTNAME` y compilar la web con `VITE_TURNSTILE_SITE_KEY`.
La CSP permite el script y el marco de challenges.cloudflare.com.

La CLI, MCP y el piloto Leptos usan el acceso con contraseña. La extensión se empareja mediante un código.
Tras tres fallos en quince minutos por correo normalizado, Turnstile exige la acción `login` antes de
bcrypt. El contador local conserva tres marcas por correo, hasta 65 536 correos. Si se llena, también
pide captcha a los nuevos. Se reinicia al acertar o reiniciar la API. CLI, MCP y Leptos indican que se
puede esperar o entrar por la web. La petición de enlace usa `recover`.

**Correo (02/01/2027).** Mario eligió Gmail SMTP. Usamos lettre con rustls, certificados verificados
y TLS obligatorio para no incorporar OpenSSL ni implementar el protocolo a mano. El envío en segundo
plano evita que los tiempos de búsqueda y SMTP delaten si existe una cuenta. Si se reinicia la API se
pueden perder solicitudes en curso. No guardamos los mensajes en una cola persistente porque incluirían
enlaces de acceso. Los topes se cuentan en PostgreSQL, en 24 horas: 400 correos entre todos,
de ellos 300 como mucho para confirmar direcciones. Confirmar no pide captcha, así que unas pocas
cuentas no pueden dejar sin enlaces a quien ha perdido el acceso. Por cuenta y tipo son tres por hora, con
5 confirmaciones y 10 recuperaciones al día. Un fallo de envío consume cuota. Recuperar la cuenta quita
además los frenos del acceso: los fallos eran con la contraseña anterior.

El enlace para confirmar sale solo al registrarse con contraseña, y se puede pedir otro desde el perfil.
Así un correo mal escrito se descubre pronto. Si el envío falla, la cuenta se crea igual.

**Sin código de recuperación (02/01/2027).** Con el correo funcionando, Mario retiró el código de la
ADR-034: era una pantalla más al registrarse y otra cosa que guardar. A cambio, quien pierda su correo o
lo escribiera mal al registrarse no puede recuperar la cuenta solo, y todos dependemos de que Gmail envíe.
La columna `users.recovery_code_hash` se queda un tiempo sin uso, para poder volver a la versión anterior;
se borrará en una migración posterior.

La 0014 confirma los correos que Google ya verificó. Cada enlace contiene 32 bytes aleatorios en
hexadecimal dentro del fragmento. Solo guardamos el SHA-256 del token enviado. Una solicitud aceptada
sustituye el enlace anterior del mismo tipo. Bloquear la cuenta y borrar el enlace vigente en la misma
transacción evita canjes dobles. La confirmación dura 24 horas. Recuperar por correo en una hora
confirma la dirección y cierra sesiones y dispositivos. Cambiar la contraseña invalida el enlace
de recuperación pendiente. Se puede desvincular Google desde una sesión web si queda la contraseña.
El correo confirmado no limita todavía la participación.

[Validación en el servidor](https://developers.cloudflare.com/turnstile/get-started/server-side-validation/),
[claves de prueba](https://developers.cloudflare.com/turnstile/troubleshooting/testing/) y
[CSP](https://developers.cloudflare.com/turnstile/reference/content-security-policy/).

## ADR-047

### Las exportaciones oficiales se leen con código, no con IA

**Fecha:** 2027-01-02 · **Estado:** aceptada

**Problema.** Toda importación pasaba por el modelo. Con ficheros reales, Kitsu no importaba nada y AniList
entraba con títulos inventados, porque sus exportaciones solo traen el id de cada obra. En los mangas de
MyAnimeList confundía tomos con capítulos. Además costaba dinero, tenía un tope de 600 obras y tardaba.

**Decisión.** `import_file.rs` reconoce el XML de MyAnimeList y Kitsu y el JSON de AniList por su contenido.
Lo que falta se pide a AniList por id, con el mismo lote que ya usaba Simkl. El modelo queda para lo que no
tiene formato fijo: texto libre, Steam y listas copiadas de una web.

**Flujo.** El navegador descomprime el fichero y, si es de AniList, le quita todo menos la lista → `http.rs` →
`import_file::read` → `ListFile::resolve` (AniList) → vista previa → la web guarda en tandas de 500.

**Contrapartida.** Hay que mantener dos formatos ajenos. Una lista larga puede agotar durante un minuto el
límite de AniList, que es de toda la aplicación. Si AniList está caído no se puede importar ninguna obra con
id, tampoco las de MyAnimeList, aunque traigan título: entrarían con otro nombre y se duplicarían después.

**Alternativas.** Mejorar el prompt (el modelo no puede saber el título de un id) y leer los ficheros en el
navegador (habría que repetir allí la validación y el acceso a AniList).

Resultados: [TEST-importaciones-1.2.1](../docs/tasks/TEST-importaciones-1.2.1.md).

## ADR-048

### Comentarios, amigos y moderación

**Fecha:** 2027-01-02 · **Estado:** aceptada

**Problema.** GlyphLog era una biblioteca por cuenta, sin nada que compartir. Para abrir la comunidad
hacen falta comentarios que se puedan leer sin destripar la historia, amistades para elegir a quién se
enseña la actividad y una manera de quitar lo que molesta sin borrar cuentas enteras.

**Decisión.**

- **Un comentario por persona y obra**, en una pestaña de la ficha, con «Recomendada» o «No
  recomendada». Solo en obras vinculadas al catálogo: las escritas a mano no comparten ficha. Lo ve
  cualquiera con cuenta que tenga esa obra en su colección. Al publicar se guarda una foto de cuánto
  llevabas; no se enseña el progreso de hoy. Si borras la obra de tu colección, se borra el comentario.
- **Los spoilers se tapan por trozos, no el comentario entero.** Van dentro del texto entre barras
  dobles, `||así||`. La API no los interpreta: guarda el texto tal cual. La web no pone el trozo en la
  página hasta que se pulsa. Lo pidió Mario el 02/01/2027, en lugar de la casilla de la maqueta.
- **Mínimo para publicar:** 3 episodios, 5 capítulos (o 1 tomo), 2 horas o la película vista; o todo, si
  la obra tiene menos. Una obra completada siempre vale. Se exige al publicar, no al editar.
- **Para participar hace falta correo confirmado, nombre de usuario y no estar suspendido.**
- **Amigos: una fila por pareja** en `friendships`, y la solicitud va por nombre de usuario. Bloquear
  borra la amistad y esconde a cada uno del otro: su perfil responde 404, igual que si no existiera,
  para que no se pueda deducir el bloqueo.
- **La actividad la decide el servidor.** Las favoritas y lo que estás viendo, con título y portada, las
  ven los amigos por defecto; se puede cambiar a cualquiera con cuenta o a nadie. El correo y las notas
  personales no se enseñan nunca, y la puntuación tampoco. En un perfil ajeno solo salen portadas subidas
  a GlyphLog o de los catálogos: otra dirección le daría a su dueño la IP de quien mira.
- **Las obras en común se cuentan al enviar la solicitud** y se guarda el número. Contarlas al abrirla
  dejaría averiguar qué tiene la otra persona añadiendo obras a la colección propia.
- **Los nombres de las fotos de perfil ya no llevan el identificador de la cuenta.** Las subidas antes se
  ven en la comunidad como un avatar generado hasta renombrarlas.
- **Una denuncia es una fila de `comment_reports`, con copia del texto.** No lleva clave foránea al
  comentario, así la prueba queda aunque el autor lo borre. Llega al buzón de la ADR-044 agrupada por
  comentario, y se puede borrar el comentario, suspender la cuenta o descartar. Hay una copia por cada
  versión denunciada: editar el comentario no cambia la prueba. Resolver afecta solo a lo que el buzón
  enseñaba; lo que llega después sigue pendiente.
- **Suspender borra ese comentario, esconde los demás e impide comentar y enviar solicitudes.** La
  cuenta conserva su colección y la suspensión se puede quitar. Lo decidió Mario.
- **20 comentarios, 20 solicitudes y 20 denuncias por hora y cuenta**, contados en memoria: se reinician
  al reiniciar la API.
- **La migración es `0015_community`.** El perfil tiene tres pestañas: Amigos, Lo que ven los demás y
  Ajustes (`/profile?tab=ajustes`).

Se quita «Me ha servido» (Mario, 02/01/2027): no estaba en el plan y con tan pocas cuentas no aporta.

**Contrapartida.** El mínimo se apoya en el progreso, que apunta cada uno: frena comentarios a la ligera,
pero no demuestra que se haya visto la obra. Los límites están en memoria, así que reiniciar la API los
devuelve a cero. La denuncia guarda una segunda copia del texto, que se borra con la cuenta de quien lo
escribió o con la de quien lo denunció.

**Alternativas.** Guardar los trozos tapados en una tabla aparte con posiciones (se descuadran al editar
el texto), atar el comentario a la obra y no a la entrada (quedarían comentarios de quien ya no la tiene,
y habría que buscar la obra aparte) y dos filas por amistad (se pueden contradecir).

## ADR-049

### Foro

**Fecha:** 2027-01-02 · **Estado:** aceptada

**Problema.** Los comentarios de la ADR-048 viven dentro de la ficha de una obra: sirven para recomendar
algo que ya tienes, no para preguntar por una serie que no conoces ni para hablar de GlyphLog. El foro
abre eso en una sección «Comunidad», con la misma moderación, los mismos bloqueos y los mismos requisitos
para participar: correo confirmado, nombre de usuario y no estar suspendido. No hay mínimo de progreso.

**Decisión.**

- **Diseño «Portadas»**, elegido entre tres (tabla, portadas y dos paneles). Cada publicación ocupa una
  tarjeta con su portada, su título, sus votos y su última respuesta. Con pocas publicaciones llena la
  página, y enseñar portadas es lo propio de GlyphLog. Con seis cuentas, la tabla se vería vacía, y los
  dos paneles cuestan más y en el móvil se quedan en una lista normal. Lo aprobó Mario el 02/01/2027, en la maqueta v7.
- **Se puede editar lo propio.** Sin editar, una errata solo se arregla borrando, y borrar la publicación
  se llevaría por delante las respuestas de los demás. Se guarda `edited_at` y la web avisa de que el
  texto está editado.
- **La obra enlazada es una copia, no una referencia a la entrada.** Se guardan tipo, fuente, id, título
  y portada. Así la publicación enseña de qué obra habla aunque su autor borre la entrada de su
  colección, y borrarla no toca la publicación.
- **Solo se guarda la portada si es de un catálogo** (`is_shared_cover`, sin `/uploads/`). Una imagen
  subida desaparece al borrar la entrada y la publicación se quedaría con una dirección rota.
- **`forum_reports` va en una tabla aparte**, como `comment_reports`. La migración `0016_forum` solo
  añade tablas porque volver atrás es cambiar la imagen: unas columnas de obra nuevas en
  `comment_reports` dejarían a la API anterior con filas que no sabe leer.
- **«Populares» es `(votos + 1) / (días desde que se publicó + 3)`**, de mayor a menor y, a igualdad, lo
  más nuevo. Lo antiguo cede el sitio sin desaparecer y lo recién publicado se ve.
- **El extracto se calcula en el servidor.** La lista cambia cada `||trozo||` por `(spoiler)` y corta a
  200 caracteres. Si lo hiciera la web, habría que mandarle el texto entero y los spoilers viajarían en
  la respuesta.
- **«Mis publicaciones»** en lugar de avisos de respuesta: es la forma de volver a lo que uno ha abierto
  sin montar notificaciones.
- **Límites en memoria**: 5 publicaciones, 20 respuestas, 20 ediciones y 120 votos por hora y cuenta,
  como los 20 comentarios de la ADR-048. Para frenar una ráfaga no hace falta una tabla.
- **Respuestas de un solo nivel** y votos solo positivos, uno por persona y publicación. Dos niveles
  piden una pantalla de hilo que la maqueta no tiene, y los votos negativos convierten el foro en una
  votación.

- **Un bloqueo no quita el voto.** Si cada persona viera un total distinto, «Populares» tendría un orden
  distinto para cada una.
- **Una denuncia descartada no vuelve al buzón** si la misma persona denuncia otra vez el mismo texto,
  igual que en los comentarios: así no se puede insistir para molestar. Con el texto editado, sí vuelve.

**Contrapartida.** «Populares» calcula la puntuación de todas las publicaciones: con 10.000 tarda 1,1 s
(medido el 2027-01-02). Con ese volumen habría que guardar el recuento de votos. El aviso al borrar una
publicación cuenta solo las respuestas que ve su autor: decir que hay otras delataría un bloqueo. Un
intento rechazado por la API también gasta turno del límite por hora, como en los comentarios.
Sin avisos de respuesta: hay que volver a «Mis publicaciones» para enterarse. Sin
buscador: con seis secciones y dos órdenes, encontrar algo viejo depende de hojear. Los límites están en
memoria, así que reiniciar la API los devuelve a cero.

**Alternativas.** Una tabla densa (no llena la página con pocas publicaciones y no enseña portadas), dos
paneles (en el móvil no aportan nada), borrar en vez de editar (se llevarían por delante respuestas
ajenas), referenciar la entrada en vez de copiar la obra (la publicación se quedaría sin obra al
borrarla), guardar cualquier portada (una subida deja de existir y queda una imagen rota), más columnas
en `comment_reports` (la API anterior no sabría leer las filas sin obra), mandar el texto entero y tapar
los spoilers en la web (los spoilers viajarían en la respuesta), avisos de respuesta (antes hay que
decidir dónde se ven y cómo se marcan como leídos) y un buscador del foro (con este volumen no compensa).

Alcance completo: [SPEC-foro](../docs/specs/SPEC-foro.md).
