import { Pools } from './Pools'
import { Plans } from './Directory'
import { ui, useLanguage, changeLanguage } from './i18n'
import { useEffect, useRef, useState, type ReactNode } from 'react'
import { open } from '@tauri-apps/plugin-dialog'
import { Check, FolderOpen, Trash2, X } from 'lucide-react'
import { desktop, rpc, type Agreements, type Choice, type Config, type Question } from './bridge'

export type Save = (command: string, args?: Record<string, unknown>) => Promise<void>

export function Modal({ title, children, close }: {
  title: string; children: ReactNode; close?: () => void
}) {
  const ref = useRef<HTMLDialogElement>(null)
  useEffect(() => {
    const element = ref.current!
    element.showModal()
    return () => element.close()
  }, [])
  return <dialog ref={ref} aria-label={title} onCancel={e => { e.preventDefault(); close?.() }}>
    <header className="row justify-between mb-5">
      <h2 className="text-xl font-bold">{title}</h2>
      {close && <button className="icon" aria-label={ui("Cerrar")} onClick={close}><X/></button>}
    </header>
    {children}
  </dialog>
}

export function SecurityDialog({ data, answer }: { data: Question; answer: (choice: Choice) => Promise<void> }) {
  const [waiting, setWaiting] = useState(false)
  const [error, setError] = useState('')
  const send = async (choice: Choice) => {
    if (waiting) return
    setWaiting(true)
    try { await answer(choice) } catch (e) { setError(String(e)); setWaiting(false) }
  }
  const cancel = () => send({ action: 'cancel' })
  const es=useLanguage()==='es'
  const path=data.title==='MCP:folder'||data.title==='MCP:file'
  const title=path?(data.title==='MCP:folder'?(es?'Carpeta permitida':'Allowed folder'):(es?'Archivo local':'Local file')):data.title==='MCP:manual'?(es?'Configuración manual':'Manual configuration'):data.title
  return <Modal title={title} close={cancel}>
    {path?<button className="secondary" onClick={async()=>{
      try{
        const selected=await open({directory:data.title==='MCP:folder',multiple:false})
        if(selected)await send({action:'value',value:selected})
      }catch(e){setError(String(e))}
    }}><FolderOpen size={16}/> {es?'Seleccionar ruta':'Choose path'}</button>:<pre className="detail">{data.detail}</pre>}
    {error && <p className="problem">{ui(error)}</p>}
    <fieldset disabled={waiting}>
      {data.mode === 'list' ? <>
        {data.rows.map((row, i) => <div key={i} className="row border-b border-edge gap-2">
          <button className="flex-1 py-3 text-left break-all hover:text-onyx" onClick={() => send({ action: 'toggle', value: i })}>{row}</button>
          <button className="icon" title={ui("Eliminar")} onClick={() => send({ action: 'remove', value: i })}><Trash2/></button>
        </div>)}
        <div className="actions"><button onClick={cancel}>{ui("Cerrar")}</button>
          <button className="primary" onClick={() => send({ action: 'add' })}>{ui("Añadir")}</button></div>
      </> : <form onSubmit={e => {
        e.preventDefault()
        const value = String(new FormData(e.currentTarget).get('reply') || '')
        void send(data.mode === 'confirm' ? { action: 'accept' } : { action: 'value', value })
      }}>
        {data.mode !== 'confirm' && <input aria-label={title} autoFocus autoComplete="off" name="reply"
          type={data.mode === 'credential' ? 'password' : 'text'} required/>}
        <div className="actions"><button type="button" onClick={cancel}>{ui("Cancelar")}</button>
          <button className="primary">{data.mode === 'confirm' ? ui("Confirmar") : ui("Continuar")}</button></div>
      </form>}
    </fieldset>
  </Modal>
}

