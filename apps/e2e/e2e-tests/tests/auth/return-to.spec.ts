import { test, expect, type Page } from '@playwright/test';
import { AppLayout } from '../../page-objects/AppLayout';
import { LoginPage } from '../../page-objects/LoginPage';
import { createTestUserAndLogin, registerTestUser, type TestUser } from '../../utils/auth-helper';
import { createEntryViaApi } from '../../utils/helpers';

/**
 * Volver a la página pedida después de iniciar sesión.
 *
 * La ruta protegida guarda en sessionStorage (`glyphlog_return_to`) la página
 * que se pidió sin sesión y el login devuelve allí una sola vez. Un código de
 * autorización de Simkl no se guarda: basta con volver a la página.
 */

/** El registro deja puesta la cookie de sesión (ADR-033); aquí hace falta entrar sin ella. */
async function registerWithoutSession(page: Page): Promise<TestUser> {
  const user = await registerTestUser(page);
  await page.context().clearCookies();
  return user;
}

test.describe('Volver tras iniciar sesión', () => {
  test('should land on the collection filter asked for without a session', async ({ page }) => {
    // ARRANGE — usuario registrado, sin sesión en el navegador, con una entrada en curso
    const user = await registerWithoutSession(page);
    await createEntryViaApi(page, user.token, { title: 'E2E En curso' });

    // ACT — pedir una vista protegida con filtro
    await page.goto('/collection?status=completed');

    // ASSERT — sin sesión manda al login
    await expect(page).toHaveURL(/\/login$/);

    // ACT
    await new LoginPage(page).login(user.email, user.password);

    // ASSERT — vuelve a la colección con su filtro, no al inicio
    await expect(page).toHaveURL(/\/collection\?status=completed$/);
    await expect(page.getByLabel('Filtrar por estado')).toHaveValue('completed');
    await expect(page.getByText('No tienes entradas en «Completado».')).toBeVisible();
  });

  test('should land on the entry asked for without a session', async ({ page }) => {
    // ARRANGE
    const user = await registerWithoutSession(page);
    const entry = await createEntryViaApi(page, user.token, { title: 'E2E Vuelta' });

    // ACT
    await page.goto(`/entries/${entry.id}`);
    await expect(page).toHaveURL(/\/login$/);
    await new LoginPage(page).login(user.email, user.password);

    // ASSERT
    await expect(page).toHaveURL(new RegExp(`/entries/${entry.id}$`));
    await expect(page.getByRole('heading', { name: 'E2E Vuelta' })).toBeVisible();
  });

  test('should go home when the session was closed on purpose', async ({ page }) => {
    // ARRANGE — sesión abierta, así que la ruta no recuerda nada al salir
    const user = await createTestUserAndLogin(page);
    await page.goto('/collection');

    // ACT
    await new AppLayout(page).clickLogout();
    await expect(page).toHaveURL(/\/login$/);
    await new LoginPage(page).login(user.email, user.password);

    // ASSERT — no vuelve a la colección: nadie pidió esa página sin sesión
    await expect.poll(() => new URL(page.url()).pathname).toBe('/');
  });

  test('should drop the Simkl authorization code and come back to the page', async ({ page }) => {
    // ARRANGE
    const user = await registerWithoutSession(page);

    // ACT — la vuelta de Simkl trae un código de un solo uso en la URL
    await page.goto('/profile/simkl?code=abc&state=xyz');
    await expect(page).toHaveURL(/\/login$/);
    await new LoginPage(page).login(user.email, user.password);

    // ASSERT — vuelve a la página, sin el código en la dirección
    await expect(page).toHaveURL(/\/profile\/simkl$/);
  });
});
