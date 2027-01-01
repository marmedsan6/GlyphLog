import { gzipSync } from 'node:zlib'
import { describe, expect, it } from 'vitest'
import { readImportFile } from './import-file'

function makeFile(content: string | Uint8Array, name: string): File {
  const bytes = typeof content === 'string' ? new TextEncoder().encode(content) : content
  const file = new File([new Uint8Array(bytes)], name)
  // jsdom no implementa `text()` ni `stream()` en los archivos.
  file.text = () => Promise.resolve(new TextDecoder().decode(bytes))
  file.stream = () => new Response(new Uint8Array(bytes)).body!
  return file
}

const row = { series_id: 1535, series_type: 0, status: 2, score: 90, progress: 37, notes: 'nota' }

describe('readImportFile', () => {
  it('de la descarga de AniList solo saca la lista, nunca el correo ni la actividad', async () => {
    const download = JSON.stringify({
      user: { email: 'persona@example.com', score_type: 2 },
      lists: [{ ...row, id: 7, user_id: 9, created_at: '2020-01-01' }],
      messages: ['privado'],
    })

    const content = await readImportFile(makeFile(download, 'gdpr_data.json'))

    expect(JSON.parse(content)).toEqual({ user: { score_type: 2 }, lists: [row] })
  })

  it('una lista vacía de AniList tampoco saca los datos de la cuenta', async () => {
    const download = '{"user":{"email":"persona@example.com"},"lists":[],"messages":["privado"]}'
    expect(await readImportFile(makeFile(download, 'gdpr_data.json'))).toBe('{"user":{},"lists":[]}')
  })

  it('no envía un JSON que no se puede leer: no se sabe qué lleva dentro', async () => {
    const cut = '{"user":{"email":"persona@example.com"},"lists":[{"series_id":1'
    await expect(readImportFile(makeFile(cut, 'gdpr_data.json'))).rejects.toThrow('dañado')
  })

  it('deja igual lo que no es de AniList', async () => {
    const others = ['<myanimelist></myanimelist>', '[1, 2]', '{"lists":[{"title":"Akira"}]}']
    for (const text of others) {
      expect(await readImportFile(makeFile(text, 'lista.json'))).toBe(text)
    }
  })

  it('descomprime el .gz de MyAnimeList', async () => {
    const xml = '<myanimelist><anime></anime></myanimelist>'
    expect(await readImportFile(makeFile(gzipSync(xml), 'animelist.xml.gz'))).toBe(xml)
  })

  it('avisa si la lista no cabe o el formato no vale', async () => {
    const long = makeFile('a'.repeat(3_000_001), 'lista.txt')
    await expect(readImportFile(long)).rejects.toThrow('demasiado larga')
    await expect(readImportFile(makeFile('a', 'lista.pdf'))).rejects.toThrow('no soportado')
  })
})
