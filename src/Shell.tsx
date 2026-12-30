import { useEffect, useRef, useState } from 'react'
import { listen } from '@tauri-apps/api/event'
import { Terminal } from '@xterm/xterm'
import { FitAddon } from '@xterm/addon-fit'
import '@xterm/xterm/css/xterm.css'
import { X, Copy, ClipboardPaste } from 'lucide-react'
import { rpc } from './bridge'
import { ui } from './i18n'
import { streamParser } from './terminalProtocol'

export function Shell({workspace, visible, busy, send, close}:{
  workspace:string; visible:boolean; busy:boolean; send:(text:string)=>void; close:()=>void
}) {
  const box = useRef<HTMLDivElement>(null)
  const instance = useRef<Terminal>()
  const [problem, fail] = useState('')
  const [fix, offer] = useState<string>()
  useEffect(()=>{
    const node=box.current!
    const terminal = new Terminal({theme:{background:'#171717',foreground:'#ececec'},fontFamily:'"JetBrains Mono Variable",monospace',
      fontSize:12,scrollback:5000,cursorBlink:true,allowProposedApi:false})
    instance.current=terminal
    const fit = new FitAddon()
    terminal.loadAddon(fit)
    terminal.open(node)
    fit.fit()
    const client=crypto.randomUUID()
    let ended=false
    let id:number|undefined
    let stop:(()=>void)|undefined
    let consume:((s:string)=>void)|undefined
    const queue: number[][]=[]
    const decoder=new TextDecoder()
    function output(bytes:number[]) {
      if (!bytes.length) {
        terminal.writeln('\r\n'+ui('Sesión finalizada'))
        return
      }
      consume?.(decoder.decode(Uint8Array.from(bytes),{stream:true}))
    }
    const observer=new ResizeObserver(()=>{
      if (node.clientWidth && node.clientHeight) fit.fit()
    })
    observer.observe(node)
    terminal.onResize(({cols,rows})=>{
      if (id) void rpc('resize_terminal',{id,cols,rows}).catch(e=>fail(String(e)))
    })
    let writes = Promise.resolve()
    terminal.onData(data=>{
      if(!id) return
      offer(undefined)
      writes=writes.then(async()=>{
        if(!ended) await rpc('terminal_input',{id,data})
      }).catch(e=>fail(String(e)))
    })
    terminal.attachCustomKeyEventHandler(e=>{
      if(e.type==='keydown' && e.ctrlKey && e.code==='KeyC' && terminal.hasSelection()){
        e.preventDefault()
        void navigator.clipboard.writeText(terminal.getSelection())
        return false
      }
      return true
    })
    async function open() {
      stop = await listen<[string,number,number[]]>('pty-data',event=>{
        const [owner,sid,bytes]=event.payload
        if(ended || owner!==client) return
        if(id===undefined) queue.push(bytes)
        else if(sid===id) output(bytes)
      })
      if(ended) {stop();return}
      const [sid,marker]=await rpc<[number,string]>('open_terminal',{workspace,client,cols:terminal.cols,rows:terminal.rows})
      if(ended) {await rpc('close_terminal',{id:sid});return}
      id=sid
      consume=streamParser(marker,data=>terminal.write(data),offer)
      queue.splice(0).forEach(output)
      await rpc('resize_terminal',{id,cols:terminal.cols,rows:terminal.rows})
    }
    open().catch(e=>{if(!ended)fail(String(e))})
    return ()=>{
      ended=true
      stop?.()
      if(id) void rpc('close_terminal',{id})
      observer.disconnect()
      terminal.dispose()
    }
  },[workspace])
  useEffect(()=>{ if(visible) instance.current?.focus() },[visible])
  return <section className="pty" hidden={!visible}>
    <div className="shell-head">
      <span title={workspace}>{problem || workspace}</span>
      <button title={ui("Copiar")} onClick={()=>void navigator.clipboard.writeText(instance.current?.getSelection() || '').catch(e=>fail(String(e)))}><Copy size={14}/></button>
      <button title={ui("Pegar")} onClick={()=>void navigator.clipboard.readText().then(s=>instance.current?.paste(s)).catch(e=>fail(String(e)))}><ClipboardPaste size={14}/></button>
      <button title={ui("Cerrar sesión de terminal")} onClick={close}><X size={15}/></button>
    </div>
    <div className="pty-screen" ref={box}/>
    {fix && <button className="fix-chat" disabled={busy} onClick={()=>{send(fix);offer(undefined)}}>✨ Fix in Chat</button>}
  </section>
}
