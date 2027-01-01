import { tabMime } from './browserSessions'
import { ui } from './i18n'
import type { Chat } from './history'
import { Globe2 } from 'lucide-react'
import { useEffect, useRef, useState } from 'react'
import {
  ArrowUp, ArrowUpRight, Blocks, Bug, ChevronDown, ChevronsUpDown,
  FileCode2, FolderOpen, Layers, Map, MessageSquare, Network, PanelLeft, Plus,
  Settings2, ShieldCheck, Slash, Sparkles, SquarePen, WandSparkles, Zap,
} from 'lucide-react'
import { Mark } from './Landscape'
import { rpc, money, projectName, type Config, type Summary, type Turn } from './bridge'

export type Run = (value: string) => void
const actions = [
  [Network, 'Analizar la arquitectura', 'Explora los módulos y sus dependencias', 'Analiza la arquitectura del proyecto y explica sus módulos, dependencias y puntos de entrada.'],
  [Bug, 'Buscar y corregir bugs', 'Detecta fallos y verifica las correcciones', 'Busca y corrige bugs reproducibles en este proyecto. Aplica parches mínimos y verifica los cambios.'],
  [Blocks, 'Conectar un servidor MCP', 'Integra herramientas externas', 'mcp_setup'],
  [WandSparkles, 'Crear una nueva Skill', 'Guarda un procedimiento reutilizable', 'skill_setup'],
] as const

export const commands = [
  ['/undo', 'Deshacer última edición', FileCode2],
  ['/map', 'Mapa del proyecto', Map],
  ['/browser', 'Navegador integrado', Globe2],
  ['/clear', 'Nueva conversación', SquarePen],
  ['/swarm', 'Comparar soluciones con Pro', Network],
  ['/settings', 'Configuración', Settings2],
  ['/mcp', 'Servidores MCP', Blocks],
  ['/skills', 'Explore Skills', WandSparkles],
  ['/verify', 'Verificar proyecto', ShieldCheck],
  ['/preview', 'Navegador integrado', Globe2],
  ['/cost', 'Costes de la sesión', Layers],
] as const

export function Sidebar({ moveTab, visible, cfg, turns, chats, current, run, choose, fresh, busy, reveal, costs }: {
  cfg?: Config; turns: Turn[]; run: Run; choose: () => void
  moveTab: (id: number, destination: Chat) => void
  visible: boolean; chats: Chat[]; current?: string
  fresh: (item?: Chat) => void; busy: boolean; reveal: () => void; costs: () => void
}) {
  const [over, setOver] = useState<string>()
  useEffect(() => {
    const clear = () => setOver(undefined)
    window.addEventListener('dragend', clear)
    window.addEventListener('drop', clear)
    return () => {
      window.removeEventListener('dragend', clear)
      window.removeEventListener('drop', clear)
    }
  }, [])
  return <aside hidden={!visible} aria-label={ui("Barra lateral")}>
    <button className="brand row" onClick={reveal}><Mark size={21}/>OnyxHarness
      <small>v0.2.0</small>
    </button>
    <button className="project row" onClick={choose} disabled={busy} title={cfg?.workspace || ui("Elegir carpeta")}>
      <FolderOpen className="text-onyx" size={19}/>
      <span className="truncate flex-1 text-left">{projectName(cfg?.workspace || '')}</span>
      <ChevronsUpDown size={15} className="text-muted"/>
    </button>
    <button className="new row" onClick={() => fresh()} disabled={busy}><SquarePen size={17}/>{ui("Nueva conversación")}</button>
    <h3>{ui("Herramientas")}</h3>
    {commands.filter(([cmd]) => ['/mcp', '/skills', '/map', '/verify'].includes(cmd)).map(([cmd, label, Icon]) =>
      <button key={cmd} className="nav" disabled={busy} onClick={() => run(cmd)}><Icon/>{ui(label)}</button>)}
    <h3>{ui("Conversaciones")}</h3>
    <div className="history-list">
      {!chats.length && <span className="nav current">{ui("Nueva conversación")}</span>}
      {chats.map(item => <button key={item.id} className={'nav ' + (item.id === current ? 'current' : '')}
        data-tab-drop={over === item.id}
        onDragOver={e => {
          if (item.id === current || !e.dataTransfer.types.includes(tabMime)) return
          e.preventDefault()
          e.dataTransfer.dropEffect = 'move'
          setOver(item.id)
        }}
        onDragLeave={e => {
          if (!(e.relatedTarget instanceof Node) || !e.currentTarget.contains(e.relatedTarget)) setOver(undefined)
        }}
        onDrop={e => {
          setOver(undefined)
          if (item.id === current || !e.dataTransfer.types.includes(tabMime)) return
          e.preventDefault()
          moveTab(Number(e.dataTransfer.getData(tabMime)), item)
        }}
        aria-disabled={busy} onClick={() => { if (!busy) fresh(item) }} title={new Date(item.updated).toLocaleString()}>
        <MessageSquare/><span className="truncate">{item.turns[0]?.prompt || ui("Nueva conversación")}</span>
      </button>)}
    </div>
    <h3>{ui("En esta sesión")}</h3>
    <div className="min-h-0 flex-1 overflow-y-auto">
      {!turns.length && <div className="current nav"><MessageSquare/>{ui("Nueva sesión")}</div>}
      {turns.map(turn => <button key={turn.id} className="nav" onClick={() => {
        reveal()
        requestAnimationFrame(() => document.getElementById('task-' + turn.id)?.scrollIntoView({ block: 'start' }))
      }}><MessageSquare/><span className="truncate">{turn.prompt}</span></button>)}
    </div>
    <div className="border-t border-edge pt-2">
      <button className="nav" disabled={busy} onClick={costs}><Layers/>{ui("Ahorro")}
        <span className="ml-auto">{cfg?.savings ? money(cfg.savings[0]) : '—'}</span>
      </button>
      <button className="nav" disabled={busy} onClick={() => run('/plans')}><Layers/>{cfg?.pro?'OnyxHarness Pro':'Pro · Coming soon'}</button>
      <button className="nav" disabled={busy} onClick={() => run('/settings')}><Settings2/>{ui("Configuración")}</button>
    </div>
  </aside>
}

