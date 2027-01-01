import { useEffect, useRef, useState } from 'react'
import { BookOpen, Check, Code2, Database, FileCheck, GitBranch, Layers, Plus, Search, ShieldCheck, Terminal, Trash2, WandSparkles, X } from 'lucide-react'
import { useLanguage } from './i18n'
import type { Choice, Question } from './bridge'
import recipes from './skills.json'

type Recipe = typeof recipes[number]
type Props = { data: Question; answer: (choice: Choice)=>Promise<void> }
const groups = ['Frontend & React','Rust & Sistemas','Python & Datos','Testing & QA','Git & DevOps','Seguridad & Auditoría','Bases de Datos','Productividad']
const icons = [Code2,Terminal,Layers,FileCheck,GitBranch,ShieldCheck,Database,BookOpen]
const colors = ['#a7c7ff','#f2ac87','#ffdc90','#acdfbf','#ec9e97','#86dcca','#acb4ff','#ccaef4']
const normalize = (s:string) => s.normalize('NFD').replace(/[\u0300-\u036f]/g,'').toLowerCase()
const keys = recipes.map(s=>normalize([s.name,s.description,s.id,groups[s.category],s.body].join(' ')))
const lookup = new Map(recipes.map(s=>[s.id,s]))

function SkillIcon({item}:{item?:Recipe}) {
  const Glyph = item ? icons[item.category] : WandSparkles
  const color = colors[item?.category ?? 7]
  return <span className="integration-icon" style={{color,backgroundColor:color+'12'}}><Glyph size={22}/></span>
}

export function SkillSuggestion({data,answer}:Props) {
  const es = useLanguage()==='es'
  const item = lookup.get(data.detail)
  const [pending,setPending] = useState(false)
  const [error,setError] = useState('')
  async function send(accept:boolean) {
    setPending(true)
    try { await answer({action:accept?'accept':'cancel'}) }
    catch(e){ setError(String(e)); setPending(false) }
  }
  return <section className="suggestion" aria-label="Skill">
    <SkillIcon item={item}/><div><b>{item?.name}</b>
      <p>{item?.description}</p>
      <div className="row gap-3">
        <button className="primary" disabled={!item || pending} onClick={()=>send(true)}>{es?'Instalar':'Install'}</button>
        <button disabled={pending} onClick={()=>send(false)}>{es?'Ignorar':'Ignore'}</button>
      </div>
      {error && <small role="alert">{error}</small>}
    </div>
  </section>
}

