import { useEffect, useState } from 'react'
import { listen } from '@tauri-apps/api/event'
import { ArrowDown, ArrowUp, ExternalLink, KeyRound, Plus, Search, Trash2, Zap } from 'lucide-react'
import { desktop, rpc, type Config } from './bridge'
import { Modal, type Save } from './Panels'
import './pools.css'

type Model = { model_id:string; display_name:string; recommended_role:string; context_window:number; supports_tools:boolean }
type Source = { id:string; name:string; badge:string; rpm_hint?:number; rpd_hint?:number; models:Model[] }
type Key = { id:string; provider_id:string; label:string }
type Member = { id:string; provider_id:string; key_id:string; model_id:string; priority:number; enabled:boolean }
type Pool = { name:string; strategy:string; live_stream:boolean; members:Member[] }
type Health = { state:string; until_epoch_ms:number; reason:string }
type Snapshot = { pool:string; current:string; health:Record<string,Health>; stats?:Record<string,{requests:number;cooldowns:number;lat_ms:number}> }
export type PoolSettings = { free_providers:Source[];catalog:{keys:Key[];pools:Pool[]};pool_status:Snapshot }
type Props = {cfg:Config;save:Save}

function useHealth(cfg:Config) {
  const [snapshot,set] = useState(cfg.pool_status)
  const [now,tick] = useState(Date.now)
  useEffect(()=>{
    if(!desktop) return
    const off=listen<Snapshot>('pool-health',event=>set(event.payload))
    void rpc<Snapshot>('pool_status').then(value=>set(old=>({...value,stats:old?.stats}))).catch(()=>{})
    const timer=setInterval(()=>tick(Date.now()),1000)
    return ()=>{clearInterval(timer);void off.then(remove=>remove())}
  },[])
  function status(id:string){
    const h=snapshot?.health[id]
    if(h?.state==='InvalidKey')return 'Clave inválida'
    if(h?.state==='Cooldown' && h.until_epoch_ms>now)return 'En pausa '+Math.ceil((h.until_epoch_ms-now)/1000)+'s'
    return 'Activo'
  }
  return {snapshot,status}
}

export function PoolPill({cfg}:{cfg:Config}) {
  const {snapshot,status}=useHealth(cfg)
  const pools=cfg.catalog.pools.filter(p=>cfg.roles[0]===p.name || cfg.roles[2]===p.name)
  const pool=pools.find(p=>p.name===snapshot?.pool)??pools[0]
  if(!pool)return null
  const members=pool.members.filter(m=>m.enabled)
  const current=members.find(m=>m.id===snapshot?.current && status(m.id)==='Activo')
  const provider=cfg.free_providers.find(p=>p.id===current?.provider_id)
  const model=provider?.models.find(m=>m.model_id===current?.model_id)
  const count=members.filter(m=>status(m.id)==='Activo').length
  return <div className="pool-pill" role="status"><Zap size={13}/>{pool.name}
    {current && <span className="truncate"> · {provider?.name??current.provider_id} {model?.display_name??current.model_id}</span>}
    <b>{count}/{members.length} activos</b></div>
}

function Card({source,models,cfg,save}:{source:Source;models:Model[]}&Props) {
  const keys=cfg.catalog.keys.filter(k=>k.provider_id===source.id)
  const [key,setKey]=useState('')
  const [label,setLabel]=useState('')
  const [model,choose]=useState('')
  const [result,display]=useState('')
  const [testing,test]=useState(false)
  const selected=models.find(m=>m.model_id===model)??models[0]
  const blocked=!cfg.pro && keys.length>0
  async function check(){
    test(true)
    try{
      const ms=await rpc<number>('test_free_provider_key',{providerId:source.id,apiKey:key,modelId:selected.model_id})
      display(ms+' ms ✓')
    }catch(e){display(String(e))}finally{test(false)}
  }
  return <article>
    <div className="row gap-2"><strong>{source.name}</strong>
      <button className="link ml-auto" onClick={()=>rpc('free_signup',{providerId:source.id}).catch(e=>display(String(e)))}>Obtener clave <ExternalLink size={12}/></button>
    </div>
    <small className="badge">{source.badge}{source.rpd_hint?' · ~'+source.rpd_hint.toLocaleString('es-ES')+' req/día':''}</small>
    <select aria-label={'Modelo de '+source.name} value={selected.model_id} onChange={e=>{choose(e.target.value);display('')}}>
      {models.map(m=><option key={m.model_id} value={m.model_id}>{m.display_name}</option>)}
    </select>
    <small>{selected.recommended_role} · {Math.round(selected.context_window/1024)}k ctx · {selected.supports_tools?'Tools':'Solo texto'} {source.rpm_hint?' · ~'+source.rpm_hint+' RPM':''}</small>
    {keys.map(k=><div key={k.id} className="row gap-2"><KeyRound size={14}/><span className="truncate">{k.label}</span>
      <button className="ml-auto" title="Eliminar clave y sus miembros" onClick={()=>{if(confirm('¿Eliminar la clave y sus miembros de todos los pools?'))void save('delete_free_provider_key',{keyId:k.id})}}><Trash2 size={14}/></button></div>)}
    {blocked?<small>OnyxHarness Pro permite apilar más claves de {source.name}.</small>:<>
      <input type="password" autoComplete="off" placeholder={source.id==='cloudflare_ai'?'Account ID:API Token':'API Key'} aria-label={'API Key '+source.name} value={key} onChange={e=>{setKey(e.target.value);display('')}}/>
      <input placeholder={'Etiqueta opcional · Key #'+(keys.length+1)} value={label} onChange={e=>setLabel(e.target.value)}/>
      <div className="row gap-2">
        <button className="secondary" disabled={!key.trim()||testing} onClick={check}>{testing?'Probando…':'Probar'}</button>
        <button className="primary flex-1" disabled={!key.trim()||testing} onClick={async()=>{
          await save('save_free_provider_key',{providerId:source.id,apiKey:key,label})
          setKey('');setLabel('')
        }}>Guardar clave</button>
      </div>
    </>}
    {result&&<small role="status" className={result.endsWith('✓')?'ok':'fail'}>{result}</small>}
  </article>
}