export function Welcome({ run, summary, busy, loading }: {
  run: Run; summary?: Summary; busy: boolean; loading: boolean
}) {
  return <div className="welcome">
    <div className="intro">
      <Mark size={43}/>
      <h2>{ui("¿En qué trabajamos?")}</h2>
      <p className="row justify-center gap-2">
        <FileCode2 size={16}/>
        {summary ? <>{summary.files} {summary.files === 1 ? 'archivo indexado' : 'archivos indexados'}
          {!!summary.languages.length && <><span>·</span>{summary.languages.join(' / ')}</>}</> :
          loading ? ui("Indexando proyecto…") : ui("Selecciona la carpeta de tu proyecto")}
      </p>
    </div>
    <section className="grid gap-3 sm:grid-cols-2" aria-label={ui("Acciones rápidas")}>
      {actions.map(([Icon, title, caption, message]) =>
        <button className="quick" key={title} disabled={busy} onClick={() => run(ui(message))}>
          <span className="tile"><Icon size={21}/></span>
          <span className="min-w-0"><strong>{ui(title)}</strong><small>{ui(caption)}</small></span>
          <ArrowUpRight size={16} className="arrow"/>
        </button>)}
    </section>
    <div className="shortcuts">
      {commands.filter(([cmd]) => ['/settings', '/mcp', '/skills', '/map'].includes(cmd)).map(([cmd, , Icon]) => <button key={cmd} disabled={busy} onClick={() => run(cmd)}>
        <Icon size={14}/>{cmd}
      </button>)}
    </div>
  </div>
}

