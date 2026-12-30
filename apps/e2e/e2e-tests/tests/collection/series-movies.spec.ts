import { test, expect, type Page } from '@playwright/test';
import { CreateEntryPage } from '../../page-objects/CreateEntryPage';
import { EntryDetailPage } from '../../page-objects/EntryDetailPage';
import { createTestUserAndLogin } from '../../utils/auth-helper';

/**
 * Series y películas de principio a fin: buscar en el catálogo, crear, seguir y
 * distinguir dos obras con el mismo título. Todo por la interfaz y contra la API
 * real; el catálogo es el Trakt falso de `apps/e2e/fake-trakt.mjs` (ver AGENTS.md).
 *
 * Sin `E2E_FAKE_TRAKT` no hay Trakt al que preguntar, así que estas pruebas se
 * saltan y la suite normal sigue sin depender de un contenedor de más.
 */
test.skip(!process.env.E2E_FAKE_TRAKT, 'Requiere el Trakt falso (E2E_FAKE_TRAKT=1)');

// Los datos del Trakt falso: la serie va 6 de 7 episodios emitidos.
const SERIES = { title: 'El faro de Sal', year: 2019 };
const DUNE = { title: 'Dune', firstYear: 1984, secondYear: 2021 };

/** Elige una obra en el buscador de catálogo. Las de Trakt llevan su fuente al lado. */
async function pickFromCatalog(
  page: Page,
  category: 'Series' | 'Películas',
  query: string,
  title: string,
  year: number
): Promise<void> {
  const createEntryPage = new CreateEntryPage(page);
  await createEntryPage.externalSearchTypeSelector.selectOption({ label: category });
  await page.getByPlaceholder('Buscar título en el catálogo…').fill(query);

  const option = page
    .getByRole('button')
    .filter({ hasText: 'Trakt' })
    .filter({ hasText: title })
    .filter({ hasText: String(year) });
  await option.click();
  await expect(page.getByText('Autocompletado desde catálogo (Trakt)')).toBeVisible();
}

/** Crea una entrada desde el catálogo y espera a la biblioteca. */
async function addFromCatalog(
  page: Page,
  category: 'Series' | 'Películas',
  query: string,
  work: { title: string; year: number }
): Promise<void> {
  const createEntryPage = new CreateEntryPage(page);
  await createEntryPage.navigate();
  await pickFromCatalog(page, category, query, work.title, work.year);
  await expect(createEntryPage.titleInput).toHaveValue(work.title);
  await createEntryPage.submit();
  await expect(page).toHaveURL('/collection');
}

/** La biblioteca filtrada por estado, con la lista ya pintada. */
async function openLibrary(
  page: Page,
  status: 'watching' | 'plan_to_watch' | 'completed'
): Promise<void> {
  await page.goto(`/collection?status=${status}`);
  await expect(page.getByRole('heading', { name: 'Mi Colección' })).toBeVisible();
}

/** Abre la ficha desde una tarjeta de la biblioteca. El año separa títulos iguales. */
async function openCard(page: Page, title: string, year?: number): Promise<EntryDetailPage> {
  const link = page.getByRole('link', { name: title });
  const card = (year === undefined ? link : link.filter({ hasText: String(year) })).first();
  await expect(card).toBeVisible();
  await card.click();
  const detailPage = new EntryDetailPage(page);
  await expect(page).toHaveURL(/\/entries\/[0-9a-f-]{36}$/);
  await expect(detailPage.title).toHaveText(title);
  return detailPage;
}

/** Abre la ficha de una obra desde la biblioteca filtrada por estado. */
async function openFromLibrary(
  page: Page,
  status: 'watching' | 'plan_to_watch' | 'completed',
  title: string,
  year?: number
): Promise<EntryDetailPage> {
  await openLibrary(page, status);
  return openCard(page, title, year);
}

/** La temporada de la rejilla de episodios, para no confundir «Episodio 1». */
function season(page: Page, number: number) {
  return page
    .locator('details')
    .filter({ has: page.locator('summary', { hasText: `Temporada ${number}` }) });
}

/** Guardados del seguimiento que llegan a la API, para esperar al que toca. */
function savedProgress(page: Page, value: number) {
  return page.waitForResponse(
    (response) =>
      response.request().method() === 'PUT' &&
      (response.request().postData() ?? '').includes(`"current_progress":${value}`)
  );
}

