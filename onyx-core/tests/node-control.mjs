// Control for validation + ID only. No queue, IPC, I/O or model.
import { performance } from 'node:perf_hooks'
import assert from 'node:assert/strict'
let last = 0
function admit(input) {
  if (!input.trim()) throw Error('Empty message')
  last = Math.max(last, Date.now()) + 1
  return last
}
const input = "  Index this workspace and explain the entry point.  "
const times = []
let previous = 0
for (let i=0; i<10_100; i++) {
  const started = performance.now()
  const id = admit(input)
  const ns = Math.round((performance.now()-started)*1e6)
  assert(id > previous)
  previous = id
  if (i>=100) times.push(ns)
}
times.sort((a,b)=>a-b)
console.log({n:times.length,p50_ns:times[4999],p95_ns:times[9499],p99_ns:times[9899],max_ns:times[9999]})
