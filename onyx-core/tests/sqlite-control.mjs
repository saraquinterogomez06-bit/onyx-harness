import { DatabaseSync } from 'node:sqlite'
import { mkdtempSync, rmSync } from 'node:fs'
import { tmpdir } from 'node:os'
import { join } from 'node:path'
import { performance } from 'node:perf_hooks'
import assert from 'node:assert/strict'

// Standalone driver control. Rust tests time the full recall API separately.
const folder = mkdtempSync(join(tmpdir(), 'onyx-sql-control-'))
const db = new DatabaseSync(join(folder, 'memory.db'))
try {
  db.exec('PRAGMA journal_mode = WAL; PRAGMA synchronous = NORMAL;')
  db.exec(`CREATE TABLE IF NOT EXISTS lessons(
        id INTEGER PRIMARY KEY, project TEXT NOT NULL, file TEXT NOT NULL,
        rule TEXT NOT NULL, UNIQUE(project,file,rule));
        CREATE INDEX IF NOT EXISTS lessons_recent ON lessons(project,id DESC,file,rule);
        DROP INDEX IF EXISTS by_project;`)
  const insert = db.prepare('INSERT INTO lessons(project,file,rule) VALUES(?,?,?)')
  db.exec('BEGIN')
  for (let n = 0; n < 512; ++n) insert.run('bench', 'src/unit' + n + '.rs', 'rule ' + n)
  db.exec('COMMIT')
  const sql = "SELECT file,rule FROM lessons WHERE project=?1 ORDER BY id DESC LIMIT 512"
  const scan = db.prepare(sql)
  const early = db.prepare(sql.replace('LIMIT 512', 'LIMIT 5'))
  const journal = db.prepare('PRAGMA journal_mode').get().journal_mode
  const synchronous = db.prepare('PRAGMA synchronous').get().synchronous
  const plan = db.prepare('EXPLAIN QUERY PLAN ' + sql).all({'?1':'bench'}).map(r => r.detail)
  assert.equal(journal, 'wal')
  assert.equal(synchronous, 1)
  assert(plan.some(row => row.includes('COVERING INDEX')))
  console.log({sqlite:db.prepare('SELECT sqlite_version() AS ver').get().ver, journal, synchronous, plan})
  for (const [label,statement,rows] of [['newest five SQL only',early,5],['full scan SQL only',scan,512]]) {
    const samples = []
    for (let i=0; i<320; i++) {
      const start = performance.now()
      const items = statement.all({'?1':'bench'})
      const us = (performance.now() - start) * 1000
      assert.equal(items.length, rows)
      assert.equal(items[0].rule, 'rule 511')
      if (i>=20) samples.push(us)
    }
    samples.sort((a,b) => a-b)
    console.log({label,n:300,median_us:samples[149].toFixed(3),p95_us:samples[284].toFixed(3)})
  }
} finally {
  db.close()
  rmSync(folder, { recursive:true, force:true })
}
