import { test, expect, type Page } from '@playwright/test';
import { createTestUserAndLogin } from '../../utils/auth-helper';

/**
 * Conectar con Simkl (Perfil → Simkl).
 *
 * Se mockean la API de GlyphLog para Simkl y la página de permiso: el servidor de pruebas
 * no tiene cuenta de Simkl. Se valida el recorrido: ir a Simkl, volver, revisar e importar.
 */

const DISCONNECTED = {
  available: true,
  connected: false,
  can_write: false,
  send_changes: false,
  needs_reconnect: false,
  connected_at: null,
  last_import_at: null,
  unsent: 0,
};
const CONNECTED = {
  ...DISCONNECTED,
  connected: true,
  can_write: true,
  connected_at: '2026-12-29T10:00:00Z',
};

async function mockSimkl(page: Page, consentQuery: string) {
  let status: Record<string, unknown> = DISCONNECTED;
  const sent: Record<string, unknown> = {};

  await page.route('https://simkl.com/**', (route) => {
    const origin = new URL(page.url()).origin;
    return route.fulfill({
      contentType: 'text/html',
      body: `<a href="${origin}/profile/simkl?${consentQuery}">Volver a GlyphLog</a>`,
    });
  });
  await page.route('**/api/v1/integrations/simkl**', async (route) => {
    const request = route.request();
    const action = request.url().split('/integrations/simkl')[1] || request.method();
    if (action === '/authorize') {
      return route.fulfill({ json: { authorize_url: 'https://simkl.com/oauth2/authorize?a=1' } });
    }
    if (action === '/callback') {
      sent.callback = request.postDataJSON();
      status = CONNECTED;
    }
    if (action === '/preview') {
      return route.fulfill({
        json: {
          created: [
            {
              type: 'anime',
              external_id: '1',
              title: 'Cowboy Bebop',
              year: 1998,
              state: { status: 'completed', progress: 26, rating: 9 },
            },
            {
              type: 'movie',
              external_id: '1',
              title: 'Dune',
              year: 2021,
              state: { status: 'completed', progress: 1, rating: null },
            },
          ],
          conflicts: [
            {
              type: 'anime',
              external_id: '20',
              entry_id: '7f7ba7c6-0c3f-4d30-a86a-0f2ab0a5be11',
              title: 'Naruto',
              glyphlog: { status: 'watching', progress: 5, rating: 8 },
              simkl: { status: 'completed', progress: 220, rating: null },
            },
          ],
          unchanged: 4,
          skipped: [],
          remaining: 0,
        },
      });
    }
    if (action === '/import') {
      sent.import = request.postDataJSON();
      return route.fulfill({ json: { created: 2, updated: 1, kept: 0 } });
    }
    if (action === 'PATCH') status = { ...status, ...request.postDataJSON() };
    if (action === 'DELETE') {
      status = DISCONNECTED;
      return route.fulfill({ status: 204 });
    }
    return route.fulfill({ json: status });
  });
  return sent;
}

test.describe('Profile — Simkl', () => {
  test.beforeEach(async ({ page }) => {
    await createTestUserAndLogin(page);
  });

  test('should connect, review the list, import it and disconnect', async ({ page }) => {
    const sent = await mockSimkl(page, 'code=abc&state=xyz&iss=https%3A%2F%2Fsimkl.com');

    await page.goto('/profile?tab=ajustes');
    await page.getByRole('link', { name: 'Conectar con Simkl' }).click();
    await page.getByRole('button', { name: 'Conectar con Simkl' }).click();
    await page.getByRole('link', { name: 'Volver a GlyphLog' }).click();

    await expect(page.getByRole('heading', { name: 'Traer mi lista' })).toBeVisible();
    await expect(page).toHaveURL(/\/profile\/simkl$/);
    expect(sent.callback).toEqual({ code: 'abc', state: 'xyz', iss: 'https://simkl.com' });

    await page.getByRole('button', { name: 'Ver mi lista de Simkl' }).click();
    await page.getByText('Ver 2 títulos que se añaden').click();
    await expect(page.getByText('Película · Vista · sin nota')).toBeVisible();
    const conflict = page.getByRole('group', { name: 'Naruto' });
    await expect(conflict.getByRole('radio', { name: /GlyphLog/ })).toBeChecked();
    await conflict.getByText('Simkl', { exact: true }).click();
    await page.getByRole('button', { name: 'Añadir 2 y cambiar 1' }).click();
    await expect(page.getByText('Lista traída.')).toBeVisible();
    expect(sent.import).toEqual({ use_simkl: ['7f7ba7c6-0c3f-4d30-a86a-0f2ab0a5be11'] });

    const send = page.getByRole('checkbox', { name: /Enviar a Simkl/ });
    await send.click();
    await expect(send).toBeChecked();

    await page.getByRole('button', { name: 'Desconectar Simkl' }).click();
    await page.getByRole('button', { name: 'Desconectar', exact: true }).click();
    await expect(page.getByRole('button', { name: 'Conectar con Simkl' })).toBeVisible();
  });

  test('should explain a denied permission', async ({ page }) => {
    await mockSimkl(page, 'error=access_denied&state=xyz');

    await page.goto('/profile/simkl');
    await page.getByRole('button', { name: 'Conectar con Simkl' }).click();
    await page.getByRole('link', { name: 'Volver a GlyphLog' }).click();

    await expect(page.getByRole('alert')).toContainText('No has dado permiso en Simkl');
    await expect(page.getByRole('button', { name: 'Conectar con Simkl' })).toBeVisible();
  });
});
