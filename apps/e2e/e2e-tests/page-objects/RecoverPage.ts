import { Page } from '@playwright/test';
import { BasePage } from './BasePage';

/**
 * Recuperar la cuenta con el código que se entrega al registrarse (ADR-034).
 */
export class RecoverPage extends BasePage {
  constructor(page: Page) {
    super(page);
  }

  // --- Locator Getters ---

  get errorMessage() {
    return this.page.getByRole('alert');
  }

  /** Código nuevo, que sustituye al usado. */
  get newCode() {
    return this.page.getByTestId('recovery-code');
  }

  // --- Actions ---

  async navigate() {
    await this.goto('/recover');
  }

  async recover(email: string, code: string, newPassword: string) {
    await this.page.getByRole('button', { name: 'Tengo un código de recuperación' }).click();
    await this.page.getByLabel('Email').fill(email);
    await this.page.getByLabel('Código de recuperación').fill(code);
    await this.page.getByLabel('Contraseña nueva', { exact: true }).fill(newPassword);
    await this.page.getByLabel('Repite la contraseña nueva').fill(newPassword);
    await this.page.getByRole('button', { name: 'Cambiar contraseña' }).click();
  }

  async confirmSaved() {
    await this.page.getByLabel('Lo he guardado').click();
    await this.page.getByRole('button', { name: 'Ir a iniciar sesión' }).click();
  }
}
