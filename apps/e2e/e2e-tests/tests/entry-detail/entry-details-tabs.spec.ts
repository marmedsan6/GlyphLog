import { test, expect, type Page } from '@playwright/test';
import { EntryDetailPage } from '../../page-objects/EntryDetailPage';
import { createTestUserAndLogin } from '../../utils/auth-helper';
import { createEntryViaApi } from '../../utils/helpers';

/**
 * Acceptance tests de la ficha completa: pestañas, rejilla de episodios, relacionados y catálogo.
 * Los catálogos externos se simulan; el seguimiento va contra la API real.
 */

const attribution = {
  source: 'anilist',
  source_url: 'https://anilist.co/anime/154587',
  fetched_at: '2026-12-29T10:00:00Z',
};

const EMPTY = {
  overview: null,
  ratings: [],
  episodes: null,
  playtime: null,
  people: null,
  watch: null,
  related: null,
  pages: [],
  unavailable: [],
};

const DETAILS = {
  ...EMPTY,
  overview: {
    attribution,
    synopsis: 'An elf mage travels north.',
    banner_image: null,
    genres: ['Adventure'],
    airing: 'releasing',
    origin: 'manga',
    format: 'tv',
    total: 12,
    volumes: null,
    minutes: 24,
    studios: ['MADHOUSE'],
    directors: [],
    publishers: [],
    platforms: [],
    game_modes: [],
  },
  ratings: [{ attribution, provider: 'anilist', value: 90, scale: 100, votes: null }],
  episodes: { attribution, total: 12, aired: 10, next_number: null, next_airs_at: null },
  related: {
    attribution,
    items: [
      {
        relation: 'sequel',
        type: 'anime',
        title: 'Secuela simulada',
        year: 2026,
        season: 'winter',
        cover_image: null,
        progress_total: 10,
        external_source: 'anilist',
        external_id: '182255',
        entry_id: null,
        entry_status: null,
      },
    ],
  },
};

async function mockDetails(page: Page, body: unknown, status = 200) {
  await page.route('**/api/v1/entries/*/details', (route) => route.fulfill({ status, json: body }));
}

async function openEntry(page: Page) {
  const { token } = await createTestUserAndLogin(page);
  const entry = await createEntryViaApi(page, token, {
    title: 'E2E Ficha completa',
    type: 'anime',
    progressTotal: 12,
  });
  const detailPage = new EntryDetailPage(page);
  await detailPage.navigate(entry.id);
  await expect(detailPage.title).toHaveText(entry.title);
  return detailPage;
}

test.describe('Ficha completa', () => {
  test('should keep the tab in the URL and work with the keyboard', async ({ page }) => {
    await mockDetails(page, DETAILS);
    const detailPage = await openEntry(page);
    await expect(page.getByText('90 / 100')).toBeVisible();

    await detailPage.tab('Resumen').press('ArrowRight');
    await expect(page).toHaveURL(/\?tab=episodios$/);
    await expect(detailPage.tab('Episodios')).toBeFocused();
    await detailPage.tab('Episodios').press('ArrowRight');
    await page.reload();

    await expect(detailPage.tab('Datos')).toHaveAttribute('aria-selected', 'true');
    await expect(page.getByText('MADHOUSE')).toBeVisible();
  });

  test('should mark up to the pressed episode and persist', async ({ page }) => {
    await mockDetails(page, DETAILS);
    const detailPage = await openEntry(page);

    await detailPage.tab('Episodios').click();
    await expect(page.getByRole('button', { name: 'Episodio 11, sin emitir' })).toBeDisabled();
    const saved = page.waitForResponse((response) => response.request().method() === 'PUT');
    await page.getByRole('button', { name: 'Episodio 7', exact: true }).click();
    await expect(detailPage.progressInput).toHaveValue('7');
    expect((await saved).ok()).toBe(true);
    await page.reload();

    await expect(page.getByRole('button', { name: 'Episodio 7, visto' })).toBeVisible();
  });

  test('should add a related work and link to it', async ({ page }) => {
    await mockDetails(page, DETAILS);
    const detailPage = await openEntry(page);

    await detailPage.tab('Relacionado').click();
    await page.getByRole('button', { name: 'Añadir Secuela simulada' }).click();
    await page.getByRole('link', { name: 'Abrir tu ficha de Secuela simulada' }).click();

    await expect(detailPage.title).toHaveText('Secuela simulada');
  });

  test('should track normally when every catalog is down', async ({ page }) => {
    await mockDetails(page, { detail: 'Error interno' }, 500);
    const detailPage = await openEntry(page);

    await expect(page.getByText('Tu seguimiento funciona igual.')).toBeVisible();
    await detailPage.increaseProgressButton.click();
    await expect(detailPage.progressInput).toHaveValue('1');
  });

  test('should link with the catalog only after confirming', async ({ page }) => {
    await mockDetails(page, EMPTY);
    await page.route('**/api/v1/external/search**', (route) =>
      route.fulfill({
        json: {
          results: [
            {
              title: 'Obra del catálogo',
              type: 'anime',
              year: 2023,
              cover_image: null,
              progress_total: 12,
              season: null,
              source: 'AniList',
              external_id: '154587',
            },
          ],
        },
      })
    );
    let linked: unknown = null;
    await page.route('**/api/v1/entries/*/catalog-link', async (route) => {
      linked = route.request().postDataJSON();
      await route.fulfill({ status: 503, json: { detail: 'El catálogo no responde.' } });
    });
    await openEntry(page);

    await page.getByRole('button', { name: 'Vincular con el catálogo' }).click();
    const dialog = page.getByRole('dialog');
    const confirm = dialog.getByRole('button', { name: 'Vincular con esta obra' });
    await expect(confirm).toBeDisabled();
    await dialog.getByRole('button', { name: /Obra del catálogo/ }).click();
    expect(linked).toBeNull();
    await confirm.click();

    await expect(dialog.getByRole('alert')).toHaveText('El catálogo no responde.');
    expect(linked).toEqual({ external_id: '154587' });
  });

  test('should show the tracking as a tab on a phone', async ({ page }) => {
    await page.setViewportSize({ width: 390, height: 844 });
    await mockDetails(page, DETAILS);
    const detailPage = await openEntry(page);

    await expect(detailPage.tracking).toHaveCount(0);
    await page.getByRole('button', { name: 'Visto el 1', exact: true }).click();
    await detailPage.tab('Seguimiento').click();
    await expect(detailPage.progressInput).toHaveValue('1');
  });
});
