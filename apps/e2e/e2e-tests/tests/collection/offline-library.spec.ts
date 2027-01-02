import { test, expect } from '@playwright/test';
import { createTestUserAndLogin } from '../../utils/auth-helper';
import { createEntryViaApi } from '../../utils/helpers';

/**
 * Abrir la app cuando el servidor no contesta (ADR-035).
 *
 * Se corta solo la API: el servidor de desarrollo no tiene service worker, así que
 * sin red de verdad no cargaría ni la página.
 */
test.describe('Biblioteca sin conexión', () => {
  test.beforeEach(async ({ page }) => {
    const user = await createTestUserAndLogin(page);
    await createEntryViaApi(page, user.token, { title: 'E2E Sin red' });
    const lastPage = page.waitForResponse((response) => response.url().includes('limit=100'));
    await page.goto('/collection');
    await lastPage;
    await expect
      .poll(() => page.evaluate(() => indexedDB.databases().then((all) => all.length)))
      .toBeGreaterThan(0);
    await page.waitForTimeout(500);
  });

  test('enseña la copia guardada y vuelve a la página pedida con la red', async ({ page }) => {
    // ACT — el servidor deja de contestar
    await page.route('**/api/v1/**', (route) => route.abort());
    await page.goto('/profile?tab=ajustes');

    // ASSERT
    await expect(page.getByRole('heading', { name: 'Tu biblioteca, sin conexión' })).toBeVisible();
    await expect(page.getByText('E2E Sin red')).toBeVisible();

    // ACT — vuelve
    await page.unroute('**/api/v1/**');
    await page.getByRole('button', { name: 'Reintentar' }).click();

    // ASSERT
    await expect(page).toHaveURL('/profile?tab=ajustes');
    await expect(page.getByText('Mi perfil', { exact: true })).toBeVisible();
  });

  test('sin sesión no queda copia que enseñar', async ({ page }) => {
    // ARRANGE — la sesión se cierra desde otro sitio: aquí solo falta la cookie
    await page.context().clearCookies();
    await page.goto('/collection');
    await expect(page).toHaveURL(/\/login$/);

    // ACT
    await page.route('**/api/v1/**', (route) => route.abort());
    await page.goto('/collection');

    // ASSERT
    await expect(page).toHaveURL(/\/login$/);
    await expect(page.getByText('E2E Sin red')).toHaveCount(0);
  });
});
