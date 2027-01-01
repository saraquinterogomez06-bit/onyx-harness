import { useEffect, useState } from 'react'
import { History, RotateCcw } from 'lucide-react'
import { rpc } from './bridge'
import { useLanguage } from './i18n'

type Point = [string,number,string[]]
type Props = {
  busy:boolean
  restore:(ids:string[])=>void
  report:(message:string)=>void
}

export function ChatActions({busy,restore,report}:Props) {
  const es = useLanguage()==='es'
  const [points,setPoints] = useState<Point[]>()
  const [loading,setLoading] = useState(false)
  useEffect(()=>{ if(busy) setPoints(undefined) },[busy])
  async function history() {
    if(points) return setPoints(undefined)
    setLoading(true)
    try { setPoints(await rpc<Point[]>('recent_checkpoints')) }
    catch(e) { report(String(e)) }
    finally { setLoading(false) }
  }
  return <div className="chat-actions">
    <button aria-expanded={!!points} disabled={busy || loading} onClick={history}><History/> Checkpoints</button>
    {points && !busy && <>
      <button className="history-dismiss" aria-label={es?'Cerrar':'Close'} onClick={()=>setPoints(undefined)}/>
      <section onKeyDown={e=>{if(e.key==='Escape')setPoints(undefined)}}>
        <strong>{es?'Restaurar al estado anterior a cada cambio':'Restore to just before a change'}</strong>
        {!points.length && <p>{es?'Aún no hay ediciones guardadas':'No edits saved yet'}</p>}
        {points.map(([id,time,files],i)=><button key={id} title={files.join('\n')} onClick={()=>{
          setPoints(undefined)
          restore(points.slice(0,i+1).map(([key])=>key))
        }}>
          <time>{new Date(time*1000).toLocaleString(es?'es':'en',{dateStyle:'short',timeStyle:'short'})}</time>
          <span>{files.slice(0,2).join(', ')}{files.length>2 && ' +'+(files.length-2)}</span><RotateCcw/>
        </button>)}
      </section>
    </>}
  </div>
}
