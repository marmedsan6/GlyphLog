import { describe, expect, it } from 'vitest'
import { runLimited } from './run-limited'

describe('runLimited', () => {
  it('limita la concurrencia y devuelve las que fallan sin parar las demás', async () => {
    let active = 0
    let peak = 0
    const done: number[] = []

    const failures = await runLimited([1, 2, 3, 4, 5, 6, 7], 3, async (item) => {
      active += 1
      peak = Math.max(peak, active)
      await new Promise((resolve) => setTimeout(resolve, 1))
      active -= 1
      if (item % 3 === 0) throw new Error(`fallo ${item}`)
      done.push(item)
    })

    expect(peak).toBe(3)
    expect(done.sort()).toEqual([1, 2, 4, 5, 7])
    expect(failures.map((failure) => failure.item)).toEqual([3, 6])
  })
})
