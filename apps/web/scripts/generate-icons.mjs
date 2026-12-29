// Genera los iconos de la PWA y el favicon a partir de una sola geometría.
//
// ¿Por qué sin dependencias? El proyecto no tenía ninguna librería de imágenes y
// los iconos cambian una vez al año: un codificador PNG de 40 líneas sale más
// barato que añadir `sharp` o `@vite-pwa/assets-generator` al árbol de la web.
//
// Uso: node apps/web/scripts/generate-icons.mjs
// Salida: public/icons/*.png, public/icons/mark.svg y public/favicon.svg

import { deflateSync } from 'node:zlib'
import { mkdirSync, writeFileSync } from 'node:fs'
import { dirname, join } from 'node:path'
import { fileURLToPath } from 'node:url'

const PUBLIC = join(dirname(fileURLToPath(import.meta.url)), '..', 'public')
const ICONS = join(PUBLIC, 'icons')

// Colores de marca, tomados de apps/web/src/index.css (tema Mando).
const CHARCOAL = '#24252d' // --foreground en claro
const CREAM = '#e6e7ec' // --background en claro
const RED = '#c2162f' // --primary en claro
const SLATE = '#6f7280' // tono neutro para la tercera mitad

// Todo se dibuja en un lienzo de 512 y se escala al tamaño final.
// Tres lomos de distinto ancho, alto y tono sobre una balda: el de la izquierda
// va inclinado, que es lo que hace que se lean como libros y no como un gráfico
// de barras. Los pies de todos caen sobre la misma línea (y = 372).
const BASELINE = 372
const SHELF = { cx: 256, cy: BASELINE + 7, w: 320, h: 14, r: 7, angle: 0, color: '#3f414d' }
const SPINES = [
  { cx: 158, w: 62, h: 168, r: 10, angle: 14, color: CREAM },
  { cx: 224, w: 68, h: 196, r: 10, angle: 0, color: RED },
  { cx: 312, w: 68, h: 232, r: 10, angle: 0, color: SLATE },
].map((spine) => {
  // El punto más bajo de un rectángulo girado determina su centro vertical.
  const radians = (spine.angle * Math.PI) / 180
  const drop = (spine.h / 2) * Math.cos(radians) + (spine.w / 2) * Math.sin(radians)
  return { ...spine, cy: BASELINE - drop }
})

function hexToRgb(hex) {
  const value = Number.parseInt(hex.slice(1), 16)
  return [(value >> 16) & 0xff, (value >> 8) & 0xff, value & 0xff]
}

// Distancia con signo a un rectángulo redondeado, con giro opcional. Negativa
// dentro, positiva fuera: sirve igual para muestrear píxeles y para el SVG.
function roundedRectDistance(px, py, shape) {
  const radians = ((shape.angle ?? 0) * Math.PI) / 180
  const dx = px - shape.cx
  const dy = py - shape.cy
  // Se gira el punto al sistema del rectángulo, en vez de girar el rectángulo.
  const lx = dx * Math.cos(radians) + dy * Math.sin(radians)
  const ly = -dx * Math.sin(radians) + dy * Math.cos(radians)
  const halfW = shape.w / 2 - shape.r
  const halfH = shape.h / 2 - shape.r
  const qx = Math.abs(lx) - halfW
  const qy = Math.abs(ly) - halfH
  const outside = Math.hypot(Math.max(qx, 0), Math.max(qy, 0))
  return outside + Math.min(Math.max(qx, qy), 0) - shape.r
}

// Cada muestra se dibuja 4x4 y se promedia: así los bordes curvos no salen
// escalonados aunque no haya librería de dibujo por detrás.
function render(size, { scale = 1, background = CHARCOAL, transparent = false } = {}) {
  const pixels = Buffer.alloc(size * size * 4)
  const base = transparent ? [0, 0, 0] : hexToRgb(background)
  const shapes = [SHELF, ...SPINES].map((shape) => ({
    ...shape,
    rgb: hexToRgb(shape.color),
    // Se escala desde el centro del lienzo para que el recorte circular de
    // Android (maskable) no se coma el dibujo.
    cx: (shape.cx - 256) * scale + 256,
    cy: (shape.cy - 256) * scale + 256,
    w: shape.w * scale,
    h: shape.h * scale,
    r: shape.r * scale,
  }))
  const unit = 512 / size
  const samples = 4

  for (let y = 0; y < size; y += 1) {
    for (let x = 0; x < size; x += 1) {
      let r = 0
      let g = 0
      let b = 0
      let a = 0
      for (let sy = 0; sy < samples; sy += 1) {
        for (let sx = 0; sx < samples; sx += 1) {
          const px = (x + (sx + 0.5) / samples) * unit
          const py = (y + (sy + 0.5) / samples) * unit
          let [sr, sg, sb, sa] = [...base, transparent ? 0 : 255]
          for (const shape of shapes) {
            if (roundedRectDistance(px, py, shape) <= 0) {
              ;[sr, sg, sb, sa] = [...shape.rgb, 255]
            }
          }
          r += sr
          g += sg
          b += sb
          a += sa
        }
      }
      const count = samples * samples
      const offset = (y * size + x) * 4
      pixels[offset] = Math.round(r / count)
      pixels[offset + 1] = Math.round(g / count)
      pixels[offset + 2] = Math.round(b / count)
      pixels[offset + 3] = Math.round(a / count)
    }
  }
  return pixels
}

