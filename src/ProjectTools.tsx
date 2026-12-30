import { useEffect, useRef, useState } from 'react'
import { CheckCheck, Search, TerminalSquare, X, Plus, Square } from 'lucide-react'
import { rpc, desktop } from './bridge'
import { ui } from './i18n'
import { Shell } from './Shell'
import './tools.css'

type Hit = {path:string; line:number; preview:string; context:string; start:number}
type Results = {hits:Hit[]; more:boolean; errors:number}

export function SearchPanel({workspace, close, attach}: {
  workspace:string; close:()=>void; attach:(text:string)=>void
}) {
  const [query, change] = useState('')
  const [result, show] = useState<Results>()
  const [error, fail] = useState('')
  useEffect(() => {
    let current = true
    if (!query.trim()) return
    const id = setTimeout(() => {
      rpc<Results>('find_text',{workspace,query}).then(data => {
        if (current) show(data)
      }, e => { if (current) fail(String(e)) })
    },180)
    return () => {
      current = false
      clearTimeout(id)
      void rpc('cancel_search')
    }
  },[workspace,query])
  return <section className="finder">
    <div className="row gap-2">
      <Search size={16}/>
      <input autoFocus placeholder={ui('Buscar texto en el proyecto')} aria-label={ui('Buscar texto en el proyecto')}
        maxLength={128} value={query} onChange={e => {change(e.target.value); show(undefined); fail('')}}/>
      <button className="icon" title="Esc" onClick={close}><X/></button>
    </div>
    <div aria-live="polite">
      {error || (query.trim() && !result && ui('Buscando…'))}
      {result && <p>{!result.hits.length ? ui('Sin resultados') : result.hits.length + (result.more ? '+ · ' + ui('Acota la búsqueda') : '')}
        {!!result.errors && ' · '+ui('Errores de lectura')+' '+result.errors}</p>}
    </div>
    {result?.hits.map((h,i) => {
      const index = h.preview.indexOf(query)
      return <div key={i}>
        {result.hits[i-1]?.path !== h.path && <h4>{h.path}</h4>}
        <button className="hit" title={ui('Adjuntar al borrador')} onClick={()=>{
          attach(h.path+':'+h.start+'–'+(h.start+h.context.split('\n').length-1)+'\n'+h.context)
          close()
        }}>
          <b>{h.line}</b><span>{h.preview.slice(0,index)}<mark>{query}</mark>{h.preview.slice(index+query.length)}</span><Plus size={15}/>
        </button>
      </div>
    })}
  </section>
}

export function ProjectTools({workspace, busy, paused, reveal, attach, send, report, verifying}: {
  workspace:string; busy:boolean; verifying:boolean; paused:boolean; reveal:()=>void
  attach:(text:string)=>void; send:(text:string)=>void; report:(text:string)=>void
}) {
  const [search, find] = useState(false)
  const [terminal, toggle] = useState(false)
  const [started, mount] = useState(false)
  const [verify, setVerify] = useState(()=>localStorage.getItem('onyx.verify')==='true')
  const [running, setRunning] = useState(false)
  const previous = useRef(workspace)
  useEffect(()=>{
    if (previous.current !== workspace) {
      previous.current = workspace
      find(false)
      mount(terminal)
    }
  },[workspace,terminal])
  useEffect(()=>{
    if (desktop) void rpc('auto_verify',{enabled:verify}).catch(e=>report(String(e)))
  },[verify,report])
  useEffect(()=>{
    setRunning(verifying)
  },[verifying])
  function focusChat() {
    requestAnimationFrame(()=>document.querySelector<HTMLTextAreaElement>('.composer textarea')?.focus())
  }
  function openSearch() {
    reveal()
    find(true)
  }
  function closeSearch() {
    find(false)
    focusChat()
  }
  function toggleTerminal() {
    reveal()
    find(false)
    mount(true)
    toggle(!terminal)
    if (terminal) focusChat()
  }
  useEffect(()=>{
    function keys(e:KeyboardEvent) {
      if (paused || e.altKey || e.isComposing) return
      if (search && e.key==='Escape') {
        e.preventDefault()
        e.stopPropagation()
        closeSearch()
      } else if (e.ctrlKey && ((!e.shiftKey && e.code==='KeyJ') || (e.shiftKey && e.code==='KeyF'))) {
        e.preventDefault()
        e.stopPropagation()
        if (!e.repeat) e.shiftKey ? openSearch() : toggleTerminal()
      }
    }
    window.addEventListener('keydown',keys,true)
    return ()=>window.removeEventListener('keydown',keys,true)
  })
  return <>
    {started && <Shell key={workspace} workspace={workspace} visible={terminal} busy={busy} send={send}
      close={()=>{mount(false);toggle(false);focusChat()}}/>}
    <div className="project-tools">
      <button title={ui('Buscar texto en el proyecto')+' (Ctrl+Shift+F)'} onClick={openSearch}><Search size={15}/></button>
      <button title="Terminal (Ctrl+J)" aria-pressed={terminal} onClick={toggleTerminal}><TerminalSquare size={16}/></button>
      <button role="switch" aria-checked={verify} disabled={busy} onClick={()=>{
        localStorage.setItem('onyx.verify',String(!verify))
        setVerify(!verify)
      }}><CheckCheck size={15}/> Auto-Verify <i/></button>
      {running && <button title={ui('Detener verificación')} onClick={()=>{void rpc('cancel_verify');setRunning(false)}}><Square size={12}/>{ui('Detener')}</button>}
    </div>
    {search && <SearchPanel key={workspace} workspace={workspace} attach={attach} close={closeSearch}/>}
  </>
}
