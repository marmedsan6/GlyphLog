/**
 * Utilidades para leer un archivo de exportación (MAL/AniList/Kitsu/Steam)
 * en el wizard de importación.
 *
 * Soporta `.xml`, `.json`, `.txt` y `.gz` (se descomprime en el navegador
 * con DecompressionStream, sin coste de red).
 */

// El de AniList trae toda la actividad de la cuenta y pesa mucho más que la lista.
const MAX_FILE_SIZE = 50 * 1024 * 1024
/** Lo que admite la API: una exportación de MyAnimeList con más de 3.000 obras. */
const MAX_CONTENT_LENGTH = 3_000_000

/** True si la extensión del archivo indica un gzip. */
export function isGzFile(fileName: string): boolean {
  return fileName.toLowerCase().endsWith('.gz')
}

/** Extensiones que el wizard acepta (texto plano y gz). */
export function isSupportedImportFile(fileName: string): boolean {
  return /\.(xml|json|txt|gz)$/i.test(fileName)
}

async function decompressGz(blob: Blob): Promise<string> {
  const stream = blob.stream().pipeThrough(new DecompressionStream('gzip'))
  return new Response(stream).text()
}

/**
 * De la descarga de AniList solo sale del navegador la lista: lleva también el correo, los
 * mensajes y la actividad de la cuenta. Vale para el archivo y para lo que se pega a mano.
 */
export function keepOnlyList(text: string): string {
  if (!text.trimStart().startsWith('{')) return text
  let data: { lists?: unknown; user?: { score_type?: unknown } | null }
  try {
    data = JSON.parse(text) as typeof data
  } catch {
    // Sin poder leerlo no se sabe qué lleva dentro, así que no se envía.
    throw new Error('El JSON está dañado o incompleto. Descárgalo otra vez y súbelo entero.')
  }
  const { lists, user } = data
  if (!Array.isArray(lists)) return text
  const rows = lists as (Record<string, unknown> | null)[]
  if (rows.some((row) => row?.series_id === undefined)) return text
  return JSON.stringify({
    user: { score_type: user?.score_type },
    lists: rows.map((row) => ({
      series_id: row?.series_id,
      series_type: row?.series_type,
      status: row?.status,
      score: row?.score,
      progress: row?.progress,
      notes: row?.notes,
    })),
  })
}

/**
 * Lee un archivo de importación y devuelve su contenido como texto.
 * Si el archivo es `.gz`, lo descomprime antes. Lanza Error con mensaje
 * descriptivo si el tipo/size no es válido.
 */
export async function readImportFile(file: File): Promise<string> {
  if (!isSupportedImportFile(file.name)) {
    throw new Error(
      'Formato no soportado. Sube un archivo .xml, .json, .txt o .gz de MyAnimeList, AniList o Steam.'
    )
  }
  if (file.size > MAX_FILE_SIZE) {
    throw new Error('El archivo supera los 50 MB. Prueba a importar la lista en dos partes.')
  }

  if (isGzFile(file.name)) {
    if (typeof DecompressionStream === 'undefined') {
      throw new Error(
        'Tu navegador no puede descomprimir .gz automáticamente. Descomprime el archivo y pega el XML.'
      )
    }
    return checkLength(keepOnlyList(await decompressGz(file)))
  }

  return checkLength(keepOnlyList(await file.text()))
}

function checkLength(content: string): string {
  if (content.length > MAX_CONTENT_LENGTH) {
    throw new Error('La lista es demasiado larga. Prueba a importarla en dos partes.')
  }
  return content
}
