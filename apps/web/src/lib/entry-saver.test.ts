import { AxiosError, type AxiosResponse } from 'axios'
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest'
import { createEntrySaver, type SaverEvent } from './entry-saver'
import type { EntryResponse, EntryUpdateBody } from '@/types'

function makeEntry(overrides: Partial<EntryResponse> = {}): EntryResponse {
  return {
    id: 'a',
    user_id: 'u',
    title: 'Frieren',
    type: 'anime',
    status: 'watching',
    rating: null,
    year: null,
    notes: null,
    cover_image: null,
    genres: null,
    season: null,
    seasons: null,
    external_source: null,
    external_id: null,
    progress_unit: 'episodes',
    progress_total: 28,
    current_progress: 17,
    release_status: 'finished',
    has_history: false,
    is_favorite: false,
    created_at: '2026-01-01T00:00:00Z',
    updated_at: '2026-01-01T00:00:00.000Z',
    ...overrides,
  }
}

function httpError(status: number, data: unknown): AxiosError {
  return new AxiosError('fallo', 'ERR', undefined, undefined, {
    status,
    data,
  } as AxiosResponse)
}

// API de mentira: aplica el cambio, mueve `updated_at` y deja resolver a mano.
function setup(initial: EntryResponse = makeEntry()) {
  let server = initial
  let tick = 0
  const pending: (() => void)[] = []
  const events: SaverEvent[] = []
  const failures: unknown[] = []

  const save = vi.fn((_id: string, body: EntryUpdateBody) => {
    return new Promise<EntryResponse>((resolve, reject) => {
      pending.push(() => {
        const failure = failures.shift()
        if (failure) {
          reject(failure)
          return
        }
        const changes = { ...body }
        delete changes.expected_updated_at
        const moved =
          changes.status === undefined && changes.current_progress === server.progress_total
            ? { status: 'completed' as const }
            : {}
        tick += 1
        server = {
          ...server,
          ...(changes as Partial<EntryResponse>),
          ...moved,
          updated_at: `2026-01-01T00:00:0${tick}.000Z`,
        }
        resolve(server)
      })
    })
  })
  const load = vi.fn(async () => server)
  const saveOnExit = vi.fn()
  const saver = createEntrySaver({
    save,
    load,
    saveOnExit,
    onServerEntry: vi.fn(),
    notify: (event) => events.push(event),
    notesDelayMs: 500,
  })

  async function respond(): Promise<void> {
    pending.shift()!()
    await vi.advanceTimersByTimeAsync(0)
  }
  async function drain(): Promise<void> {
    await vi.advanceTimersByTimeAsync(0)
    while (pending.length > 0) await respond()
  }

  return {
    saver,
    save,
    load,
    saveOnExit,
    events,
    failures,
    respond,
    drain,
    server: () => server,
    changeElsewhere: (changes: Partial<EntryResponse>) => {
      server = { ...server, ...changes, updated_at: '2026-02-01T00:00:00.000Z' }
    },
  }
}

function step(api: ReturnType<typeof setup>, entry: EntryResponse, delta = 1): void {
  const current = api.saver.view(entry).current_progress ?? 0
  api.saver.change(entry, { current_progress: current + delta })
}

function savedGroups(events: SaverEvent[]) {
  return events.flatMap((event) => (event.type === 'saved' ? [event.group] : []))
}

beforeEach(() => vi.useFakeTimers())
afterEach(() => vi.useRealTimers())

describe('cola y agrupación', () => {
  it('cinco toques suman cinco, sin peticiones en paralelo y con un solo aviso', async () => {
    const entry = makeEntry()
    const api = setup(entry)

    for (let i = 0; i < 5; i += 1) step(api, entry)

    expect(api.saver.view(entry).current_progress).toBe(22)
    expect(api.save).toHaveBeenCalledTimes(1)

    await api.drain()

    expect(api.save.mock.calls.map(([, body]) => body)).toEqual([
      { current_progress: 18, expected_updated_at: '2026-01-01T00:00:00.000Z' },
      { current_progress: 22, expected_updated_at: '2026-01-01T00:00:01.000Z' },
    ])
    expect(api.server().current_progress).toBe(22)
    expect(savedGroups(api.events)).toHaveLength(1)
    expect(savedGroups(api.events)[0].before).toEqual({
      current_progress: 17,
      status: 'watching',
    })
  })

  it('usa el updated_at más nuevo que traiga la pantalla', async () => {
    const api = setup()
    const entry = makeEntry()
    step(api, entry)
    await api.drain()

    step(api, makeEntry({ current_progress: 18, updated_at: '2026-03-01T00:00:00.000Z' }))

    expect(api.save.mock.calls[1][1]).toEqual({
      current_progress: 19,
      expected_updated_at: '2026-03-01T00:00:00.000Z',
    })
  })

  it('no envía nada si el cambio se anula antes de salir', async () => {
    const entry = makeEntry()
    const api = setup(entry)

    step(api, entry) // en vuelo
    step(api, entry) // en cola: 19
    step(api, entry, -1) // en cola: 18, igual que lo que estará confirmado
    await api.drain()

    expect(api.save).toHaveBeenCalledTimes(1)
    expect(api.server().current_progress).toBe(18)
  })

  it('no mezcla un cambio de estado con el progreso posterior', async () => {
    const entry = makeEntry()
    const api = setup(entry)

    step(api, entry)
    api.saver.change(entry, { status: 'on_hold' })
    step(api, entry)
    await api.drain()

    expect(api.save.mock.calls.map(([, body]) => body.status)).toEqual([
      undefined,
      'on_hold',
      undefined,
    ])
  })
})

