# Visión General de la Arquitectura

## Resumen

GlyphLog sigue una arquitectura **cliente-servidor desacoplada**. El frontend es una SPA (Single Page Application) que se comunica con el backend a través de una API REST. Ambos conviven en un **monorepo gestionado con Turborepo**, lo que permite cacheo de builds, pipelines de CI unificados y una experiencia de desarrollo coherente.

Además de la SPA y la API, el monorepo incluye una **extensión de Chrome** (`apps/extension`, GlyphLog Companion) que consume la API autenticándose con device tokens.

Para el desarrollo local, **Docker Compose** levanta PostgreSQL, la API y Vite; la web también puede correr en el host con `pnpm --filter web dev`.

---

## Diagrama principal

```mermaid
graph TD
    subgraph Cliente
        Browser["Browser\n(React SPA)"]
        Extension["Extensión Chrome\n(Companion)"]
    end

    subgraph Monorepo["Monorepo — Turborepo"]
        Web["apps/web\nReact 18 + Vite + TypeScript"]
        API["apps/api-rust\nRust + Axum + SQLx"]
    end

    subgraph Infraestructura
        DB[("PostgreSQL 15")]
        Docker["Docker Compose\n(desarrollo local)"]
    end

    Browser -->|HTTP / JSON| API
    Extension -->|device token| API
    Web -->|build| Browser
    API -->|SQLx| DB
    Docker -->|provisiona| DB
    Turborepo -->|orquesta| Web
    Turborepo -->|orquesta| API
```

---

## Decisiones arquitectónicas principales

| Decisión | Alternativa considerada | Razón |
|---|---|---|
| SPA (React + Vite) | SSR con Next.js | App personal sin requisitos de SEO; despliegue estático simple. |
| Rust + Axum + SQLx | FastAPI + SQLAlchemy, Express | Binario único sin runtime Python, SQL explícito en los repositorios y contrato OpenAPI generado desde el código (ADR-019, ADR-028). |
| PostgreSQL | SQLite, MySQL | Robustez relacional, enums y UUID, y la misma base de datos en desarrollo y producción. |
| Turborepo | Nx, scripts manuales | Cacheo de tareas, pipelines declarativos, DX sin complejidad. |
| Docker Compose (local y producción) | VM con servicios instalados a mano | Un único archivo por entorno, reproducible; producción en el mini PC con nginx y Cloudflare Tunnel. |
| Router → Service → Repository | Queries en router | Separación de responsabilidades y testeabilidad (ADR-001/ADR-008). |

---

## Flujo de datos típico

```mermaid
sequenceDiagram
    actor Usuario
    participant SPA as React SPA
    participant API as API Rust
    participant DB as PostgreSQL

    Note over Usuario, DB: Flujo: Login
    Usuario->>SPA: Introduce credenciales
    SPA->>API: POST /api/v1/auth/login
    API->>DB: SELECT user WHERE email = ?
    DB-->>API: User row
    API-->>SPA: 200 OK { access_token }
    SPA->>SPA: Guarda el token en memoria y lo renueva con la cookie (ADR-033)

    Note over Usuario, DB: Flujo: Crear entrada
    Usuario->>SPA: Rellena formulario nueva entrada
    SPA->>API: POST /api/v1/entries (Bearer token)
    API->>API: Valida JWT
    API->>DB: INSERT INTO entries ...
    DB-->>API: Entry row creada
    API-->>SPA: 201 Created { entry }
    SPA->>SPA: Invalida caché TanStack Query
```

---

## Principios de diseño

- **Separación de responsabilidades**: el frontend no contiene lógica de negocio; el backend no genera HTML.
- **Contrato explícito**: la API define tipos estrictos con Serde y los publica como OpenAPI; el frontend los refleja con TypeScript (tipos OpenAPI regenerados).
- **Sin over-engineering**: no se añaden abstracciones hasta que el problema concreto las justifica.
- **Desplegable independientemente**: frontend y backend pueden desplegarse y escalarse por separado.
- **Entorno reproducible**: cualquier desarrollador levanta el proyecto con `docker compose build && docker compose run --rm migrations && docker compose up -d`.