export function SkillDirectory({data,answer}:Props) {
  const es = useLanguage()==='es'
  const tr = (s:string,en:string)=>es?s:en
  const ref = useRef<HTMLDialogElement>(null)
  const [tab,setTab] = useState(Number(sessionStorage.getItem('skills.tab')||0))
  const [search,setSearch] = useState(sessionStorage.getItem('skills.search')||'')
  const [group,setGroup] = useState(Number(sessionStorage.getItem('skills.group')??-1))
  const [pending,setPending] = useState(false)
  const [error,setError] = useState('')
  const [expanded,setExpanded] = useState('')
  const saved = data.rows.map(row=>{
    const {id,label,active}: {id:string;label:string;active:boolean} = JSON.parse(row)
    const [,scope,...note] = label.split(' · ')
    return {id,scope,note:note.join(' · '),active}
  })
  const installed = new Set(saved.map(s=>s.id.toLowerCase()))
  useEffect(()=>{
    const dialog=ref.current!
    dialog.showModal()
    return ()=>dialog.close()
  },[])
  async function send(choice:Choice) {
    if(pending)return
    setPending(true)
    sessionStorage.setItem('skills.tab',String(tab))
    sessionStorage.setItem('skills.search',search)
    sessionStorage.setItem('skills.group',String(group))
    try { await answer(choice) } catch(e) {setError(String(e));setPending(false)}
  }
  const close=()=>void send({action:'cancel'})
  const terms=normalize(search.trim()).split(/\s+/)
  const filtered=recipes.filter((s,i)=>(group===-1 || group===s.category || group===-2 && s.popular)
    && terms.every(t=>keys[i].includes(t)))
  const tabs=[tr('Explorar','Explore')+' ('+recipes.length+' Skills)',tr('Instaladas','Installed')+' · '+saved.length,tr('Crear Nueva','Create New')]
  return <dialog className="mcp-directory" aria-label="Skills" ref={ref} onCancel={e=>{e.preventDefault();close()}}>
    <header className="row gap-3"><WandSparkles size={23}/><h2 className="text-xl font-bold flex-1">Skills</h2>
      <button className="icon" aria-label={tr('Cerrar','Close')} onClick={close}><X/></button></header>
    <nav>{tabs.map((name,i)=><button key={i} aria-pressed={tab===i} onClick={()=>setTab(i)}>{name}</button>)}</nav>
    {data.detail && <p role="status" className={data.detail.startsWith('✓')?'online':'fault'}>{data.detail}</p>}
    {error && <p role="alert">{error}</p>}
    {tab===0 && <>
      <label className="catalog-search"><Search size={17}/><input autoFocus value={search} aria-label="Skills"
        placeholder={tr('Buscar por técnica, nombre o tarea','Search by technique, name or task')}
        onChange={e=>{setSearch(e.target.value);if(group===-2)setGroup(-1)}}/><small aria-live="polite">{filtered.length}</small></label>
      <div className="categories">{[tr('Populares','Popular'),tr('Todas','All'),...groups].map((name,i)=>
        <button key={name} aria-pressed={group===i-2} onClick={()=>setGroup(i-2)}>{name}</button>)}</div>
      <div className="directory-grid" key={group+search}>
        {filtered.map(item=>{
          const done=installed.has(item.id)
          return <article className="integration" key={item.id}>
            <button aria-expanded={expanded===item.id} aria-label={item.name} onClick={()=>setExpanded(expanded===item.id?'':item.id)}><SkillIcon item={item}/></button>
            <div className="min-w-0 flex-1"><strong>{item.name}</strong><p title={item.description}>{item.description}</p></div>
            <button className="icon connect" disabled={pending || done} aria-label={(done?tr('Instalada','Installed'):tr('Instalar','Install'))+' '+item.name}
              onClick={()=>send({action:'value',value:item.id})}>{done?<Check className="online"/>:<Plus/>}</button>
            {expanded===item.id && <section><p style={{whiteSpace:'pre-wrap'}}>{item.body}</p></section>}
          </article>})}
        {!filtered.length && <div className="no-results"><Search/>{tr('Sin resultados','No matches')}</div>}
      </div>
    </>}
    {tab===1 && <div className="directory-grid">
      {saved.map((s,i)=><article className="integration" key={i}>
        <SkillIcon item={lookup.get(s.id)}/>
        <div className="min-w-0 flex-1"><strong>{lookup.get(s.id)?.name||s.id}</strong><p title={s.note}>{s.scope} · {s.note}</p></div>
        <button disabled={pending} aria-pressed={s.active} onClick={()=>send({action:'toggle',value:i})}>{s.active?tr('Activa','Active'):tr('Inactiva','Disabled')}</button>
        <button disabled={pending} className="icon" aria-label={tr('Eliminar','Remove')+' '+s.id} onClick={()=>send({action:'remove',value:i})}><Trash2/></button>
      </article>)}
      {!saved.length && <div className="no-results"><BookOpen/>{tr('Aún no hay skills instaladas','No installed skills yet')}</div>}
    </div>}
    {tab===2 && <section className="manual stack">
      <h3>{tr('Crear o importar una Skill','Create or import a Skill')}</h3>
      <p>{tr('Escribe instrucciones en Markdown, importa una URL o usa recent para guardar la última tarea.','Write Markdown instructions, import a URL or enter recent to save the last task.')}</p>
      <button disabled={pending} className="primary" onClick={()=>send({action:'add'})}>{tabs[2]} <Plus size={16}/></button>
    </section>}
  </dialog>
}
