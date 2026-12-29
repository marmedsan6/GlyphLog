import { test, expect } from '@playwright/test';
import { GlyphAiConnectPage } from '../../page-objects/GlyphAiConnectPage';
import { ProfilePage } from '../../page-objects/ProfilePage';
import { createTestUserAndLogin } from '../../utils/auth-helper';
import { API_BASE_URL } from '../../utils/test-config';

/**
 * GlyphAI con el asistente propio de la persona (Perfil → GlyphAI).
 *
 * La página /glyphai/connect crea un token de asistente (90 días, se renueva
 * con el uso y se revoca desde Perfil → Dispositivos) y muestra los ejemplos
 * de Claude Code, Codex y otros clientes MCP con ese token dentro.
 */

test.describe('GlyphAI con tu propio asistente', () => {
  test('should create an assistant token and show it in the client snippets', async ({
    page,
    context,
  }) => {
    // ARRANGE
    await createTestUserAndLogin(page);
    await context.grantPermissions(['clipboard-read', 'clipboard-write']);
    const connectPage = new GlyphAiConnectPage(page);
    await connectPage.navigate();

    // ASSERT — antes de crear el token los ejemplos llevan el marcador
    await expect(connectPage.heading).toBeVisible();
    await expect(connectPage.snippet('Claude Code')).toContainText('<tu_token>');

    // ACT
    await connectPage.createToken('Claude de prueba');

    // ASSERT — el token solo se muestra ahora y viaja dentro de cada ejemplo
    await expect(connectPage.tokenStatus).toContainText('Token «Claude de prueba» creado');
    await expect(connectPage.snippet('Claude Code')).not.toContainText('<tu_token>');
    await expect(connectPage.snippet('Claude Code')).toContainText('claude mcp add');
    await expect(connectPage.snippet('Claude Code')).toContainText('Bearer ');
    await expect(connectPage.snippet('Codex (OpenAI)')).toContainText('[mcp_servers.glyphlog]');
    await expect(connectPage.snippet('Otros clientes MCP (.mcp.json)')).toContainText('/mcp');

    // ACT — copiar el comando de Claude Code
    await connectPage.copyButton('Claude Code').click();

    // ASSERT
    await expect(connectPage.copyButton('Claude Code')).toContainText('Copiado');
  });

  test('should list the assistant token in the profile and revoke it', async ({ page }) => {
    // ARRANGE — token creado por API, como lo hace la página de conexión
    const { token } = await createTestUserAndLogin(page);
    const response = await page.request.post(`${API_BASE_URL}/devices/assistant`, {
      headers: { Authorization: `Bearer ${token}` },
      data: { device_name: 'Asistente de prueba' },
    });
    expect(response.status()).toBe(201);

    const profilePage = new ProfilePage(page);
    await profilePage.navigate();

    // ASSERT — el token aparece como dispositivo de asistente y activo
    await expect(profilePage.deviceSection).toBeVisible();
    await expect(page.getByText('Asistente de prueba', { exact: true })).toBeVisible();
    await expect(page.getByText('Asistente (MCP)', { exact: true })).toBeVisible();
    await expect(page.getByText('Activo', { exact: true })).toBeVisible();

    // ACT — revocar con confirmación
    await profilePage.revokeButton.click();
    await expect(profilePage.revokeDialog).toContainText('¿Revocar acceso al dispositivo?');
    await profilePage.confirmRevokeButton.click();

    // ASSERT — el aviso confirma el cambio y el token desaparece de la lista
    await expect(page.getByText('Dispositivo revocado', { exact: true })).toBeVisible();
    await expect(page.getByText('No tienes ningún dispositivo emparejado.')).toBeVisible();
    await expect(profilePage.revokeButton).toHaveCount(0);
    await expect(page.getByText('Asistente de prueba', { exact: true })).toHaveCount(0);
  });
});
