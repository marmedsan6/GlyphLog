import { test, expect } from '@playwright/test';

/**
 * Acceptance tests de páginas públicas y de error.
 *
 * - /privacy: página pública de privacidad (sin autenticación).
 * - cualquier ruta desconocida: página 404 con enlace de vuelta al inicio.
 */

test.describe('Public pages', () => {
  test('should show the privacy page without authentication', async ({ page }) => {
    // ACT
    await page.goto('/privacy');

    // ASSERT
    await expect(
      page.getByRole('heading', { name: 'Privacidad de GlyphLog Companion' })
    ).toBeVisible();
    await expect(page.getByText('Qué datos se tratan')).toBeVisible();
    await expect(page.getByText('Dónde se guarda')).toBeVisible();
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
