import { describe, expect, it } from 'vitest'
import type { ChatMessageInput } from '@/services/ai.service'
import { historyToSend, MAX_SENT_CHARS, MAX_SENT_MESSAGES } from './chat-history'

const user = (content: string): ChatMessageInput => ({ role: 'user', content })
const assistant = (content: string): ChatMessageInput => ({ role: 'assistant', content })
const thread = (turns: number) =>
  Array.from({ length: turns }, (_, i) => [user(`p${i}`), assistant(`r${i}`)]).flat()

describe('historyToSend', () => {
  it('manda entero un hilo que cabe, sin los mensajes en blanco', () => {
    expect(historyToSend([user('a'), assistant(' \n'), assistant('b')], user('c'))).toEqual([
      user('a'),
      assistant('b'),
      user('c'),
    ])
  })

  it('con un hilo largo manda lo más reciente y empieza por la persona', () => {
    const sent = historyToSend(thread(250), user('nuevo'))
    expect(sent.length).toBeLessThanOrEqual(MAX_SENT_MESSAGES)
    expect(sent[0]).toEqual(user('p226'))
    expect(sent.at(-2)).toEqual(assistant('r249'))
    expect(sent.at(-1)).toEqual(user('nuevo'))
  })

  it('apura el tope de caracteres sin pasarse', () => {
    const long = '😀'.repeat(MAX_SENT_CHARS - 5)
    const fits = [user(long), assistant('1234')]
    expect(historyToSend(fits, user('n'))).toHaveLength(3)
    expect(historyToSend(fits, user('nn'))).toEqual([user('nn')])
  })

  it('un mensaje nuevo que ocupa todo el tope va solo', () => {
    const message = user('n'.repeat(MAX_SENT_CHARS))
    expect(historyToSend(thread(3), message)).toEqual([message])
  })
})
