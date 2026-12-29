import { test, expect } from '@playwright/test';
import { CollectionPage } from '../../page-objects/CollectionPage';
import { createTestUserAndLogin } from '../../utils/auth-helper';
import { createEntryViaApi, getEntryViaApi } from '../../utils/helpers';

/**
 * «Sigue por aquí»: apuntar el siguiente episodio desde la biblioteca y deshacerlo.
 */

test.describe('Progreso desde la biblioteca', () => {
  test('should bring five entries in progress up to date with five taps', async ({ page }) => {
    // ARRANGE — cinco series en curso
    const { token } = await createTestUserAndLogin(page);
    const entries = [];
    for (const title of ['Serie Uno', 'Serie Dos', 'Serie Tres', 'Serie Cuatro', 'Serie Cinco']) {
      entries.push(await createEntryViaApi(page, token, { title, progressTotal: 12 }));
    }

    const collectionPage = new CollectionPage(page);
    await collectionPage.navigate();
    const titles = collectionPage.entryCards.getByRole('heading');
    await expect(titles).toHaveCount(5);
    const order = await titles.allTextContents();

    // ACT — un toque en cada una, sin abrir ninguna ficha
    for (const entry of entries) {
      await page.getByRole('button', { name: `Visto el 1: ${entry.title}` }).click();
    }

    // ASSERT — las cinco quedan guardadas, sin diálogos y sin cambiar de sitio
    for (const entry of entries) {
      await expect(page.getByRole('button', { name: `Visto el 2: ${entry.title}` })).toBeVisible();
      await expect
        .poll(async () => (await getEntryViaApi(page, token, entry.id)).current_progress)
        .toBe(1);
    }
    await expect(page.getByRole('alertdialog')).toHaveCount(0);
    await expect(titles).toHaveText(order);
    await expect(page).toHaveURL('/collection');
  });

  test('should undo five taps on the same entry with a single toast', async ({ page }) => {
    // ARRANGE
    const { token } = await createTestUserAndLogin(page);
    const entry = await createEntryViaApi(page, token, {
      title: 'E2E Cinco toques',
      progressTotal: 12,
    });

    const collectionPage = new CollectionPage(page);
    await collectionPage.navigate();

    // ACT — cinco toques seguidos
    for (let tap = 0; tap < 5; tap += 1) {
      await collectionPage.stepButton(entry.title).click();
    }
    await expect
      .poll(async () => (await getEntryViaApi(page, token, entry.id)).current_progress)
      .toBe(5);

    // ASSERT — un solo aviso, que deshace los cinco
    await expect(collectionPage.undoButton).toHaveCount(1);
    await collectionPage.undoButton.click();

    await expect(page.getByRole('button', { name: `Visto el 1: ${entry.title}` })).toBeVisible();
    await expect
      .poll(async () => (await getEntryViaApi(page, token, entry.id)).current_progress)
      .toBe(0);
  });

  test('should move a paused entry to watching and give the status back on undo', async ({
    page,
  }) => {
    // ARRANGE — una entrada en pausa, corregida desde su ficha
    const { token } = await createTestUserAndLogin(page);
    const entry = await createEntryViaApi(page, token, {
      title: 'E2E Pausada',
      status: 'on_hold',
      progressTotal: 12,
    });
    await page.goto(`/entries/${entry.id}`);

    // ACT
    await page.getByRole('button', { name: 'Sumar progreso' }).click();
    await expect(page.getByRole('button', { name: 'Viendo', exact: true })).toHaveAttribute(
      'aria-pressed',
      'true'
    );
    await page.getByRole('button', { name: 'Deshacer', exact: true }).click();

    // ASSERT — vuelven el progreso y el estado anteriores
    await expect
      .poll(async () => {
        const saved = await getEntryViaApi(page, token, entry.id);
        return `${saved.status} ${saved.current_progress ?? 0}`;
      })
      .toBe('on_hold 0');
  });

  test('should offer to complete when it is unknown whether the show has ended', async ({
    page,
  }) => {
    // ARRANGE — sin catálogo no se sabe si ha terminado
    const { token } = await createTestUserAndLogin(page);
    const entry = await createEntryViaApi(page, token, {
      title: 'E2E Un capítulo',
      progressTotal: 1,
    });

    const collectionPage = new CollectionPage(page);
    await collectionPage.navigate();

    // ACT
    await collectionPage.stepButton(entry.title).click();
    await page.getByRole('button', { name: 'Marcar como completada' }).click();

    // ASSERT
    await expect
      .poll(async () => (await getEntryViaApi(page, token, entry.id)).status)
      .toBe('completed');
    await expect(collectionPage.sectionToggle('Completado')).toBeVisible();
  });
});
