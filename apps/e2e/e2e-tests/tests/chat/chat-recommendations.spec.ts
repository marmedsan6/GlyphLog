import { test, expect } from '@playwright/test';
import { ChatPage } from '../../page-objects/ChatPage';
import { createTestUserAndLogin } from '../../utils/auth-helper';
import { mockChatRecommendations, mockCreateEntry } from '../../fixtures/api-mocks';
import type { MockCreatedEntry } from '../../fixtures/api-mocks';

/**
 * Acceptance test: generar recomendaciones desde el chat de GlyphAI y añadir
 * una a la colección como "Plan to Watch".
 *
 * Flujo: menú "+" → Recomendaciones → tipo (Anime) → POST /ai/recommendations
 * → tarjetas en el chat → "Añadir a Plan to Watch" → POST /entries/ → toast.
 */

test.describe('GlyphAI Chat — recomendaciones', () => {
  test('should generate recommendations from the chat and add one to the collection', async ({
    page,
  }) => {
    // ARRANGE — autenticar y mockear la generación + la creación de entrada
    await createTestUserAndLogin(page);
    await mockChatRecommendations(page);
    const created: MockCreatedEntry[] = [];
    await mockCreateEntry(page, (entry) => created.push(entry));

    const chatPage = new ChatPage(page);
    await chatPage.navigate();

    // ACT — menú funciones → Recomendaciones → Anime
    await chatPage.generateRecommendations('Anime');

    // ASSERT — el asistente responde con las tarjetas de recomendación mockeadas
    await expect(page.getByText(/Te he recomendado estos/)).toBeVisible();
    await expect(page.getByText('Monster', { exact: true }).first()).toBeVisible();
    await expect(page.getByText('Psycho-Pass', { exact: true }).first()).toBeVisible();

    // ACT — añadir la primera recomendación a Plan to Watch
    await chatPage.addToPlanToWatchButton.first().click();

    // ASSERT — toast de éxito (exact: true evita el span role="status" del toast)
    await expect(page.getByText('Añadido a Plan to Watch', { exact: true })).toBeVisible();

    // ASSERT — se creó la entrada con estado plan_to_watch
    expect(created).toHaveLength(1);
    expect(created[0].status).toBe('plan_to_watch');
  });
});
