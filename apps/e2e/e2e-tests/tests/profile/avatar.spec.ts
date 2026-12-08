import { test, expect } from '@playwright/test';
import { ProfilePage } from '../../page-objects/ProfilePage';
import { createTestUserAndLogin } from '../../utils/auth-helper';
import { mockAvatarUpload, mockAvatarDelete } from '../../fixtures/api-mocks';

/**
 * Acceptance tests del avatar de perfil (RF-4).
 *
 * Cubre subir un avatar (seleccionar imagen → recortar en el diálogo →
 * POST /users/me/avatar) y eliminarlo (DELETE /users/me/avatar).
 *
 * La subida se mockea porque el endpoint real escribe en disco; lo que se
 * valida aquí es el flujo completo de UI: file input → cropper → confirmación
 * → toast de éxito.
 */

/** PNG de 1x1 píxel válido (pasa la validación de tipo y tamaño del frontend). */
const PNG_1X1 = Buffer.from(
  'iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR42mP8z8BQDwAEhQGAhKmMIQAAAABJRU5ErkJggg==',
  'base64'
);

test.describe('Profile — avatar', () => {
  test.beforeEach(async ({ page }) => {
    await createTestUserAndLogin(page);
  });

  test('should upload an avatar through the cropper dialog', async ({ page }) => {
    // ARRANGE
    await mockAvatarUpload(page);
    const profilePage = new ProfilePage(page);
    await profilePage.navigate();

    // ACT — seleccionar una imagen (input file oculto)
    await profilePage.avatarFileInput.setInputFiles({
      name: 'avatar.png',
      mimeType: 'image/png',
      buffer: PNG_1X1,
    });

    // ASSERT — se abre el diálogo de recorte
    await expect(profilePage.cropperDialog).toBeVisible();

    // ACT — confirmar el recorte (POST /users/me/avatar mockeado)
    await profilePage.applyCropButton.click();

    // ASSERT — toast de éxito y el diálogo se cierra
    await expect(page.getByText('Avatar actualizado', { exact: true })).toBeVisible();
    await expect(profilePage.cropperDialog).toHaveCount(0);
  });

  test('should reject an invalid avatar file type without calling the API', async ({ page }) => {
    // ARRANGE — espía: si se llama al endpoint, el test falla
    let uploadCalled = false;
    await page.route('**/api/v1/users/me/avatar', (route) => {
      uploadCalled = true;
      void route.fallback();
    });

    const profilePage = new ProfilePage(page);
    await profilePage.navigate();

    // ACT — seleccionar un archivo que no es imagen
    await profilePage.avatarFileInput.setInputFiles({
      name: 'notes.txt',
      mimeType: 'text/plain',
      buffer: Buffer.from('hola'),
    });

    // ASSERT — error de validación inline, sin diálogo ni llamada a la API
    await expect(page.getByText('El avatar debe ser JPG, PNG o WebP')).toBeVisible();
    await expect(profilePage.cropperDialog).toHaveCount(0);
    expect(uploadCalled).toBe(false);
  });

  test('should delete the avatar', async ({ page }) => {
    // ARRANGE
    await mockAvatarDelete(page);
    const profilePage = new ProfilePage(page);
    await profilePage.navigate();

    // ACT
    await profilePage.deleteAvatarButton.click();

    // ASSERT — toast de éxito (DELETE /users/me/avatar mockeado)
    await expect(page.getByText('Avatar eliminado', { exact: true })).toBeVisible();
  });
});
