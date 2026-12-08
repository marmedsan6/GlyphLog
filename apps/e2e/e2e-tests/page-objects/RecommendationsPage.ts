import { Page } from '@playwright/test';
import { AppLayout } from './AppLayout';

/**
 * Página de recomendaciones personalizadas (requiere autenticación).
 * Genera recomendaciones con Claude y muestra tarjetas de resultado.
 */
export class RecommendationsPage extends AppLayout {
  constructor(page: Page) {
    super(page);
  }

  // --- Locator Getters ---

  get heading() {
    return this.page.getByRole('heading', { name: 'Recomendaciones personalizadas' });
  }

  get generateButton() {
    return this.page.getByRole('button', { name: 'Generar recomendaciones' });
  }

  get recommendationCards() {
    return this.page.locator('.grid .bg-card');
  }

  /** Botón "Añadir a Plan to Watch" dentro de la tarjeta de una recomendación. */
  addToPlanToWatchButton(title: string) {
    return this.page
      .getByText(title, { exact: true })
      .locator('xpath=ancestor::div[contains(@class,"bg-card")][1]')
      .getByRole('button', { name: 'Añadir a Plan to Watch' });
  }

  // --- Actions ---

  async navigate() {
    await this.goto('/recommendations');
    await this.page.waitForLoadState('domcontentloaded');
  }

  async generate() {
    await this.generateButton.click();
  }
}
