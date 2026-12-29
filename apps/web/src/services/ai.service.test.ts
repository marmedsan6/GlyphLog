import { afterEach, describe, expect, it, vi } from 'vitest'
import { isGlyphAiPaused } from '@/utils/api-errors'
import { streamChat } from './ai.service'

describe('Pausa de GlyphAI', () => {
  afterEach(() => { vi.unstubAllGlobals() })

  it('conserva el código y el detalle del 503 antes del stream', async () => {
    const body = { detail: 'En pausa', code: 'glyphai_paused' }
    vi.stubGlobal('fetch', vi.fn().mockResolvedValue(new Response(JSON.stringify(body), { status: 503 })))
    await expect(streamChat([]).next()).rejects.toMatchObject({ message: body.detail, code: body.code })
    expect(isGlyphAiPaused({ isAxiosError: true, response: { data: body } })).toBe(true)
    expect(isGlyphAiPaused(new Error(body.detail))).toBe(false)
  })

  it('reconoce la pausa en un evento del stream', async () => {
    const event = { error: 'En pausa', code: 'glyphai_paused' }
    vi.stubGlobal('fetch', vi.fn().mockResolvedValue(new Response(`data: ${JSON.stringify(event)}\n\n`)))
    const { value } = await streamChat([]).next()
    expect(value).toEqual({ type: 'error', message: event.error, code: event.code })
  })
})
