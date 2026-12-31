import { useEffect, useMemo, useRef, useState } from 'react'
import { Blocks, Check, ChevronRight, CircleAlert, Cloud, Code2, CreditCard, Database, ExternalLink, Figma, Folder, Github, Gitlab, Globe2, Layers, Link2, MoreHorizontal, Plus, Search, Slack, X } from 'lucide-react'
import { useLanguage } from './i18n'
import { rpc, type Choice, type Question } from './bridge'
import catalog from './catalog.json'
import './directory.css'

const brands: Record<string, typeof Blocks> = { github: Github, gitlab: Gitlab, slack: Slack, figma: Figma, filesystem: Folder }
const categories: Record<string, typeof Blocks> = { dev: Code2, db: Database, work: Layers, cloud: Cloud, design: Globe2, pay: CreditCard }
const palette: Record<string,string> = { github:'#ececec', gitlab:'#fc7850', slack:'#70dfbc', figma:'#b993ff', dev:'#9baeff',db:'#72d3ad',work:'#ceaffc',cloud:'#87c7ff',design:'#f997ae',pay:'#f7bd78' }
const entries = new Map(catalog.map(e=>[e.id,e]))
type Item = typeof catalog[number]
type Props = { data: Question; answer: (choice: Choice)=>Promise<void> }
type Saved = { id:string; active:boolean; saved:boolean; tools?:number; error?:string }
const normalize = (s:string) => s.normalize('NFD').replace(/[\u0300-\u036f]/g,'').toLowerCase()
const searchKeys = new Map(catalog.map(e=>[e.id, normalize([e.id,e.name,e.provider,e.description,e.es,e.category,e.target,
  e.id==='github'?'pull requests revisión código repositorio solicitudes cambios issues':'',
  e.id==='filesystem'?'archivos carpeta local':'',e.id==='atlassian'?'jira tareas incidencias':'',
  e.id==='sentry'?'incidencia error stacktrace':'',e.id==='postgres'?'postgresql base de datos':'',
  e.id==='notion'?'página documento':''].join(' '))]))
function Logo({item}:{item?:Item}) {
  const id=item?.id||''
  const icon=item?.icon||''
  const Glyph=brands[id]||categories[icon]||Blocks
  const color=palette[id]||palette[icon]||'#98d6be'
  return <span className="integration-icon" style={{color,backgroundColor:color+'12'}}>{item?.brand?<img width={22} height={22} src={'/brands/'+item.brand+'.svg'} alt=""/>:<Glyph size={22}/>}</span>
}

export function Suggestion({data,answer}:Props){
  const item=entries.get(data.detail)
  const es=useLanguage()==='es'
  const [busy,setBusy]=useState(false)
  const [error,setError]=useState('')
  async function send(accept:boolean){
    setBusy(true)
    try { await answer({action:accept?'accept':'cancel'}) }
    catch(e){setError(String(e)); setBusy(false)}
  }
  const reasons:Record<string,string> = {
    github:es?'Revisa el diff, los comentarios y las comprobaciones de la pull request.':'Inspect the pull request diff, comments and checks.',
    supabase:es?'Consulta el esquema y los datos de tu proyecto Supabase.':'Query the schema and data in your Supabase project.',
    notion:es?'Lee la página de Notion en el contexto de esta tarea.':'Read the Notion page for this task.',
    sentry:es?'Consulta la traza y los eventos de la incidencia.':'Look up the stack trace and events for this issue.'
  }
  return <section className="suggestion" role="region" aria-label="MCP">
    <Logo item={item}/><div><b>{item?.name}</b>
    <p>{reasons[data.detail]||(es?item?.es:item?.description)}</p>
    <div className="row gap-3"><button className="primary" disabled={busy} onClick={()=>send(true)}>{es?'Conectar':'Connect'}</button>
    <button disabled={busy} onClick={()=>send(false)}>{es?'Ignorar':'Ignore'}</button></div>
    {error&&<small role="alert">{error}</small>}</div>
  </section>
}

