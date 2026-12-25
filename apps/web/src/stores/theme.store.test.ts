import { describe, expect, it, beforeEach, vi } from 'vitest'
import { renderHook, act } from '@testing-library/react'
import { useThemeStore } from './theme.store'

const localStorageMock = (() => {
  let store: Record<string, string> = {}
  return {
    getItem: vi.fn((key: string) => store[key] ?? null),
    setItem: vi.fn((key: string, value: string) => {
      store[key] = value
    }),
    removeItem: vi.fn((key: string) => {
      delete store[key]
    }),
    clear: vi.fn(() => {
      store = {}
    }),
  }
})()

Object.defineProperty(window, 'localStorage', {
  value: localStorageMock,
})

// El valor inicial se lee al cargar el módulo: hay que importarlo de nuevo en cada caso.
async function loadFreshStore() {
  vi.resetModules()
  const { useThemeStore: store } = await import('./theme.store')
  return store.getState()
}

describe('initial values from localStorage', () => {
  beforeEach(() => {
    localStorageMock.clear()
  })

  it('should default to Mando in light mode when nothing is stored', async () => {
    expect(await loadFreshStore()).toMatchObject({ theme: 'light', colorTheme: 'mando' })
  })

  it('should keep the color theme and the light/dark mode independent', async () => {
    localStorageMock.setItem('glyphlog-theme', 'dark')
    localStorageMock.setItem('glyphlog-color-theme', 'metro')
    expect(await loadFreshStore()).toMatchObject({ theme: 'dark', colorTheme: 'metro' })
  })

  it('should fall back to Mando when the stored color theme is unknown', async () => {
    localStorageMock.setItem('glyphlog-color-theme', 'biblioteca')
    expect((await loadFreshStore()).colorTheme).toBe('mando')
  })
})

describe('useThemeStore', () => {
  beforeEach(() => {
    localStorageMock.clear()
    useThemeStore.setState({ theme: 'light' })
  })

  it('should initialize as light when no preference is stored', () => {
    const { result } = renderHook(() => useThemeStore())
    expect(result.current.theme).toBe('light')
  })

  it('should initialize as dark when localStorage has dark preference', () => {
    localStorageMock.setItem('glyphlog-theme', 'dark')
    useThemeStore.setState({ theme: 'dark' })

    const { result } = renderHook(() => useThemeStore())
    expect(result.current.theme).toBe('dark')
  })

  it('should set theme and persist to localStorage', () => {
    const { result } = renderHook(() => useThemeStore())

    act(() => {
      result.current.setTheme('dark')
    })

    expect(result.current.theme).toBe('dark')
    expect(localStorageMock.setItem).toHaveBeenCalledWith('glyphlog-theme', 'dark')
  })

  it('should toggle theme between light and dark', () => {
    const { result } = renderHook(() => useThemeStore())

    act(() => {
      result.current.toggleTheme()
    })

    expect(result.current.theme).toBe('dark')
    expect(localStorageMock.setItem).toHaveBeenCalledWith('glyphlog-theme', 'dark')

    act(() => {
      result.current.toggleTheme()
    })

    expect(result.current.theme).toBe('light')
    expect(localStorageMock.setItem).toHaveBeenCalledWith('glyphlog-theme', 'light')
  })

  it('should set the color theme, persist it and leave the mode alone', () => {
    const { result } = renderHook(() => useThemeStore())

    act(() => {
      result.current.setColorTheme('sala-de-cine')
    })

    expect(result.current.colorTheme).toBe('sala-de-cine')
    expect(result.current.theme).toBe('light')
    expect(localStorageMock.getItem('glyphlog-color-theme')).toBe('sala-de-cine')
    expect(localStorageMock.getItem('glyphlog-theme')).toBeNull()
  })

  it('should toggle from dark to light on second call', () => {
    localStorageMock.setItem('glyphlog-theme', 'dark')
    useThemeStore.setState({ theme: 'dark' })

    const { result } = renderHook(() => useThemeStore())

    act(() => {
      result.current.toggleTheme()
    })

    expect(result.current.theme).toBe('light')
  })
})
