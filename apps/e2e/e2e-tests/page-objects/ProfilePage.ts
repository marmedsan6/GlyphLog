import { Page } from '@playwright/test';
import { AppLayout } from './AppLayout';

/**
 * Página de perfil del usuario (requiere autenticación).
 * Permite ver y editar username, bio, avatar y gestionar dispositivos.
 */
export class ProfilePage extends AppLayout {
  constructor(page: Page) {
    super(page);
  }

  // --- Locator Getters ---

  get heading() {
    return this.page.getByText('Mi perfil', { exact: true });
  }

  get editButton() {
    return this.page.getByRole('button', { name: 'Editar perfil' });
  }

  get usernameInput() {
    return this.page.getByLabel('Nombre de usuario');
  }

  get bioInput() {
    return this.page.getByLabel('Bio');
  }

  get saveButton() {
    return this.page.getByRole('button', { name: 'Guardar cambios' });
  }

  get cancelButton() {
    return this.page.getByRole('button', { name: 'Cancelar' });
  }

  get deviceSection() {
    return this.page.getByText('Dispositivos emparejados', { exact: true });
  }

  /** Botón de revocar de un dispositivo activo (uno por fila). */
  get revokeButton() {
    return this.page.getByRole('button', { name: 'Revocar' });
  }

  get revokeDialog() {
    return this.page.getByRole('alertdialog');
  }

  get confirmRevokeButton() {
    return this.page.getByRole('button', { name: 'Sí, revocar' });
  }

  get importSectionHeading() {
    return this.page.getByText('Importaciones', { exact: true });
  }

  get importLink() {
    return this.page.getByRole('link', { name: 'Importar entradas' });
  }

  // --- Avatar ---

  get changeAvatarButton() {
    return this.page.getByRole('button', { name: 'Cambiar avatar' });
  }

  get deleteAvatarButton() {
    return this.page.getByRole('button', { name: 'Eliminar avatar' });
  }

  /** Input file oculto que abre el cropper al seleccionar imagen. */
  get avatarFileInput() {
    return this.page.locator('input[type="file"]');
  }

  /** Diálogo del recortador (AlertDialog "Ajustar imagen de portada"). */
  get cropperDialog() {
    return this.page.getByRole('alertdialog');
  }

  get applyCropButton() {
    return this.page.getByRole('button', { name: 'Aplicar recorte' });
  }

  // --- Cuenta ---

  /** Navegadores con la sesión abierta, uno por fila. */
  get sessions() {
    return this.page.getByRole('listitem').filter({ hasText: /Esta sesión|Último uso/ });
  }

  closeSessionButton(client: string) {
    return this.page.getByRole('button', { name: `Cerrar la sesión de ${client}` });
  }

  get exportButton() {
    return this.page.getByRole('button', { name: 'Descargar mis datos' });
  }

  // --- Actions ---

  async navigate() {
    await this.goto('/profile?tab=ajustes');
    await this.page.waitForLoadState('domcontentloaded');
  }

  async clickEdit() {
    await this.editButton.click();
  }

  async saveUsernameAndBio(username: string, bio: string) {
    await this.clickEdit();
    await this.usernameInput.fill(username);
    await this.bioInput.fill(bio);
    await this.saveButton.click();
  }

  async save() {
    await this.saveButton.click();
  }

  async cancel() {
    await this.cancelButton.click();
  }

  async changePassword(current: string, next: string) {
    await this.page.getByRole('button', { name: 'Cambiar contraseña' }).click();
    await this.page.getByLabel('Contraseña actual').fill(current);
    await this.page.getByLabel('Contraseña nueva', { exact: true }).fill(next);
    await this.page.getByLabel('Repite la contraseña nueva').fill(next);
    await this.page.getByRole('button', { name: 'Guardar contraseña' }).click();
  }

  async deleteAccount(confirmation: string) {
    await this.page.getByRole('button', { name: 'Borrar mi cuenta' }).click();
    await this.page.getByLabel('Escribe BORRAR para confirmar').fill(confirmation);
    await this.page.getByRole('button', { name: 'Borrar cuenta' }).click();
  }
}
