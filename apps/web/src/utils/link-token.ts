/** Token de un enlace de correo. Va en el fragmento, que el navegador no envía al servidor. */
export function readLinkToken(hash: string): string {
  return new URLSearchParams(hash.replace(/^#/, '')).get('token') ?? ''
}
