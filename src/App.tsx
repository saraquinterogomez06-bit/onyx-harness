import { SkillDirectory, SkillSuggestion } from './Skills'
import { ChatActions } from './ChatActions'
import { Directory, McpPrompt, Plans, Suggestion } from './Directory'
import { ProjectTools } from './ProjectTools'
import { ui, useLanguage } from './i18n'
import { blank, historyFor, persist, recoveryDraft, type Chat } from './history'
import { Browser, Inspector, PageTabs, Separator, WorkTabs } from './Browser'
import { PromptCard } from './AgentPrompt'
import { tabMime } from './browserSessions'
import { useBrowser } from './useBrowser'
import { useEffect, useRef, useState } from 'react'
import { AlertCircle, X } from 'lucide-react'
import {
  advance, desktop, rpc, subscribe, type Choice, type Config, type FileDiff,
  type AgentPrompt, type HarnessEvent, type Question, type Summary, type Turn,
} from './bridge'
import { ChangedFiles, ExportChat, needsProvider, QuickStart } from './ChatTools'
import { PoolPill } from './Pools'
import { Composer, Sidebar, Welcome } from './Workspace'
import { Modal, QuickSetup, Preferences, ProjectPicker, SecurityDialog } from './Panels'
import { ResponseCard } from './Conversation'

type Panel = 'plans' | 'settings' | 'folder' | 'skill_setup' | 'mcp_setup'
type Active = { directory?: boolean; previous?: Chat; id?: number; events: HarnessEvent[]; checkpoint?: string; restoring?: string; restored?: string[] }

