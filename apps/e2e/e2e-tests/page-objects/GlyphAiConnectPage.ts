import { Page } from '@playwright/test';
import { AppLayout } from './AppLayout';

/**
 * Página /glyphai/connect (requiere autenticación).
 *
 * Sirve para usar GlyphAI desde el asistente propio de la persona (Claude Code,
 * Codex u otro cliente MCP): crea un token de asistente y muestra los ejemplos
 * de configuración con ese token dentro.
 */
export class GlyphAiConnectPage extends AppLayout {
  constructor(page: Page) {
    super(page);
  }

  // --- Locator Getters ---

  get heading() {
    return this.page.getByRole('heading', { name: 'Usa GlyphAI con tu propio asistente' });
  }

  get nameInput() {
    return this.page.getByLabel('Nombre');
  }

  get createTokenButton() {
    return this.page.getByRole('button', { name: 'Crear token' });
  }

  /** Aviso con el token recién creado (solo se muestra una vez). */
  get tokenStatus() {
    return this.page.getByRole('status');
  }

  get tokenError() {
    return this.page.getByRole('alert');
  }

  /** Bloque de configuración de un cliente, por su título. */
  snippet(title: 'Claude Code' | 'Codex (OpenAI)' | 'Otros clientes MCP (.mcp.json)') {
    return this.page.getByRole('region', { name: title });
  }

  /** Botón de copiar del bloque indicado (su aria-label no cambia al copiar). */
  copyButton(title: 'Claude Code' | 'Codex (OpenAI)' | 'Otros clientes MCP (.mcp.json)') {
    return this.page.getByRole('button', { name: `Copiar ${title}` });
  }

  // --- Actions ---

  async navigate() {
    await this.goto('/glyphai/connect');
    await this.page.waitForLoadState('domcontentloaded');
  }

  async createToken(name: string) {
    await this.nameInput.fill(name);
    await this.createTokenButton.click();
  }
}
