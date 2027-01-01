// Descarga el motor y los modelos de las notas de voz (TinyASR) a `public/voz/`.
//
// Son 35 MB de binarios de otro proyecto, así que no se versionan: la imagen los baja al
// compilar. El commit y las sumas fijan qué se ejecuta en el navegador de la gente; si algo no
// coincide, la compilación falla. Para cambiar de versión hay que repetir las pruebas del
// hito 1.1.3 y cambiar también VOICE_VERSION en `src/voice/files.ts`.
import { createHash } from 'node:crypto'
import { mkdir, readFile, writeFile } from 'node:fs/promises'

const COMMIT = 'c2e03f26442ab2e4b9e14c3919a85eede2f86d84'
const RAW = 'https://raw.githubusercontent.com'
const TINYASR = `${RAW}/dkaraush/tinyasr/${COMMIT}`
const FILES = {
  'tinyasr.wasm': {
    url: `${TINYASR}/web/tinyasr.wasm`,
    sum: 'feaf674f85b66ff80243397f3c10f103d5eef92ffae277490601ea45af2eb0e7',
  },
  'en-es-it-pt.tzf.gz': {
    url: `${TINYASR}/models/en-es-it-pt.tzf.gz`,
    sum: '7f2dcfcf16abd076769291aff538afa48ae08697c1ec69b90c7b9896f28b2e20',
  },
  'silero_vad.onnx.gz': {
    url: `${TINYASR}/models/silero_vad.onnx.gz`,
    sum: '4f4fd094f7d05a852d037c5c190c91fd2c0b87047f4f788da63ad7322e7fbc13',
  },
  'LICENSE': {
    url: `${TINYASR}/LICENSE`,
    sum: 'cfc7749b96f63bd31c3c42b5c471bf756814053e847c10f3eb003417bc523d30',
  },
  // El detector de voz es de Silero, con licencia MIT.
  'LICENSE-silero': {
    url: `${RAW}/snakers4/silero-vad/caddb3b7ce1dee88a14d5621a0e9a8fdeb2c2c48/LICENSE`,
    sum: '2e63e9a38b6e8fc0c7bc37ce174caca1862870856c6daf5697cfb785e925520b',
  },
}

const folder = new URL(`../public/voz/${COMMIT.slice(0, 7)}/`, import.meta.url)
const sha256 = (data) => createHash('sha256').update(data).digest('hex')

await mkdir(folder, { recursive: true })
await Promise.all(
  Object.entries(FILES).map(async ([name, { url, sum }]) => {
    const target = new URL(name, folder)
    const saved = await readFile(target).catch(() => null)
    if (saved && sha256(saved) === sum) return
    const response = await fetch(url)
    if (!response.ok) throw new Error(`${name}: HTTP ${response.status}`)
    const data = Buffer.from(await response.arrayBuffer())
    if (sha256(data) !== sum) throw new Error(`${name}: la suma SHA-256 no coincide`)
    await writeFile(target, data)
  })
)
