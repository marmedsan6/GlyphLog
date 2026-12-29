import { test, expect } from '@playwright/test';
import { CollectionPage } from '../../page-objects/CollectionPage';
import { createTestUserAndLogin } from '../../utils/auth-helper';
import { createEntryViaApi } from '../../utils/helpers';

/**
 * Filtro por estado de la biblioteca.
 *
 * Sin filtro la colección se agrupa en «Sigue por aquí» y una sección plegable
 * por estado. Con `?status=` manda un solo estado, y el estado vive en la URL
 * para poder compartir o recargar la vista.
 */

test.describe('Filtro por estado', () => {
  test('should show only the chosen status and keep it in the URL', async ({ page }) => {
    // ARRANGE — una entrada en curso y otra terminada
    const { token } = await createTestUserAndLogin(page);
    await createEntryViaApi(page, token, { title: 'E2E En curso' });
    await createEntryViaApi(page, token, { title: 'E2E Terminada', status: 'completed' });

    const collectionPage = new CollectionPage(page);
    await collectionPage.navigate();

    // ACT
    await collectionPage.filterByStatus('completed');

    // ASSERT — el estado queda en la dirección y la vista muestra solo ese estado
    await expect(page).toHaveURL(/\/collection\?status=completed$/);
    await expect(collectionPage.statusFilter).toHaveValue('completed');
    await expect(page.getByRole('heading', { name: /^Completado/ })).toBeVisible();
    await expect(page.getByText('E2E Terminada')).toBeVisible();
    await expect(page.getByText('E2E En curso')).toHaveCount(0);
  });

  test('should offer every status when the chosen one is empty', async ({ page }) => {
    // ARRANGE — el usuario no tiene nada abandonado
    const { token } = await createTestUserAndLogin(page);
    await createEntryViaApi(page, token, { title: 'E2E En curso' });

    // ACT — enlace directo a un estado vacío
    await page.goto('/collection?status=dropped');

    // ASSERT
    await expect(page.getByText('No tienes entradas en «Abandonado».')).toBeVisible();
    await page.getByRole('button', { name: 'Ver todos los estados' }).click();

    // ASSERT — quitar el filtro devuelve la biblioteca agrupada
    await expect(page).toHaveURL(/\/collection$/);
    await expect(page.getByRole('heading', { name: 'Sigue por aquí' })).toBeVisible();
    await expect(page.getByText('E2E En curso')).toBeVisible();
  });

  test('should keep the status filter when the page is reloaded', async ({ page }) => {
    // ARRANGE
    const { token } = await createTestUserAndLogin(page);
    await createEntryViaApi(page, token, { title: 'E2E Terminada', status: 'completed' });

    // ACT — la dirección trae el filtro y se recarga
    await page.goto('/collection?status=completed');
    await page.reload();

    // ASSERT
    const collectionPage = new CollectionPage(page);
    await expect(collectionPage.statusFilter).toHaveValue('completed');
    await expect(page.getByRole('heading', { name: /^Completado/ })).toBeVisible();
    await expect(page.getByText('E2E Terminada')).toBeVisible();
  });
});