export function Directory({data,answer}:Props){
  const es=useLanguage()==='es'
  const tr=(s:string,en:string)=>es?s:en
  const list:Saved[]=useMemo(()=>data.rows.map(row=>JSON.parse(row)),[data])
  const active=list.filter(x=>x.active).length
  const [tab,setTab]=useState(()=>Number(sessionStorage.getItem('mcp.tab')||0))
  const [filter,setFilter]=useState(sessionStorage.getItem('mcp.group')||'popular')
  const [search,setSearch]=useState(sessionStorage.getItem('mcp.query')||'')
  useEffect(()=>{
    sessionStorage.setItem('mcp.tab',String(tab))
    sessionStorage.setItem('mcp.group',filter)
    sessionStorage.setItem('mcp.query',search)
  },[tab,filter,search])
  const [menu,setMenu]=useState('')
  const [failure,setFailure]=useState('')
  const [pending,setPending]=useState(false)
  const [about,setAbout]=useState('')
  const ref=useRef<HTMLDialogElement>(null)
  const grid=useRef<HTMLDivElement>(null)
  const free=data.title==='MCP:free'
  const groups:Record<string,string>={popular:tr('Populares','Popular'),all:tr('Todos','All'),dev:tr('Desarrollo y Git','Development & Git'),db:tr('Bases de datos','Databases'),work:tr('Productividad','Productivity'),cloud:'Cloud & DevOps',design:tr('Diseño y Web','Design & Web'),pay:tr('Pagos y SaaS','Payments & SaaS')}
  useEffect(()=>{
    const dialog=ref.current!
    dialog.showModal()
    return ()=>dialog.close()
  },[])
  useEffect(()=>{grid.current?.scrollTo(0,0);setMenu('')},[search,filter,tab])
  const result=useMemo(()=>{
    const terms=normalize(search.trim()).split(/\s+/)
    return catalog.filter(e=>(filter==='all'||filter===e.category||filter==='popular'&&e.popular)&&terms.every(w=>searchKeys.get(e.id)?.includes(w)))
  },[filter,search])
  async function send(c:Choice){
    if(pending)return
    setPending(true)
    try {await answer(c)} catch(e){setFailure(String(e));setPending(false)}
  }
  const close=()=>{sessionStorage.removeItem('mcp.query');sessionStorage.removeItem('mcp.group');sessionStorage.removeItem('mcp.tab');void send({action:'cancel'})}
  function card(id:string){
    const e=entries.get(id)
    const index=list.findIndex(l=>l.id===id)
    const state=list[index]
    const note=state?.active?tr('Activo','Active')+' · '+state.tools+' '+tr('herramientas','tools'):state?.error?tr('Error · reintentar','Error · retry'):state?.saved?tr('Guardado','Saved'):tr('Desconectado','Disconnected')
    const name=e?.name||id
    const action=()=>send(state?{action:'toggle',value:index}:{action:'value',value:id})
    return <article key={id} data-id={id} className={'integration '+(menu===id?'expanded':'')}>
      <button aria-label={tr("Detalles de ","Details for ")+name} onClick={()=>setAbout(about===id?'':id)}><Logo item={e}/></button>
      <div className="min-w-0 flex-1"><strong title={name}>{name}</strong>
      <p title={tab===0?(es?e?.es:e?.description):state?.error||note} className={state?.active?'online':state?.error?'fault':''}>{tab===0?(es?e?.es:e?.description):note}</p></div>
      <button className="icon connect" disabled={pending} aria-label={state?tr('Opciones de ','Options for ')+name:tr('Conectar ','Connect ')+name}
        aria-expanded={state?menu===id:undefined} onClick={()=>state?setMenu(menu===id?'':id):action()}>{state?(state.active?<Check className="online"/>:<MoreHorizontal/>):<Plus/>}</button>
      {about===id&&e&&<section className="origin">
        <b>{e.provider} · {e.kind==='official'?tr('Oficial','Official'):e.kind==='reference'?tr('Referencia','Reference'):tr('Comunidad','Community')}</b>
        <p>{es?e.es:e.description}</p><p>{e.requirements} · {e.auth} · {e.transport}</p>
        <code>{[e.target,...e.args].join(' ')}</code>
        <p>{e.source}</p>
      </section>}
      {menu===id && state && <section><p>{note}</p>{state.error&&<p className="fault">{state.error}</p>}
        <button onClick={action}>{state.active?tr('Desactivar','Disable'):tr('Reactivar','Reconnect')}</button>
        <button onClick={()=>send({action:'value',value:'check:'+id})}>{tr('Comprobar','Check')}</button>
        <button onClick={()=>send({action:'value',value:'edit:'+id})}>{tr('Configurar','Configure')}</button>
        <button onClick={()=>send({action:'remove',value:index})}>{tr('Eliminar','Remove')}</button>
      </section>}
    </article>
  }
  return <dialog className="mcp-directory" aria-label="MCP" ref={ref} onCancel={e=>{e.preventDefault();void close()}}>
    <header className="row gap-3"><Blocks size={23}/><h2 className="text-xl font-bold flex-1">{tr('Servidores MCP','MCP Servers')}</h2>
      <small>{free?tr(active+' de 3 MCP activos',active+' of 3 MCP active'):active+' '+tr('activos','active')}</small>
      <button className="icon" aria-label={tr('Cerrar','Close')} onClick={close}><X/></button></header>
    <nav>{[tr('Explorar','Explore')+' · '+catalog.length,tr('Conectados','Connected')+' · '+list.length,tr('Añadir manualmente','Add manually')].map((v,i)=>
      <button key={i} aria-pressed={tab===i} onClick={()=>setTab(i)}>{v}</button>)}</nav>
    {data.detail&&<p role="status" className={data.detail.startsWith('!')?'fault':'online'}>{data.detail}</p>}
    {failure&&<p role="alert">{failure}</p>}
    {tab===0&&<>
      <label className="catalog-search"><Search size={17}/><input autoFocus value={search} aria-label={tr('Buscar servidores','Search servers')} placeholder={tr('Buscar por nombre, proveedor o palabra clave','Search by name, provider or keyword')} onChange={event=>{setSearch(event.target.value);if(filter==='popular')setFilter('all')}}/>
      <small aria-live="polite">{result.length}</small></label>
      <div className="categories">{Object.entries(groups).map(([k,v])=><button key={k} aria-pressed={k===filter} onClick={()=>setFilter(k)}>{v}</button>)}</div>
    </>}
    {tab===2?<section className="manual stack"><h3>{tr('Comando local o URL remota','Local command or remote URL')}</h3>
      <p>{tr('Usa un comando sin secretos o una URL HTTPS. Introduce las credenciales en el siguiente paso.','Use a command without secrets or an HTTPS URL. Enter credentials in the next step.')}</p>
      <form className="stack" onSubmit={e=>{e.preventDefault();void send({action:'value',value:'manual:'+String(new FormData(e.currentTarget).get('source')).trim()})}}>
      <input name="source" required autoFocus aria-label="MCP URL / command" placeholder="npx -y @modelcontextprotocol/server-memory" autoComplete="off"/>
      <button className="primary">{tr('Continuar','Continue')} <ChevronRight size={14}/></button></form></section>:
      <div ref={grid} className="directory-grid">
      {tab===0?result.map(x=>card(x.id)):list.map(x=>card(x.id))}
      {!(tab===0?result:list).length&&<div className="no-results"><Blocks/><b>{tab?tr('Aún no has conectado ningún servidor','No servers connected yet'):tr('Sin resultados','No matches')}</b>
      <button onClick={()=>{setSearch('');setFilter('all');setTab(0)}}>{tr('Ver todo el catálogo','Browse the full catalog')}</button></div>}
      </div>}
  </dialog>
}

