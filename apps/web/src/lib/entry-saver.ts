import { isAxiosError } from 'axios'
import type { EntryResponse, EntryStatus, EntryUpdateBody, ReleaseStatus } from '@/types'

// Guardado del seguimiento (estado, progreso, nota y notas), compartido por la
// biblioteca y la ficha. Vive fuera de React para que la cola y el texto a medias
// sobrevivan a los cambios de página.
//
// Reglas:
// - Nunca hay dos peticiones de la misma entrada a la vez. Lo que llega mientras una
//   está en vuelo se acumula y sale en la siguiente.
// - Cada petición lleva el `updated_at` de la respuesta anterior.
// - La interfaz no toca la caché de forma optimista: pinta los datos del servidor con
//   lo pendiente encima (`view`), así deshacer un fallo es solo olvidar lo pendiente.

export interface TrackingPatch {
  status?: EntryStatus
  current_progress?: number | null
  rating?: number | null
  notes?: string | null
}

export type TrackingField = keyof TrackingPatch
export type ChangeKind = 'status' | 'progress' | 'rating' | 'notes'

// Lo mínimo para guardar. La lista de la biblioteca no trae las notas; la ficha sí.
export interface TrackedEntry {
  id: string
  title: string
  status: EntryStatus
  current_progress?: number | null
  rating: number | null
  notes?: string | null
  updated_at: string
  release_status?: ReleaseStatus | null
  has_history?: boolean
}

// Cambios seguidos de la misma entrada y del mismo tipo: un solo aviso y un solo deshacer.
export interface UndoGroup {
  entryId: string
  kind: ChangeKind
  // Valores del servidor justo antes del primer cambio del grupo.
  before: TrackingPatch
  onRate?: () => void
}

export type SaverEvent =
  | { type: 'saved'; entry: EntryResponse; group: UndoGroup }
  | { type: 'undone'; entry: EntryResponse }
  | { type: 'failed'; entry: TrackedEntry; patch: TrackingPatch; error: unknown; retry: () => void }
  | { type: 'conflict'; entry: EntryResponse; lost: TrackingField[]; notesConflict: boolean }

export interface SaverDeps {
  save: (id: string, body: EntryUpdateBody) => Promise<EntryResponse>
  load: (id: string) => Promise<EntryResponse>
  // Envío que sobrevive al cierre de la página (no se espera respuesta).
  saveOnExit: (id: string, body: EntryUpdateBody) => void
  // La respuesta del servidor va a la caché. `settled`: ya no queda nada en cola.
  onServerEntry: (entry: EntryResponse, settled: boolean) => void
  notify: (event: SaverEvent) => void
  notesDelayMs?: number
}

export interface NotesState {
  // Lo que se está escribiendo; `null` si manda lo que tiene el servidor.
  draft: string | null
  saving: boolean
  failed: boolean
  // Las notas cambiaron en otro sitio mientras se escribía aquí.
  conflict: { remote: string | null } | null
}

interface QueueItem {
  patch: TrackingPatch
  // Sin grupo: es un deshacer.
  group: UndoGroup | null
}

interface State {
  confirmed: TrackedEntry
  queue: QueueItem[]
  inflight: QueueItem | null
  running: boolean
  idleWaiters: (() => void)[]
  draft: string | null
  notesTimer: ReturnType<typeof setTimeout> | null
  notesFailed: boolean
  notesConflict: { remote: string | null } | null
}

const NOTES_DELAY_MS = 800
const TRACKING_FIELDS: readonly TrackingField[] = ['status', 'current_progress', 'rating', 'notes']

function isEntryModified(error: unknown): boolean {
  if (!isAxiosError(error) || error.response?.status !== 409) return false
  const data: unknown = error.response.data
  return (
    typeof data === 'object' && data !== null && 'code' in data && data.code === 'entry_modified'
  )
}

// La API recorta las notas y guarda `null` si quedan vacías.
function normalizeNotes(notes: string | null | undefined): string | null {
  return notes?.trim() || null
}

function fieldValue(source: TrackingPatch, field: TrackingField): unknown {
  return field === 'notes' ? normalizeNotes(source.notes) : (source[field] ?? null)
}

// Quita lo que ya es igual. El estado se conserva si va con un cambio de progreso: sin
// él, la API aplicaría sus reglas y podría mover la entrada (p. ej. al deshacer).
function changedFields(patch: TrackingPatch, current: TrackingPatch): TrackingPatch {
  const result: TrackingPatch = {}
  for (const field of TRACKING_FIELDS) {
    if (field in patch && fieldValue(patch, field) !== fieldValue(current, field)) {
      Object.assign(result, { [field]: patch[field] })
    }
  }
  if ('current_progress' in result && patch.status !== undefined) result.status = patch.status
  return result
}

