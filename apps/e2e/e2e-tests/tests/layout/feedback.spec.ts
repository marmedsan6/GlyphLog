import { test, expect } from '@playwright/test';
import { createTestUserAndLogin } from '../../utils/auth-helper';

test.describe('¿Echas algo en falta?', () => {
  // Al elegir una opción se cierran el menú y el cajón: la página tiene que seguir respondiendo.
  test('se abre desde el cajón del móvil y envía un fallo', async ({ page }) => {
    await page.setViewportSize({ width: 390, height: 844 });
    await createTestUserAndLogin(page);
    await page.goto('/collection');

    await page.getByRole('button', { name: 'Abrir menú de navegación' }).click();
    await page.getByRole('button', { name: 'Menú de perfil' }).click();
    await expect(page.getByRole('menuitem', { name: /Buzón/ })).toHaveCount(0);
    await page.getByRole('menuitem', { name: '¿Echas algo en falta?' }).click();

    await page.getByRole('button', { name: 'Algo falla' }).click();
    await page.getByLabel('¿Qué estabas haciendo y qué ha pasado?').fill('El botón no responde');
    await page.getByRole('button', { name: 'Enviar' }).click();
    await expect(page.getByText('Recibido, gracias.')).toBeVisible();
  });

  test('el buzón no se abre con otra cuenta', async ({ page }) => {
    await createTestUserAndLogin(page);
    await page.goto('/inbox');
    await expect(page.getByText(/solo lo puede ver quien administra/)).toBeVisible();
  });
});