function ProviderForm({ save, focus }: { save: Save; focus: (name:string) => void }) {
  const [zen, setZen] = useState(true)
  return <form className="stack" autoComplete="off" onSubmit={async e => {
    e.preventDefault()
    const form = e.currentTarget
    const provider = Object.fromEntries(new FormData(form))
    await save('add_provider', { provider })
    focus(String(provider.name).trim())
    form.reset()
  }}>
    <div className="row gap-2">
      <button type="button" aria-pressed={zen} className="secondary" onClick={() => setZen(true)}>OpenCode Zen</button>
      <button type="button" aria-pressed={!zen} className="secondary" onClick={() => setZen(false)}>{ui("Otro proveedor")}</button>
    </div>
    <div className="grid grid-cols-2 gap-3">
      <label>{ui("Nombre")}<input key={String(zen)} defaultValue={zen ? 'OpenCode Zen' : ''} name="name" required placeholder="OpenAI" /></label>
      <label>{ui("Formato")}<select key={String(zen)} name="format" defaultValue="openai">
        {["openai","anthropic","gemini","ollama"].map(fmt => <option key={fmt}>{fmt}</option>)}
      </select></label>
    </div>
    <label>{ui("URL base")}<input key={String(zen)} defaultValue={zen ? 'https://opencode.ai/zen/v1' : ''} type="url" required name="base_url" placeholder="https://api.openai.com/v1"/></label>
    <label>{ui("Clave de API")}<input key={String(zen)} type="password" name="api_key" autoComplete="new-password" placeholder={ui("Opcional para Ollama")}/></label>
    {zen && <small>{ui("Si ya guardaste tu clave de Zen, selecciona el proveedor de arriba. Si es tu primera vez, pega tu clave y pulsa «Guardar y elegir modelos».")}</small>}
    <small>{ui("Las claves literales se guardan en texto plano en el perfil local.")}</small>
    <button className="primary">{ui("Guardar y elegir modelos")}</button>
  </form>
}

type ChoiceSet = { list?: string[]; error?: string; loading?: boolean }
type Assignment = { provider: string; model: string }
function Roles({ cfg, save, preferred }: { cfg: Config; save: Save; preferred: string }) {
  const available = cfg.providers.filter(p => p.available)
  const [values, setValues] = useState<Assignment[]>(() => [0,2].map(i => {
    const saved = available.find(p => p.name === (preferred || cfg.roles[i]))
    return { provider:saved?.name ?? available[0]?.name ?? '', model:saved?.name === cfg.roles[i] ? cfg.roles[i+1] : '' }
  }))
  const [catalog, setCatalog] = useState<Record<string, ChoiceSet>>({})
  const [manual, setManual] = useState([false,false])
  const [revision, refresh] = useState(0)
  const [approved, allow] = useState<string[]>([])
  const selected = [...new Set(values.map(row => row.provider).filter(Boolean))]
  const allowed = selected.filter(name => !cfg.ask_approval || cfg.catalog?.pools.some(p=>p.name===name) || approved.includes(name))
  const key = JSON.stringify(allowed)
  const pending = useRef(new Map<string,Promise<string[]>>())
  useEffect(() => {
    let open = true
    for (const name of allowed) {
      let job = pending.current.get(name)
      if (!job) {
        setCatalog(prev => ({ ...prev, [name]:{ loading:true } }))
        job = rpc<string[]>('list_models', { provider:name })
        pending.current.set(name,job)
      }
      job.then(list => {
        if (!open) return
        setCatalog(prev => ({ ...prev, [name]:{ list } }))
        setValues(rows => rows.map((row, i) => {
          if (row.provider !== name || list.includes(row.model) || manual[i]) return row
          const preferred = i ? /sonnet|gpt-5|pro\b|large|opus|coder/i : /mini|flash|small|haiku|free/i
          return { ...row, model:list.find(m => preferred.test(m)) ?? list[0] ?? '' }
        }))
      }).catch(e => {
        if (open) setCatalog(prev => ({ ...prev, [name]:{ error:String(e) } }))
      })
    }
    return () => { open = false }
  }, [key, revision])

  function reload(name: string) {
    pending.current.delete(name)
    allow(prev => [...new Set([...prev,name])])
    refresh(n => n+1)
  }

  function change(index: number, patch: Partial<Assignment>) {
    setValues(rows => rows.map((row,i) => i === index ? { ...row,...patch } : row))
  }

  if (!available.length) return <p>{ui("Guarda la clave de un proveedor para consultar sus modelos.")}</p>
  const complete = values.every((item,i) => item.provider && item.model.trim() &&
    (manual[i] || catalog[item.provider]?.list?.includes(item.model)))
  return <form className="stack model-guide" onSubmit={e => {
    e.preventDefault()
    if (complete) void save('set_models', Object.fromEntries(new FormData(e.currentTarget)))
  }}>
    <small>{ui("Elige quién explora el proyecto y quién escribe el código. Usamos la URL y la clave guardadas para consultar el catálogo.")}</small>
    {selected.map(name => {
      const status = catalog[name]
      const provider = available.find(item => item.name === name)
      return <div key={name} className="model-source">
        <div className="row gap-2">
          <strong className="truncate flex-1">{name}</strong>
          <button type="button" className="secondary" disabled={status?.loading}
            onClick={() => reload(name)}>{status?.loading ? 'Consultando…' : status?.error ? ui("Reintentar") :
              status?.list ? ui("Actualizar") : ui("Consultar modelos")}</button>
        </div>
        <small className="break-all">{provider?.base_url}</small>
        {status?.list && <small role="status">{status.list.length} {ui("modelos disponibles")}</small>}
        {status?.error && <small role="alert">{status.error} {ui("Puedes introducir el ID a mano.")}</small>}
        {!status && cfg.ask_approval && <small>{ui("Pulsa «Consultar modelos» para autorizar esta conexión.")}</small>}
      </div>
    })}
    {values.map(({provider,model},i) => {
      const role = i ? 'architect' : 'explorer'
      const state = catalog[provider]
      return <section key={role} className="model-assignment">
        <div className="row gap-2">
          <strong>{i ? ui("Arquitecto") : ui("Explorador")}</strong>
          <small>{i ? ui("Diseña y modifica archivos") : ui("Lee y localiza archivos")}</small>
        </div>
        <div className="model-fields">
          <label>{ui("Proveedor")}
            <select name={role+'Provider'} value={provider} onChange={e => {
              change(i,{ provider:e.target.value, model:'' })
              setManual(prev => prev.map((m,j) => i === j ? false : m))
            }}>
              {available.map(p => <option key={p.name} value={p.name}>{p.format==='pool'?'⚡ ':''}{p.name}</option>)}
            </select>
          </label>
          <label>{ui("Modelo")}
            {manual[i] ? <input name={role+'Model'} value={model} placeholder={ui("ID exacto")} required
              onChange={e => change(i,{model:e.target.value})}/> :
              <select name={role+'Model'} value={model} disabled={!state?.list?.length} required
                onChange={e => change(i,{model:e.target.value})}>
                {!state?.list?.includes(model) && <option value="">{state?.loading ? ui("Buscando modelos…") : ui("Consultar catálogo")}</option>}
                {state?.list?.map(id => <option key={id} value={id}>{id}</option>)}
              </select>}
          </label>
        </div>
        {available.find(p=>p.name===provider)?.format!=='pool'&&<button type="button" className="model-manual"  onClick={() => {
          setManual(prev => prev.map((m,j) => i === j ? !m : m))
          if (manual[i] && !state?.list?.includes(model)) change(i, {model:state?.list?.[0] ?? ''})
        }}>{manual[i] ? ui("Volver al desplegable") : ui("Introducir ID manualmente")}</button>}
      </section>
    })}
    <button className="primary" disabled={!complete}>{ui("Guardar modelos")}</button>
  </form>
}

