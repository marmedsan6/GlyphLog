// Página que pidió la persona antes de iniciar sesión, para llevarla allí después.
// Va en sessionStorage y no en el estado de la ruta porque el acceso con Google sale
// de la aplicación y vuelve a cargarla.
const RETURN_KEY = 'glyphlog_return_to'

export function rememberReturnTo({ pathname, search }: { pathname: string; search: string }) {
  if (/^\/login\/?$/i.test(pathname)) return
  // Un código de autorización (vuelta de Simkl) no se guarda: basta con volver a la página.
  const query = new URLSearchParams(search).has('code') ? '' : search
  sessionStorage.setItem(RETURN_KEY, pathname + query)
}

/** Devuelve la página pedida una sola vez; si no hay, el inicio. */
export function takeReturnTo(): string {
  const path = sessionStorage.getItem(RETURN_KEY)
  sessionStorage.removeItem(RETURN_KEY)
  return path && !/^\/login\/?(?:\?|$)/i.test(path) ? path : '/'
}
