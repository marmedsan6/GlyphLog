import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest'
import { screen, waitFor, within } from '@testing-library/react'
import userEvent from '@testing-library/user-event'
import { useAuthStore } from '@/stores/auth.store'
import {
  makeAnime,
  makeCurrentSeason,
  makeGamesResponse,
  makeManga,
  makeMangaResponse,
} from '@/test/fixtures/discover'
import { makeContinuing, makeForYou, makeHomeMe, makeWeeks } from '@/test/fixtures/home'
import {
  callsTo,
  failWith,
  mockCreateEntry,
  mockGet,
  region,
  renderHome,
  routes,
  seasonLoaded,
  setupHomeApi,
} from '@/test/home-page-harness'

vi.mock('@/lib/api-client')
vi.mock('@/services/entry.service')
vi.mock('@/services/profile.service')
vi.mock('@/lib/env', () => ({
  env: { apiUrl: 'http://localhost:8000/api/v1', apiBaseUrl: '', glyphaiEnabled: false },
}))

const IN_LIST = 'En tu lista'

beforeEach(() => {
  setupHomeApi()
})

afterEach(() => {
  useAuthStore.setState({ isAuthenticated: false })
  vi.useRealTimers()
})

// Elemento de la cuadrícula o de la fila por su título visible.
async function itemByTitle(scope: ReturnType<typeof within>, title: string) {
  return (await scope.findByText(title, { selector: 'p' })).closest('li') as HTMLElement
}

// Temporada con un anime de romaji propio en el tercer puesto de la cuadrícula.
function seasonWithRomaji() {
  const response = makeCurrentSeason()
  response.items[3] = makeAnime({
    id: 1003,
    title: 'Otoño serie 4',
    title_english: 'Otoño serie 4',
    title_romaji: 'Kurai Tsuki',
  })
  return response
}

describe('«En tu lista»', () => {
  it('CA-43: an anime whose romaji matches a stored anime title is marked, without add button', async () => {
    routes['anime-season?current'] = seasonWithRomaji
    routes['manga?trending'] = () =>
      makeMangaResponse('trending', [
        makeManga({
          id: 2003,
          title: 'Kurai Tsuki',
          title_english: null,
          title_romaji: 'Kurai Tsuki',
        }),
      ])
    routes['home/me'] = () =>
      makeHomeMe({ library_titles: { anime: ['  KURAI   tsuki '], manga: [], game: [], series: [], movie: [] } })
    renderHome({ authenticated: true })
    const season = await seasonLoaded()

    const owned = await itemByTitle(season, 'Otoño serie 4')
    expect(await within(owned).findByText(IN_LIST)).toBeInTheDocument()
    expect(within(owned).queryByRole('button')).not.toBeInTheDocument()

    const other = await itemByTitle(season, 'Otoño serie 2')
    expect(within(other).queryByText(IN_LIST)).not.toBeInTheDocument()
    expect(within(other).getByRole('button', { name: 'Añadir: Otoño serie 2' })).toBeEnabled()

    // EC-16: el manga con el mismo título no está en la lista de manga.
    const manga = await itemByTitle(region('Lo que más se lee'), 'Kurai Tsuki')
    expect(within(manga).queryByText(IN_LIST)).not.toBeInTheDocument()
    expect(within(manga).getByRole('button', { name: 'Quiero leerlo: Kurai Tsuki' })).toBeEnabled()
  })

  it('CA-43: without a session there are no ribbons and no /home requests', async () => {
    routes['anime-season?current'] = seasonWithRomaji
    routes['home/me'] = () =>
      makeHomeMe({
        library_titles: { anime: ['Kurai Tsuki'], manga: [], game: [], series: [], movie: [] },
        library_external_ids: { anilist: { anime: ['1001'], manga: [] }, igdb: { game: [] }, trakt: { series: [], movie: [] } },
      })
    renderHome()
    const season = await seasonLoaded()

    await itemByTitle(season, 'Otoño serie 4')
    expect(screen.queryByText(IN_LIST)).not.toBeInTheDocument()
    expect(mockGet.mock.calls.some(([url]) => url.startsWith('/home'))).toBe(false)
  })

  it('CA-56: an id in library_external_ids marks the anime even with another title', async () => {
    routes['home/me'] = () =>
      makeHomeMe({
        library_external_ids: {
          anilist: { anime: ['1000', '1001'], manga: ['1002'] },
          igdb: { game: ['3001'] }, trakt: { series: [], movie: [] },
        },
      })
    renderHome({ authenticated: true })
    const season = await seasonLoaded()

    const owned = await itemByTitle(season, 'Otoño serie 2')
    expect(await within(owned).findByText(IN_LIST)).toBeInTheDocument()
    expect(within(owned).queryByRole('button')).not.toBeInTheDocument()

    // El mismo id guardado como manga no marca al anime.
    const sameIdAsManga = await itemByTitle(season, 'Otoño serie 3')
    expect(within(sameIdAsManga).queryByText(IN_LIST)).not.toBeInTheDocument()
    expect(
      within(sameIdAsManga).getByRole('button', { name: 'Añadir: Otoño serie 3' })
    ).toBeEnabled()

    // La destacada y los juegos también llevan la franja y pierden el botón.
    const feature = season.getByRole('heading', { level: 3, name: 'Otoño serie 1' }).parentElement!
    expect(within(feature).getByText(IN_LIST)).toBeInTheDocument()
    expect(
      season.queryByRole('button', { name: /^Añadir a pendientes: Otoño serie 1/ })
    ).not.toBeInTheDocument()
    const games = region('Los juegos más esperados')
    const game = (await games.findByText('Ember & Iron', { selector: 'p' })).closest('li')!
    expect(within(game).getByText(IN_LIST)).toBeInTheDocument()
    expect(within(game).queryByRole('button')).not.toBeInTheDocument()
  })

  it('CA-44: adding refreshes /home/me and the item then shows «En tu lista»', async () => {
    const user = userEvent.setup()
    renderHome({ authenticated: true })
    const season = await seasonLoaded()
    const item = await itemByTitle(season, 'Otoño serie 2')
    await waitFor(() => expect(callsTo('/home/me')).toHaveLength(1))

    routes['home/me'] = () =>
      makeHomeMe({
        library_external_ids: { anilist: { anime: ['1001'], manga: [] }, igdb: { game: [] }, trakt: { series: [], movie: [] } },
      })
    await user.click(within(item).getByRole('button', { name: 'Añadir: Otoño serie 2' }))

    await waitFor(() => expect(callsTo('/home/me')).toHaveLength(2))
    expect(await within(item).findByText(IN_LIST)).toBeInTheDocument()
    // Lo recién añadido conserva su confirmación (y el foco no se pierde en la nada).
    expect(
      within(item).getByRole('button', { name: 'Añadido a tu lista: Otoño serie 2' })
    ).toBeDisabled()
  })
})

