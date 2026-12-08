import { Page } from '@playwright/test';
import { AppLayout } from './AppLayout';

/**
 * Página de GlyphAI /chat (requiere autenticación).
 * Chat con historial persistente (sidebar de conversaciones), streaming de
 * respuestas, descubrimiento de YouTube y recomendaciones desde el menú "+".
 */
export class ChatPage extends AppLayout {
  constructor(page: Page) {
    super(page);
  }

  // --- Locator Getters: input y menú de funciones ---

  get input() {
    return this.page.getByLabel('Mensaje para GlyphAI');
  }

  get sendButton() {
    return this.page.getByLabel('Enviar mensaje');
  }

  get functionsButton() {
    return this.page.getByLabel('Abrir funciones');
  }

  get recommendationsMenuItem() {
    return this.page.getByRole('menuitem', { name: 'Recomendaciones' });
  }

  get youtubeMenuItem() {
    return this.page.getByRole('menuitem', { name: 'Descubrimiento YouTube' });
  }

  // --- Locator Getters: diálogo YouTube ---

  get youtubeDialog() {
    return this.page.getByRole('dialog', { name: 'Canales de YouTube' });
  }

  get youtubeUrlsInput() {
    return this.page.getByLabel('URLs de canales de YouTube');
  }

  get youtubeAnalyzeButton() {
    return this.getByRoleInDialog('button', { name: 'Analizar' });
  }

  // --- Locator Getters: sidebar de conversaciones ---

  get newConversationButton() {
    return this.page.getByRole('button', { name: 'Nueva conversación' });
  }

  get conversationsNav() {
    return this.page.getByRole('navigation', { name: 'Conversaciones' });
  }

  /** Item de la sidebar (div role=button que contiene título y fecha). */
  conversationItem(title: string) {
    return this.conversationsNav.locator('div[role="button"]', { hasText: title });
  }

  deleteConversationButton(title: string) {
    return this.page.getByRole('button', { name: `Eliminar conversación ${title}`, exact: true });
  }

  get deleteConfirmDialog() {
    return this.page.getByRole('alertdialog');
  }

  get confirmDeleteButton() {
    return this.page.getByRole('button', { name: 'Eliminar', exact: true });
  }

  // --- Locator Getters: contenido del chat ---

  get welcomeHeading() {
    return this.page.getByRole('heading', { name: 'Habla con GlyphAI' });
  }

  /** Chip de sugerencia de la pantalla de bienvenida. */
  welcomeSuggestion(text: string) {
    return this.page.getByRole('button', { name: text, exact: true });
  }

  /**
   * Tarjeta (.bg-card) de una sugerencia: se localiza por el ancestor más
   * cercano al texto exacto del título, porque el mensaje del asistente también
   * puede ser .bg-card y contiene todas las tarjetas (evita strict mode).
   */
  private suggestionCard(title: string) {
    return this.page
      .getByText(title, { exact: true })
      .locator('xpath=ancestor::div[contains(@class,"bg-card")][1]');
  }

  /** Botón "Añadir a mi lista" dentro de la tarjeta de una sugerencia de YouTube. */
  addSuggestionButton(title: string) {
    return this.suggestionCard(title).getByRole('button', { name: 'Añadir a mi lista' });
  }

  /** Badge "En tu lista" dentro de la tarjeta de una sugerencia ya añadida. */
  addedBadge(title: string) {
    return this.suggestionCard(title).getByText('En tu lista');
  }

  /** Botón "Añadir a Plan to Watch" de las tarjetas de recomendación del chat. */
  get addToPlanToWatchButton() {
    return this.page.getByRole('button', { name: 'Añadir a Plan to Watch' });
  }

  // --- Actions ---

  async navigate() {
    await this.goto('/chat');
    await this.page.waitForLoadState('domcontentloaded');
  }

  async sendMessage(text: string) {
    await this.input.fill(text);
    // Enter envía (el botón flotante de chat puede solapar al botón de enviar).
    await this.input.press('Enter');
  }

  async openYoutubeDialog() {
    await this.functionsButton.click();
    await this.youtubeMenuItem.click();
  }

  /** Abre el submenú Funciones → Recomendaciones y elige un tipo. */
  async generateRecommendations(typeLabel: 'Anime' | 'Manga' | 'Videojuegos') {
    await this.functionsButton.click();
    await this.recommendationsMenuItem.hover();
    await this.page.getByRole('menuitem', { name: typeLabel, exact: true }).click();
  }

  async fillYoutubeUrls(urls: string) {
    await this.youtubeUrlsInput.fill(urls);
  }

  async submitYoutubeAnalysis() {
    await this.youtubeAnalyzeButton.click();
  }

  // --- Helpers ---

  private getByRoleInDialog(role: string, options: { name: string }) {
    return this.youtubeDialog.getByRole(role as 'button', options);
  }
}
