import { test, expect } from '@playwright/test';
import { LoginPage } from '../../page-objects/LoginPage';
import { RecoverPage } from '../../page-objects/RecoverPage';
import { registerTestUser } from '../../utils/auth-helper';

/**
 * Recuperar la cuenta con el código, la segunda vía junto al enlace por correo (ADR-034 y 046).
 */
test.describe('Recuperar la cuenta', () => {
  test('cambia la contraseña con el código y lo gasta', async ({ page }) => {
    // ARRANGE — el código se copia a mano: en minúsculas y con espacios
    const user = await registerTestUser(page);
    await page.context().clearCookies();
    const typedByHand = user.recoveryCode.toLowerCase().replace(/-/g, ' ');
    const recoverPage = new RecoverPage(page);

    // ACT — se llega desde el acceso
    await page.goto('/login');
    await page.getByRole('link', { name: 'He olvidado la contraseña' }).click();
    await expect(page).toHaveURL('/recover');
    await recoverPage.recover(user.email, typedByHand, 'OtraClave456!');

    // ASSERT — hay código nuevo, y la contraseña nueva abre la sesión
    await expect(recoverPage.newCode).toBeVisible();
    await expect(recoverPage.newCode).not.toHaveText(user.recoveryCode);
    await recoverPage.confirmSaved();
    await expect(page).toHaveURL('/login');
    await new LoginPage(page).login(user.email, 'OtraClave456!');
    await expect(page).toHaveURL('/');

    // ASSERT — el código usado ya no vale
    await recoverPage.navigate();
    await recoverPage.recover(user.email, user.recoveryCode, 'TerceraClave789!');
    await expect(recoverPage.errorMessage).toBeVisible();
    await expect(recoverPage.newCode).toHaveCount(0);
  });
});