export function createEntrySaver(deps: SaverDeps) {
  const states = new Map<string, State>()
  const listeners = new Set<() => void>()
  let currentGroup: UndoGroup | null = null
  let version = 0

  function emit(): void {
    version += 1
    listeners.forEach((listener) => listener())
  }

  function isBusy(state: State): boolean {
    return state.inflight !== null || state.queue.length > 0
  }

  function pendingItems(state: State): QueueItem[] {
    return state.inflight ? [state.inflight, ...state.queue] : state.queue
  }

  // Confirmado por el servidor con lo pendiente encima.
  function effective(state: State): TrackedEntry {
    return pendingItems(state).reduce<TrackedEntry>(
      (entry, item) => ({ ...entry, ...item.patch }),
      state.confirmed
    )
  }

  function hasPendingNotes(state: State): boolean {
    return pendingItems(state).some((item) => 'notes' in item.patch)
  }

  // Un borrador ya guardado se suelta cuando el servidor pasa a decir otra cosa
  // (deshacer, otro dispositivo). Uno sin guardar no se toca nunca.
  function adopt(state: State, next: TrackedEntry): void {
    const previous = normalizeNotes(state.confirmed.notes)
    state.confirmed = next
    if (state.draft === null || state.notesTimer || hasPendingNotes(state)) return
    if (normalizeNotes(state.draft) === previous && normalizeNotes(next.notes) !== previous) {
      state.draft = null
    }
  }

  function ensure(entry: TrackedEntry): State {
    let state = states.get(entry.id)
    if (!state) {
      state = {
        confirmed: entry,
        queue: [],
        inflight: null,
        running: false,
        idleWaiters: [],
        draft: null,
        notesTimer: null,
        notesFailed: false,
        notesConflict: null,
      }
      states.set(entry.id, state)
      return state
    }
    const incoming = Date.parse(entry.updated_at)
    const known = Date.parse(state.confirmed.updated_at)
    if (incoming > known || (incoming === known && !isBusy(state))) {
      adopt(state, { ...state.confirmed, ...entry })
    }
    return state
  }

  // La entrada tal como debe verse. No muta nada: se llama al pintar.
  function view<T extends TrackedEntry>(entry: T): T {
    const state = states.get(entry.id)
    if (!state) return entry
    const newer = Date.parse(state.confirmed.updated_at) > Date.parse(entry.updated_at)
    let result: T = entry
    if (newer) {
      const { status, current_progress, rating, updated_at } = state.confirmed
      result = { ...entry, status, current_progress, rating, updated_at }
      if (state.confirmed.notes !== undefined) result.notes = state.confirmed.notes
      if (state.confirmed.release_status !== undefined) {
        result.release_status = state.confirmed.release_status
      }
      if (state.confirmed.has_history !== undefined)
        result.has_history = state.confirmed.has_history
    }
    return pendingItems(state).reduce<T>((value, item) => ({ ...value, ...item.patch }), result)
  }

  function change(
    entry: TrackedEntry,
    patch: TrackingPatch,
    options: { onRate?: () => void } = {}
  ): void {
    const state = ensure(entry)
    const changes = changedFields(patch, effective(state))
    if (Object.keys(changes).length === 0) return

    const kind: ChangeKind =
      'current_progress' in changes
        ? 'progress'
        : 'status' in changes
          ? 'status'
          : 'rating' in changes
            ? 'rating'
            : 'notes'
    const group =
      currentGroup?.entryId === entry.id && currentGroup.kind === kind
        ? currentGroup
        : { entryId: entry.id, kind, before: {} }
    if (options.onRate) group.onRate = options.onRate
    currentGroup = group

    enqueue(state, { patch: changes, group })
  }

  function enqueue(state: State, item: QueueItem): void {
    const last = state.queue[state.queue.length - 1]
    if (last && item.group && last.group === item.group) {
      last.patch = { ...last.patch, ...item.patch }
    } else {
      state.queue.push(item)
    }
    emit()
    void pump(state)
  }

  // Anota los valores previos justo antes de enviar: son exactamente los del servidor.
  function recordBefore(group: UndoGroup, patch: TrackingPatch, confirmed: TrackedEntry): void {
    const fields = Object.keys(patch) as TrackingField[]
    // Subir o bajar el progreso puede mover el estado; deshacer tiene que devolverlo.
    if (fields.includes('current_progress') && !fields.includes('status')) fields.push('status')
    for (const field of fields) {
      if (!(field in group.before)) {
        Object.assign(group.before, { [field]: confirmed[field] ?? null })
      }
    }
  }

  async function pump(state: State): Promise<void> {
    if (state.running) return
    state.running = true

    while (state.queue.length > 0) {
      const item = state.queue.shift()!
      const patch = changedFields(item.patch, state.confirmed)
      if (Object.keys(patch).length === 0) continue
      if (item.group) recordBefore(item.group, patch, state.confirmed)
      state.inflight = { patch, group: item.group }
      try {
        const saved = await deps.save(state.confirmed.id, {
          ...patch,
          expected_updated_at: state.confirmed.updated_at,
        })
        state.inflight = null
        if ('notes' in patch) state.notesFailed = false
        adopt(state, saved)
        deps.onServerEntry(saved, state.queue.length === 0)
        if (!item.group) deps.notify({ type: 'undone', entry: saved })
        else if (!state.queue.some((next) => next.group === item.group)) {
          deps.notify({ type: 'saved', entry: saved, group: item.group })
        }
      } catch (error) {
        state.inflight = null
        if (isEntryModified(error)) await resolveConflict(state, { ...item, patch }, error)
        else fail(state, { ...item, patch }, error)
      }
      emit()
    }

    state.running = false
    state.idleWaiters.splice(0).forEach((resolve) => resolve())
    emit()
  }

  // El valor vuelve atrás (se olvida lo pendiente) y el aviso permite reintentar. Las
  // notas no se revierten: el texto sigue en el cuadro.
  function fail(state: State, item: QueueItem, error: unknown): void {
    const failed = [item, ...state.queue.splice(0)]
    if (failed.some((entry) => 'notes' in entry.patch)) state.notesFailed = true

    // Las notas a medias se reintentan con el texto del cuadro, que puede haber crecido.
    const retriable = failed.filter((entry) => !('notes' in entry.patch) || state.draft === null)
    const patch = failed.reduce<TrackingPatch>((all, entry) => ({ ...all, ...entry.patch }), {})
    deps.notify({
      type: 'failed',
      entry: state.confirmed,
      patch,
      error,
      retry: () => {
        currentGroup = retriable[retriable.length - 1]?.group ?? currentGroup
        state.queue.push(...retriable.map((entry) => ({ ...entry })))
        state.notesFailed = false
        if (retriable.length < failed.length) flushNotes(state.confirmed.id)
        emit()
        void pump(state)
      },
    })
  }

  async function resolveConflict(state: State, item: QueueItem, error: unknown): Promise<void> {
    const dropped = [item, ...state.queue.splice(0)]
    const previousNotes = normalizeNotes(state.confirmed.notes)
    const draft = state.draft
    let fresh: EntryResponse
    try {
      fresh = await deps.load(state.confirmed.id)
    } catch {
      state.queue.unshift(...dropped.slice(1))
      fail(state, item, error)
      return
    }
    adopt(state, fresh)
    deps.onServerEntry(fresh, true)
    if (currentGroup?.entryId === fresh.id) currentGroup = null

    const lost = [
      ...new Set(
        dropped.flatMap((entry) =>
          (Object.keys(entry.patch) as TrackingField[]).filter((field) => field !== 'notes')
        )
      ),
    ]
    let notesConflict = false
    if (dropped.some((entry) => 'notes' in entry.patch) || state.notesTimer) {
      const notesPatch = dropped.reduce<TrackingPatch>(
        (all, entry) => ('notes' in entry.patch ? { notes: entry.patch.notes } : all),
        {}
      )
      const mine = state.draft ?? draft ?? notesPatch.notes ?? null
      const remote = normalizeNotes(fresh.notes)
      if (remote === previousNotes) {
        // El otro cambio no tocó las notas: se reenvían sin molestar.
        state.draft = mine
        clearNotesTimer(state)
        state.queue.push({
          patch: { notes: normalizeNotes(mine) },
          group: { entryId: fresh.id, kind: 'notes', before: {} },
        })
      } else if (remote !== normalizeNotes(mine)) {
        clearNotesTimer(state)
        state.draft = mine ?? ''
        state.notesConflict = { remote: fresh.notes }
        notesConflict = true
      }
    }
    if (lost.length > 0 || notesConflict) {
      deps.notify({ type: 'conflict', entry: fresh, lost, notesConflict })
    }
  }

  function undo(group: UndoGroup): void {
    const state = states.get(group.entryId)
    if (!state) return
    if (currentGroup === group) currentGroup = null
    state.queue = state.queue.filter((item) => item.group !== group)
    if ('notes' in group.before) {
      state.draft = null
      state.notesFailed = false
      clearNotesTimer(state)
    }
    enqueue(state, { patch: { ...group.before }, group: null })
  }

  function clearNotesTimer(state: State): void {
    if (state.notesTimer) clearTimeout(state.notesTimer)
    state.notesTimer = null
  }

  function setNotesDraft(entry: TrackedEntry, text: string): void {
    const state = ensure(entry)
    state.draft = text
    state.notesFailed = false
    clearNotesTimer(state)
    if (!state.notesConflict) {
      state.notesTimer = setTimeout(() => flushNotes(entry.id), deps.notesDelayMs ?? NOTES_DELAY_MS)
    }
    emit()
  }

  function flushNotes(id: string): void {
    const state = states.get(id)
    if (!state) return
    clearNotesTimer(state)
    if (state.draft === null || state.notesConflict) return
    change(state.confirmed, { notes: normalizeNotes(state.draft) })
  }

  function resolveNotesConflict(id: string, choice: 'mine' | 'theirs'): void {
    const state = states.get(id)
    if (!state?.notesConflict) return
    state.notesConflict = null
    if (choice === 'theirs') state.draft = null
    else flushNotes(id)
    emit()
  }

  function notesState(id: string): NotesState {
    const state = states.get(id)
    return {
      draft: state?.draft ?? null,
      saving: !!state && (state.notesTimer !== null || hasPendingNotes(state)),
      failed: state?.notesFailed ?? false,
      conflict: state?.notesConflict ?? null,
    }
  }

  // Al cerrar o recargar, la petición en vuelo se cancela: va otra vez junto a lo pendiente.
  function flushOnExit(): void {
    states.forEach((state, id) => {
      const body: EntryUpdateBody = pendingItems(state).reduce<TrackingPatch>(
        (all, item) => ({ ...all, ...item.patch }),
        {}
      )
      if (
        state.draft !== null &&
        !state.notesConflict &&
        normalizeNotes(state.draft) !== normalizeNotes(state.confirmed.notes)
      ) {
        body.notes = normalizeNotes(state.draft)
      }
      clearNotesTimer(state)
      if (Object.keys(body).length === 0) return
      // Con una petición en vuelo no se sabe cuál será el último `updated_at`.
      if (!state.inflight) body.expected_updated_at = state.confirmed.updated_at
      deps.saveOnExit(id, body)
    })
  }

  function flushAllNotes(): void {
    states.forEach((_, id) => flushNotes(id))
  }

  return {
    subscribe(listener: () => void): () => void {
      listeners.add(listener)
      return () => listeners.delete(listener)
    },
    getVersion: () => version,
    view,
    change,
    undo,
    setNotesDraft,
    flushNotes,
    resolveNotesConflict,
    notesState,
    flushAllNotes,
    flushOnExit,
    // El aviso se cerró: el siguiente cambio empieza otro grupo.
    endGroup(group: UndoGroup): void {
      if (currentGroup === group) currentGroup = null
    },
    // Para no escribir en paralelo con las acciones en lote.
    whenIdle(id: string): Promise<void> {
      const state = states.get(id)
      if (!state?.running) return Promise.resolve()
      return new Promise((resolve) => state.idleWaiters.push(resolve))
    },
    // Una escritura ajena al seguimiento. Lo que se marque mientras tanto espera su turno
    // y sale después, con el `updated_at` nuevo.
    async exclusive(
      entry: TrackedEntry,
      write: () => Promise<EntryResponse>
    ): Promise<EntryResponse> {
      const state = ensure(entry)
      while (state.running) {
        await new Promise<void>((resolve) => state.idleWaiters.push(resolve))
      }
      state.running = true
      try {
        const saved = await write()
        adopt(state, saved)
        return saved
      } finally {
        state.running = false
        void pump(state)
      }
    },
    forget(id: string): void {
      const state = states.get(id)
      if (!state) return
      clearNotesTimer(state)
      state.queue = []
      states.delete(id)
    },
    reset(): void {
      states.forEach((state) => {
        clearNotesTimer(state)
        state.queue = []
      })
      states.clear()
      currentGroup = null
      emit()
    },
  }
}

export type EntrySaver = ReturnType<typeof createEntrySaver>

// Registro de los guardadores vivos, para vaciarlos al cerrar la página o la sesión.
const registry = new Set<EntrySaver>()
let listening = false

export function registerEntrySaver(saver: EntrySaver): void {
  registry.add(saver)
  if (listening || typeof window === 'undefined') return
  listening = true
  window.addEventListener('pagehide', () => registry.forEach((item) => item.flushOnExit()))
  // En el móvil la pestaña puede morir en segundo plano sin avisar: se guarda ya, con
  // una petición normal para no perder la cuenta de lo confirmado.
  document.addEventListener('visibilitychange', () => {
    if (document.visibilityState === 'hidden') registry.forEach((item) => item.flushAllNotes())
  })
}

// Al cerrar sesión: primero se manda lo pendiente con el token aún válido.
export function closeEntrySavers(): void {
  registry.forEach((saver) => {
    saver.flushOnExit()
    saver.reset()
  })
}
