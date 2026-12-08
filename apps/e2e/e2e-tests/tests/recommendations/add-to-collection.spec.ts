import { test, expect } from '@playwright/test';
import { RecommendationsPage } from '../../page-objects/RecommendationsPage';
import { createTestUserAndLogin } from '../../utils/auth-helper';
import { mockRecommendationsGenerate } from '../../fixtures/llm-mocks';
import { mockCreateEntry, type MockCreatedEntry } from '../../fixtures/api-mocks';

/**
 * Acceptance test: añadir una recomendación a la colección como
 * "Plan to Watch" desde la página /recommendations.
 *
 * Flujo: generar recomendaciones (LLM mockeado) → tarjeta con botón
 * "Añadir a Plan to Watch" → POST /entries/ → toast de éxito.
 */

test.describe('Recommendations — añadir a la colección', () => {
  test('should add a generated recommendation to Plan to Watch', async ({ page }) => {
    // ARRANGE — autenticar y mockear generación + creación de entrada
    await createTestUserAndLogin(page);
    await mockRecommendationsGenerate(page);
    const created: MockCreatedEntry[] = [];
    await mockCreateEntry(page, (entry) => created.push(entry));

    const recommendationsPage = new RecommendationsPage(page);
    await recommendationsPage.navigate();
    await recommendationsPage.generate();

    // ASSERT — tarjetas de recomendación visibles
    await expect(page.getByText('Monster', { exact: true })).toBeVisible();

    // ACT — añadir "Monster" a Plan to Watch desde su tarjeta
    await recommendationsPage.addToPlanToWatchButton('Monster').click();

    // ASSERT — toast de éxito y POST /entries/ llamado con el título correcto
    await expect(page.getByText('Añadido a Plan to Watch', { exact: true })).toBeVisible();
    expect(created).toHaveLength(1);
    expect(created[0].title).toBe('Monster');
    expect(created[0].type).toBe('anime');
    expect(created[0].status).toBe('plan_to_watch');
  });
});
