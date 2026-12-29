import { test, expect } from '@playwright/test';
import { CreateEntryPage } from '../../page-objects/CreateEntryPage';
import { EntryDetailPage } from '../../page-objects/EntryDetailPage';
import { createTestUserAndLogin } from '../../utils/auth-helper';
import { createEntryViaApi, getEntryViaApi } from '../../utils/helpers';

/**
 * Acceptance tests para el progreso (RF-3).
 * Cubre configurar total al crear y cambiar el seguimiento en la ficha.
 */

test.describe('Progress', () => {
  test('should configure progress total when creating an entry', async ({ page }) => {
    // ARRANGE — autenticar y navegar a crear entrada
    await createTestUserAndLogin(page);
    const createPage = new CreateEntryPage(page);
    await createPage.navigate();

    const title = `E2E Progress ${Date.now()}`;

    // ACT — crear anime con total de 12 episodios
    await createPage.createEntry({ title, type: 'anime', progressTotal: 12 });

    // ASSERT — redirige a colección con la entrada creada
    await expect(page).toHaveURL('/collection');
    await expect(page.getByRole('link', { name: title })).toBeVisible();
  });

  test('should write progress in place and reject values over the total', async ({ page }) => {
    // ARRANGE
    const { token } = await createTestUserAndLogin(page);
    const entry = await createEntryViaApi(page, token, {
      title: 'E2E Progress Update',
      progressTotal: 12,
    });

    const detailPage = new EntryDetailPage(page);
    await detailPage.navigate(entry.id);
    await expect(detailPage.progressInput).toHaveValue('0');

    // ACT / ASSERT — por encima del total no se guarda
    await detailPage.setProgress('15');
    await expect(detailPage.progressError).toHaveText('No puede superar 12');

    // ACT — llegar al total
    await detailPage.setProgress('12');

    // ASSERT — sin catálogo no se completa sola: se ofrece completarla
    await detailPage.tracking.getByRole('button', { name: 'Marcar como completada' }).click();
    await expect(detailPage.statusButton('Completado')).toHaveAttribute('aria-pressed', 'true');
    await expect
      .poll(async () => (await getEntryViaApi(page, token, entry.id)).current_progress)
      .toBe(12);
  });

  test('should keep the notes when leaving or reloading right after writing', async ({ page }) => {
    // ARRANGE
    const { token } = await createTestUserAndLogin(page);
    const entry = await createEntryViaApi(page, token, { title: 'E2E Notas' });
    const detailPage = new EntryDetailPage(page);
    await detailPage.navigate(entry.id);

    // ACT — escribir y salir sin esperar
    await detailPage.notesInput.fill('Antes de salir');
    await detailPage.backButton.click();

    // ASSERT
    await expect
      .poll(async () => (await getEntryViaApi(page, token, entry.id)).notes)
      .toBe('Antes de salir');

    // ACT — escribir y recargar sin esperar
    await detailPage.navigate(entry.id);
    await detailPage.notesInput.fill('Antes de recargar');
    await page.reload();

    // ASSERT
    await expect(detailPage.notesInput).toHaveValue('Antes de recargar');
  });
});