describe('«Sigues viendo»', () => {
  it('CA-45: shows each entry with its season or type, progress and episode notice', async () => {
    vi.useFakeTimers({ toFake: ['Date'] })
    vi.setSystemTime(new Date(2026, 11, 17, 12, 0))
    const tomorrow = new Date(2026, 11, 18, 12, 0).toISOString()
    routes['home/me'] = () =>
      makeHomeMe({
        continuing: [
          makeContinuing({ entry_id: 'a', title: 'Herbal Diaries', available_episode: 11 }),
          makeContinuing({
            entry_id: 'b',
            title: 'Ink Tower',
            type: 'manga',
            season: null,
            year: 2019,
            current_progress: 241,
            progress_total: null,
            progress_unit: 'chapters',
          }),
          makeContinuing({
            entry_id: 'c',
            title: 'Blue Hour',
            next_episode: { number: 12, airing_at: tomorrow },
          }),
          makeContinuing({
            entry_id: 'd',
            title: 'Long Road',
            type: 'game',
            season: null,
            current_progress: 12,
            progress_total: 40,
            progress_unit: 'hours',
          }),
        ],
      })
    renderHome({ authenticated: true })

    const section = within(await screen.findByRole('region', { name: 'Sigues viendo' }))
    const cards = await section.findAllByRole('listitem')
    expect(cards).toHaveLength(4)

    const herbal = within(cards[0])
    expect(herbal.getByText('Herbal Diaries', { selector: 'p' })).toBeInTheDocument()
    expect(herbal.getByText('Otoño 2026')).toBeInTheDocument()
    expect(herbal.getByText('Episodio 10 de 12')).toBeInTheDocument()
    expect(herbal.getByText('Episodio 11 disponible')).toBeInTheDocument()
    const bar = herbal.getByRole('progressbar', { name: 'Progreso de Herbal Diaries' })
    expect(bar).toHaveAttribute('aria-valuenow', '10')
    expect(bar).toHaveAttribute('aria-valuemax', '12')
    expect(herbal.getByRole('link')).toHaveAttribute('href', '/entries/a')

    const ink = within(cards[1])
    expect(ink.getByText('Manga')).toBeInTheDocument()
    expect(ink.getByText('Capítulo 241')).toBeInTheDocument()

    const blue = within(cards[2])
    expect(blue.getByText('El 12 sale el viernes')).toBeInTheDocument()
    expect(blue.queryByText(/disponible/)).not.toBeInTheDocument()

    const game = within(cards[3])
    expect(game.getByText('Videojuego')).toBeInTheDocument()
    expect(game.getByText('12 h de 40 h')).toBeInTheDocument()
  })

  it('CA-45: an episode airing in more than 7 days or already aired is not announced', async () => {
    vi.useFakeTimers({ toFake: ['Date'] })
    vi.setSystemTime(new Date(2026, 11, 17, 12, 0))
    routes['home/me'] = () =>
      makeHomeMe({
        continuing: [
          makeContinuing({
            entry_id: 'far',
            title: 'Far Away',
            next_episode: { number: 12, airing_at: new Date(2026, 11, 25, 12).toISOString() },
          }),
          makeContinuing({
            entry_id: 'past',
            title: 'Past Show',
            next_episode: { number: 12, airing_at: new Date(2026, 11, 16, 12).toISOString() },
          }),
        ],
      })
    renderHome({ authenticated: true })

    const section = within(await screen.findByRole('region', { name: 'Sigues viendo' }))
    expect(await section.findByText('Far Away', { selector: 'p' })).toBeInTheDocument()
    expect(section.queryByText(/sale el/)).not.toBeInTheDocument()
  })

  it('EC-19: an entry without total nor progress says «Episodio 0» and no notice', async () => {
    routes['home/me'] = () =>
      makeHomeMe({
        continuing: [
          makeContinuing({
            title: 'Blank Slate',
            current_progress: null,
            progress_total: null,
            progress_unit: null,
          }),
        ],
      })
    renderHome({ authenticated: true })

    const section = within(await screen.findByRole('region', { name: 'Sigues viendo' }))
    expect(await section.findByText('Episodio 0')).toBeInTheDocument()
    expect(section.queryByRole('progressbar')).not.toBeInTheDocument()
    expect(section.queryByText(/disponible|sale el/)).not.toBeInTheDocument()
  })

  it('CA-45: does not appear with continuing: []', async () => {
    renderHome({ authenticated: true })

    await waitFor(() => expect(callsTo('/home/me')).toHaveLength(1))
    expect(
      await screen.findByText('Cuando marques episodios, aquí verás tu ritmo de cada semana.')
    ).toBeInTheDocument()
    expect(screen.queryByRole('region', { name: 'Sigues viendo' })).not.toBeInTheDocument()
    expect(screen.queryByText('Sigues viendo')).not.toBeInTheDocument()
  })
})

