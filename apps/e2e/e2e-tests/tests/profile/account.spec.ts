import { readFile } from 'node:fs/promises';
import { test, expect } from '@playwright/test';
import { LoginPage } from '../../page-objects/LoginPage';
import { ProfilePage } from '../../page-objects/ProfilePage';
import { createTestUserAndLogin, type TestUser } from '../../utils/auth-helper';
import { API_BASE_URL } from '../../utils/test-config';

/**
 * Cuenta: sesiones abiertas, contraseña, descarga de datos y borrado (ADR-034).
 */
test.describe('Cuenta', () => {
  let user: TestUser;
  let profilePage: ProfilePage;

  test.beforeEach(async ({ page }) => {
    user = await createTestUserAndLogin(page);
    profilePage = new ProfilePage(page);
    await profilePage.navigate();
  });

  test('cierra a distancia la sesión de otro navegador', async ({ page, browser }) => {
    // ARRANGE — la misma cuenta, abierta en un segundo navegador
    const other = await browser.newContext({
      userAgent: 'Mozilla/5.0 (Android 16; Mobile; rv:146.0) Gecko/146.0 Firefox/146.0',
    });
    const otherPage = await other.newPage();
    const otherLogin = new LoginPage(otherPage);
    await otherLogin.navigate();
    await otherLogin.login(user.email, user.password);
    await expect(otherPage).toHaveURL('/');
    await page.reload();

    // ACT
    await expect(profilePage.sessions).toHaveCount(2);
    await profilePage.closeSessionButton('Firefox en Android').click();

    // ASSERT — desaparece de la lista y el otro navegador se queda fuera
    await expect(profilePage.sessions).toHaveCount(1);
    await expect(profilePage.sessions).toContainText('Esta sesión');
    await otherPage.goto('/profile');
    await expect(otherPage).toHaveURL('/login');
    await other.close();
  });

  test('cambia la contraseña sin perder esta sesión y estrena código', async ({ page }) => {
    await profilePage.changePassword(user.password, 'OtraClave456!');

    await expect(page.getByText(/^Contraseña cambiada\./)).toBeVisible();
    await expect(page.getByTestId('recovery-code')).not.toHaveText(user.recoveryCode);
    await page.reload();
    await expect(profilePage.heading).toBeVisible();
    const oldPassword = await page.request.post(`${API_BASE_URL}/auth/login`, {
      data: { email: user.email, password: user.password },
    });
    expect(oldPassword.status()).toBe(401);
    const oldCode = await page.request.post(`${API_BASE_URL}/auth/recover`, {
      data: { email: user.email, recovery_code: user.recoveryCode, new_password: 'Intruso789!' },
    });
    expect(oldCode.status()).toBe(400);
  });

  test('descarga los datos de la cuenta en JSON', async ({ page }) => {
    const downloading = page.waitForEvent('download');
    await profilePage.exportButton.click();
    const download = await downloading;

    expect(download.suggestedFilename()).toMatch(/^glyphlog-datos-\d{4}-\d{2}-\d{2}\.json$/);
    const content = await readFile(await download.path(), 'utf8');
    expect(JSON.parse(content)).toMatchObject({ account: { email: user.email } });
    expect(content).not.toContain('hash');
  });

  test('borra la cuenta tras escribir BORRAR y vuelve a la portada', async ({ page }) => {
    await profilePage.deleteAccount('BORRAR');

    await expect(page).toHaveURL('/');
    await expect(page.getByText('Cuenta borrada', { exact: true })).toBeVisible();
    const login = await page.request.post(`${API_BASE_URL}/auth/login`, {
      data: { email: user.email, password: user.password },
    });
    expect(login.status()).toBe(401);
  });
});
