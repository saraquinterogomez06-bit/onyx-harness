// Measures only the Git subprocess and private copies, independently of the Rust engine.
import { execFile, execFileSync } from 'node:child_process'
import { promisify } from 'node:util'
import { copyFile, mkdir, mkdtemp, readFile, rm, writeFile } from 'node:fs/promises'
import { tmpdir } from 'node:os'
import { join, resolve, dirname } from 'node:path'
import { performance } from 'node:perf_hooks'
import assert from 'node:assert/strict'

const base = await mkdtemp(join(tmpdir(), 'onyx-worktree-test-'))
const root = join(base, 'repo')
const hooks = join(base, 'hooks')
const fixture = ['rs','ts','py']
const files = Array.from({length:96},(_,i) => 'unit' + i + '.' + fixture[i%3])
const env = { ...process.env, GIT_CONFIG_NOSYSTEM:'1', GIT_CONFIG_GLOBAL:join(base,'empty.conf'), GIT_TERMINAL_PROMPT:'0' }
for (const k of Object.keys(env)) {
  if (/^GIT_/.test(k) && !['GIT_CONFIG_NOSYSTEM','GIT_CONFIG_GLOBAL','GIT_TERMINAL_PROMPT'].includes(k)) delete env[k]
}
const opts = {cwd:root,env,windowsHide:true,timeout:3000,encoding:'utf8'}
const git = (...args) => execFileSync('git',['-c','core.hooksPath='+hooks,...args],opts)
const asyncGit = promisify(execFile)
const prepare = async path => {
  await asyncGit('git',['-c','core.hooksPath='+hooks,'worktree','add','--detach','--no-checkout',path],opts)
  for (const f of files) await copyFile(join(root,f),join(path,f))
}
try {
  await mkdir(root)
  await mkdir(hooks)
  git('init','--quiet','--template='+hooks)
  for (const [i,f] of files.entries()) await writeFile(join(root,f),'// local edit '+i)
  git('add','--',files[0])
  git('-c','user.name=Onyx Bench','-c','user.email=bench@example.invalid','-c','commit.gpgsign=false','commit','--quiet','-m','fixture')
  await writeFile(join(root,files[0]),'uncommitted content')
  const rows = []
  for (const parallel of [false,true]) {
    const samples = []
    for (let i=0; i<3; ++i) {
      const pair = ['a','b'].map(n=>join(base,n+i))
      const start = performance.now()
      if (parallel) {
        const done = await Promise.allSettled(pair.map(prepare))
        for (const result of done) if (result.status === 'rejected') throw result.reason
      } else {
        for (const p of pair) await prepare(p)
      }
      samples.push(Number((performance.now()-start).toFixed(3)))
      await writeFile(join(pair[0],files[0]),'private edit')
      for (const p of [root,pair[1]]) assert.equal(await readFile(join(p,files[0]),'utf8'),'uncommitted content')
      for (const p of pair) git('worktree','remove','--force',p)
      assert.equal(git('worktree','list','--porcelain').split('worktree ').length-1,1)
    }
    const ordered = [...samples].sort((a,b)=>a-b)
    rows.push({parallel,samples_ms:samples,median_ms:ordered[1]})
  }
  console.log(JSON.stringify({version:git('--version').trim(),files:files.length,workers:2,rows}))
} finally {
  if (dirname(resolve(base)) === resolve(tmpdir()) && base.includes('onyx-worktree-test-')) {
    await rm(base,{recursive:true,force:true})
  }
}
