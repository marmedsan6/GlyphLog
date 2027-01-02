import { test, expect } from '@playwright/test';
import { RecoverPage } from '../../page-objects/RecoverPage';

/**
 * Recuperar la cuenta con un enlace por correo (ADR-046). Aquí no llega ningún correo: el
 * canje de un enlace bueno se prueba en la API, con un servidor SMTP falso.
 */
test.describe('Recuperar la cuenta', () => {
  test('se llega desde el acceso y se puede pedir un enlace', async ({ page }) => {
    const recoverPage = new RecoverPage(page);
    await page.route('**/auth/recover/request', (route) => route.fulfill({ status: 202 }));

    await page.goto('/login');
    await page.getByRole('link', { name: 'He olvidado la contraseña' }).click();
    await expect(page).toHaveURL('/recover');
    await recoverPage.request('alguien@example.com');

    await expect(page.getByText(/Si hay una cuenta con ese correo/)).toBeVisible();
  });

  test('un enlace caducado sale de la dirección y ofrece pedir otro', async ({ page }) => {
    const recoverPage = new RecoverPage(page);
    await page.route('**/auth/recover/link', (route) =>
      route.fulfill({ status: 400, json: { code: 'link_invalid', detail: 'No vale' } })
    );

    await page.goto('/recover#token=caducado');
    await expect(page).toHaveURL('/recover');
    await recoverPage.changePassword('OtraClave456!');

    await expect(recoverPage.errorMessage).toContainText('Este enlace ya no vale');
    await page.getByRole('button', { name: 'Pedir otro enlace' }).click();
    await expect(page.getByLabel('Email')).toBeVisible();
  });
});