function Builder({cfg,save}:{cfg:Config;save:Save}){
  const {keys,pools}=cfg.catalog
  const [name,choose]=useState('Free Pool')
  const [notice,warn]=useState('')
  const [models,input]=useState<Record<string,string>>({})
  const {snapshot,status}=useHealth(cfg)
  const pool=pools.find(p=>p.name===name)??pools[0]
  const accounts=cfg.providers.filter(p=>p.available&&(p.oauth||p.format==='ollama'))
  const saveAll=(next:Pool[])=>save('save_provider_pools',{pools:next})
  function update(members:Member[],strategy=pool.strategy){
    warn('')
    if(!cfg.pro && members.length>3){warn('OnyxHarness Pro desbloquea miembros ilimitados. Free admite tres.');return}
    const next={...pool,strategy,members:members.map((m,priority)=>({...m,priority}))}
    void saveAll(pools.map(p=>p.name===pool.name?next:p))
  }
  function move(i:number,by:number){
    const order=pool.members.slice()
    const [item]=order.splice(i,1)
    order.splice(i+by,0,item)
    update(order)
  }
  function choice(provider_id:string,key_id:string,model_id:string,title:string){
    const match=pool.members.find(m=>m.key_id===key_id&&m.provider_id===provider_id&&m.model_id===model_id)
    return <label className="candidate" key={JSON.stringify([provider_id,key_id,model_id])}>
      <input type="checkbox" checked={!!match} onChange={()=>update(match?pool.members.filter(m=>m!==match):
        [...pool.members,{id:crypto.randomUUID(),provider_id,key_id,model_id,enabled:true,priority:pool.members.length}])}/>
      {title}
    </label>
  }
  return <>
    <div className="row gap-2">
      <select aria-label="Pool" value={pool.name} onChange={e=>choose(e.target.value)}>{pools.map(p=><option key={p.name} value={p.name}>⚡ {p.name}</option>)}</select>
      <button className="secondary shrink-0" onClick={()=>{
        if(!cfg.pro){warn('OnyxHarness Pro permite crear pools ilimitados y consultar la telemetría de cada miembro.');return}
        const name=prompt('Nombre del pool')?.trim()
        if(name){void saveAll([...pools,{name,strategy:'Cascade',live_stream:true,members:[]}]);choose(name)}
      }}><Plus size={14}/> Nuevo Pool</button>
      {pool!==pools[0]&&<button title="Eliminar pool" disabled={cfg.roles.includes(pool.name)} onClick={()=>{if(confirm('¿Eliminar '+pool.name+'?'))void saveAll(pools.filter(p=>p!==pool))}}><Trash2 size={15}/></button>}
    </div>
    <div className="row gap-3">
      <select aria-label="Estrategia" value={pool.strategy} onChange={e=>update(pool.members,e.target.value)}>
        <option value="Cascade">Cascada</option><option value="RoundRobin">Rotación</option>
        <option value="SmartContextAndTools">Auto por Contexto/Tools</option>
      </select>
      <button className="primary shrink-0" disabled={!pool.members.some(m=>m.enabled)} onClick={()=>save('select_provider',{name:pool.name})}>Usar en ambos roles</button>
    </div>
    <label className="delivery-mode">
      <span>Entrega de la respuesta</span>
      <select value={pool.live_stream?'live':'complete'} onChange={event=>{
        const live_stream=event.target.value==='live'
        void saveAll(pools.map(p=>p.name===pool.name?{...p,live_stream}:p))
      }}>
        <option value="live">Streaming en tiempo real</option>
        <option value="complete">Respuesta completa</option>
      </select>
      <small>{pool.live_stream
        ? 'El texto se muestra al llegar. Si cambia el proveedor, se corrige solo el borrador de la respuesta actual.'
        : 'El texto se muestra cuando un proveedor termina correctamente.'}</small>
    </label>
    {notice&&<div className="upgrade">{notice}</div>}
    <div className="pool-order">
    {pool.members.map((m,i)=>{
      const source=cfg.free_providers.find(p=>p.id===m.provider_id)
      const stats=snapshot?.stats?.[m.id]
      const state=status(m.id)
      return <div key={m.id} className="pool-row">
        <input aria-label="Activar miembro" type="checkbox" checked={m.enabled} onChange={()=>update(pool.members.map(item=>item===m?{...m,enabled:!m.enabled}:item))}/>
        <div className="flex-1 min-w-0"><strong>{source?.name??m.provider_id} · {keys.find(k=>k.id===m.key_id)?.label??'Local / OAuth'}</strong>
          <small>{m.model_id}</small>
          {cfg.pro && stats&&<small>{stats.requests} peticiones · {stats.cooldowns} pausas · {stats.lat_ms} ms</small>}
        </div>
        <small title={snapshot?.health[m.id]?.reason} className={!m.enabled?'':state==='Activo'?'ok':'fail'}>{m.enabled?state:'Desactivado'}</small>
        <button title="Subir" disabled={!i} onClick={()=>move(i,-1)}><ArrowUp size={15}/></button>
        <button title="Bajar" disabled={i===pool.members.length-1} onClick={()=>move(i,1)}><ArrowDown size={15}/></button>
        <button title="Quitar miembro" onClick={()=>update(pool.members.filter(item=>item!==m))}><Trash2 size={15}/></button>
      </div>
    })}
    </div>
    <strong>Modelos disponibles · {pool.members.length}{!cfg.pro?' / 3':''}</strong>
    {!keys.length&&!accounts.length&&<small>Guarda una clave en el catálogo o conecta ChatGPT, Claude u Ollama.</small>}
    <div className="pool-grid">
      {keys.map(k=>{
        const p=cfg.free_providers.find(x=>x.id===k.provider_id)
        return p&&<article key={k.id}><strong>{p.name} · {k.label}</strong>
          {p.models.map(m=>choice(p.id,k.id,m.model_id,m.display_name))}
        </article>
      })}
      {accounts.map(p=><article key={p.name}><strong>{p.name}</strong>
        <input placeholder="ID de modelo" value={models[p.name]??''} onChange={e=>input({...models,[p.name]:e.target.value})}/>
        {models[p.name]?.trim()&&choice(p.name,'',models[p.name].trim(),models[p.name].trim())}
      </article>)}
    </div>
  </>
}