test.describe('Series y películas', () => {
  test('should move to the next season and stop at the last aired episode', async ({ page }) => {
    // ARRANGE
    await createTestUserAndLogin(page);
    await addFromCatalog(page, 'Series', 'faro', SERIES);
    const detailPage = await openFromLibrary(page, 'watching', SERIES.title);

    // La API cuenta los episodios de las tres temporadas, sin los especiales.
    await expect(detailPage.tracking.getByText('/ 7 ep.')).toBeVisible();
    await expect(detailPage.tab('Episodios')).toBeVisible();

    // ACT: un toque por episodio hasta acabar la T1.
    const nextStep = (label: string) => page.getByRole('button', { name: label, exact: true });
    await expect(nextStep('Visto T1, ep. 1')).toBeVisible();
    await nextStep('Visto T1, ep. 1').click();
    await expect(nextStep('Visto T1, ep. 2')).toBeVisible();
    await nextStep('Visto T1, ep. 2').click();
    await expect(nextStep('Visto T1, ep. 3')).toBeVisible();
    const lastOfSeason = savedProgress(page, 3);
    await nextStep('Visto T1, ep. 3').click();

    // ASSERT: el siguiente paso pasa solo a la T2 y lo guardado se confirma.
    await expect(nextStep('Visto T2, ep. 1')).toBeVisible();
    expect((await lastOfSeason).ok()).toBe(true);

    // ACT: hasta el último emitido, desde la rejilla de episodios.
    await detailPage.tab('Episodios').click();
    await season(page, 3).locator('summary').click();
    const lastAired = season(page, 3).getByRole('button', { name: 'Episodio 1', exact: true });
    await expect(lastAired).toBeEnabled();
    const marked = savedProgress(page, 6);
    await lastAired.click();
    expect((await marked).ok()).toBe(true);

    // ASSERT: 6 de 7 es estar al día, y el séptimo aún no se puede marcar.
    await expect(detailPage.tracking.getByText('Al día', { exact: true })).toBeVisible();
    // En una serie la etiqueta lleva la temporada: «Progreso · T3, ep. 1 de 2».
    await expect(detailPage.tracking.getByRole('textbox', { name: /^Progreso/ })).toHaveValue('6');
    await expect(
      season(page, 3).getByRole('button', { name: 'Episodio 2, sin emitir' })
    ).toBeDisabled();

    // Y sigue así al volver a cargar la ficha.
    await page.reload();
    await expect(detailPage.tracking.getByText('Al día', { exact: true })).toBeVisible();
  });

  test('should tell two movies with the same title apart by year', async ({ page }) => {
    // ARRANGE: las dos «Dune», desde el buscador.
    await createTestUserAndLogin(page);
    await addFromCatalog(page, 'Películas', 'dune', { title: DUNE.title, year: DUNE.firstYear });
    await addFromCatalog(page, 'Películas', 'dune', { title: DUNE.title, year: DUNE.secondYear });

    // ASSERT: en la biblioteca están las dos, cada una con su año.
    await openLibrary(page, 'plan_to_watch');
    const cards = page.getByTestId('entry-card');
    await expect(cards).toHaveCount(2);
    await expect(page.getByText(`Película · ${DUNE.firstYear}`)).toBeVisible();
    await expect(page.getByText(`Película · ${DUNE.secondYear}`)).toBeVisible();

    // ACT: marcar la de 1984 como vista.
    const detailPage = await openFromLibrary(page, 'plan_to_watch', DUNE.title, DUNE.firstYear);
    // Una película no lleva barra ni contador: solo se ve o no se ve.
    await expect(detailPage.tracking.getByRole('progressbar')).toHaveCount(0);
    await expect(detailPage.progressInput).toHaveCount(0);
    const seen = page.waitForResponse(
      (response) =>
        response.request().method() === 'PUT' &&
        (response.request().postData() ?? '').includes('"status":"completed"')
    );
    await page.getByRole('button', { name: 'Marcar como vista', exact: true }).click();
    await expect(page.getByRole('button', { name: 'Marcar como no vista', exact: true })).toBeVisible();
    expect((await seen).ok()).toBe(true);

    // ASSERT: la de 1984 ya está vista y la de 2021 sigue pendiente.
    await openLibrary(page, 'plan_to_watch');
    await expect(cards).toHaveCount(1);
    await expect(cards.first()).toContainText(String(DUNE.secondYear));
    await openLibrary(page, 'completed');
    await expect(cards).toHaveCount(1);
    await expect(cards.first()).toContainText(String(DUNE.firstYear));

    // ACT: quitarle el visto a la de 1984.
    await openCard(page, DUNE.title, DUNE.firstYear);
    await expect(page.getByRole('button', { name: 'Marcar como no vista', exact: true })).toBeVisible();
    await page.getByRole('button', { name: 'Marcar como no vista', exact: true }).click();
    await expect(page.getByRole('button', { name: 'Marcar como vista', exact: true })).toBeVisible();

    // ASSERT: vuelven a estar las dos pendientes.
    await openLibrary(page, 'plan_to_watch');
    await expect(cards).toHaveCount(2);
  });

  test('should refuse a movie that is already in the collection', async ({ page }) => {
    // ARRANGE: una «Dune» de 1984 en la biblioteca.
    await createTestUserAndLogin(page);
    await addFromCatalog(page, 'Películas', 'dune', { title: DUNE.title, year: DUNE.firstYear });

    // ACT: la misma otra vez, desde el buscador.
    const createEntryPage = new CreateEntryPage(page);
    await createEntryPage.navigate();
    await pickFromCatalog(page, 'Películas', 'dune', DUNE.title, DUNE.firstYear);
    await createEntryPage.submit();

    // ASSERT: error de duplicado, sin salir del formulario y sin crear nada.
    await expect(page.getByText('Ya tienes esta entrada en tu colección')).toBeVisible();
    await expect(page).toHaveURL('/entries/new');
    await openLibrary(page, 'plan_to_watch');
    await expect(page.getByTestId('entry-card')).toHaveCount(1);
  });

  test('should fit a series detail on a phone without scrolling sideways', async ({ page }) => {
    // ARRANGE
    await page.setViewportSize({ width: 390, height: 844 });
    await createTestUserAndLogin(page);
    await addFromCatalog(page, 'Series', 'faro', SERIES);
    const detailPage = await openFromLibrary(page, 'watching', SERIES.title);

    const overflow = () =>
      page.evaluate(
        () => document.documentElement.scrollWidth - document.documentElement.clientWidth
      );

    // ASSERT: nada sobresale, ni en el resumen ni en la rejilla de episodios.
    await expect(detailPage.tracking).toHaveCount(0);
    expect(await overflow()).toBeLessThanOrEqual(0);
    await detailPage.tab('Episodios').click();
    await expect(season(page, 1).getByRole('button', { name: 'Episodio 1', exact: true })).toBeVisible();
    expect(await overflow()).toBeLessThanOrEqual(0);
  });
});
