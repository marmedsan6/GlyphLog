// Guardados que salen al cerrar la página o la sesión, sin que nadie espere respuesta.
//
// El servidor invalida el token en cuanto se cierra la sesión (ADR-034). Si el cierre
// llegara antes que uno de estos guardados, el cambio se perdería sin avisar.

const MAX_WAIT_MS = 3000

const pending = new Set<Promise<unknown>>()

export function trackExitSave(save: Promise<unknown>): void {
  const settled = save.catch(() => undefined).finally(() => pending.delete(settled))
  pending.add(settled)
}

/** Espera a que terminen, con un tope: una red caída no puede impedir cerrar la sesión. */
export async function exitSavesSettled(): Promise<void> {
  if (pending.size === 0) return
  await Promise.race([
    Promise.all(pending),
    new Promise((resolve) => setTimeout(resolve, MAX_WAIT_MS)),
  ])
}