describe('«Tu ritmo»', () => {
  it('CA-46: draws 8 bars with an accessible label per week', async () => {
    routes['home/me'] = () =>
      makeHomeMe({
        pace: {
          weeks: makeWeeks([
            { episodes: 9 },
            { episodes: 12 },
            {},
            { episodes: 14 },
            { episodes: 11 },
            { episodes: 6 },
            { episodes: 10, chapters: 3 },
            { episodes: 1, hours: 2.5 },
          ]),
        },
      })
    renderHome({ authenticated: true })
    const stats = region('La temporada en cifras')

    const bars = await stats.findAllByRole('img', { name: /^Semana del / })
    expect(bars).toHaveLength(8)
    expect(
      stats.getByRole('img', { name: 'Semana del 7 dic: 10 episodios, 3 capítulos' })
    ).toBeInTheDocument()
    expect(stats.getByRole('img', { name: 'Semana del 9 nov: 0 episodios' })).toBeInTheDocument()
    expect(
      stats.getByRole('img', { name: 'Semana del 14 dic: 1 episodio, 2,5 h' })
    ).toBeInTheDocument()
    // Rótulos de la primera, la cuarta y la última semana.
    expect(stats.getByText('26 oct')).toBeInTheDocument()
    expect(stats.getByText('16 nov')).toBeInTheDocument()
    expect(stats.getByText('14 dic')).toBeInTheDocument()
    expect(stats.queryByRole('link', { name: 'Crear cuenta' })).not.toBeInTheDocument()
  })

  it('a week with chapters or hours but no episodes still gets a visible bar', async () => {
    routes['home/me'] = () =>
      makeHomeMe({
        pace: { weeks: makeWeeks([{ episodes: 4 }, { chapters: 12 }, {}, {}, {}, {}, {}, {}]) },
      })
    renderHome({ authenticated: true })
    const stats = region('La temporada en cifras')

    const bars = await stats.findAllByRole('img', { name: /^Semana del / })
    expect(bars[0]).toHaveStyle({ height: '100%' })
    expect(bars[1]).toHaveStyle({ height: '3px' })
    expect(bars[2]).toHaveStyle({ height: '0%' })
  })

  it('CA-46: with every week at zero shows the empty message', async () => {
    renderHome({ authenticated: true })
    const stats = region('La temporada en cifras')

    expect(
      await stats.findByText('Cuando marques episodios, aquí verás tu ritmo de cada semana.')
    ).toBeInTheDocument()
    expect(stats.queryAllByRole('img', { name: /^Semana del / })).toHaveLength(0)
  })

  it('a failing /home/me only breaks «Tu ritmo» and «Sigues viendo», with retry', async () => {
    routes['home/me'] = failWith(500, 'Internal server error')
    const user = userEvent.setup()
    renderHome({ authenticated: true })
    const stats = region('La temporada en cifras')

    expect(await stats.findByText('No hemos podido cargar tu ritmo.')).toBeInTheDocument()
    expect(
      await region('Sigues viendo').findByText('No hemos podido cargar tus series en curso.')
    ).toBeInTheDocument()
    expect(await screen.findByRole('heading', { name: 'Otoño serie 1' })).toBeInTheDocument()
    expect(await stats.findByRole('heading', { name: 'Géneros' })).toBeInTheDocument()
    expect(
      await region('Para ti').findByRole('heading', { name: 'Night Ferry' })
    ).toBeInTheDocument()

    routes['home/me'] = () => makeHomeMe({ pace: { weeks: makeWeeks([{ episodes: 3 }]) } })
    await user.click(stats.getByRole('button', { name: 'Reintentar' }))
    expect(
      await stats.findByRole('img', { name: 'Semana del 26 oct: 3 episodios' })
    ).toBeInTheDocument()
  })
})