export function McpPrompt({data,answer}:Props){
  const es=useLanguage()==='es'
  const tr=(s:string,en:string)=>es?s:en
  const ref=useRef<HTMLDialogElement>(null)
  const [error,setError]=useState('')
  const [busy,setBusy]=useState(false)
  const open=()=>rpc('mcp_credential_page',{id:data.title.split(' · ')[0]}).catch(e=>setError(String(e)))
  const page=data.mode==='credential'&&data.rows[0]
  useEffect(()=>{
    const dialog=ref.current!
    dialog.showModal()
    if(page && dialog.dataset.opened!=='true'){
      dialog.dataset.opened='true'
      void open()
    }
    return ()=>dialog.close()
  },[])
  async function send(choice:Choice){
    if(busy)return
    setBusy(true)
    try{await answer(choice)}catch(e){setError(String(e));setBusy(false)}
  }
  const cancel=()=>send({action:'cancel'})
  const replacement=data.title==='MCP:replace'
  const waiting=data.title==='MCP:waiting'
  const auth=data.title==='MCP:oauth'
  return <dialog className="mcp-prompt" aria-label="MCP" ref={ref} onCancel={e=>{e.preventDefault();void cancel()}}>
    <header className="row gap-2"><Logo item={entries.get(data.title.split(' · ')[0])}/><b>{replacement?tr('Elige qué servidor pausar','Choose a server to pause'):waiting?tr('Esperando autorización','Waiting for authorization'):auth?tr('Autorizar en el navegador','Authorize in your browser'):data.title}</b></header>
    <p>{replacement?tr('Free admite tres servidores activos. Si falla la conexión, conservarás el conjunto actual.','Free supports three active servers. If the connection fails, your current set stays active.'):data.detail}</p>
    {replacement&&data.rows.map((v,i)=><button className="secondary" key={v} onClick={()=>send({action:'toggle',value:i})}>{entries.get(v)?.name||v}</button>)}
    {auth&&<><button className="primary" onClick={()=>send({action:'add'})}>OAuth <ExternalLink size={15}/></button><button className="secondary" onClick={()=>send({action:'value',value:'token'})}>Bearer token</button></>}
    {data.mode==='credential'&&<form className="stack" onSubmit={e=>{e.preventDefault();const input=e.currentTarget.elements.namedItem('token') as HTMLInputElement;void send({action:'value',value:input.value});input.value=''}}>
      <input required autoFocus type="password" autoComplete="off" name="token" aria-label={data.title}/>
      {page&&<button type="button" className="secondary" onClick={open}>{tr('Abrir página oficial','Open provider page')} <ExternalLink size={15}/></button>}
      <button className="primary">{tr('Conectar','Connect')}</button>
    </form>}
    {error&&<p role="alert"><CircleAlert size={16}/>{error}</p>}
    <button disabled={busy} onClick={cancel}>{tr('Cancelar','Cancel')}</button>
  </dialog>
}