describe('deshacer', () => {
  it('devuelve el progreso y el estado que movió el cambio', async () => {
    const entry = makeEntry({ current_progress: 27 })
    const api = setup(entry)
    step(api, entry)
    await api.drain()
    expect(api.server().status).toBe('completed')

    api.saver.undo(savedGroups(api.events)[0])
    await api.drain()

    expect(api.save.mock.calls[1][1]).toMatchObject({
      current_progress: 27,
      status: 'watching',
    })
    expect(api.server()).toMatchObject({ current_progress: 27, status: 'watching' })
    expect(api.events.at(-1)?.type).toBe('undone')
  })

  it('manda el estado aunque no cambie, para que la API no lo recalcule', async () => {
    const entry = makeEntry({ current_progress: 28 })
    const api = setup(entry)
    step(api, entry, -1)
    await api.drain()

    api.saver.undo(savedGroups(api.events)[0])
    await api.drain()

    expect(api.save.mock.calls[1][1]).toMatchObject({
      current_progress: 28,
      status: 'watching',
    })
    expect(api.server().status).toBe('watching')
  })

  it('tras cerrarse el aviso, el siguiente cambio se deshace por separado', async () => {
    const entry = makeEntry()
    const api = setup(entry)
    step(api, entry)
    await api.drain()
    api.saver.endGroup(savedGroups(api.events)[0])

    step(api, entry)
    await api.drain()

    const [first, second] = savedGroups(api.events)
    expect(second).not.toBe(first)
    expect(second.before.current_progress).toBe(18)
  })
})

describe('fallo', () => {
  it('vuelve atrás y «Reintentar» recupera todo lo pendiente', async () => {
    const entry = makeEntry()
    const api = setup(entry)
    api.failures.push(new Error('sin red'))
    step(api, entry)
    step(api, entry)
    await api.drain()

    expect(api.saver.view(entry).current_progress).toBe(17)
    const failed = api.events.find((event) => event.type === 'failed')
    expect(failed).toMatchObject({ patch: { current_progress: 19 } })

    if (failed?.type === 'failed') failed.retry()
    await api.drain()

    expect(api.server().current_progress).toBe(19)
    expect(savedGroups(api.events).at(-1)?.before.current_progress).toBe(17)
  })

  it('no revierte las notas a medias', async () => {
    const entry = makeEntry()
    const api = setup(entry)
    api.failures.push(new Error('sin red'))
    api.saver.setNotesDraft(entry, 'Ojo al episodio 18')
    await vi.advanceTimersByTimeAsync(500)
    await api.drain()

    expect(api.saver.notesState('a')).toMatchObject({
      draft: 'Ojo al episodio 18',
      failed: true,
    })

    api.saver.flushNotes('a')
    await api.drain()

    expect(api.server().notes).toBe('Ojo al episodio 18')
    expect(api.saver.notesState('a').failed).toBe(false)
  })
})

describe('borrador de notas', () => {
  it('no pierde una vuelta atrás escrita mientras se guardaba', async () => {
    const entry = makeEntry({ notes: 'x' })
    const api = setup(entry)
    api.saver.setNotesDraft(entry, 'xy')
    await vi.advanceTimersByTimeAsync(500)
    api.saver.setNotesDraft(entry, 'x')
    await api.respond()

    expect(api.saver.notesState('a').draft).toBe('x')

    await vi.advanceTimersByTimeAsync(500)
    await api.drain()

    expect(api.server().notes).toBe('x')
  })
})

