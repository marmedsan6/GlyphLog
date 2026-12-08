import { Page } from '@playwright/test';
import { AppLayout } from './AppLayout';

/**
 * Página /discover/youtube (requiere autenticación).
 * Gestión de canales de YouTube (localStorage) + análisis de sus vídeos
 * para descubrir contenido recomendado y añadirlo a la colección.
 */
export class YoutubeDiscoveryPage extends AppLayout {
  constructor(page: Page) {
    super(page);
  }

  // --- Locator Getters ---

  get heading() {
    return this.page.getByRole('heading', { name: 'Descubre desde YouTube' });
  }

  get channelUrlInput() {
    return this.page.getByLabel('URL del canal');
  }

  get addChannelButton() {
    return this.page.getByRole('button', { name: 'Añadir', exact: true });
  }

  get analyzeButton() {
    return this.page.getByRole('button', { name: /Analizar mis canales|Analizando/ });
  }

  get savedChannelsLabel() {
    return this.page.getByText(/Canales guardados \(\d\/5\)/);
  }

  get emptyChannelsMessage() {
    return this.page.getByText('No has añadido ningún canal todavía.');
  }

  /** Botón "Eliminar canal" de la fila que contiene la URL dada. */
  removeChannelButton(channelUrl: string) {
    return this.page
      .locator('div', { hasText: channelUrl })
      .filter({ has: this.page.getByRole('button', { name: 'Eliminar canal' }) })
      .getByRole('button', { name: 'Eliminar canal' })
      .first();
  }

  /** Tarjeta (.bg-card) de una sugerencia, localizada por el título exacto. */
  private suggestionCard(title: string) {
    return this.page
      .getByText(title, { exact: true })
      .locator('xpath=ancestor::div[contains(@class,"bg-card")][1]');
  }

  /** Botón "Añadir a mi lista" dentro de la tarjeta de una sugerencia. */
  addSuggestionButton(title: string) {
    return this.suggestionCard(title).getByRole('button', { name: 'Añadir a mi lista' });
  }

  addedBadge(title: string) {
    return this.suggestionCard(title).getByText('En tu lista');
  }

  // --- Actions ---

  async navigate() {
    await this.goto('/discover/youtube');
    await this.page.waitForLoadState('domcontentloaded');
  }

  async addChannel(url: string) {
    await this.channelUrlInput.fill(url);
    await this.addChannelButton.click();
  }

  async analyze() {
    await this.analyzeButton.click();
  }
}
