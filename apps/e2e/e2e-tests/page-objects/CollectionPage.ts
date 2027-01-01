import { Page } from '@playwright/test';
import { AppLayout } from './AppLayout';

/**
 * Colección del usuario (requiere autenticación).
 * Muestra grid de entradas, filtros, paginación, búsqueda y ordenamiento.
 */
export class CollectionPage extends AppLayout {
  constructor(page: Page) {
    super(page);
  }

  // --- Locator Getters ---

  get heading() {
    return this.page.getByRole('heading', { name: 'Mi Colección' });
  }

  get entryCount() {
    return this.page.getByText(/\d+ (entradas|entrada)/);
  }

  get newEntryButton() {
    return this.page.getByRole('link', { name: /nueva entrada/i });
  }

  get filterGroup() {
    return this.page.getByRole('group', { name: 'Filtrar por tipo' });
  }

  get sortButton() {
    return this.page.getByRole('button', { name: /ordenar por/i });
  }

  /** Selector de estado de la biblioteca («Todos los estados», En curso, …). */
  get statusFilter() {
    return this.page.getByLabel('Filtrar por estado');
  }

  /** Tarjetas de «Sigue por aquí» y portadas de las secciones. */
  get entryCards() {
    return this.page.getByTestId('entry-card');
  }

  get emptyState() {
    return this.page.getByText('Aún no tienes entradas en tu colección.');
  }

  get createFirstEntryButton() {
    return this.page.getByRole('link', { name: 'Crear primera entrada' });
  }

  /** Avisos del guardado, con su «Deshacer». */
  get undoButton() {
    return this.page.getByRole('button', { name: 'Deshacer', exact: true });
  }

  get showRemainingButton() {
    return this.page.getByRole('button', { name: /^Ver las \d+ restantes$/ });
  }

  get showMoreButton() {
    return this.page.getByRole('button', { name: 'Ver más' });
  }

  /** Cabecera plegable de un estado, con su recuento. */
  sectionToggle(label: 'Pendiente' | 'Completado' | 'Pausado' | 'Abandonado') {
    return this.page.getByRole('button', { name: new RegExp(`^${label}\\s*\\d+$`) });
  }

  /** Botón del siguiente paso de una entrada en curso: «Visto el 3: Título». */
  stepButton(title: string) {
    // El corazón de la tarjeta se llama igual: «Añadir a favoritas: Título».
    const name = new RegExp(`^(?!(?:Añadir a|Quitar de) favoritas)[^:]+: ${title}$`);
    return this.page.getByRole('button', { name });
  }

  get searchResultsBanner() {
    return this.page.getByText(/Resultados de búsqueda para/i);
  }

  entryCard(title: string) {
    const card = this.entryCards.filter({ hasText: title }).first();
    return { card };
  }

  // --- Actions ---

  async navigate() {
    await this.goto('/collection');
    await this.page.waitForLoadState('domcontentloaded');
  }

  async clickNewEntry() {
    await this.newEntryButton.click();
  }

  async filterByType(type: 'all' | 'anime' | 'manga' | 'game') {
    const labels: Record<string, string> = {
      all: 'Todos',
      anime: 'Anime',
      manga: 'Manga',
      game: 'Juego',
    };
    await this.filterGroup.getByRole('button', { name: labels[type], exact: true }).click();
  }

  async filterByStatus(
    status: 'watching' | 'plan_to_watch' | 'completed' | 'on_hold' | 'dropped'
  ) {
    await this.statusFilter.selectOption(status);
  }

  async sortBy(label: 'Más reciente' | 'Más antiguo' | 'Título A-Z' | 'Título Z-A') {
    await this.sortButton.click();
    await this.page.getByRole('menuitemradio', { name: label }).click();
  }
}
