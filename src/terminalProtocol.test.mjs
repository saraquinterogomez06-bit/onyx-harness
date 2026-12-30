import test from 'node:test'
import assert from 'node:assert/strict'
import { streamParser, diagnostics } from './terminalProtocol.ts'

test('chunked PTY: true status, ANSI, successful retry and credentials', () => {
  const events = []
  let screen = ''
  const read = streamParser('__frame__', s => screen += s, event => events.push(event))
  const frame = (status,line) => '__frame__'+status+'|'+Buffer.from(line).toString('base64')+'|'
  const output = 'error\n'+frame(0,'echo error') + '\x1b[31mfailed\x1b[0m\nAPI_KEY=private\n' +
    frame(23,'cmd /c exit 23') + 'ok\n'+frame(0,'echo ok')
  for(const char of output) read(char)
  assert.equal(events.length,3)
  assert.equal(events[0],undefined)
  assert.equal(events[2],undefined)
  assert.match(events[1],/untrusted/)
  assert.match(events[1],/cmd \/c exit 23/)
  assert.match(events[1],/23/)
  assert.match(events[1],/failed/)
  assert.doesNotMatch(events[1],/private|0031m|31m|__frame__/)
  assert.match(screen,/\x1b\[31mfailed/)
  assert.doesNotMatch(screen,/__frame__/)
})

test('diagnostic limits context and scrubs credentials in command and output',()=>{
  const text = diagnostics('tool --password "secret with spaces"',1,
    'irrelevant\n'+'trace\n'.repeat(30)+'https://name:hidden@server/ Authorization: Bearer abc123\nexit')
  assert.doesNotMatch(text,/irrelevant|hidden|abc123|secret with spaces/)
  assert.match(text,/exit/)
})