export function Composer({ pickPool, profile, setProfile, report, run, cfg, busy, setApproval, folder, draft, change, narrow, expand }: {
  pickPool:(name:string)=>Promise<void>
  profile: string; setProfile: (value: string) => void; report: (error: string) => void
  setApproval: (ask: boolean) => Promise<void>
  run: Run; cfg?: Config; busy: boolean; folder: () => void; draft: string
  change: (v: string) => void; narrow: boolean; expand: () => void
}) {
  const box = useRef<HTMLTextAreaElement>(null)
  const [menu, setMenu] = useState(false)
  const [position, setPosition] = useState(0)
  const [caret, setCaret] = useState(0)
  const [dismissed, dismiss] = useState(false)
  const [files, setFiles] = useState<string[]>()
  useEffect(() => { setFiles(undefined); dismiss(false) }, [cfg?.workspace])
  const mention = draft.slice(0, caret).match(/(?:^|\s)@([^@\n"]*)$/)
  const query = mention?.[1].replaceAll('\\', '/').toLowerCase()
  const searching = !busy && !menu && !dismissed && query !== undefined && cfg?.stage === 'workspace'
  useEffect(() => {
    if (!searching) { setFiles(undefined); return }
    let stale = false
    rpc<string[]>('workspace_files').then(paths => {
      if (!stale) setFiles(paths.map(path => path.replaceAll('\\','/')))
    }).catch(error => {
      if (!stale) { setFiles([]); report(String(error)) }
    })
    return () => { stale = true }
  }, [searching, cfg?.workspace])
  const matches: string[] | undefined = searching && files ? [] : undefined
  if (matches && files && query !== undefined) {
    for (const path of files) {
      if (path.toLowerCase().includes(query)) matches.push(path)
      if (matches.length === 60) break
    }
  }
  const options = commands.filter(([name]) => name.startsWith(draft.toLowerCase()))
  const list = menu ? commands : options
  const count = searching ? matches?.length ?? 0 : list.length
  const selected = position % Math.max(1, count)
  const visible = !busy && !dismissed && (menu || searching || (draft.startsWith('/') && options.length > 0 && !options.some(([name]) => name === draft)))
  useEffect(() => {
    if (visible) document.querySelector('.commands .current')?.scrollIntoView({ block: 'nearest' })
  }, [visible, selected, matches?.length])
  const send = () => {
    setMenu(false)
    if (!busy && draft.trim()) run(draft.trim())
  }
  useEffect(() => {
    const area = box.current!
    area.style.height = 'auto'
    area.style.height = Math.min(166,area.scrollHeight) + 'px'
  }, [draft])
  useEffect(() => { if (!busy) box.current?.focus() }, [busy])
  const pick = (index: number) => {
    setMenu(false)
    dismiss(true)
    const area = box.current!
    area.focus()
    if (searching && matches && mention) {
      const file = matches[index]
      const path = /\s/.test(file) ? '@"' + file + '" ' : '@' + file + ' '
      const start = caret - mention[1].length - 1
      change(draft.slice(0, start) + path + draft.slice(caret))
      requestAnimationFrame(() => area.setSelectionRange(start + path.length, start + path.length))
      return
    }
    const name = list[index][0]
    if (name === '/swarm') change('/swarm ')
    else if (['/browser','/clear','/undo','/map'].includes(name)) {
      if (draft.startsWith('/')) change('')
      run(name)
    } else change(name)
  }
  return <footer>
    <div className="composer" onBlur={e => { if (!e.currentTarget.contains(e.relatedTarget)) { setMenu(false); dismiss(true) } }}>
      {visible && <div id="composer-options" className="commands" aria-label={ui("Comandos disponibles")}>
        {searching ? matches?.length ? matches.map((path, i) =>
          <button key={path} className={'nav ' + (selected === i ? 'current' : '')} title={path}
            onMouseDown={e => e.preventDefault()} onClick={() => pick(i)}>
            <FileCode2/><span className="truncate">{path}</span>
          </button>) : <p className="p-2 text-xs text-muted">{ui(files ? 'Sin resultados' : 'Buscando archivos…')}</p>
        : list.map(([name, label, Icon], i) => <button key={name}
          className={'nav ' + (selected === i ? 'current' : '')}
          onMouseDown={e => e.preventDefault()} onClick={() => pick(i)}><Icon/><b>{name}</b>{ui(label)}{name === '/swarm' && !cfg?.pro && <small className="pro-tag">PRO</small>}</button>)}
      </div>}
      <textarea ref={box} aria-autocomplete="list" aria-controls={visible ? 'composer-options' : undefined} aria-label={ui("Mensaje")} rows={1} placeholder={ui("Pídele a OnyxHarness que explore, corrija o construya algo…")}
        disabled={busy} value={draft} onSelect={e => setCaret(e.currentTarget.selectionStart)}
        onChange={e => {
          change(e.target.value)
          setCaret(e.target.selectionStart)
          setPosition(0)
          setMenu(false)
          dismiss(false)
        }}
        onKeyDown={e => {
          if (e.nativeEvent.isComposing) return
          if (visible && count && ['ArrowDown','ArrowUp','Tab'].includes(e.key)) {
            e.preventDefault()
            if (e.key === 'Tab') pick(selected)
            else setPosition((position + (e.key === 'ArrowDown' ? 1 : count - 1)) % count)
          } else if (e.key === 'Escape') {
            setMenu(false)
            dismiss(true)
          } else if (e.key === 'Enter' && !e.shiftKey) {
            e.preventDefault()
            if (visible && count) pick(selected)
            else if (!visible || !searching || files) send()
          }
        }}/>
      <div className="row gap-1">
        <button className="icon" title={ui("Abrir carpeta de proyecto")} disabled={busy} onClick={folder}><FolderOpen/></button>
        <button className="icon" title={ui("Comandos")} onClick={() => {
          dismiss(menu); setMenu(!menu); setPosition(0); box.current?.focus()
        }} disabled={busy}><Slash/></button>
        <div className="divider"/>
        {cfg?.catalog?.pools.some(p=>p.members.some(m=>m.enabled)) &&
          <select className="quick-pool" title="Seleccionar pool para ambos roles" aria-label="Pool rápido" disabled={busy}
            value={cfg.roles[0]===cfg.roles[2] && cfg.catalog.pools.some(p=>p.name===cfg.roles[0])?cfg.roles[0]:''}
            onChange={event=>void pickPool(event.target.value)}>
            <option value="" disabled>⚡ Pools</option>
            {cfg.catalog.pools.map(p=><option key={p.name} value={p.name} disabled={!p.members.some(m=>m.enabled)}>⚡ {p.name}</option>)}
          </select>}
        <button className="model row gap-2 min-w-0" disabled={busy} onClick={() => run('/settings')} title={ui("Configurar modelos")}>
          <Sparkles size={15}/><span className="truncate">{(cfg?.roles[3]==="auto"?cfg.roles[2]:cfg?.roles[3]) || ui("Elegir modelo")}</span><ChevronDown size={14}/>
        </button>
        <div className="flex-1"/>
        <label className="approval-selector" title={cfg?.ask_approval
          ? ui("Pide permiso antes de cada cambio, ejecución y conexión del agente.")
          : ui("Autoriza las acciones normales y consulta las que pueden afectar a tus datos.")}>
          <Zap size={14} aria-hidden="true"/>
          <select aria-label={ui("Modo de aprobación")} disabled={busy || !cfg} value={cfg?.ask_approval ? 'ask' : 'auto'}
            onChange={event => void setApproval(event.currentTarget.value === 'ask')}>
            <option value="auto">{ui("Aprobar automáticamente")}</option>
            <option value="ask">{ui("Solicitar aprobación")}</option>
          </select>
          <ChevronDown size={13} aria-hidden="true"/>
        </label>
        <label className="approval-selector routing-pill" title={cfg?.roles.join(' · ')}>
          <select aria-label="Model profile" disabled={busy || !cfg} value={profile} onChange={e => setProfile(e.target.value)}>
            <option value="auto">Auto Router (Explorer + Architect)</option>
            <option value="explorer">Explorer Only (Max Savings)</option>
            <option value="architect">Architect Only</option>
          </select>
          <ChevronDown size={13}/>
        </label>
        <button className="send" disabled={busy || !draft.trim()} onClick={send} title={ui("Enviar (Enter)")} aria-label={ui("Enviar mensaje")}><ArrowUp size={21}/></button>
      </div>
    </div>
    <div className="hints" title="Ctrl+J · Terminal   Ctrl+Shift+F · Search   Ctrl+B · Browser   Ctrl+Shift+B · Sidebar">
      {narrow && <button className="row gap-1 mr-auto truncate" disabled={busy} onClick={expand}>
        <Plus size={14}/>{projectName(cfg?.workspace || '')}
      </button>}
      <span><kbd>Enter</kbd> {ui("Enviar")}</span><span><kbd>Shift + Enter</kbd> {ui("Nueva línea")}</span>
      <span><kbd>Ctrl + J</kbd> Terminal</span>
      <span><kbd>Ctrl + Shift + F</kbd> {ui("Buscar texto en el proyecto")}</span>
      <span><kbd>Ctrl + Shift + B</kbd> {ui("Barra lateral")}</span>
      <span><kbd>Ctrl + B</kbd> {ui("Navegador integrado")}</span>
    </div>
  </footer>
}
