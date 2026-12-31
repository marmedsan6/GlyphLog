import { test, expect } from '@playwright/test';

/**
 * Acceptance tests de páginas públicas y de error.
 *
 * - /privacy: página pública de privacidad (sin autenticación).
 * - /terms: condiciones de uso (sin autenticación), enlazadas desde el registro.
 * - cualquier ruta desconocida: página 404 con enlace de vuelta al inicio.
 */

test.describe('Public pages', () => {
  test('should show the privacy page without authentication', async ({ page }) => {
    // ACT
    await page.goto('/privacy');

    // ASSERT
    await expect(
      page.getByRole('heading', { name: 'Privacidad de GlyphLog', exact: true })
    ).toBeVisible();
    // La ficha de Chrome Web Store apunta aquí: la extensión conserva su sección.
    await expect(page.getByRole('heading', { name: 'Extensión GlyphLog Companion' })).toBeVisible();
    await expect(page.getByRole('heading', { name: 'Qué datos se tratan' })).toBeVisible();
    await expect(page.getByRole('heading', { name: 'Dónde se guarda' })).toBeVisible();
  });

  test('should reach the terms from the register page without authentication', async ({ page }) => {
    // ACT
    await page.goto('/register');
    await expect(page.getByText(/aceptas las condiciones de uso/)).toBeVisible();
    await page.getByRole('link', { name: 'Condiciones de uso' }).click();

    // ASSERT
    await expect(page).toHaveURL('/terms');
    await expect(page.getByRole('heading', { name: 'Condiciones de uso' })).toBeVisible();
  });

  test('should show the 404 page for unknown routes and navigate back home', async ({ page }) => {
    // ACT
    await page.goto('/ruta-que-no-existe-123');

    // ASSERT
    await expect(page.getByText('404')).toBeVisible();
    await expect(page.getByRole('heading', { name: 'Página no encontrada' })).toBeVisible();

    // ACT — volver al inicio desde el enlace
    await page.getByRole('link', { name: 'Volver al inicio' }).click();

    // ASSERT
    await expect(page).toHaveURL('/');
  });
});
