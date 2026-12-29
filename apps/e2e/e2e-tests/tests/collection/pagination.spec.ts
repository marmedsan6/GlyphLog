import { test, expect } from '@playwright/test';
import { CollectionPage } from '../../page-objects/CollectionPage';
import { createTestUserAndLogin } from '../../utils/auth-helper';
import { createEntriesViaApi } from '../../utils/helpers';

/**
 * La colección carga por tandas: 6 en «Sigue por aquí» y 30 por sección plegable.
 */

test.describe('Cargas de la colección', () => {
  test('should show six entries in progress and the rest on demand', async ({ page }) => {
    // ARRANGE
    const { token } = await createTestUserAndLogin(page);
    await createEntriesViaApi(page, token, 8, { titlePrefix: 'E2E Curso' });

    const collectionPage = new CollectionPage(page);
    // Un enlace antiguo con página no debe romper nada.
    await page.goto('/collection?page=2');

    await expect(collectionPage.entryCount).toHaveText(/8 entradas/);
    await expect(collectionPage.entryCards).toHaveCount(6);

    // ACT
    await collectionPage.showRemainingButton.click();

    // ASSERT
    await expect(collectionPage.entryCards).toHaveCount(8);
    await expect(collectionPage.showRemainingButton).toHaveCount(0);
  });

  test('should load more in a long section and remember it folded', async ({ page }) => {
    // ARRANGE — una sección con más de una tanda
    const { token } = await createTestUserAndLogin(page);
    await createEntriesViaApi(page, token, 31, { titlePrefix: 'E2E Fin', status: 'completed' });

    const collectionPage = new CollectionPage(page);
    await collectionPage.navigate();
    await expect(collectionPage.entryCards).toHaveCount(30);

    // ACT
    await collectionPage.showMoreButton.click();
    await expect(collectionPage.entryCards).toHaveCount(31);

    // ACT — plegar y recargar
    await collectionPage.sectionToggle('Completado').click();
    await expect(collectionPage.entryCards).toHaveCount(0);
    await page.reload();

    // ASSERT
    await expect(collectionPage.sectionToggle('Completado')).toHaveAttribute(
      'aria-expanded',
      'false'
    );
    await expect(collectionPage.entryCards).toHaveCount(0);
  });

  test('should change the status of several entries at once', async ({ page }) => {
    // ARRANGE
    const { token } = await createTestUserAndLogin(page);
    await createEntriesViaApi(page, token, 3, { titlePrefix: 'E2E Lote' });

    const collectionPage = new CollectionPage(page);
    await collectionPage.navigate();

    // ACT
    await page.getByRole('button', { name: 'Seleccionar' }).click();
    await page.getByRole('checkbox', { name: 'E2E Lote 01' }).click();
    await page.getByRole('checkbox', { name: 'E2E Lote 02' }).click();
    await page.getByLabel('Cambiar el estado de las seleccionadas').selectOption('on_hold');

    // ASSERT
    await expect(collectionPage.sectionToggle('Pausado')).toHaveText(/2$/);
    await expect(collectionPage.entryCards).toHaveCount(3);
  });
});
