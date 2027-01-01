# Arquitectura del Frontend

## Stack

| Tecnología | Versión | Rol |
|---|---|---|
| React | 18 | Librería UI principal, renderizado basado en componentes |
| Vite | 8.x | Bundler y servidor de desarrollo (HMR) |
| TypeScript | 5.x | Tipado estático en todo el código |
| Tailwind CSS | 3.x | Utilidades CSS, diseño responsive |
| shadcn/ui | — | Componentes UI accesibles y estilizables sobre Radix UI |
| React Router | 7.x | Navegación client-side (SPA) |
| TanStack Query | 5.x | Server state: caché, sincronización e invalidación |
| Zustand | 5.x | Estado global de UI (auth, tema) |
| React Hook Form | 7.x | Formularios no controlados (eficiencia de re-render) |
| Zod | 4.x | Validación declarativa de formularios y contratos |
| Axios | 1.x | Cliente HTTP centralizado con interceptores |
| recharts | 3.x | Gráficos para estadísticas |
| react-easy-crop | 6.x | Recorte de portadas con zoom/arrastre |
| reicon-react | 1.x | Iconos SVG (tema toggle, ADR-007) |
| lucide-react | 0.x | Iconos principal de la app |

---

## Estructura de carpetas

```
apps/web/src/
├── components/
│   ├── ui/          # Componentes generados por shadcn/ui — no modificar directamente
│   └── shared/      # Componentes del dominio de GlyphLog (ContinueCard, CoverCard, etc.)
├── pages/           # Una carpeta/archivo por ruta. Orquestan componentes y hooks
├── hooks/           # Custom hooks reutilizables (lógica sin UI)
├── services/        # Funciones de llamada a la API (axios)
├── stores/          # Stores de Zustand (auth, theme)
├── types/           # Interfaces y tipos TypeScript compartidos
├── utils/           # Funciones puras de utilidad (formatters, validators, etc.)
└── lib/             # Configuración de librerías externas (queryClient, axios instance, etc.)
```

---

## Convenciones de componentes React

### Functional components siempre

```tsx
// ✅ Correcto
export function EntryCard({ entry }: EntryCardProps) {
  return <div>{entry.title}</div>;
}

// ❌ Evitar — class components y default exports anónimos
export default class EntryCard extends React.Component { ... }
export default ({ e }: any) => <div>{e.title}</div>;
```

### Props tipadas con interface de TypeScript

```tsx
interface EntryCardProps {
  entry: Entry;
  onDelete?: (id: string) => void;
}

export function EntryCard({ entry, onDelete }: EntryCardProps) { ... }
```

### Named exports para todos los componentes

```tsx
// ✅
export function CreateEntryForm() { ... }

// ❌
export default function CreateEntryForm() { ... }
```

### shadcn/ui para componentes base

Los componentes de `src/components/ui/` son generados por `shadcn/ui` y no deben modificarse directamente. Para personalizar su comportamiento, crea un componente wrapper en `src/components/shared/`.

---

## Gestión de estado

| Tipo de estado | Solución | Justificación |
|---|---|---|
| Estado local de componente | `useState` | Simple para lógica interna local |
| Estado global de UI / Auth | **Zustand** | `auth.store.ts` y `theme.store.ts` centralizan estado sin re-renders innecesarios (selectores reactivos) |
| Server state (datos de la API) | TanStack Query | Caché, loading/error states, invalidación automática |

Se prefiere Zustand y TanStack Query sobre Context API o Redux. Los formularios usan **React Hook Form + Zod** (`entry-form-schema.ts`) para evitar re-renders por tecla y validar declarativamente.

---

## Routing

Configurado con **React Router v7** en modo browser history (`createBrowserRouter`). `RouterProvider` lleva
`useTransitions={false}`: borrar la cuenta cambia de página y cierra la sesión en el mismo pintado (ADR-039).

### Rutas principales

| Ruta | Componente | Acceso |
|---|---|---|
| `/` | `HomePage` | Público — redirige a `/collection` si autenticado |
| `/login` | `LoginPage` | Público |
| `/register` | `RegisterPage` | Público |
| `/collection` | `CollectionPage` | Protegida |
| `/entries/new` | `CreateEntryPage` | Protegida |
| `/entries/:id` | `EntryDetailPage` | Protegida |
| `/profile` | `ProfilePage` | Protegida |
| `/profile/simkl` | `SimklPage` | Protegida — también es la dirección de vuelta de Simkl |
| `/recommendations` | `RecommendationsPage` | Protegida |
| `/chat` | `ChatPage` | Protegida |
| `/stats` | `StatsPage` | Protegida |

Las rutas protegidas están envueltas en un componente `ProtectedRoute` que verifica la sesión activa.

---

## Ficha de entrada

`/entries/:id` vive en `src/pages/entry-detail/` y separa dos cosas: el seguimiento, que se guarda en la entrada, y lo que los catálogos saben de la obra, que llega aparte y puede fallar sin romper nada.

Las secciones son pestañas y la activa se guarda en la dirección, así que se puede enlazar una concreta: `?tab=resumen|seguimiento|episodios|duracion|datos|relacionado|historial`. «Seguimiento» solo existe en móvil, por debajo de 768 px; en escritorio ese panel va siempre a la izquierda y la pestaña no aparece. Una pestaña sin contenido tampoco se muestra, salvo la pedida en la dirección mientras se carga.