describe('«Para ti»', () => {
  it('CA-47: shows 3 recommendations with their reasons in bold, add buttons and GlyphAI link', async () => {
    renderHome({ authenticated: true })
    const forYou = region('Para ti')

    const cards = await forYou.findAllByRole('listitem')
    expect(cards).toHaveLength(3)

    const first = within(cards[0])
    expect(first.getByRole('heading', { name: 'Night Ferry' })).toBeInTheDocument()
    const firstReason = first.getByText(
      (_, element) => element?.tagName === 'P' && /^Le diste/.test(element.textContent ?? '')
    )
    expect(firstReason).toHaveTextContent('Le diste un 9 a Monster, que también es de misterio.')
    expect(within(firstReason).getByText('9').tagName).toBe('B')
    expect(within(firstReason).getByText('Monster').tagName).toBe('B')
    expect(within(firstReason).getByText('misterio').tagName).toBe('B')

    const second = within(cards[1])
    const secondReason = second.getByText(
      (_, element) => element?.tagName === 'P' && /^Tus mejores/.test(element.textContent ?? '')
    )
    expect(secondReason).toHaveTextContent(
      'Tus mejores notas son de romance y drama, y esta tiene un 8,5 en AniList.'
    )
    expect(within(secondReason).getByText('romance').tagName).toBe('B')
    expect(within(secondReason).getByText('drama').tagName).toBe('B')
    expect(within(secondReason).getByText('8,5').tagName).toBe('B')

    expect(cards[2]).toHaveTextContent(
      'Le diste un 8,5 a Iron Saga, que también es de ciencia ficción y acción.'
    )

    expect(forYou.getAllByRole('button', { name: /^Añadir a pendientes: / })).toHaveLength(3)
    expect(forYou.getByRole('link', { name: 'Pedir más a GlyphAI' })).toHaveAttribute(
      'href',
      '/chat'
    )
    expect(screen.queryByTestId('for-you-sample')).not.toBeInTheDocument()
  })

  it('CA-47: adding a recommendation saves it as pending', async () => {
    const user = userEvent.setup()
    renderHome({ authenticated: true })
    const forYou = region('Para ti')

    await user.click(
      await forYou.findByRole('button', { name: 'Añadir a pendientes: Night Ferry' })
    )

    await waitFor(() => expect(mockCreateEntry).toHaveBeenCalledTimes(1))
    expect(mockCreateEntry.mock.calls[0][0]).toMatchObject({
      title: 'Night Ferry',
      type: 'anime',
      status: 'plan_to_watch',
      external_source: 'anilist',
      external_id: '7001',
    })
    expect(
      await forYou.findByRole('button', { name: 'Añadido a tu lista: Night Ferry' })
    ).toBeDisabled()
  })

  it('CA-47: with not_enough_data shows its message and a link to the collection', async () => {
    routes['home/for-you'] = () =>
      makeForYou({ status: 'not_enough_data', favorite_genres: [], items: [] })
    renderHome({ authenticated: true })
    const forYou = region('Para ti')

    expect(
      await forYou.findByText(
        'Puntúa al menos tres series que te gusten y aquí verás qué ver después.'
      )
    ).toBeInTheDocument()
    expect(forYou.getByRole('link', { name: 'Ir a tu colección' })).toHaveAttribute(
      'href',
      '/collection'
    )
    expect(forYou.queryAllByRole('listitem')).toHaveLength(0)
  })

  it('CA-47: if /home/for-you fails only that section shows an error, and retry asks again', async () => {
    routes['home/for-you'] = failWith(503, 'No se pudieron cargar las recomendaciones.')
    const user = userEvent.setup()
    renderHome({ authenticated: true })
    const forYou = region('Para ti')

    const alert = await forYou.findByRole('alert')
    expect(alert).toHaveTextContent('No hemos podido cargar tus recomendaciones.')
    expect(await screen.findByRole('heading', { name: 'Otoño serie 1' })).toBeInTheDocument()
    expect(await screen.findByText('Ink River', { selector: 'p' })).toBeInTheDocument()
    expect(
      await screen.findByText('Cuando marques episodios, aquí verás tu ritmo de cada semana.')
    ).toBeInTheDocument()
    expect(screen.getAllByRole('alert')).toHaveLength(1)

    routes['home/for-you'] = () => makeForYou()
    await user.click(within(alert).getByRole('button', { name: 'Reintentar' }))
    expect(await forYou.findByRole('heading', { name: 'Night Ferry' })).toBeInTheDocument()
  })

  it('an ok answer without candidates says so instead of an empty block', async () => {
    routes['home/for-you'] = () => makeForYou({ items: [] })
    renderHome({ authenticated: true })

    expect(
      await region('Para ti').findByText(
        'Esta temporada no hay series que encajen con tus géneros favoritos.'
      )
    ).toBeInTheDocument()
  })
})