export function Preferences({ manual, cfg, save, close, folder, pending, error }: {
  manual?: boolean
  cfg: Config; save: Save; close: () => void; folder: () => void; pending: boolean; error: string
}) {
  const language = useLanguage()
  const [legal, setLegal] = useState<Agreements>()
  const [failure, setFailure] = useState('')
  const { stage, providers } = cfg
  const [accounts, setAccounts] = useState<Record<string, { connected: boolean; external: boolean }>>({})
  const manualProviders = providers.filter(p => !p.oauth && p.format!=='pool')
  useEffect(() => {
    if (!desktop || (stage !== 'connect' && stage !== 'workspace')) return
    let current = true
    rpc<typeof accounts>('get_auth_status').then(result => {
      if (current) setAccounts(result)
    }).catch(e => { if (current) setFailure(String(e)) })
    return () => { current = false }
  }, [cfg, stage])
  const [catalogVersion, reloadCatalog] = useState(0)
  const [preferred, focusProvider] = useState('')
  const modelsAnchor = useRef<HTMLDivElement>(null)
  function showModels(name:string) {
    focusProvider(name)
    reloadCatalog(n => n+1)
    window.requestAnimationFrame(() => modelsAnchor.current?.scrollIntoView({ block:'nearest' }))
  }
  const agreement = stage === 'license' || stage === 'nda'
  const nda = stage === 'nda'
  useEffect(() => {
    if (agreement) rpc<Agreements>('get_agreements').then(setLegal).catch(e => setFailure(String(e)))
  }, [agreement])
  const dismiss = nda ? () => { void save('cancel_pro_nda') } : close
  return <Modal title={agreement ? (nda ? ui("Confidencialidad Pro") : ui("Licencia de OnyxHarness")) :
    stage === 'connect' ? ui("Conecta un proveedor") : ui("Configuración")} close={pending ? undefined : dismiss}>
    <fieldset className="stack" disabled={pending}>
      <label className="row justify-between gap-3">
        {language === 'en' ? 'Language' : 'Idioma'}
        <select value={language} onChange={event => changeLanguage(event.target.value === 'es' ? 'es' : 'en')}>
          <option value="en">English</option>
          <option value="es">Español</option>
        </select>
      </label>
      {agreement ? legal && <>
        <pre className="detail">{nda ? legal.nda : legal.eula}</pre>
        {nda ? <form className="stack" onSubmit={e => {
          e.preventDefault()
          void save('accept_pro_nda', { phrase: new FormData(e.currentTarget).get('phrase') })
        }}>
          <label>{ui("Escribe «")}{legal.phrase}{ui("» para continuar")}<input name="phrase" required autoComplete="off"/></label>
          <button className="primary">{ui("Aceptar NDA y activar Pro")}</button>
        </form> : <button className="primary" onClick={() => save('accept_eula')}>{ui("He leído y acepto la licencia")}</button>}
      </> : <>
        {stage === 'workspace' && <button className="secondary" onClick={folder}>
          <FolderOpen size={16}/><span className="truncate">{cfg.workspace}</span>
        </button>}
        <div className="row gap-3 text-xs text-muted">
          {cfg.eula_accepted && <span>{ui("Licencia aceptada")}</span>}
          {cfg.nda_accepted && <span>{ui("Confidencialidad aceptada")}</span>}
        </div>
        {cfg.warning && <p className="problem" role="alert">{ui(cfg.warning)}</p>}
        <Pools cfg={cfg} save={save} error={error}/>
        {['ChatGPT', 'Claude'].map(provider => {
          const status = accounts[provider]
          const active = cfg.roles[0] === provider && cfg.roles[2] === provider
          return <div key={provider} className="stack">
            <div className="row gap-2">
              <button type="button" className="primary flex-1"
                onClick={() => status?.connected
                  ? save('select_provider', { name: provider })
                  : save('start_oauth_login', { provider })} disabled={status?.connected && active}>
                {language === 'es' ? 'Continuar con' : 'Continue with'} {provider}
              </button>
              {status?.connected && <>
                <small className="text-green-500" role="status">{language === 'es' ? '● Conectado' : '● Connected'}</small>
                <button type="button" className="secondary" onClick={() => save('disconnect_oauth', { provider })}>
                  {language === 'es' ? 'Desconectar' : 'Disconnect'}
                </button>
              </>}
            </div>
            {status?.external && !status.connected && <small>
              {provider === 'Claude' ? 'Claude Code' : 'Codex'} · {language === 'es' ? 'Sesión local detectada. Autoriza OnyxHarness en el navegador.' : 'Local session detected. Authorize OnyxHarness in your browser.'}
            </small>}
          </div>
        })}
        <details open={manual} className="provider">
          <summary>{language === 'es' ? 'O usar API Key / Endpoint personalizado (OpenRouter, FreeLLMAPI, Ollama...)' : 'Or use an API key / custom endpoint (OpenRouter, FreeLLMAPI, Ollama...)'}</summary>
          <div className="stack mt-3">
        {manualProviders.map(p => <details className="provider" key={p.name}>
          <summary className="row gap-2">
            <span className="font-bold">{p.name}</span>
            <small>{p.available ? ui("Disponible") : ui("Falta clave")}</small>
            {cfg.roles[2] === p.name && <Check size={16} className="text-sage ml-auto"/>}
          </summary>
          <div className="stack mt-3">
            <small className="break-all">{p.base_url}</small>
            <form className="row gap-2" onSubmit={e => {
              e.preventDefault()
              const form = e.currentTarget
              const apiKey = new FormData(form).get('key')
              form.reset()
              void save('set_api_key', { provider: p.name, apiKey }).then(() => showModels(p.name))
            }}>
              <input aria-label={ui("Nueva clave")} name="key" type="password" required autoComplete="new-password" placeholder={ui("Nueva clave")}/>
              <button className="secondary">{ui("Guardar")}</button>
              {p.has_key && <button type="button" className="icon" title={ui("Borrar clave")}
                onClick={() => save('remove_api_key', { provider: p.name })}><Trash2/></button>}
            </form>
            <button disabled={!p.available} className="secondary" onClick={() => showModels(p.name)}>
              {ui("Usar este proveedor")}
            </button>
          </div>
        </details>)}
        <details open={manual || !manualProviders.length} className="provider">
          <summary>{ui("Añadir proveedor")}</summary><div className="mt-4"><ProviderForm save={save} focus={showModels}/></div>
        </details>
          </div>
        </details>
        {stage === 'workspace' && <>
          <div ref={modelsAnchor} className="stack"><h3>{ui("Selecciona tus modelos")}</h3><Roles preferred={preferred} key={JSON.stringify([cfg.roles, cfg.providers, catalogVersion])} cfg={cfg} save={save}/></div>
          <Plans pro={cfg.pro}/>
          {!cfg.pro && <button className="secondary" onClick={() => save('personal_trial')}>
            {ui("Usar mi licencia Pro local")}
          </button>}
          {cfg.license && <p className="text-sage">{language === 'es' ? cfg.license.replace('Lifetime', 'Vitalicio') : cfg.license}</p>}
          <button className="secondary" onClick={async () => {
            try {
              setFailure('')
              const path = await open({ multiple: false, filters: [{name:'Pro', extensions:['bundle']}, {name:'All', extensions:['*']}] })
              if (path) await save('select_pro_bundle', { path })
            } catch (e) { setFailure(String(e)) }
          }}>{ui("Seleccionar pro.bundle")}</button>
        </>}
      </>}
      <button className="github-star" type="button" onClick={() => rpc('star_on_github').catch(e => setFailure(String(e)))}>
        ⭐ Star OnyxHarness on GitHub
      </button>
      {(error || failure) && <p role="alert" className="problem">{ui(error || failure)}</p>}
    </fieldset>
  </Modal>
}