const CRC_TABLE = (() => {
  const table = new Int32Array(256)
  for (let n = 0; n < 256; n += 1) {
    let c = n
    for (let k = 0; k < 8; k += 1) {
      c = c & 1 ? 0xedb88320 ^ (c >>> 1) : c >>> 1
    }
    table[n] = c
  }
  return table
})()

function crc32(buffer) {
  let c = 0xffffffff
  for (const byte of buffer) {
    c = CRC_TABLE[(c ^ byte) & 0xff] ^ (c >>> 8)
  }
  return (c ^ 0xffffffff) >>> 0
}

function chunk(type, data) {
  const length = Buffer.alloc(4)
  length.writeUInt32BE(data.length)
  const body = Buffer.concat([Buffer.from(type, 'ascii'), data])
  const crc = Buffer.alloc(4)
  crc.writeUInt32BE(crc32(body))
  return Buffer.concat([length, body, crc])
}

// PNG en RGBA de 8 bits, filtro 0 por fila. Nada de paletas: son cuatro colores
// planos y comprimen bien igual.
function encodePng(size, pixels) {
  const header = Buffer.alloc(13)
  header.writeUInt32BE(size, 0)
  header.writeUInt32BE(size, 4)
  header[8] = 8 // profundidad de bit
  header[9] = 6 // RGBA
  const raw = Buffer.alloc(size * (size * 4 + 1))
  for (let y = 0; y < size; y += 1) {
    raw[y * (size * 4 + 1)] = 0
    pixels.copy(raw, y * (size * 4 + 1) + 1, y * size * 4, (y + 1) * size * 4)
  }
  return Buffer.concat([
    Buffer.from([0x89, 0x50, 0x4e, 0x47, 0x0d, 0x0a, 0x1a, 0x0a]),
    chunk('IHDR', header),
    chunk('IDAT', deflateSync(raw, { level: 9 })),
    chunk('IEND', Buffer.alloc(0)),
  ])
}

function writePng(name, size, options) {
  writeFileSync(join(ICONS, name), encodePng(size, render(size, options)))
}

function svg(options) {
  const { scale = 1 } = options
  const rect = (shape) => {
    const w = shape.w * scale
    const h = shape.h * scale
    const cx = (shape.cx - 256) * scale + 256
    const cy = (shape.cy - 256) * scale + 256
    const rotate = shape.angle ? ` transform="rotate(${shape.angle} ${cx} ${cy})"` : ''
    return `  <rect x="${cx - w / 2}" y="${cy - h / 2}" width="${w}" height="${h}" rx="${shape.r * scale}" fill="${shape.color}"${rotate} />`
  }
  return [
    '<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 512 512" role="img" aria-label="GlyphLog">',
    `  <rect width="512" height="512" fill="${CHARCOAL}" />`,
    ...SPINES.map(rect),
    rect(SHELF),
    '</svg>',
    '',
  ].join('\n')
}

mkdirSync(ICONS, { recursive: true })

// Instalable en Android y escritorio.
writePng('icon-192.png', 192)
writePng('icon-512.png', 512)
// Recorte circular de Android: el dibujo se queda dentro del 80 % central.
writePng('icon-maskable-192.png', 192, { scale: 0.78 })
writePng('icon-maskable-512.png', 512, { scale: 0.78 })
// iOS no lee el manifiesto: necesita su propio apple-touch-icon, sin transparencia.
writePng('apple-touch-icon-180.png', 180)
// Pestaña del navegador.
writePng('favicon-32.png', 32)
writePng('favicon-16.png', 16)

writeFileSync(join(ICONS, 'mark.svg'), svg({}))
writeFileSync(join(PUBLIC, 'favicon.svg'), svg({}))
