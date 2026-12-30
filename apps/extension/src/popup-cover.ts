export function escapeHtml(str: string): string {
  return str.replace(/[&<>'"]/g, (tag) => ({
    '&': '&amp;',
    '<': '&lt;',
    '>': '&gt;',
    "'": '&#39;',
    '"': '&quot;',
  })[tag] || tag);
}

/** La portada es texto guardado por la API: se escapa antes de meterla en el atributo. */
export function coverHtml(coverImage: string | undefined, apiBaseUrl: string): string {
  if (!coverImage) return `<div class="entry-cover-placeholder">📖</div>`;
  const url = coverImage.startsWith('http')
    ? coverImage
    : `${apiBaseUrl.replace(/\/+$/, '')}/${coverImage.replace(/^\/+/, '')}`;
  return `<img class="entry-cover" src="${escapeHtml(url)}" alt="Portada" />`;
}
