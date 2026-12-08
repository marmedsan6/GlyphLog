import { test, expect } from '@playwright/test';
import { ImportPage } from '../../page-objects/ImportPage';
import { createTestUserAndLogin } from '../../utils/auth-helper';

/**
 * Acceptance test de validación del wizard de importación (RF-5).
 *
 * El frontend exige al menos 10 caracteres antes de llamar a
 * POST /import/parse: con menos muestra un toast de error y no se gasta
 * una llamada al LLM.
 */

test.describe('Import — validación', () => {
  test('should show an error toast and not call the API when content is too short', async ({
    page,
  }) => {
    // ARRANGE — autenticar y espiar el endpoint de parseo
    await createTestUserAndLogin(page);
    let parseCalled = false;
    await page.route('**/api/v1/import/parse', (route) => {
      parseCalled = true;
      void route.fulfill({
        status: 200,
        contentType: 'application/json',
        body: JSON.stringify({ entries: [], warnings: [] }),
      });
    });

    const importPage = new ImportPage(page);
    await importPage.navigate();

    // ACT — paso 1 → paso 2 y pegar un contenido insuficiente (< 10 caracteres)
    await importPage.selectSourceMyAnimeList();
    await importPage.continueToPaste();
    await importPage.pasteContent('abc');
    await importPage.parse();

    // ASSERT — toast de error visible, seguimos en el paso 2 y no hubo llamada
    await expect(page.getByText('Contenido insuficiente', { exact: true })).toBeVisible();
    await expect(importPage.parseButton).toBeVisible();
    await expect(importPage.previewHeading).toHaveCount(0);
    expect(parseCalled).toBe(false);
  });
});