export default function App() {
  useLanguage()
  const [chat, setChat] = useState<Chat>()
  const web = useBrowser(chat?.id ?? '')
  const [notice, setNotice] = useState('')
  useEffect(() => {
    if (!notice) return
    const timer = window.setTimeout(() => setNotice(''), 2700)
    return () => clearTimeout(timer)
  }, [notice])
  const split = !web.workspace
  const [foldedBy, foldSidebar] = useState<'app' | 'web'>()
  const [movingTab, setMovingTab] = useState(false)
  const sidebar = movingTab || !foldedBy || (web.workspace && foldedBy === 'web')
  function toggleSidebar() {
    foldSidebar(sidebar ? (web.workspace ? 'app' : 'web') : undefined)
  }
  useEffect(() => {
    if (web.workspace && foldedBy === 'web') foldSidebar(undefined)
  }, [web.workspace, foldedBy])
  useEffect(() => {
    const hotkey = (e: KeyboardEvent) => {
      if ((e.ctrlKey || e.metaKey) && !e.altKey && e.key.toLowerCase() === 'b') {
        e.preventDefault()
        if (e.repeat || pauseBrowser) return
        if (e.shiftKey) toggleSidebar()
        else web.toggleBrowser()
      }
    }
    window.addEventListener('keydown', hotkey)
    return () => window.removeEventListener('keydown', hotkey)
  })
  const [toolbar, setToolbar] = useState<HTMLDivElement | null>(null)
  const accumulated = useRef('')
  const savedScroll = useRef(0)
  const [cfg, setConfig] = useState<Config>()
  const [summary, setSummary] = useState<Summary>()
  const [loading, setLoading] = useState(false)
  const [turns, setTurns] = useState<Turn[]>([])
  // A failed attempt can be discarded without rewriting saved turns or replaying output.
  const [poolDraft, setPoolDraft] = useState<{id:number; text:string}>()
  const [chats, setChats] = useState<Chat[]>([])
  const [storageError, setStorageError] = useState('')
  const saved = useRef<Turn[]>([])
  const saveDeadline = useRef<number>()
  const chatProject = useRef<string>()
  const [busy, setBusy] = useState(false)
  const [verifying, setVerifying] = useState(false)
  const [pending, setPending] = useState(false)
  const [profile, setProfile] = useState('auto')
  const [manual, setManual] = useState(false)
  const [panel, setPanel] = useState<Panel>()
  const [dialog, setDialog] = useState<Question>()
  const [connecting,setConnecting]=useState(false)
  const [prompt, setPrompt] = useState<AgentPrompt>()
  const pauseBrowser = !!panel || !!dialog || !!prompt
  const [error, setError] = useState('')
  const [output, setOutput] = useState('')
  const [draft, setDraft] = useState('')
  const active = useRef<Active>()
  const viewport = useRef<HTMLDivElement>(null)
  const following = useRef(true)
  const scan = useRef(0)

  useEffect(() => {
    if ((!split || !web.collapsed) && web.tab === 'chat' && viewport.current) {
      viewport.current.scrollTop = following.current ? viewport.current.scrollHeight : savedScroll.current
    }
  }, [web.tab, web.collapsed, split])

  async function openChat(next: Chat) {
    const history = next.turns.filter(item => item.done && !item.undone && !item.prompt.startsWith('/'))
      .slice(-24).map(item => [item.prompt.slice(0,16000),item.text.slice(-24000)])
    if (desktop) await rpc('new_session', { workspace:next.workspace, history })
    saveDeadline.current = undefined
    saved.current = next.turns
    following.current = true
    savedScroll.current = 0
    setChat(next)
    setTurns(next.turns)
    setDraft('')
    web.select('chat')
  }

  async function loadChats(config: Config) {
    if (config.stage !== 'workspace' || config.workspace === chatProject.current) return
    setPending(true)
    try {
      const records = await historyFor(config.workspace)
      await openChat(records[0] ?? blank(config.workspace))
      setChats(records)
      chatProject.current = config.workspace
    } catch (e) {
      setStorageError(ui("No se pudo recuperar el historial.") + String(e))
      chatProject.current = undefined
      setChat(blank(config.workspace))
      setTurns([])
      setChats([])
    } finally { setPending(false) }
  }

  useEffect(() => {
    if (!chat || !turns.length || saved.current === turns || cfg?.workspace !== chat.workspace) return
    const store = () => {
      if (saved.current === turns) return
      saveDeadline.current = undefined
      saved.current = turns
      const record = { ...chat, turns, updated:Date.now() }
      setChats(items => [record, ...items.filter(other => other.id !== record.id)])
      void persist(record).then(() => setStorageError('')).catch(e => {
        setStorageError(ui("Error al guardar la conversación.") + String(e))
      })
    }
    if (!busy || turns.length > saved.current.length) { store(); return }
    // A continuous stream must not postpone the write indefinitely.
    saveDeadline.current ??= performance.now() + 600
    const timer = window.setTimeout(store, Math.max(0, saveDeadline.current - performance.now()))
    window.addEventListener('pagehide', store)
    return () => { clearTimeout(timer); window.removeEventListener('pagehide', store) }
  }, [chat, turns, busy, cfg?.workspace])

  async function demoProfile(config: Config) {
    if (config.stage !== 'workspace' || sessionStorage.getItem('onyx-demo') === 'shown') return
    if (!await rpc<boolean>('trial_mode')) return
    sessionStorage.setItem('onyx-demo','shown')
    web.remember(await rpc<string>('demo_server'), false)
    if (!config.pro && !config.warning && !sessionStorage.getItem('onyx-license-offered')) {
      sessionStorage.setItem('onyx-license-offered', 'yes')
      setPanel('settings')
      try {
        const license = await rpc<Config>('personal_trial')
        setConfig(license)
      } catch (e) { setError(String(e)) }
    }
  }

  const [bootstrap, setBootstrap] = useState<'ready' | 'failed'>()
  const startupSent = useRef(false)
  function index() {
    const current = ++scan.current
    setLoading(true)
    return rpc<Summary>('project_summary').then(data => {
      if (current === scan.current) setSummary(data)
    }).catch(e => {
      if (current === scan.current) setError(ui("No se pudo indexar el proyecto.") + e)
    }).finally(() => { if (current === scan.current) setLoading(false) })
  }

  function update(id: number, fn: (item: Turn) => Turn) {
    setTurns(prev => prev.map(turn => turn.id === id ? fn(turn) : turn))
  }

  function receive(event: HarnessEvent) {
    const task = active.current
    if (!task) return
    if (task.id === undefined) {
      task.events.push(event)
      return
    }
    const id = task.id
    if (event.task_id !== id) return
    if (event.type === 'pool_draft') {
      const delta = event.delta
      setPoolDraft(old => delta === null ? undefined : {
        id, text: (old?.id === id ? old.text : '') + delta
      })
      return
    }
    if (event.type === 'text' || event.type === 'finished') setPoolDraft(undefined)
    if (event.type === 'local_output') { setOutput(prev => (prev + event.text).slice(-60000)); web.probe(event.text); return }
    if (event.type === 'local_server') {
      web.remember(event.url, true, true)
      return
    }
    if (event.type === 'text') accumulated.current = (accumulated.current + event.text).slice(-20000)
    if (event.type === 'text' && event.text.startsWith('\n\n**Auto-Verify**')) setVerifying(true)
    if (event.type === 'checkpoint') task.checkpoint = event.id
    update(id, turn => advance(turn, event))
    if (event.type === 'dialog') {
      setConnecting(false)
      setDialog(event)
      if(['MCP:suggest','Skills:suggest'].includes(event.title) && following.current){
        if(split)web.openWorkspace()
        requestAnimationFrame(()=>document.querySelector('.suggestion')?.scrollIntoView({block:'nearest'}))
      }
    }
    if (event.type === 'ask_user_prompt' && !event.floating) setPrompt(event)
    if(event.type==='prompt_closed')setDialog(d=>d?.dialog_id===event.dialog_id?undefined:d)
    if(task.directory && event.type==='text')return
    if (event.type === 'prompt_closed') setPrompt(p => p?.dialog_id === event.dialog_id ? undefined : p)
    if (event.type === 'usage') {
      setConfig(prev => prev && { ...prev, savings: event.savings })
    }
    if (event.type === 'finished') {
      setConnecting(false)
      if(task.directory && !event.success)setError(accumulated.current || ui('Revisa la conexión MCP'))
      setVerifying(false)
      setDialog(undefined)
      setPrompt(undefined)
      void complete(id, event.success, event.workspace)
    }
  }

  async function complete(id: number, success: boolean, workspace?: string | null) {
    const task = active.current
    if (!task || task.id !== id) return
    if (!success && task.checkpoint) {
      update(id, turn => ({ ...turn, checkpoint: undefined }))
    }
    if (success && !task.restoring && /(?:localhost|127\.0\.0\.1|\[::1\]):/i.test(accumulated.current)) {
      web.probe(accumulated.current)
    }
    if (success && task.checkpoint) {
      const checkpoint = task.checkpoint
      try {
        const changes = await rpc<FileDiff[]>('get_changes', { checkpoint })
        update(id, turn => ({ ...turn, changes }))
      } catch (e) { setError(ui("No se pudo abrir el diff.") + String(e)) }
      index()
    }
    if (success && task.restoring) {
      const restored = task.restored || []
      setTurns(prev => {
        const original = prev.findLastIndex(turn => turn.checkpoint && !turn.undone)
        return prev.map((turn, i) => (task.restoring === '*' ? i === original : turn.checkpoint === task.restoring || !!turn.checkpoint && restored.includes(turn.checkpoint))
          ? { ...turn, undone: true } : turn)
      })
      index()
    }
    // The engine has released its lock. Keep the initiating turn in the destination
    // and leave all earlier turns in their original project.
    if (workspace && workspace !== chatProject.current && chatProject.current !== undefined) {
      const current = workspace
      chatProject.current = current
      setConfig(prev => prev && { ...prev, workspace:current })
      setOutput('')
      setSummary(undefined)
      web.reset()
      const next = blank(current)
      if (!task.previous) setChat(prev => prev ? { ...next, id:prev.id } : next)
      else setChat(next)
      setTurns(items => items.filter(item => item.id === id))
      setChats([])
      following.current = true
      savedScroll.current = 0
      index()
      try {
        if (task.previous) await persist(task.previous)
        const records = await historyFor(current)
        if (chatProject.current === current) {
          setChats(items => [...items, ...records.filter(item => !items.some(existing => existing.id === item.id))])
        }
      } catch (e) { setStorageError(ui("No se pudo actualizar el historial del proyecto.") + String(e)) }
    }
    active.current = undefined
    setBusy(false)
  }

  useEffect(() => {
    let off: (() => void) | undefined
    let mounted = true
    if (desktop) {
      void subscribe(receive).then(async unlisten => {
        if (!mounted) return unlisten()
        off = unlisten
        await web.sessions.load().catch(e => {
          setStorageError(ui("No se pudieron leer las pestañas.") + ' ' + String(e))
        })
        const config = await rpc<Config>('get_config')
        await loadChats(config)
        setConfig(config)
        if (config.warning) { setError(config.warning); setPanel('settings') }
        const quickStart = config.stage === 'connect' && needsProvider(config)
        if (config.stage !== 'workspace' && !quickStart) setPanel('settings')
        await demoProfile(config)
        if (config.stage === 'workspace') await index()
        if (mounted) setBootstrap('ready')
      }).catch(e => {
        if (mounted) { setError(String(e)); setBootstrap('failed') }
      })
    }
    return () => {
      mounted = false
      off?.()
    }
  }, [])
  useEffect(() => {
    if (!desktop || !bootstrap || loading || pending || startupSent.current) return
    let frame = requestAnimationFrame(() => {
      frame = requestAnimationFrame(() => {
        startupSent.current = true
        void rpc('startup_ready', { stage: cfg?.stage ?? 'failed',
          ok: bootstrap === 'ready' && !error && !storageError }).catch(() => {})
      })
    })
    return () => cancelAnimationFrame(frame)
  }, [bootstrap, cfg?.stage, loading, pending, error, storageError])


  useEffect(() => {
    if (web.tab !== 'chat') return
    const el = viewport.current
    if (el && following.current) el.scrollTop = el.scrollHeight
  }, [turns, poolDraft])

  const blocked = busy || pending || (desktop && !cfg)

  useEffect(() => {
    if (!desktop || !cfg?.pro || busy || pending || !cfg.pro_expires_at) return
    const end = Date.parse(cfg.pro_expires_at)
    if (!Number.isFinite(end)) return
    let disposed = false
    let timer: number
    function verifyPlan() {
      window.clearTimeout(timer)
      if (end > Date.now()) {
        timer = window.setTimeout(verifyPlan, Math.min(end - Date.now(), 86_400_000))
        return
      }
      void rpc<Config>('get_config').then(current => {
        if (disposed || current.pro) return
        setConfig(current)
        if (current.warning) { setError(current.warning); setPanel('settings') }
      }).catch(e => { if (!disposed) setError(String(e)) })
    }
    verifyPlan()
    window.addEventListener('focus', verifyPlan)
    return () => {
      disposed = true
      window.clearTimeout(timer)
      window.removeEventListener('focus', verifyPlan)
    }
  }, [cfg?.pro, cfg?.pro_expires_at, busy, pending])
  const dismiss = () => { setManual(false); setError(''); setPanel(undefined) }
  const choose = () => {
    setError('')
    if (!desktop) {
      setError(ui("El selector de proyectos está disponible en OnyxHarness."))
      return
    }
    setPanel('folder')
  }

  async function save(command: string, args?: Record<string, unknown>) {
    setPending(true)
    setError('')
    try {
      const config = await rpc<Config>(command, args)
      setConfig(config)
      if (config.warning) setError(config.warning)
      if (['set_approval_mode','save_provider_pools','save_free_provider_key','delete_free_provider_key'].includes(command)) return
      if (config.stage === 'connect' && command === 'accept_eula' && needsProvider(config) && !config.warning) {
        dismiss()
        return
      }
      if (command === 'set_workspace' && config.workspace !== cfg?.workspace) {
        following.current = true
        setTurns([])
        setDraft('')
        setOutput('')
      setSummary(undefined)
        web.reset()
      }
      if (config.stage === 'workspace') {
        await loadChats(config)
        const providerChange = ['start_oauth_login', 'disconnect_oauth', 'remove_api_key', 'set_api_key', 'select_provider', 'add_provider']
        if (!panel || !providerChange.includes(command)) dismiss()
        if (command === 'set_workspace' || !summary) index()
        if (command !== 'set_workspace' && command !== 'add_provider' && command !== 'select_provider') await demoProfile(config)
      } else setPanel('settings')
    } catch (e) { setError(String(e)) }
    finally { setPending(false) }
  }

  // A browser-only conversation also needs a durable ID in the sidebar.
  useEffect(() => {
    if (!chat || cfg?.workspace !== chat.workspace || turns.length || web.pages.length < 2 || chats.some(item => item.id === chat.id)) return
    setChats(items => [chat, ...items])
    void persist(chat).catch(e => setStorageError(String(e)))
  }, [chat, turns.length, web.pages.length, chats, cfg?.workspace])

  function moveTab(id: number, destination: Chat) {
    if (!chat || destination.workspace !== chat.workspace) return
    const moved = web.sessions.move(chat.id, destination.id, id)
    if (!moved) return
    const name = destination.turns[0]?.prompt || ui("Nueva conversación")
    void moved.then(() => setNotice(ui("Pestaña movida a") + ' ' + name), () => setNotice(''))
  }

  async function fresh(existing?: Chat) {
    if (blocked || !cfg) return
    if (existing && existing.id === chat?.id) { web.openWorkspace(); return }
    setPending(true)
    try {
      await openChat(existing ?? blank(cfg.workspace))
      setError('')
      index()
    } catch (e) { setError(String(e)) }
    finally { setPending(false) }
  }

  async function switchProfile(next: string) {
    setPending(true)
    try {
      await rpc('set_routing_profile', { profile: next })
      setProfile(next)
    } catch (e) { setError(String(e)) }
    finally { setPending(false) }
  }

  function recover(turn: Turn) {
    setDraft(old => old || recoveryDraft(turn, document.documentElement.lang === 'es'))
    requestAnimationFrame(() => document.querySelector<HTMLTextAreaElement>('.composer textarea')?.focus())
  }

  function shareUrl(url: string) {
    web.select('chat')
    web.collapse(false)
    setDraft(text => text ? text + '\n' + url : url)
    requestAnimationFrame(() => document.querySelector<HTMLTextAreaElement>('.composer textarea')?.focus())
  }

  async function run(value: string, jpeg?: string, restored?: string[]) {
    if (active.current || pending) return
    setError('')
    if (!desktop) {
      setError(ui("Abre OnyxHarness para trabajar con el motor local y las carpetas del equipo."))
      return
    }
    if (!cfg) {
      setError(ui("El perfil aún no está disponible. Vuelve a abrir la aplicación."))
      return
    }
    if (!jpeg && value === '/plans') { setPanel('plans'); return }
    if (!jpeg && value === '/clear') {
      if (cfg.stage === 'workspace') await fresh()
      else setDraft('')
      return
    }
    if (!jpeg && value === '/browser') {
      if (draft.trim().startsWith('/')) setDraft('')
      if (!split) web.toggleBrowser()
      else web.collapse(true)
      return
    }
    if (value === '/preview' && !jpeg) {
      web.add()
      if (draft.trim() === value) setDraft('')
      return
    }
    if (!jpeg && (value === '/settings' || cfg.stage !== 'workspace' || (onboarding && turns.length === 0 && !['/mcp','mcp_setup','/skills','skill_setup'].includes(value)))) {
      if (!value.startsWith('/') && !value.endsWith('_setup') && cfg.stage !== 'workspace') setDraft(value)
      if (value === '/settings' && draft.trim() === value) setDraft('')
      setPanel('settings')
      return
    }
    if (!jpeg && value === 'mcp_setup') value = '/mcp'
    if (!jpeg && value === '/skills') {
      sessionStorage.setItem('skills.tab','0')
      sessionStorage.removeItem('skills.search')
      sessionStorage.removeItem('skills.group')
    }
    if (!jpeg && value === 'skill_setup') { sessionStorage.setItem('skills.tab','2'); value='/skills' }
    if (!jpeg && value === '/swarm') { if(!cfg.pro)setPanel('plans');else setDraft('/swarm '); return }
    if (split && web.collapsed && !jpeg && value !== '/map' && !value.startsWith('/undo')) web.openWorkspace()
    if (!jpeg && value === '/map' && split) {
      web.collapse(false)
      web.select('map')
      if (draft.trim() === value) setDraft('')
      return
    }
    if (web.tab !== 'chat' && (jpeg || !value.startsWith('/undo'))) web.select('chat')
    accumulated.current = ''
    const task: Active = { directory: ['/mcp','/skills'].includes(value), events: [], previous: chat && turns.length ? { ...chat, turns } : undefined }
    const restore = !jpeg && (value === '/undo' || value.startsWith('/undo '))
    const checkpoint = restore ? value.slice(6).trim() : ''
    if (restore) { task.restoring = checkpoint || '*'; task.restored=restored }
    active.current = task
    if(!task.directory)following.current = true
    setBusy(true)
    const prompt = jpeg ? 'view' : value.split(' ')[0]
    const source = value.slice(prompt.length).trim()
    const label = value.includes(ui("Contenido web de referencia no fiable.")) ? ui("Modo IA ·") + value.split(ui("Contenido web de referencia no fiable."))[0] : jpeg ? value : restore ? '/undo' : ['/mcp','/skills'].includes(prompt) ? prompt : value
    try {
      let id: number
      if (jpeg) {
        id = await rpc<number>('send_view', { image: jpeg, message: value })
      } else switch (prompt) {
        case '/mcp': case '/skills':
          id = await rpc<number>(prompt.slice(1), { source: source || null })
          break
        case '/undo':
          id = await rpc<number>('undo', { checkpoint: checkpoint || null })
          break
        default:
          id = await rpc<number>('send_message', { message: value })
      }
      task.id = id
      if (!jpeg && (draft.trim() === value || value.startsWith('/undo ') && draft.trim() === '/undo')) setDraft('')
      if(!task.directory)setTurns(prev => [...prev, { id, prompt: jpeg ? ui("Vista del navegador ·") + value : label, steps: [], text: '', baseline: cfg.savings?.[0] }])
      for (const event of task.events) {
        receive(event)
      }
      task.events = []
    } catch (e) {
      active.current = undefined
      setBusy(false)
      setError(String(e))
    }
  }

  async function answer(choice: Choice) {
    const dialogId = dialog?.dialog_id
    if(dialog && (dialog.title.startsWith('MCP:') || dialog.mode==='credential' || active.current?.directory)){
      setConnecting(dialog.title.startsWith('MCP:') && choice.action!=='cancel')
    }
    try { await rpc('respond_dialog', { dialogId, choice }) }
    catch (e) {
      setConnecting(false)
      if (!String(e).includes('caducado')) throw e
      setError(String(e))
    }
    setDialog(current => current?.dialog_id === dialogId ? undefined : current)
  }

  const latest = turns.findLast(turn => turn.checkpoint && !turn.undone && turn.changes?.length !== 0)
  const onboarding = cfg && ['connect', 'workspace'].includes(cfg.stage) && needsProvider(cfg)

  return <div className="shell" onDragStart={e => {
    if (e.dataTransfer.types.includes(tabMime)) setMovingTab(true)
  }} onDragEnd={() => setMovingTab(false)} onDrop={() => setMovingTab(false)}>
    {(web.sessionError || notice) && <div role={web.sessionError ? 'alert' : 'status'} className="tab-notice">
      {web.sessionError || notice}
    </div>}
    <Sidebar moveTab={moveTab} visible={sidebar} cfg={cfg} turns={turns} chats={chats} current={chat?.id} run={run} fresh={fresh} busy={blocked} choose={choose} reveal={web.openWorkspace} costs={() => run('/cost')}/>
    <div className="app-content">
      <PageTabs exportButton={<ExportChat turns={turns} report={setNotice}/>} web={web} toolbar={setToolbar} sidebar={sidebar} toggleSidebar={toggleSidebar}/>
      <div className="flex flex-1 min-h-0 relative">
        <main hidden={split && web.collapsed} className={split ? 'work-split' : ''}>
          {split && !web.collapsed && <WorkTabs web={web} turns={turns}/>}
          {split && !web.collapsed && web.tab !== 'chat' && <Inspector output={output} filter={web.fileFilter} setFilter={web.setFileFilter} tab={web.tab} turns={turns} busy={blocked}
            workspace={cfg?.workspace} undo={id => run('/undo ' + id)}/>}
          <div className="chat-pane" hidden={split && (web.collapsed || web.tab !== 'chat')}>
          {cfg?.catalog && <PoolPill cfg={cfg}/>}
          <div className="viewport" ref={viewport} onScroll={e => {
            const el = e.currentTarget
            if (!el.clientHeight) return
            savedScroll.current = el.scrollTop
            following.current = el.scrollHeight - el.scrollTop - el.clientHeight < 70
          }}>
            {!turns.length && onboarding ? <QuickStart save={save} busy={blocked}
              configure={() => { setManual(true); setPanel('settings') }}/> :
            turns.length === 0 ? <Welcome summary={summary} loading={loading} busy={blocked} run={run}/> :
              <div className="thread">
                {turns.map(turn => <div key={turn.id} id={'task-' + turn.id}>
                  <ResponseCard turn={poolDraft?.id===turn.id ? {...turn,text:turn.text+poolDraft.text} : turn} canUndo={!blocked && latest?.id === turn.id}
                    recover={turn.done === false && !blocked && !draft && !turn.prompt.trimStart().startsWith('/') &&
                      !turn.restoring ? () => recover(turn) : undefined}
                    undo={() => run('/undo ' + turn.checkpoint)}/>
                  {dialog?.title==='Skills:suggest' && turn.id===active.current?.id && <SkillSuggestion data={dialog} key={dialog.dialog_id} answer={answer}/>}
                  {dialog?.title==='MCP:suggest' && turn.id===active.current?.id && <Suggestion data={dialog} key={dialog.dialog_id} answer={answer}/>}
                </div>)}
              </div>}
          </div>
          {storageError && <div role="alert" className="problem mx-auto">{storageError}</div>}
          {error && !panel && <div role="alert" className="problem row gap-2 mx-auto">
            <AlertCircle size={16}/><span className="flex-1">{ui(error)}</span>
            <button onClick={() => setError('')} aria-label={ui("Cerrar aviso")}><X size={15}/></button>
          </div>}
          {latest && <ChangedFiles turn={latest} busy={blocked} undo={() => run('/undo ' + latest.checkpoint)}/>}
          {desktop && cfg?.stage === 'workspace' && <ProjectTools verifying={verifying} workspace={cfg.workspace} busy={blocked}
            paused={pauseBrowser} report={setError}
            reveal={()=>{ if(split && web.collapsed) web.collapse(false); web.select('chat') }}
            send={text=>void run(text)}
            attach={block=>setDraft(old=>old+(old ? '\n\n' : '')+block+'\n')}/>}
          {cfg?.stage==='workspace' && <ChatActions busy={blocked}
            restore={ids=>void run('/undo ' + ids[0] + ':' + ids[ids.length-1],undefined,ids)} report={setError}/>}
          <Composer pickPool={name=>save('select_provider',{name})} profile={profile} setProfile={switchProfile} report={setError} run={run} cfg={cfg} busy={blocked} setApproval={ask => save('set_approval_mode', { ask })} draft={draft} change={setDraft}
            folder={choose} narrow={!sidebar && !split} expand={() => foldSidebar(undefined)}/>
          </div>
          {split && !web.collapsed && web.tab !== 'chat' && error && <button className="problem mx-auto" onClick={() => setError('')}>{ui(error)} ×</button>}
        </main>
        {split && <>
          <Separator web={web}/>
          <Browser shareUrl={shareUrl} key={chat?.id} folder={choose} workspace={cfg?.workspace} web={web} sidebar={sidebar} toolbar={toolbar} paused={pauseBrowser || (desktop && !cfg && !error)} disabled={blocked || cfg?.stage !== 'workspace'}
            analyze={run}/>
        </>}
      </div>
    </div>
    {panel === 'skill_setup' &&
      <QuickSetup skill close={dismiss} run={run}/>}
    {panel === 'plans' && <Modal title="OnyxHarness · 0.2.5" close={dismiss}><Plans pro={!!cfg?.pro}/></Modal>}
    {panel === 'settings' && cfg && <Preferences manual={manual} cfg={cfg} save={save} close={dismiss}
      folder={choose} pending={pending} error={error}/>}
    {panel === 'folder' && <ProjectPicker select={path => save('set_workspace', { path })} close={dismiss} error={error}/>}
    {prompt && <div className="question-overlay">
      <PromptCard data={prompt} key={prompt.dialog_id} send={value => rpc<void>('respond_dialog', {
        dialogId: prompt.dialog_id, choice: value === null ? { action:'cancel' } : { action:'value', value },
      })}/>
    </div>}
    {connecting && !dialog && <div role="status" className="connecting-mcp">MCP · {document.documentElement.lang==='es'?'Conectando…':'Connecting…'}</div>}
    {dialog && !['MCP:suggest','Skills:suggest'].includes(dialog.title) && (dialog.title==='Skills' ? <SkillDirectory data={dialog} key={dialog.dialog_id} answer={answer}/> : ['MCP:free','MCP:pro'].includes(dialog.title)
      ? <Directory data={dialog} key={dialog.dialog_id} answer={answer}/>
      : dialog.mode==='credential'||['MCP:replace','MCP:oauth','MCP:waiting'].includes(dialog.title)
        ? <McpPrompt data={dialog} key={dialog.dialog_id} answer={answer}/>
        : <SecurityDialog data={dialog} key={dialog.dialog_id} answer={answer}/>)}
  </div>
}
