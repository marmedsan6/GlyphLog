import { Page } from '@playwright/test';
import { AppLayout } from './AppLayout';

/**
 * Página de detalle de entrada /entries/:id (requiere autenticación).
 * Permite cambiar el seguimiento en el sitio, corregir los datos y eliminar la entrada.
 */
export class EntryDetailPage extends AppLayout {
  constructor(page: Page) {
    super(page);
  }

  // --- Locator Getters ---

  /** Título de la entrada en modo lectura (h1 dentro de la vista de detalle). */
  get title() {
    return this.page.getByRole('heading', { level: 1 });
  }

  get editButton() {
    return this.page.getByTestId('edit-button');
  }

  get deleteButton() {
    return this.page.getByTestId('delete-button');
  }

  // Panel «Tu seguimiento»: todo se cambia en el sitio.
  get tracking() {
    return this.page.getByRole('region', { name: 'Tu seguimiento' });
  }

  get progressInput() {
    return this.tracking.getByLabel('Progreso', { exact: true });
  }

  get increaseProgressButton() {
    return this.tracking.getByRole('button', { name: 'Sumar progreso' });
  }

  get progressError() {
    return this.tracking.getByRole('alert');
  }

  statusButton(label: string) {
    return this.tracking.getByRole('button', { name: label, exact: true });
  }

  get ratingInput() {
    return this.tracking.getByLabel('Tu nota', { exact: true });
  }

  get notesInput() {
    return this.tracking.getByLabel('Notas privadas');
  }

  get undoButton() {
    return this.page.getByRole('button', { name: 'Deshacer', exact: true });
  }

  get backButton() {
    return this.page.getByRole('button', { name: 'Volver' });
  }

  // Diálogo de confirmación de eliminación
  get deleteDialog() {
    return this.page.getByRole('alertdialog');
  }

  get confirmDeleteButton() {
    return this.deleteDialog.getByRole('button', { name: 'Eliminar' });
  }

  get cancelDeleteButton() {
    return this.deleteDialog.getByRole('button', { name: 'Cancelar' });
  }

  /** Pestaña de la ficha, por su nombre visible. */
  tab(name: string) {
    return this.page.getByRole('tab', { name, exact: true });
  }

  // Historial de progreso (ProgressTimeline), en su pestaña
  get progressTimelineCard() {
    return this.page.getByTestId('progress-timeline-card');
  }

  get timelineEvents() {
    return this.page.locator('[data-testid^="timeline-event-"]');
  }

  // Modal de reinicio de progreso (ResetProgressModal)
  get resetProgressDialog() {
    return this.page.getByRole('alertdialog', { name: 'Reiniciar progreso' });
  }

  get confirmResetButton() {
    return this.resetProgressDialog.getByRole('button', { name: 'Reiniciar y guardar' });
  }

  get cancelResetButton() {
    return this.resetProgressDialog.getByRole('button', { name: 'Cancelar' });
  }

  get resetReasonInput() {
    return this.resetProgressDialog.locator('#reset-reason');
  }

  // Formulario «Corregir datos»
  get editFormTitle() {
    return this.page.getByText('Corregir datos', { exact: true });
  }

  get titleInput() {
    return this.page.getByLabel('Título');
  }

  get saveChangesButton() {
    return this.page.getByRole('button', { name: 'Guardar cambios' });
  }

  /** Selector nativo de tipo del formulario de edición (id="type"). */
  get editTypeSelector() {
    return this.page.locator('#type');
  }

  // --- Actions ---

  async navigate(entryId: string) {
    await this.goto(`/entries/${entryId}`);
    await this.page.waitForLoadState('domcontentloaded');
  }

  async clickEdit() {
    await this.editButton.click();
  }

  async editTitle(newTitle: string) {
    await this.clickEdit();
    await this.titleInput.fill(newTitle);
    await this.saveChangesButton.click();
  }

  async setProgress(value: string) {
    await this.progressInput.fill(value);
    await this.progressInput.press('Enter');
  }

  async openDeleteDialog() {
    await this.deleteButton.click();
  }

  async confirmDelete() {
    await this.confirmDeleteButton.click();
  }

  async cancelDelete() {
    await this.cancelDeleteButton.click();
  }

  /** Cambia el tipo en el formulario de edición y guarda (sin cambiar título). */
  async changeTypeAndSave(type: 'anime' | 'manga' | 'game') {
    const labels: Record<string, string> = {
      anime: 'Anime',
      manga: 'Manga',
      game: 'Videojuego',
    };
    await this.clickEdit();
    await this.editTypeSelector.selectOption({ label: labels[type] });
    await this.saveChangesButton.click();
  }
}
