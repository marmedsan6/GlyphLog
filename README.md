# 🎮 GlyphLog

### Track your anime, manga, games, series & movies — all in one place

![Status](https://img.shields.io/badge/estado-en%20desarrollo-yellow?style=flat-square)
![License](https://img.shields.io/badge/licencia-MIT-blue?style=flat-square)
![Node](https://img.shields.io/badge/node-%3E%3D20.19-brightgreen?style=flat-square&logo=node.js)
![Rust](https://img.shields.io/badge/Rust-edition%202024-000000?style=flat-square&logo=rust)
![React](https://img.shields.io/badge/React-18-61DAFB?style=flat-square&logo=react)
![PostgreSQL](https://img.shields.io/badge/PostgreSQL-15-336791?style=flat-square&logo=postgresql)

---

## 📖 Descripción

GlyphLog es una aplicación web personal para **registrar, organizar y hacer seguimiento** de animes, mangas, videojuegos, series y películas. Permite llevar un control centralizado del contenido multimedia que consumes: qué estás viendo, qué has terminado, en qué punto vas y cómo lo valoras.

### Objetivo

El proyecto tiene una doble finalidad:

- **Formativa**: explorar y consolidar conocimientos en un stack moderno full-stack (React + Rust + PostgreSQL) dentro de una arquitectura monorepo real.
- **Portfolio**: demostrar capacidad para diseñar, construir y documentar una aplicación web completa, desde la arquitectura hasta el despliegue.

---

## 🛠️ Stack Tecnológico

| Capa                      | Tecnología                                                             |
| ------------------------- | ---------------------------------------------------------------------- |
| **Frontend**              | React 18, Vite, TypeScript, Tailwind CSS, shadcn/ui                    |
| **Backend**               | Rust, Axum, SQLx, Tokio                                                |
| **Base de datos**         | PostgreSQL 15, migraciones SQL de sqlx                                 |
| **Infraestructura local** | Docker, Docker Compose                                                 |
| **Monorepo**              | Turborepo, pnpm workspaces                                             |
| **Despliegue**            | Docker Compose en el mini PC `pod02` detrás de Cloudflare Tunnel       |

---

## 🏗️ Arquitectura

```mermaid
graph TD
    A[Browser] --> B[React SPA\napps/web]
    B -->|HTTP / REST| C[API Rust\napps/api-rust]
    C -->|SQLx| D[(PostgreSQL 15)]
    C --> E[Serde\nValidación y JSON]

    subgraph Monorepo - Turborepo
        B
        C
    end

    subgraph Infraestructura local
        G[Docker Compose]
        G --> C
        G --> D
    end
```

---

## 📁 Estructura del Proyecto

```
GlyphLog/
├── apps/
│   ├── web/                  # Frontend — React 18 + Vite + TypeScript
│   │   ├── src/
│   │   │   ├── components/   # Componentes reutilizables (ui/ y shared/)
│   │   │   ├── pages/        # Vistas / rutas (home, collection, login, etc.)
│   │   │   ├── hooks/        # Custom hooks (useAuth, useEntries, etc.)
│   │   │   ├── services/     # Servicios de llamada a la API (auth, entry)
│   │   │   ├── stores/       # Stores globales con Zustand (auth, theme)
│   │   │   ├── lib/          # Clientes y utilidades (api-client, env)
│   │   │   ├── utils/        # Utilidades puras (formatters, errors)
│   │   │   └── types/        # Tipos autogenerados y manuales de TypeScript
│   │   ├── public/
│   │   └── vite.config.ts
│   │
│   ├── api-rust/             # Backend — Rust (Axum) + SQLx + PostgreSQL
│   │   ├── src/
│   │   │   ├── http.rs       # Rutas, validación y registro con `routes!`
│   │   │   ├── *_service.rs  # Lógica de negocio
│   │   │   ├── *_repository.rs # SQL y persistencia a BD
│   │   │   ├── openapi.rs    # Esquemas del contrato
│   │   │   └── main.rs       # Entrada: servidor, `--migrate` y `--openapi`
│   │   └── migrations/       # Migraciones SQL: NNNN_nombre.up.sql y .down.sql
│   ├── cli/                  # CLI `glyphlog` — consola + skill para agentes (apps/cli)
│   └── mcp/                  # Servidor MCP `glyphlog-mcp` — conecta chats a la API (apps/mcp)
│
├── packages/
│   └── api-client/           # Cliente HTTP tipado de la API, compartido por CLI y MCP
│
├── docs/
│   ├── architecture/         # Documentación de diseño y decisiones técnicas (ADRs)
│   └── tasks/                # Tareas del backlog y guías de configuración
│
├── memory-bank/              # Contexto persistente para desarrollo asistido por IA
│   ├── project-context.md    # Estado actual y alcance del proyecto
│   ├── decisions.md          # Historial de decisiones de arquitectura (ADRs)
│   └── patterns.md           # Patrones de desarrollo y convenciones
│
├── docker-compose.yml        # Stack local: PostgreSQL, API, nginx y Vite
├── turbo.json                # Configuración de Turborepo
├── pnpm-workspace.yaml       # Configuración de pnpm workspaces
├── AGENTS.md                 # Guía para asistentes IA
└── README.md
```

---

## ✅ Requisitos Previos

Asegúrate de tener instaladas las siguientes herramientas antes de continuar:

| Herramienta    | Versión mínima | Verificar                |
| -------------- | -------------- | ------------------------ |
| Node.js        | 20.19+ o 22.12+ | `node --version`         |
| pnpm           | >= 9           | `pnpm --version`         |
| Docker         | >= 24          | `docker --version`       |
| Docker Compose | >= 2.20        | `docker compose version` |
| Rust           | 1.99 (opcional: sin él, `scripts/migration/cargo.sh` usa Docker) | `cargo --version` |
| Git            | >= 2.40        | `git --version`          |

---

## 🚀 Instalación y Setup

### 1. Clonar el repositorio

```bash
git clone https://github.com/marmedsan6/GlyphLog.git
cd GlyphLog
```

### 2. Instalar dependencias del monorepo

```bash
pnpm install
```

### 3. Configurar variables de entorno

```bash
# Variables del frontend
cp apps/web/.env.example apps/web/.env.local

# Variables del backend (el servicio `api` las lee de aquí)
cp apps/api/.env.example apps/api/.env
```

Edita los archivos `.env` con tus valores locales. Consulta los comentarios dentro de cada archivo para más información.

### 4. Levantar los servicios con Docker Compose

```bash
# Aplica el esquema y arranca el stack local
docker compose run --rm --build migrations
docker compose up -d --build --remove-orphans
```

Verifica que los servicios estén corriendo:

```bash
docker compose ps
```

La web queda en `http://localhost:5173` y la API en `http://localhost:8000`, a través de nginx. Para trabajar con Vite en el host, con los contenedores arriba: `docker compose stop web` y `pnpm --filter web dev`. Las migraciones las aplica el servicio `migrations` con la misma imagen que la API; el servidor no migra al arrancar (ADR-027).

---

## ⚡ Comandos Disponibles

### Turborepo (desde la raíz)

| Comando                 | Descripción                                          |
| ----------------------- | ---------------------------------------------------- |
| `pnpm --filter web dev` | Servidor de desarrollo de la web (Vite)              |
| `pnpm build`            | Compila todos los paquetes para producción           |
| `pnpm lint`             | Ejecuta el linter en todos los paquetes              |
| `pnpm test`             | Ejecuta los tests en todos los paquetes              |
| `pnpm clean`            | Elimina los artefactos de build (`dist/`, `.turbo/`) |

### Docker Compose

| Comando                         | Descripción                                         |
| ------------------------------- | --------------------------------------------------- |
| `docker compose up -d postgres` | Levanta solo PostgreSQL en segundo plano            |
| `docker compose down`           | Detiene y elimina los contenedores de base de datos |
| `docker compose logs -f`        | Muestra los logs en tiempo real                     |
| `docker compose ps`             | Lista el estado de los servicios                    |

---

## 🗺️ Roadmap

### ✅ Fase 0 — Setup

- [x] Definición de arquitectura y stack
- [x] Configuración del monorepo con Turborepo
- [x] Estructura base del proyecto
- [x] Docker Compose con PostgreSQL
- [x] Scaffolding inicial de `apps/web` y `apps/api`
- [x] CI básico

### ✅ Fase 1 — MVP

- [x] Registro e inicio de sesión local (JWT)
- [x] Google OAuth: integración en frontend y backend (popup consent screen)
- [x] CRUD completo de entradas: anime, manga, videojuego (incluyendo campos opcionales)
- [x] Subida, actualización y eliminación de imágenes de portada
- [x] Colección con «Sigue por aquí», secciones por estado, selección múltiple y edición en el sitio con «Deshacer»

### 🔲 Fase 2 — Progreso (Próxima)

- [ ] Tracking de progreso detallado (episodio actual, capítulo, horas de juego)
- [ ] Historial de actualizaciones por entrada

### 🔲 Fase 3 — Enriquecimiento

- [ ] Tags y categorías personalizadas
- [ ] Reseñas privadas y valoraciones avanzadas

### 🔲 Fase 4 — Mejoras UX & Analytics

- [ ] Estadísticas personales (dashboard visual de consumo)
- [ ] Exportación completa de datos de la colección

---

## 📐 Decisiones Técnicas

Las decisiones de arquitectura del proyecto están documentadas como ADRs (Architecture Decision Records) en [`docs/architecture/`](./docs/architecture/).

Resumen de las decisiones más relevantes:

- **SPA en lugar de SSR**: la aplicación es de uso personal y no requiere SEO, por lo que una SPA con React + Vite es suficiente y más sencilla de desplegar estáticamente.
- **Rust (Axum + SQLx) en lugar de FastAPI**: un binario único sin runtime ni entorno virtual, el SQL visible en los repositorios y el contrato OpenAPI generado desde el propio código (ADR-019, ADR-028).
- **PostgreSQL sobre SQLite**: la misma base de datos en desarrollo y en producción evita inconsistencias, y ofrece enums nativos y UUID.
- **Monorepo con Turborepo**: facilita la gestión de dependencias compartidas y la ejecución de tareas en paralelo a medida que el proyecto crece.

---

## 🤖 Trabajo con IA

Resumen de las herramientas para agentes IA en el proyecto:

- [`AGENTS.md`](./AGENTS.md): instrucciones y convenciones para agentes IA que trabajen en el proyecto (convenciones de código, arquitectura).
- [`memory-bank/`](./memory-bank/): contexto persistente del proyecto (brief, contexto técnico, decisiones activas, progreso) para mantener coherencia entre sesiones de trabajo con IA.

Si utilizas un agente IA en este proyecto, lee `AGENTS.md` primero.

---

## 📄 Licencia

Este proyecto está bajo la licencia [MIT](./LICENSE).

---

<p align="center">
  Hecho con ☕ por <a href="https://github.com/marmedsan6">mariobox</a>
</p>
