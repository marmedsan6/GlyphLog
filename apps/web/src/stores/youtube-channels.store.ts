import { create } from 'zustand'

const STORAGE_KEY = 'glyphlog_youtube_channels'
export const MAX_YOUTUBE_CHANNELS = 5

/**
 * Devuelve el localStorage disponible. Se accede vía `window.localStorage`
 * primero porque en algunos entornos de test (Node con su global experimental
 * de localStorage) el global `localStorage` puede ser undefined aunque
 * `window.localStorage` exista (happy-dom).
 */
function getStorage(): Storage | undefined {
  if (typeof window !== 'undefined' && window.localStorage) return window.localStorage
  if (typeof localStorage !== 'undefined') return localStorage
  return undefined
}

function loadChannels(): string[] {
  const storage = getStorage()
  const stored = storage?.getItem(STORAGE_KEY)
  if (!stored) return []

  try {
    const parsed: unknown = JSON.parse(stored)
    return Array.isArray(parsed) && parsed.every((c): c is string => typeof c === 'string')
      ? parsed
      : []
  } catch {
    return []
  }
}

function persistChannels(channels: string[]): void {
  try {
    getStorage()?.setItem(STORAGE_KEY, JSON.stringify(channels))
  } catch {
    // localStorage no disponible (modo incógnito extremo, tests sin DOM)
  }
}

interface YoutubeChannelsState {
  channels: string[]
  addChannel: (url: string) => void
  removeChannel: (url: string) => void
  clearChannels: () => void
}

/**
 * Store global de canales de YouTube guardados (zustand).
 *
 * ¿Por qué store y no estado local por hook?
 * La página /discover/youtube y el YoutubeChannelManager consumían antes
 * instancias separadas de useYoutubeChannels: cada una con su propio useState.
 * Al añadir un canal en el manager, el botón "Analizar mis canales" de la página
 * seguía deshabilitado hasta recargar (el estado de la página solo se rehidrataba
 * desde localStorage al montar). Con un store compartido, todas las instancias
 * ven el mismo estado al instante.
 *
 * Persistencia manual en localStorage (misma clave que antes) para ser
 * compatible con datos ya guardados y poder leerla fuera de React si hiciera falta.
 */
export const useYoutubeChannelsStore = create<YoutubeChannelsState>((set, get) => ({
  channels: loadChannels(),

  addChannel: (url) => {
    const current = get().channels
    if (current.length >= MAX_YOUTUBE_CHANNELS) {
      throw new Error(`Máximo ${MAX_YOUTUBE_CHANNELS} canales permitidos`)
    }
    if (current.includes(url)) {
      throw new Error('Este canal ya está en la lista')
    }
    const next = [...current, url]
    persistChannels(next)
    set({ channels: next })
  },

  removeChannel: (url) => {
    const next = get().channels.filter((channel) => channel !== url)
    persistChannels(next)
    set({ channels: next })
  },

  clearChannels: () => {
    persistChannels([])
    set({ channels: [] })
  },
}))
