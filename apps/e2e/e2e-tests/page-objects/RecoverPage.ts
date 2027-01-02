import { Page } from '@playwright/test';
import { BasePage } from './BasePage';

/**
 * Recuperar la cuenta con un enlace por correo (ADR-046).
 */
export class RecoverPage extends BasePage {
  constructor(page: Page) {
    super(page);
  }

  // --- Locator Getters ---

  get errorMessage() {
    return this.page.getByRole('alert');
  }

  // --- Actions ---

  async request(email: string) {
    await this.page.getByLabel('Email').fill(email);
    await this.page.getByRole('button', { name: 'Enviarme un enlace' }).click();
  }

  async changePassword(newPassword: string) {
    await this.page.getByLabel('Contraseña nueva', { exact: true }).fill(newPassword);
    await this.page.getByLabel('Repite la contraseña nueva').fill(newPassword);
    await this.page.getByRole('button', { name: 'Cambiar contraseña' }).click();
  }
}
