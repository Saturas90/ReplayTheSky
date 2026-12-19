import { LosslessNumber } from 'lossless-json'
import { expect, test } from 'vitest'
import { decodeJson } from '../../src/adapters/json'

test('JSON decoding preserves decimal tokens and quoted text inside arrays', () => {
  const bytes = Buffer.from('[{"origin":"a:\\"b\\\\c","value":20.000000000000001,"quoted":"20"}]')
  expect(decodeJson(bytes)).toStrictEqual([
    { origin: 'a:"b\\c', value: new LosslessNumber('20.000000000000001'), quoted: '20' },
  ])
})

test.each([
  ['equal duplicate', Buffer.from('[{"value":1,"\\u0076alue":1}]')],
  ['conflicting duplicate', Buffer.from('{"value":1,"value":2}')],
  ['malformed JSON', Buffer.from('[1,]')],
  ['invalid UTF-8 inside a string', Buffer.from([0x22, 0xff, 0x22])],
] as const)('JSON decoding rejects %s', (_, bytes) => {
  expect(() => decodeJson(bytes)).toThrow()
})
