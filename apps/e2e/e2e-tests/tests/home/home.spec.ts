import { test, expect } from '@playwright/test';
import { HomePage } from '../../page-objects/HomePage';
import { mockDiscover } from '../../fixtures/api-mocks';

/**
 * Portada pública de descubrimiento sin sesión, con /discover/* simulados.
 */
test.describe('Home Page (sin sesión)', () => {
  let homePage: HomePage;

  test.beforeEach(async ({ page }) => {
    homePage = new HomePage(page);
  });

  test('shows the public header, the intro and every public section', async ({ page }) => {
    const homeRequests: string[] = [];
    page.on('request', (request) => {
      if (request.url().includes('/api/v1/home/')) homeRequests.push(request.url());
    });
    await mockDiscover(page);
    await homePage.navigate();

    await expect(homePage.loginLink).toBeVisible();
    await expect(homePage.registerLink).toBeVisible();
    await expect(homePage.intro).toBeVisible();
    await expect(
      homePage.mangaSection.getByText('Paper Crane', { exact: true }).last()
    ).toBeVisible();
    await expect(
      homePage.gamesSection.getByText('Ember & Iron', { exact: true }).last()
    ).toBeVisible();
    await expect(homePage.statsSection.getByRole('heading', { name: 'Géneros' })).toBeVisible();
    await expect(
      homePage.statsSection.getByRole('heading', { name: 'Mejor valoradas' })
    ).toBeVisible();
    await expect(homePage.statsSection.getByRole('link', { name: 'Crear cuenta' })).toBeVisible();
    await expect(
      homePage.forYouSection.getByRole('link', { name: 'Crear cuenta gratis' })
    ).toHaveAttribute('href', '/register');
    expect(homeRequests).toHaveLength(0);
  });

  test('(a) shows the current season pressed, its feature and 8 grid items', async ({ page }) => {
    await mockDiscover(page);
    await homePage.navigate();

    await expect(homePage.seasonButton('Otoño 2026')).toHaveAttribute('aria-pressed', 'true');
    await expect(homePage.featureHeading).toHaveText('Otoño serie 1');
    await expect(homePage.seasonGridItems).toHaveCount(8);
  });

  test('(b) switching to the next season changes the content', async ({ page }) => {
    await mockDiscover(page);
    await homePage.navigate();

    await homePage.seasonButton('Invierno 2027').click();

    await expect(homePage.seasonButton('Invierno 2027')).toHaveAttribute('aria-pressed', 'true');
    await expect(homePage.featureHeading).toHaveText('Invierno serie 1');
    await expect(
      homePage.seasonSection.getByText('Empieza en enero.', { exact: false })
    ).toBeVisible();
  });

  test('(c) adding without an account asks to create one', async ({ page }) => {
    await mockDiscover(page);
    await homePage.navigate();

    await homePage.firstGridAddButton.click();

    await expect(homePage.accountNotice).toBeVisible();
    await homePage.accountNoticeLink.click();
    await expect(page).toHaveURL('/register');
  });

  test('(d) a failing games endpoint only breaks the games section', async ({ page }) => {
    await mockDiscover(page, { gamesStatus: 503 });
    await homePage.navigate();

    await expect(
      homePage.gamesSection.getByText('No hemos podido cargar los juegos.')
    ).toBeVisible();
    await expect(homePage.gamesSection.getByRole('button', { name: 'Reintentar' })).toBeVisible();
    await expect(homePage.featureHeading).toHaveText('Otoño serie 1');
    await expect(
      homePage.mangaSection.getByText('Paper Crane', { exact: true }).last()
    ).toBeVisible();
  });

  test('navigates to login from «Entrar»', async ({ page }) => {
    await mockDiscover(page);
    await homePage.navigate();
    await homePage.clickLogin();
    await expect(page).toHaveURL('/login');
  });

  test('navigates to register from «Crear cuenta»', async ({ page }) => {
    await mockDiscover(page);
    await homePage.navigate();
    await homePage.clickRegister();
    await expect(page).toHaveURL('/register');
  });
});
