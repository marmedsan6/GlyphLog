import { Page } from '@playwright/test';
import { BasePage } from './BasePage';

/**
 * Portada de descubrimiento (`/`). Es pública: sin sesión lleva una cabecera propia
 * con «Entrar» y «Crear cuenta»; con sesión se pinta dentro de AppLayout.
 */
export class HomePage extends BasePage {
  constructor(page: Page) {
    super(page);
  }

  // --- Locator Getters ---

  get header() {
    return this.page.getByRole('banner');
  }

  get loginLink() {
    return this.header.getByRole('link', { name: 'Entrar' });
  }

  get registerLink() {
    return this.header.getByRole('link', { name: 'Crear cuenta' });
  }

  get intro() {
    return this.page.getByText('GlyphLog es tu registro de anime, manga, videojuegos, series y películas.');
  }

  get themeToggle() {
    return this.page.getByRole('button', {
      name: /cambiar tema|toggle theme/i,
    });
  }

  get seasonSection() {
    return this.page.getByRole('region', { name: 'Temporada de anime' });
  }

  seasonButton(label: string) {
    return this.seasonSection.getByRole('button', { name: label });
  }

  get featureHeading() {
    return this.seasonSection.getByRole('heading', { level: 3 });
  }

  get seasonGridItems() {
    return this.seasonSection
      .getByRole('list', { name: 'Más series de la temporada' })
      .getByRole('listitem');
  }

  get firstGridAddButton() {
    // El nombre accesible es «Añadir: <obra>»; el texto visible, solo «Añadir».
    return this.seasonSection.getByRole('button', { name: /^Añadir: / }).first();
  }

  get mangaSection() {
    return this.page.getByRole('region', { name: 'Lo que más se lee' });
  }

  get gamesSection() {
    return this.page.getByRole('region', { name: 'Los juegos más esperados' });
  }

  get statsSection() {
    return this.page.getByRole('region', { name: 'La temporada en cifras' });
  }

  get forYouSection() {
    return this.page.getByRole('region', { name: 'Para ti' });
  }

  /** Elemento de la cuadrícula de temporada por su título visible. */
  seasonGridItem(title: string) {
    return this.seasonGridItems.filter({ has: this.page.getByText(title, { exact: true }) });
  }

  get continuingSection() {
    return this.page.getByRole('region', { name: 'Sigues viendo' });
  }

  get continuingCards() {
    return this.continuingSection
      .getByRole('list', { name: 'Series en curso' })
      .getByRole('listitem');
  }

  /** Barras de «Tu ritmo»: una por semana, con su etiqueta accesible. */
  get paceBars() {
    return this.statsSection
      .getByRole('list', { name: 'Episodios por semana' })
      .getByRole('img');
  }

  get forYouCards() {
    return this.forYouSection
      .getByRole('list', { name: 'Recomendaciones' })
      .getByRole('listitem');
  }

  get askGlyphAILink() {
    return this.forYouSection.getByRole('link', { name: 'Pedir más a GlyphAI' });
  }

  get accountNotice() {
    return this.page
      .getByRole('status')
      .filter({ hasText: 'Para guardarlo necesitas una cuenta.' });
  }

  get accountNoticeLink() {
    return this.accountNotice.getByRole('link', { name: 'Crear cuenta' });
  }

  // --- Actions ---

  async navigate() {
    await this.goto('/');
    await this.page.waitForLoadState('domcontentloaded');
  }

  async clickLogin() {
    await this.loginLink.click();
  }

  async clickRegister() {
    await this.registerLink.click();
  }
}
