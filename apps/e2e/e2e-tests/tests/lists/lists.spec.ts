import { test, expect } from '@playwright/test';
import { EntryDetailPage } from '../../page-objects/EntryDetailPage';
import { ListsPage } from '../../page-objects/ListsPage';
import { createTestUserAndLogin } from '../../utils/auth-helper';
import { createEntryViaApi } from '../../utils/helpers';

/**
 * Listas propias: crear, editar y borrar, y cómo lo ven «Mis listas» y la ficha.
 */

test.describe('Mis listas', () => {
  test('should rename a list and show the new name everywhere', async ({ page }) => {
    // ARRANGE — una lista que llena la persona, con una obra añadida desde su ficha
    const { token } = await createTestUserAndLogin(page);
    const entry = await createEntryViaApi(page, token, { title: 'E2E Lista', type: 'game' });
    const lists = new ListsPage(page);
    await lists.create('Invierno', 'La lleno yo');
    await expect(lists.heading).toHaveText('Invierno');
    await page.goto(`/entries/${entry.id}`);
    const addToList = page.getByRole('button', { name: 'Añadir a lista' });
    await addToList.click();
    const option = (name: string) => page.getByRole('menuitemcheckbox', { name });
    await option('Invierno').click();
    await expect(option('Invierno')).toBeChecked();
    await page.keyboard.press('Escape');

    // ACT
    await page.getByRole('link', { name: 'Mis listas' }).click();
    await lists.listCard('Invierno').click();
    await lists.editLink.click();
    await expect(lists.nameInput).toHaveValue('Invierno');
    await expect(lists.kindButton('Se llena sola')).toHaveCount(0);
    await lists.nameInput.fill('Verano');
    await lists.saveButton.click();

    // ASSERT — la lista, «Mis listas» y la ficha, sin recargar la página
    await expect(lists.heading).toHaveText('Verano');
    await expect(lists.works).toHaveCount(1);
    await page.getByRole('link', { name: 'Mis listas' }).first().click();
    await expect(lists.listCard('Verano')).toContainText('1 obra');
    await lists.listCard('Verano').click();
    await lists.works.first().click();
    await addToList.click();
    await expect(option('Verano')).toBeChecked();
    await expect(option('Invierno')).toHaveCount(0);
  });

  test('should change the filters of an automatic list', async ({ page }) => {
    // ARRANGE
    const { token } = await createTestUserAndLogin(page);
    await createEntryViaApi(page, token, { title: 'E2E Ocho', type: 'game', rating: 8 });
    await createEntryViaApi(page, token, { title: 'E2E Diez', type: 'game', rating: 10 });
    const lists = new ListsPage(page);
    await lists.create('Notas altas', 'Se llena sola');
    await expect(lists.works).toHaveCount(2);

    // ACT
    await lists.editLink.click();
    await lists.filter('Nota mínima').selectOption('9');
    await expect(page.getByText('Ahora mismo entra 1 obra')).toBeVisible();
    await lists.saveButton.click();

    // ASSERT
    await expect(page.getByText('1 obra. Se rellena sola: nota de 9 o más')).toBeVisible();
    await expect(lists.works).toHaveCount(1);
    await expect(lists.works).toContainText('E2E Diez');
  });

  test('should ask before deleting a list and keep its works', async ({ page }) => {
    // ARRANGE
    const { token } = await createTestUserAndLogin(page);
    const entry = await createEntryViaApi(page, token, { title: 'E2E Queda', type: 'game' });
    const lists = new ListsPage(page);
    await lists.create('Para borrar', 'Se llena sola');
    await expect(lists.works).toHaveCount(1);

    // ACT — cancelar no la borra
    await lists.deleteButton.click();
    await expect(lists.deleteDialog).toContainText('Para borrar');
    await expect(lists.deleteDialog).toContainText('Las obras siguen en tu colección.');
    await lists.deleteDialog.getByRole('button', { name: 'Cancelar' }).click();
    await expect(lists.heading).toHaveText('Para borrar');
    await lists.deleteButton.click();
    await lists.deleteDialog.getByRole('button', { name: 'Borrar lista' }).click();

    // ASSERT
    await expect(page).toHaveURL('/lists');
    await expect(lists.listCard('Favoritas')).toBeVisible();
    await expect(lists.listCard('Para borrar')).toHaveCount(0);
    const detail = new EntryDetailPage(page);
    await detail.navigate(entry.id);
    await expect(detail.title).toHaveText('E2E Queda');
  });

  test('should show the heart and «Añadir a lista» without scrolling', async ({ page }) => {
    const { token } = await createTestUserAndLogin(page);
    const entry = await createEntryViaApi(page, token, { title: 'E2E Ficha', progressTotal: 12 });
    for (const viewport of [
      { width: 1366, height: 768 },
      { width: 390, height: 844 },
    ]) {
      await page.setViewportSize(viewport);
      await page.goto(`/entries/${entry.id}`);
      for (const name of ['Añadir a favoritas', 'Añadir a lista']) {
        await expect(page.getByRole('button', { name })).toBeInViewport({ ratio: 1 });
      }
    }
  });
});