export function Plans({pro}:{pro:boolean}){
  const es=useLanguage()==='es'
  const [feature,set]=useState('')
  const rows=es?[
    ['MCP sin límite de plan','Activa tantos servidores como admita tu equipo.'],
    ['Swarm','Compara varias soluciones en paralelo con una licencia activa.'],
    ['Perfiles MCP por proyecto','Previsto · Cambia el conjunto al abrir el proyecto y duplica perfiles sin secretos.'],
    ['Auto-Verify avanzado','Previsto · Guarda una secuencia por proyecto con aprobaciones y dos correcciones.'],
    ['Estadísticas avanzadas','Previsto · Consulta tendencias de uso y ahorro por modelo, proyecto y periodo.']
  ]:[
    ['Unlimited MCP','Activate as many servers as your computer supports.'],
    ['Swarm','Compare solutions in parallel with an active license.'],
    ['Project MCP profiles','Planned · Switch sets with your project and duplicate profiles without secrets.'],
    ['Advanced Auto-Verify','Planned · Save checks per project with approvals and two correction rounds.'],
    ['Advanced statistics','Planned · Explore usage and savings by model, project and period.']
  ]
  return <section className="plans"><h3>{es?'Comparar planes':'Compare plans'}</h3>
    <div><article><b>Free · {es?'Disponible':'Available'}</b><strong>€0</strong>
    <p>{catalog.length} MCP · {es?'3 activos a la vez':'3 active at once'}</p>
    <p>{es?'Configuraciones guardadas, OAuth y sugerencias ilimitadas.':'Saved configurations, OAuth and unlimited suggestions.'}</p>
    <p>{es?'Chat, Ollama, terminal, navegador, búsqueda y Auto-Verify estándar.':'Chat, Ollama, terminal, browser, search and standard Auto-Verify.'}</p></article>
    <article><b>{pro?'OnyxHarness Pro':'Pro · Coming soon'}</b>
    <strong>{es?'12,99 €/mes · 29,99 € vitalicio':'€12.99/mo · €29.99 lifetime'}</strong>
    {rows.map(([name,detail],i)=><button type="button" key={name} onClick={()=>set(detail)}>{name} <small>{i>1?(es?'Previsto':'Planned'): 'PRO'}</small></button>)}</article></div>
    {feature&&<p role="status">{feature} {!pro&&'Pro · Coming soon'}</p>}
    <small>{es?'Los proveedores de modelos facturan su consumo por separado.':'Model providers charge separately for usage.'}</small>
  </section>
}