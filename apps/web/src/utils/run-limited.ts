export interface Failure<T> {
  item: T
  error: unknown
}

// No hay endpoint masivo: se lanzan las peticiones de `limit` en `limit` y un fallo no
// detiene las demás.
export async function runLimited<T>(
  items: readonly T[],
  limit: number,
  task: (item: T) => Promise<unknown>
): Promise<Failure<T>[]> {
  const failures: Failure<T>[] = []
  let next = 0

  async function worker(): Promise<void> {
    while (next < items.length) {
      const item = items[next++]
      try {
        await task(item)
      } catch (error) {
        failures.push({ item, error })
      }
    }
  }

  await Promise.all(Array.from({ length: Math.min(limit, items.length) }, worker))
  return failures
}
