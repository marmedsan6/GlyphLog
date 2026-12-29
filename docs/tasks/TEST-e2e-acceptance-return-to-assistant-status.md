# [TEST] Ampliación acceptance tests E2E — vuelta tras login, asistente propio y filtro por estado (RF-12..RF-14)

> **Estado:** completada
> **Prioridad:** media
> **Dependencias:** `TEST-e2e-acceptance-tests.md` (suite base RF-0..RF-7) y `TEST-e2e-acceptance-progress-search.md` (RF-8..RF-11)

## Contexto

La suite E2E (`apps/e2e`) cubría hasta RF-11. Desde entonces entraron en producción funciones nuevas que no tenían test: volver a la página pedida después de iniciar sesión (PR #90), la página `/glyphai/connect` con tokens de asistente para el asistente propio (Claude Code, Codex u otro cliente MCP) y el filtro por estado de la biblioteca nueva (`?status=`), con su estado vacío y su persistencia en la URL.

## Objetivo

Añadir acceptance tests para esos tres recorridos con el mismo estilo que el resto de la suite: usuarios únicos por test, backend real, Page Objects y aserciones sobre lo que ve la persona.

## Especificación

**Spec:** [`docs/specs/SPEC-e2e-acceptance-tests.md`](../specs/SPEC-e2e-acceptance-tests.md) — ampliada con RF-12 (volver tras el login), RF-13 (GlyphAI con el asistente propio) y RF-14 (filtro por estado).

**Origen:**
- RF-12 — PR #90, `apps/web/src/lib/return-to.ts` y `components/shared/protected-route.tsx`.
- RF-13 — página `apps/web/src/pages/chat/glyphai-connect.page.tsx` y `components/shared/device-manager.tsx`.
- RF-14 — `apps/web/src/utils/library-params.ts` y `components/shared/library/library-filters.tsx`.

## Tareas técnicas

- [x] Page object `GlyphAiConnectPage` (cabecera, formulario del token, bloques de configuración y botones de copiar).
- [x] `CollectionPage.statusFilter` y `filterByStatus()`.
- [x] `ProfilePage.revokeButton`, `revokeDialog` y `confirmRevokeButton`.
- [x] Spec `auth/return-to.spec.ts` (RF-12): 4 tests.
- [x] Spec `chat/glyphai-connect.spec.ts` (RF-13): 2 tests.
- [x] Spec `collection/status-filter.spec.ts` (RF-14): 3 tests.
- [x] Actualizar la tabla de rutas de `apps/e2e/AGENTS.md` (faltaban `/glyphai/connect` y `/profile/simkl`, y sobraba `/stats`, que no existe).

## Criterios de aceptación

- ✅ Los 3 specs nuevos pasan en Chromium (9 tests) contra backend real con usuarios únicos.
- ✅ La suite completa en Chromium pasa: **107 passed, 1 skipped** (el de importación real, que exige `RUN_REAL_E2E=1` y Bedrock).
- ✅ `tsc --noEmit` del paquete `@glyphlog/e2e` sin errores.
- ✅ Sin `waitForTimeout`; selectores por rol, label o aria-label.
- ✅ Cada criterio de aceptación traza a la spec (RF-12..RF-14).

## Notas técnicas

- El token de asistente se crea contra la API real (`POST /api/v1/devices/assistant`); el test solo simula el clic del formulario en el primer caso y usa la API en el segundo para llegar directo a Perfil.
- `GET /api/v1/devices/` filtra `is_revoked IS FALSE`: tras revocar, el dispositivo desaparece de la lista y la pantalla muestra «No tienes ningún dispositivo emparejado.». El badge «Revocado» del componente no se llega a ver con el contrato actual.
- Con `?status=` y la colección totalmente vacía se muestra el estado vacío genérico («Tu estantería está vacía»); el aviso por estado («No tienes entradas en «Completado».») aparece cuando hay alguna entrada en otro estado. Los tests cubren los dos caminos.
- El test de copiar necesita `context.grantPermissions(['clipboard-read', 'clipboard-write'])`; el botón mantiene su `aria-label` y cambia el texto a «Copiado».
- La suite se ejecutó con un stack efímero: Postgres propio (5432 interno), API Rust desde `apps/api-rust` con `RATE_LIMIT_REGISTER=1000/minute`, y Vite en `:5173` con `VITE_API_URL=/api/v1` (proxy a `:8000`). Nada tocó los contenedores de producción.

## Archivos relevantes

- `apps/e2e/e2e-tests/tests/auth/return-to.spec.ts`
- `apps/e2e/e2e-tests/tests/chat/glyphai-connect.spec.ts`
- `apps/e2e/e2e-tests/tests/collection/status-filter.spec.ts`
- `apps/e2e/e2e-tests/page-objects/GlyphAiConnectPage.ts`
- `apps/e2e/e2e-tests/page-objects/CollectionPage.ts`
- `apps/e2e/e2e-tests/page-objects/ProfilePage.ts`
