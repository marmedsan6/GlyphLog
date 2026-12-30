// Registro del service worker que hace la web instalable (etapa 4).
//
// Solo en la compilación de producción: en desarrollo el service worker se
// quedaría con los ficheros de Vite y volvería loco a cualquiera que estuviera
// tocando estilos.

export function registerServiceWorker(): void {
  if (!import.meta.env.PROD) return
  if (!('serviceWorker' in navigator)) return

  // Si ya había un service worker controlando la página, una versión nueva
  // significa que el usuario está viendo código viejo con ficheros nuevos: se
  // recarga una vez al tomar el control. En la primera instalación no hay
  // controlador y no hay nada que recargar.
  const hadController = navigator.serviceWorker.controller !== null
  let reloading = false
  navigator.serviceWorker.addEventListener('controllerchange', () => {
    if (!hadController || reloading) return
    reloading = true
    window.location.reload()
  })

  window.addEventListener('load', () => {
    void navigator.serviceWorker.register('/sw.js').catch((error: unknown) => {
      console.warn('[GlyphLog] No se pudo registrar el service worker', error)
    })
  })
}
