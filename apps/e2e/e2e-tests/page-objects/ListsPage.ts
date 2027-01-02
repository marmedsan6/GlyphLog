import { Page } from '@playwright/test';
import { AppLayout } from './AppLayout';

/**
 * «Mis listas», una lista y el formulario de crear y editar (requiere autenticación).
 */
export class ListsPage extends AppLayout {
  constructor(page: Page) {
    super(page);
  }

  // --- Locator Getters ---

  get heading() {
    return this.page.getByRole('heading', { level: 1 });
  }

  /** Tarjeta de «Mis listas», con el nombre y cuántas obras tiene. */
  listCard(name: string) {
    return this.page.getByRole('main').getByRole('link', { name: new RegExp(`^${name} \\d+ obra`) });
  }

  get works() {
    return this.page.getByTestId('entry-card');
  }

  get editLink() {
    return this.page.getByRole('link', { name: 'Editar lista' });
  }

  get deleteButton() {
    return this.page.getByRole('button', { name: 'Borrar lista' });
  }

  get deleteDialog() {
    return this.page.getByRole('alertdialog', { name: '¿Borrar lista?' });
  }

  get nameInput() {
    return this.page.getByLabel('Nombre');
  }

  get saveButton() {
    return this.page.getByRole('button', { name: /^(Crear lista|Guardar cambios)$/ });
  }

  kindButton(label: 'La lleno yo' | 'Se llena sola') {
    return this.page.getByRole('button', { name: label });
  }

  filter(label: 'Tipo' | 'Estado' | 'Género' | 'Nota mínima') {
    return this.page.getByLabel(label, { exact: true });
  }

  // --- Actions ---

  async navigate(path = '') {
    await this.goto(`/lists${path}`);
  }

  async create(name: string, kind: 'La lleno yo' | 'Se llena sola') {
    await this.navigate('/new');
    await this.nameInput.fill(name);
    await this.kindButton(kind).click();
    await this.saveButton.click();
  }
}