export function ProjectPicker({ select, close, error }: {
  select: (path: string) => void; close: () => void; error: string
}) {
  const [path, setPath] = useState('')
  const [issue, setIssue] = useState('')
  return <Modal title={ui("Abrir proyecto")} close={close}>
    <form className="stack" onSubmit={e => { e.preventDefault(); select(path.trim()) }}>
      <label>{ui("Carpeta del proyecto")}<input autoFocus required value={path} placeholder={ui("Ruta absoluta")}
        onChange={e => setPath(e.target.value)}/></label>
      <button type="button" className="secondary" disabled={!desktop} onClick={async () => {
        try {
          const selected = await open({ directory: true, multiple: false })
          if (selected) setPath(selected)
        } catch (e) { setIssue(String(e)) }
      }}><FolderOpen size={16}/>{ui("Explorar carpetas")}</button>
      {error || issue ? <p className="problem">{error || issue}</p> : null}
      <button disabled={!desktop || !path.trim()} className="primary">{ui("Abrir carpeta")}</button>
    </form>
  </Modal>
}


export function QuickSetup({ skill, close, run }: {
  skill: boolean; close: () => void; run: (value: string) => void
}) {
  const cmd = skill ? '/skills' : '/mcp'
  const start = (input: string) => {
    close()
    run(cmd + ' ' + input.trim())
  }
  return <Modal title={skill ? ui("Crear una nueva Skill") : ui("Conectar un servidor MCP")} close={close}>
    <div className="stack">
      {skill && <button className="secondary" onClick={() => start('recent')}>{ui("Guardar el último turno como Skill")}</button>}
      <form className="stack" onSubmit={e => {
        e.preventDefault()
        start(String(new FormData(e.currentTarget).get('source')))
      }}>
        <label>{skill ? ui("Importar desde una URL de Markdown") : 'URL o comando de inicio del servidor'}
          <input name="source" required autoFocus autoComplete="off" type={skill ? 'url' : 'text'}
            placeholder={skill ? 'https://…/SKILL.md' : 'https://…/mcp'}/>
        </label>
        <small>{ui("OnyxHarness te mostrará los detalles para confirmar antes de guardar.")}</small>
        <button className="primary">{skill ? ui("Revisar Skill") : ui("Revisar conexión")}</button>
      </form>
    </div>
  </Modal>
}