describe('Capa personal (RF-14)', () => {
  it('CA-31: with session data the main area keeps the style rules', async () => {
    vi.useFakeTimers({ toFake: ['Date'] })
    vi.setSystemTime(new Date(2026, 11, 17, 12, 0))
    routes['home/me'] = () =>
      makeHomeMe({
        continuing: [
          makeContinuing({ available_episode: 11 }),
          makeContinuing({
            entry_id: 'c',
            title: 'Blue Hour',
            next_episode: { number: 12, airing_at: new Date(2026, 11, 18, 12).toISOString() },
          }),
        ],
        pace: { weeks: makeWeeks([{ episodes: 4 }, {}, {}, { episodes: 2, chapters: 5 }]) },
        library_external_ids: { anilist: { anime: ['1001'], manga: [] }, igdb: { game: [] }, trakt: { series: [], movie: [] } },
      })
    routes['games?month'] = () => makeGamesResponse('month')
    renderHome({ authenticated: true })

    await screen.findByRole('region', { name: 'Sigues viendo' })
    await screen.findAllByRole('img', { name: /^Semana del / })
    await region('Para ti').findByRole('heading', { name: 'Night Ferry' })
    await screen.findByText(IN_LIST)
    await screen.findByText('Ember & Iron', { selector: 'p' })

    const main = screen.getByRole('main')
    expect(main.querySelectorAll('.uppercase, .font-mono')).toHaveLength(0)
    expect(main.textContent).not.toMatch(/[·→]/)
  })
})
