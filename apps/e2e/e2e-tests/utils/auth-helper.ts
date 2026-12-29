import { Page } from '@playwright/test';
import { API_BASE_URL } from './test-config';

/**
 * Helper para autenticación en tests protegidos.
 *
 * Registra un usuario vía API y deja la sesión abierta en el contexto del
 * navegador. Así los tests de páginas protegidas (collection, profile, etc.) no
 * necesitan pasar por el flujo de UI de login.
 *
 * Cómo: el registro responde con la cookie de refresco `HttpOnly` y `page.request`
 * comparte las cookies con el contexto, así que la app la encuentra al arrancar y
 * se pide su propio token de acceso (ADR-033). Antes se inyectaba el token en
 * `sessionStorage`; el frontend ya no lo guarda ahí.
 *
 * Estrategia: email único con timestamp para no colisionar con la BD real.
 * Sin limpieza posterior (los tests usan emails únicos).
 */

export interface TestUser {
  email: string;
  password: string;
  token: string;
  recoveryCode: string;
}

/**
 * Registra un usuario único vía API y devuelve sus credenciales + token,
 * sin tocar el estado del navegador. Útil para el login por UI (donde el
 * propio formulario persiste el token).
 */
export async function registerTestUser(page: Page): Promise<TestUser> {
  // Sufijo aleatorio además del timestamp: con 6 workers en paralelo,
  // `Date.now()` puede colisionar en el mismo milisegundo y provocar 409.
  const random = Math.random().toString(36).slice(2, 8);
  const email = `e2e-${Date.now()}-${random}@example.com`;
  const password = 'TestPass123!';

  const response = await page.request.post(`${API_BASE_URL}/auth/register`, {
    data: { email, password },
  });

  if (!response.ok()) {
    const body = await response.text();
    throw new Error(`Failed to register test user: ${response.status()} ${body}`);
  }

  const { access_token, recovery_code } = await response.json();
  return { email, password, token: access_token, recoveryCode: recovery_code };
}

export async function createTestUserAndLogin(page: Page): Promise<TestUser> {
  const user = await registerTestUser(page);

  // Con la cookie ya puesta, basta con cargar la app: al arrancar pide su token
  // de acceso con la cookie de refresco.
  await page.goto('/');

  return user;
}
