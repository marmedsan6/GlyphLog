import { describe, expect, it, vi, beforeEach, afterEach } from 'vitest'
import { renderHook, act } from '@testing-library/react'
import { useYoutubeChannels } from './useYoutubeChannels'
import { useYoutubeChannelsStore } from '@/stores/youtube-channels.store'

describe('useYoutubeChannels', () => {
  beforeEach(() => {
    // Limpiar localStorage y resetear el store global (zustand guarda estado
    // en memoria entre tests del mismo archivo aunque se limpie localStorage)
    window.localStorage.clear()
    useYoutubeChannelsStore.setState({ channels: [] })
  })

  afterEach(() => {
    window.localStorage.clear()
    useYoutubeChannelsStore.setState({ channels: [] })
  })

  it('starts with empty channels', () => {
    const { result } = renderHook(() => useYoutubeChannels())

    expect(result.current.channels).toEqual([])
    expect(result.current.canAddMore).toBe(true)
  })

  it('adds a channel successfully', () => {
    const { result } = renderHook(() => useYoutubeChannels())

    act(() => {
      result.current.addChannel('https://www.youtube.com/@TheAnimeMan')
    })

    expect(result.current.channels).toHaveLength(1)
    expect(result.current.channels[0]).toBe('https://www.youtube.com/@TheAnimeMan')
  })

  it('persists channels in localStorage', () => {
    const { result } = renderHook(() => useYoutubeChannels())

    act(() => {
      result.current.addChannel('https://www.youtube.com/@Channel1')
    })

    // Verificar que se guardó en localStorage
    const stored = window.localStorage.getItem('glyphlog_youtube_channels')
    expect(stored).toBeTruthy()
    const parsed = JSON.parse(stored!)
    expect(parsed).toHaveLength(1)
    expect(parsed[0]).toBe('https://www.youtube.com/@Channel1')
  })

  it('loads channels from localStorage on store creation (fresh module)', async () => {
    // El store lee localStorage al crearse (module scope), así que para
    // testear la carga inicial hay que re-importar el módulo fresco.
    const channels = [
      'https://www.youtube.com/@Channel1',
      'https://www.youtube.com/@Channel2',
    ]
    window.localStorage.setItem('glyphlog_youtube_channels', JSON.stringify(channels))

    vi.resetModules()
    const { useYoutubeChannelsStore: freshStore } = await import(
      '@/stores/youtube-channels.store'
    )
    expect(freshStore.getState().channels).toEqual(channels)
  })

  it('removes a channel', () => {
    const { result } = renderHook(() => useYoutubeChannels())

    act(() => {
      result.current.addChannel('https://www.youtube.com/@Channel1')
      result.current.addChannel('https://www.youtube.com/@Channel2')
    })

    expect(result.current.channels).toHaveLength(2)

    act(() => {
      result.current.removeChannel('https://www.youtube.com/@Channel1')
    })

    expect(result.current.channels).toHaveLength(1)
    expect(result.current.channels[0]).toBe('https://www.youtube.com/@Channel2')
  })

  it('clears all channels', () => {
    const { result } = renderHook(() => useYoutubeChannels())

    act(() => {
      result.current.addChannel('https://www.youtube.com/@Channel1')
      result.current.addChannel('https://www.youtube.com/@Channel2')
    })

    expect(result.current.channels).toHaveLength(2)

    act(() => {
      result.current.clearChannels()
    })

    expect(result.current.channels).toHaveLength(0)
  })

  it('throws error when adding more than max channels', () => {
    const { result } = renderHook(() => useYoutubeChannels())

    // Añadir 5 canales (máximo)
    act(() => {
      result.current.addChannel('https://www.youtube.com/@Channel1')
      result.current.addChannel('https://www.youtube.com/@Channel2')
      result.current.addChannel('https://www.youtube.com/@Channel3')
      result.current.addChannel('https://www.youtube.com/@Channel4')
      result.current.addChannel('https://www.youtube.com/@Channel5')
    })

    expect(result.current.channels).toHaveLength(5)
    expect(result.current.canAddMore).toBe(false)

    // Intentar añadir un sexto
    expect(() => {
      act(() => {
        result.current.addChannel('https://www.youtube.com/@Channel6')
      })
    }).toThrow('Máximo 5 canales permitidos')

    expect(result.current.channels).toHaveLength(5)
  })

  it('throws error when adding duplicate channel', () => {
    const { result } = renderHook(() => useYoutubeChannels())

    act(() => {
      result.current.addChannel('https://www.youtube.com/@Channel1')
    })

    expect(() => {
      act(() => {
        result.current.addChannel('https://www.youtube.com/@Channel1')
      })
    }).toThrow('Este canal ya está en la lista')

    expect(result.current.channels).toHaveLength(1)
  })

  it('updates canAddMore when approaching limit', () => {
    const { result } = renderHook(() => useYoutubeChannels())

    expect(result.current.canAddMore).toBe(true)

    act(() => {
      result.current.addChannel('https://www.youtube.com/@Channel1')
      result.current.addChannel('https://www.youtube.com/@Channel2')
      result.current.addChannel('https://www.youtube.com/@Channel3')
      result.current.addChannel('https://www.youtube.com/@Channel4')
    })

    expect(result.current.canAddMore).toBe(true)

    act(() => {
      result.current.addChannel('https://www.youtube.com/@Channel5')
    })

    expect(result.current.canAddMore).toBe(false)
  })

  it('synchronizes all hook instances through the shared store (regression: page + manager)', () => {
    // Bug corregido: antes cada instancia del hook tenía su propio useState,
    // así que la página /discover/youtube no veía los canales añadidos en el
    // YoutubeChannelManager hasta recargar.
    const page = renderHook(() => useYoutubeChannels())
    const manager = renderHook(() => useYoutubeChannels())

    act(() => {
      manager.result.current.addChannel('https://www.youtube.com/@iLuTV')
    })

    expect(manager.result.current.channels).toHaveLength(1)
    expect(page.result.current.channels).toEqual(['https://www.youtube.com/@iLuTV'])
    expect(page.result.current.canAddMore).toBe(true)

    act(() => {
      page.result.current.removeChannel('https://www.youtube.com/@iLuTV')
    })

    expect(manager.result.current.channels).toEqual([])
  })
})
