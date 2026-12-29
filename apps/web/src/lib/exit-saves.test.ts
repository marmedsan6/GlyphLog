import { afterEach, describe, expect, it, vi } from 'vitest'
import { exitSavesSettled, trackExitSave } from './exit-saves'

afterEach(() => vi.useRealTimers())

describe('exitSavesSettled', () => {
  it('espera a los guardados en curso, también si fallan', async () => {
    let finish: () => void = () => undefined
    trackExitSave(new Promise<void>((resolve) => (finish = resolve)))
    trackExitSave(Promise.reject(new Error('sin red')))
    const closed = vi.fn()
    const waiting = exitSavesSettled().then(closed)
    await new Promise((resolve) => setTimeout(resolve))
    expect(closed).not.toHaveBeenCalled()
    finish()
    await waiting
    expect(closed).toHaveBeenCalled()
  })

  it('no espera para siempre', async () => {
    vi.useFakeTimers()
    let finish: () => void = () => undefined
    trackExitSave(new Promise<void>((resolve) => (finish = resolve)))
    const waiting = exitSavesSettled()
    await vi.advanceTimersByTimeAsync(3000)
    await expect(waiting).resolves.toBeUndefined()
    finish()
  })
})