describe('409 entry_modified', () => {
  const modified = () => httpError(409, { code: 'entry_modified', detail: 'Cambió' })

  it('recarga la entrada, descarta el cambio y lo explica', async () => {
    const entry = makeEntry()
    const api = setup(entry)
    api.changeElsewhere({ current_progress: 25 })
    api.failures.push(modified())
    step(api, entry)
    await api.drain()

    expect(api.load).toHaveBeenCalledWith('a')
    expect(api.saver.view(entry).current_progress).toBe(25)
    expect(api.save).toHaveBeenCalledTimes(1)
    expect(api.events.at(-1)).toMatchObject({ type: 'conflict', lost: ['current_progress'] })
  })

  it('reenvía las notas si el otro cambio no las tocó', async () => {
    const entry = makeEntry()
    const api = setup(entry)
    api.changeElsewhere({ current_progress: 25 })
    api.failures.push(modified())
    api.saver.setNotesDraft(entry, 'Mis notas')
    api.saver.flushNotes('a')
    await api.drain()

    expect(api.server()).toMatchObject({ notes: 'Mis notas', current_progress: 25 })
    expect(api.save.mock.calls[1][1].expected_updated_at).toBe('2026-02-01T00:00:00.000Z')
  })

  it('si las notas cambiaron en otro sitio, conserva lo escrito y deja elegir', async () => {
    const entry = makeEntry()
    const api = setup(entry)
    api.changeElsewhere({ notes: 'Desde el móvil' })
    api.failures.push(modified())
    api.saver.setNotesDraft(entry, 'Desde el PC')
    api.saver.flushNotes('a')
    await api.drain()

    expect(api.saver.notesState('a')).toMatchObject({
      draft: 'Desde el PC',
      conflict: { remote: 'Desde el móvil' },
    })

    // Seguir escribiendo no pisa nada hasta elegir.
    api.saver.setNotesDraft(entry, 'Desde el PC, más')
    await vi.advanceTimersByTimeAsync(2000)
    expect(api.save).toHaveBeenCalledTimes(1)

    api.saver.resolveNotesConflict('a', 'mine')
    await api.drain()
    expect(api.server().notes).toBe('Desde el PC, más')
  })

  it('un 409 sin code es un fallo normal', async () => {
    const entry = makeEntry()
    const api = setup(entry)
    api.failures.push(httpError(409, { detail: 'Título repetido' }))
    step(api, entry)
    await api.drain()

    expect(api.load).not.toHaveBeenCalled()
    expect(api.events.at(-1)?.type).toBe('failed')
  })
})

describe('notas', () => {
  it('se guardan al dejar de escribir y conservan el texto tal cual', async () => {
    const entry = makeEntry()
    const api = setup(entry)
    api.saver.setNotesDraft(entry, 'Me está')
    await vi.advanceTimersByTimeAsync(300)
    api.saver.setNotesDraft(entry, 'Me está gustando ')
    await vi.advanceTimersByTimeAsync(499)
    expect(api.save).not.toHaveBeenCalled()

    await vi.advanceTimersByTimeAsync(1)
    await api.drain()

    expect(api.save).toHaveBeenCalledTimes(1)
    expect(api.save.mock.calls[0][1].notes).toBe('Me está gustando')
    expect(api.saver.notesState('a').draft).toBe('Me está gustando ')
  })

  it('al cerrar la página se envía lo pendiente, también lo que iba en vuelo', async () => {
    const entry = makeEntry()
    const api = setup(entry)
    step(api, entry)
    api.saver.setNotesDraft(entry, 'A medias')

    api.saver.flushOnExit()

    expect(api.saveOnExit).toHaveBeenCalledWith('a', {
      current_progress: 18,
      notes: 'A medias',
    })
  })

  it('al cerrar la página sin peticiones en vuelo manda expected_updated_at', () => {
    const entry = makeEntry()
    const api = setup(entry)
    api.saver.setNotesDraft(entry, 'A medias')

    api.saver.flushOnExit()

    expect(api.saveOnExit).toHaveBeenCalledWith('a', {
      notes: 'A medias',
      expected_updated_at: '2026-01-01T00:00:00.000Z',
    })
  })

  it('holds the changes made during another write and sends them afterwards', async () => {
    const { saver, save, drain, events } = setup()
    let finish = (_entry: EntryResponse) => {}
    const write = saver.exclusive(
      makeEntry(),
      () => new Promise<EntryResponse>((resolve) => (finish = resolve))
    )

    saver.change(makeEntry(), { current_progress: 18 })
    await vi.advanceTimersByTimeAsync(0)
    expect(save).not.toHaveBeenCalled()
    expect(saver.view(makeEntry()).current_progress).toBe(18)

    finish(makeEntry({ progress_total: 30, updated_at: '2026-01-01T00:00:00.500Z' }))
    await write
    await drain()
    expect(save).toHaveBeenCalledWith('a', {
      current_progress: 18,
      expected_updated_at: '2026-01-01T00:00:00.500Z',
    })
    expect(events.map((event) => event.type)).toEqual(['saved'])
  })

  it('sends what was waiting even if the other write fails', async () => {
    const { saver, save, drain } = setup()
    const write = saver.exclusive(makeEntry(), () => Promise.reject(new Error('sin red')))
    saver.change(makeEntry(), { rating: 8 })

    await expect(write).rejects.toThrow('sin red')
    await drain()
    expect(save).toHaveBeenCalledTimes(1)
  })
})
