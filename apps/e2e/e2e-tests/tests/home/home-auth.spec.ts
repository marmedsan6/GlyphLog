import { test, expect } from '@playwright/test';
import { HomePage } from '../../page-objects/HomePage';
import { CollectionPage } from '../../page-objects/CollectionPage';
import { mockDiscover, mockForYou } from '../../fixtures/api-mocks';
import { createTestUserAndLogin } from '../../utils/auth-helper';
import { createEntryViaApi, updateProgressViaApi } from '../../utils/helpers';

/**
 * Portada con sesión (CA-48): /discover/* y /home/for-you simulados con `page.route`;
 * /home/me y el alta de entradas van contra el stack real.
 *
 * El anime en curso se llama como el tercer elemento de la temporada simulada
 * («Otoño serie 3»), así que también sirve para comprobar «En tu lista» por título.
 */
test.describe('Home Page (con sesión)', () => {
  const IN_PROGRESS = 'Otoño serie 3';

  test('shows the personal layer and adding from the grid marks the item', async ({ page }) => {
    const user = await createTestUserAndLogin(page);
    await createEntryViaApi(page, user.token, {
      title: 'Monster',
      type: 'anime',
      status: 'completed',
      rating: 9,
    });
    const watching = await createEntryViaApi(page, user.token, {
      title: IN_PROGRESS,
      type: 'anime',
      status: 'watching',
      progressTotal: 12,
      progressUnit: 'episodes',
    });
    await updateProgressViaApi(page, user.token, watching.id, 4);

    await mockDiscover(page);
    await mockForYou(page);
    const homePage = new HomePage(page);
    await homePage.navigate();

    // «Sigues viendo» con la entrada en curso.
    const card = homePage.continuingCards.filter({ hasText: IN_PROGRESS });
    await expect(card).toBeVisible();
    await expect(card).toContainText('Episodio 4 de 12');

    // «En tu lista» sobre el elemento de la temporada con el mismo título, sin botón.
    const owned = homePage.seasonGridItem(IN_PROGRESS);
    await expect(owned.getByText('En tu lista', { exact: true })).toBeVisible();
    await expect(owned.getByRole('button')).toHaveCount(0);

    // «Tu ritmo»: 8 barras, con los episodios marcados en la última semana.
    await expect(homePage.paceBars).toHaveCount(8);
    await expect(homePage.paceBars.last()).toHaveAccessibleName(/: 4 episodios/);

    // «Para ti»: tres recomendaciones y el enlace a GlyphAI.
    await expect(homePage.forYouCards).toHaveCount(3);
    await expect(homePage.forYouCards.first()).toContainText(
      'Le diste un 9 a Monster, que también es de misterio.'
    );
    await expect(homePage.askGlyphAILink).toHaveAttribute('href', '/chat');

    // Añadir desde la cuadrícula: alta real y el elemento queda como añadido.
    await homePage.seasonSection.getByRole('button', { name: 'Añadir: Otoño serie 2' }).click();
    const added = homePage.seasonSection.getByRole('button', {
      name: 'Añadido a tu lista: Otoño serie 2',
    });
    await expect(added).toBeVisible();
    await expect(added).toBeDisabled();
    await expect(
      homePage.seasonGridItem('Otoño serie 2').getByText('En tu lista', { exact: true })
    ).toBeVisible();

    // La entrada está en la colección.
    const collectionPage = new CollectionPage(page);
    await collectionPage.goto('/collection');
    await expect(collectionPage.entryCards.filter({ hasText: 'Otoño serie 2' })).toHaveCount(1);
  });
});
