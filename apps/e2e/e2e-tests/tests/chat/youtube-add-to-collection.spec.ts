import { test, expect } from '@playwright/test';
import { ChatPage } from '../../page-objects/ChatPage';
import { createTestUserAndLogin } from '../../utils/auth-helper';
import { mockYoutubeDiscoveryEndpoint } from '../../fixtures/llm-mocks';
import { mockCreateEntry, type MockCreatedEntry } from '../../fixtures/api-mocks';

/**
 * Acceptance test: añadir una sugerencia de YouTube a la colección desde el chat.
 *
 * Flujo: descubrimiento YouTube en GlyphAI → tarjeta de sugerencia con botón
 * "Añadir a mi lista" → POST /entries/ → toast de éxito + badge "En tu lista".
 */

test.describe('YouTube Discovery — añadir sugerencia a la colección', () => {
  test('should add a YouTube suggestion to the collection from the chat', async ({ page }) => {
    // ARRANGE — autenticar, mockear descubrimiento y la creación de la entrada
    await createTestUserAndLogin(page);
    await mockYoutubeDiscoveryEndpoint(page);
    const created: MockCreatedEntry[] = [];
    await mockCreateEntry(page, (entry) => created.push(entry));

    const chatPage = new ChatPage(page);
    await chatPage.navigate();

    // ACT — lanzar el descubrimiento de YouTube desde el chat
    await chatPage.openYoutubePanel();
    await chatPage.addYoutubeChannel('https://www.youtube.com/@iLuTV');
    await chatPage.submitYoutubeAnalysis();

    // ASSERT — aparecen las sugerencias mockeadas
    await expect(page.getByText('Neon Genesis Evangelion', { exact: true })).toBeVisible();

    // ACT — añadir la primera sugerencia a la colección
    const addButton = chatPage.addSuggestionButton('Neon Genesis Evangelion');
    await expect(addButton).toBeVisible();
    await addButton.click();

    // ASSERT — toast de éxito y la tarjeta pasa a "En tu lista"
    // (exact: true evita el strict mode con el span role="status" del toast)
    await expect(page.getByText('Añadido a tu lista', { exact: true })).toBeVisible();
    await expect(chatPage.addedBadge('Neon Genesis Evangelion')).toBeVisible();
    await expect(chatPage.addSuggestionButton('Neon Genesis Evangelion')).toHaveCount(0);

    // ASSERT — se llamó a POST /entries/ con el título y tipo correctos
    expect(created).toHaveLength(1);
    expect(created[0].title).toBe('Neon Genesis Evangelion');
    expect(created[0].type).toBe('anime');
    expect(created[0].status).toBe('plan_to_watch');
  });
});