El estado del catálogo viene de `useEntryDetails` (`GET /entries/{id}/details`): un minuto de validez, sin reintentos. Si la obra ha crecido, la API ya ha subido el total de la entrada y el hook invalida la entrada para que se vea. `useLinkEntry` vincula con una obra concreta.

| Fichero | Rol |
|---|---|
| `entry-detail.page.tsx` | Ruta: carga la entrada y resuelve guardado, borrado y corrección |
| `entry-detail-view.tsx` | Cabecera, pestañas y el panel de la activa |
| `entry-tabs.ts` | Pestañas disponibles, etiquetas y cuál está activa |
| `summary-tab.tsx` | Sinopsis, notas de cada fuente, próximo episodio, dónde verla y enlaces |
| `episodes-tab.tsx`, `next-episode.tsx` | Rejilla de episodios y cuenta atrás del siguiente |
| `playtime-tab.tsx` | Horas de juego por estilo |
| `data-tab.tsx`, `detail-block.tsx` | Datos y reparto; cada bloque con su fuente |
| `related-tab.tsx` | Obras relacionadas y si ya están en la biblioteca |
| `catalog-notice.tsx` | Aviso de fuente caída o entrada sin vincular |
| `catalog-link-dialog.tsx` | Diálogo para vincular la entrada con una obra del catálogo |
| `total-offer.tsx` | Oferta de usar el total del catálogo, sin cambiarlo por su cuenta |

Las pestañas usan `components/shared/tabs.tsx`, con el patrón de teclado de la WAI (`Tabs`, role `tablist`). `useMediaQuery` decide móvil o escritorio y `useNow` alimenta las cuentas atrás.

### Series y películas

`entry.seasons` trae las temporadas de la serie con sus episodios y los emitidos, y `utils/series-progress.ts` convierte el único número del progreso en «T2, ep. 3 de 10» y en la etiqueta de cada episodio. La rejilla de `episodes-tab.tsx` se pinta por temporadas; una película no la lleva, porque su total es 1. Si el catálogo anuncia una temporada nueva de una serie completada, `summary-tab.tsx` avisa de ella y el estado no cambia. Los estados de una película son «Planeo ver», «Vista» y «Abandonada» (`utils/entry-labels.ts`). Las portadas y los fondos de Trakt llegan por la ruta firmada de la API (ADR-036), así que la web los pinta como cualquier otra portada.

---

## Conexión con Simkl

La conexión con Simkl es opcional y vive en `src/pages/simkl/`. `SimklCard`, en el perfil, no se pinta si el servidor no ofrece la integración (`available` falso), así que una instancia sin Simkl no deja un hueco roto.

`/profile/simkl` es la página de ajustes y, a la vez, la dirección de retorno que se registra en Simkl. Si la dirección trae `code`, se canjea una sola vez con `useFinishSimkl` y los parámetros se borran del historial con `replace`: el código no se queda en la barra ni al volver atrás, y un `error=access_denied` se cuenta como permiso denegado, no como fallo del servidor.

| Fichero | Rol |
|---|---|
| `simkl.page.tsx` | Ruta: vuelta del permiso, estado de la conexión y ajustes |
| `simkl-import.tsx` | Vista previa de lo que se traería, choques con lo que ya existe y confirmación |
| `hooks/useSimkl.ts`, `services/simkl.service.ts` | Consultas y mutaciones de la conexión |

Traer la lista no toca la biblioteca hasta que se confirma: la vista previa separa lo que se añade, lo que entra en conflicto y lo que se queda fuera. Trae anime, series y películas, y cada obra lleva su tipo con `TYPE_LABELS`, tanto en lo que se añade como en los choques, que se identifican por el `entry_id` de la entrada y permiten elegir cuál toma el estado de Simkl. Si la lista es larga, la respuesta trae `remaining`, las series y películas que aún no se han buscado en el catálogo: la página avisa y propone volver a pedir la lista pasados unos minutos.

---

## Llamadas a la API

### Patrón service layer

Todas las llamadas HTTP se centralizan en `src/services/`. Los componentes y hooks nunca usan `fetch` o `axios` directamente.

```typescript
// src/services/entry.service.ts
import { apiClient } from "@/lib/api-client";
import type { EntryCreate, EntryResponse, PaginatedEntryResponse } from "@/types";

export async function getEntries(params?: EntryListParams): Promise<PaginatedEntryResponse> {
  const response = await apiClient.get<PaginatedEntryResponse>("/entries/", { params });
  return response.data;
}
```

Los hooks de TanStack Query consumen estos servicios:

```typescript
// src/hooks/useEntries.ts
import { useQuery } from "@tanstack/react-query";
import { getEntries } from "@/services/entry.service";

export function useEntries(params?: EntryListParams) {
  return useQuery({
    queryKey: ["entries", params],
    queryFn: () => getEntries(params),
  });
}
```

---

## Variables de entorno

| Variable | Descripción | Ejemplo |
|---|---|---|
| `VITE_API_URL` | URL base de la API REST para axios | `http://localhost:8000/api/v1` |
| `VITE_API_BASE_URL` | URL base sin prefijo (recursos estáticos) | `http://localhost:8000` |
| `VITE_GOOGLE_CLIENT_ID` | Client ID de Google Console (opcional) | `123456-abcdef.apps.googleusercontent.com` |

Las variables de Vite deben tener prefijo `VITE_`. Se definen en `.env.local` (no commiteado) y `.env.example` (commiteado como referencia).