export function Pools({cfg,save,error}:Props&{error:string}){
  const [tab,set]=useState('')
  const [role,filter]=useState('')
  const [query,search]=useState('')
  if(!cfg.catalog)return null
  const list=cfg.free_providers.map(p=>({...p,models:p.models.filter(m=>
    (!role||m.recommended_role===role||m.recommended_role==='Both')&&
    [p.name,m.display_name,m.model_id].join(' ').toLowerCase().includes(query.toLowerCase().trim()))})).filter(p=>p.models.length)
  return <>
    <button className="secondary" onClick={()=>set('catalog')}><Zap size={16}/> Free Providers & Pools</button>
    {tab&&<Modal title="Free Providers & Pools" close={()=>set('')}>
      <div className="pool-panel stack">
        <nav>{[['catalog','Catálogo Gratuito'],['pools','Free Pool & Pools']].map(([id,title])=>
          <button key={id} aria-pressed={tab===id} onClick={()=>set(id)}>{title}</button>)}</nav>
        {error&&<p role="alert" className="fail">{error}</p>}
        {tab==='catalog'?<>
          <div className="row gap-2"><Search size={16}/><input aria-label="Buscar proveedor o modelo" placeholder="Buscar proveedor o modelo" value={query} onChange={e=>search(e.target.value)}/>
            <select aria-label="Rol" value={role} onChange={e=>filter(e.target.value)}><option value="">Todos</option><option>Explorer</option><option>Architect</option></select>
          </div>
          <small>Cuotas orientativas. Comprueba el plan y el modelo antes de usarlos. Probar envía una petición breve.</small>
          {!list.length&&<small>Sin coincidencias</small>}
          <div className="pool-grid">{list.map(p=><Card key={p.id} source={p} models={p.models} cfg={cfg} save={save}/>)}</div>
        </>:<Builder cfg={cfg} save={save}/>}
      </div>
    </Modal>}
  </>
}
