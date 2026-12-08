import { test, expect } from '@playwright/test';
import { YoutubeDiscoveryPage } from '../../page-objects/YoutubeDiscoveryPage';
import { createTestUserAndLogin } from '../../utils/auth-helper';
import { mockAnalyzeChannels, mockCreateEntry } from '../../fixtures/api-mocks';
import type { MockCreatedEntry } from '../../fixtures/api-mocks';

/**
 * Acceptance tests de la página /discover/youtube.
 *
 * Cubre la gestión de canales (añadir/eliminar, guardados en localStorage),
 * el análisis de canales (POST /discover/youtube/analyze mockeado) y añadir
 * una sugerencia resultante a la colección.
 */

const CHANNEL_URL = 'https://www.youtube.com/@iLuTV';

test.describe('YouTube Discovery page (/discover/youtube)', () => {
  test('should add and remove a channel and keep analyze disabled while there are none', async ({
    page,
  }) => {
    // ARRANGE
    await createTestUserAndLogin(page);
    const youtubePage = new YoutubeDiscoveryPage(page);
    await youtubePage.navigate();

    // ASSERT — estado inicial: sin canales, botón de análisis deshabilitado
    await expect(youtubePage.heading).toBeVisible();
    await expect(youtubePage.emptyChannelsMessage).toBeVisible();
    await expect(youtubePage.analyzeButton).toBeDisabled();

    // ACT — añadir un canal
    await youtubePage.addChannel(CHANNEL_URL);

    // ASSERT — el canal queda guardado y el botón de análisis se habilita al
    // instante (la página y el manager comparten el store de canales)
    await expect(youtubePage.savedChannelsLabel).toHaveText('Canales guardados (1/5)');
    await expect(page.getByText(CHANNEL_URL)).toBeVisible();
    await expect(youtubePage.analyzeButton).toBeEnabled();

    // ACT — eliminar el canal
    await youtubePage.removeChannelButton(CHANNEL_URL).click();

    // ASSERT — vuelve el estado vacío y el botón se deshabilita
    await expect(youtubePage.emptyChannelsMessage).toBeVisible();
    await expect(youtubePage.analyzeButton).toBeDisabled();
  });

  test('should analyze channels and add a suggestion to the collection', async ({ page }) => {
    // ARRANGE — autenticar, añadir canal y mockear análisis + creación de entrada
    await createTestUserAndLogin(page);
    await mockAnalyzeChannels(page);
    const created: MockCreatedEntry[] = [];
    await mockCreateEntry(page, (entry) => created.push(entry));

    const youtubePage = new YoutubeDiscoveryPage(page);
    await youtubePage.navigate();
    await youtubePage.addChannel(CHANNEL_URL);

    // El botón se habilita sin recargar: página y manager comparten el store
    await expect(youtubePage.analyzeButton).toBeEnabled();

    // ACT — analizar los canales guardados
    await youtubePage.analyze();

    // ASSERT — se muestran las nuevas sugerencias del análisis mockeado
    await expect(page.getByText('Nuevas sugerencias (2)')).toBeVisible();
    await expect(page.getByText('Neon Genesis Evangelion', { exact: true })).toBeVisible();
    await expect(page.getByText('Chainsaw Man', { exact: true })).toBeVisible();

    // ACT — añadir la primera sugerencia a la colección
    const addButton = youtubePage.addSuggestionButton('Neon Genesis Evangelion');
    await expect(addButton).toBeVisible();
    await addButton.click();

    // ASSERT — toast de éxito, badge "En tu lista" y POST /entries/ llamado
    await expect(page.getByText('Añadido a tu lista', { exact: true })).toBeVisible();
    await expect(youtubePage.addedBadge('Neon Genesis Evangelion')).toBeVisible();
    expect(created).toHaveLength(1);
    expect(created[0].title).toBe('Neon Genesis Evangelion');
    expect(created[0].status).toBe('plan_to_watch');
  });

  test('should show an error alert when the analysis fails', async ({ page }) => {
    // ARRANGE
    await createTestUserAndLogin(page);
    await page.route('**/api/v1/discover/youtube/analyze', (route) =>
      route.fulfill({
        status: 503,
        contentType: 'application/json',
        body: JSON.stringify({ detail: 'YouTube discovery no está disponible' }),
      })
    );

    const youtubePage = new YoutubeDiscoveryPage(page);
    await youtubePage.navigate();
    await youtubePage.addChannel(CHANNEL_URL);
    await expect(youtubePage.analyzeButton).toBeEnabled();

    // ACT
    await youtubePage.analyze();

    // ASSERT — alerta de error visible (axios propaga "Request failed with status code 503").
    // Hay otra alerta informativa en la página, así que filtramos por el texto del error.
    const errorAlert = page.locator('[role="alert"]').filter({ hasText: /status code 503/ });
    await expect(errorAlert).toBeVisible();
  });
});
