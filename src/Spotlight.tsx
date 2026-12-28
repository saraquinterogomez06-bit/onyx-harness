import { ui } from './i18n'
import { useState } from 'react'
import { ArrowRight, CornerDownLeft, Files, Globe, PanelLeft, PanelsTopLeft, Search, Terminal } from 'lucide-react'
import { desktop, rpc } from './bridge'
import type { BrowserState } from './useBrowser'

type Props = {
  web: BrowserState
  visit: (address: string) => void
  folder: () => void
  workspace?: string
}

export function Spotlight({ web, visit, folder, workspace }: Props) {
  const [query, setQuery] = useState('')
  const [open, setOpen] = useState(false)
  const [cursor, setCursor] = useState(-1)
  const [paths, setPaths] = useState<string[]>([])
  const text = query.trim()
  const needle = text.toLowerCase()

  function panel(tab: 'chat' | 'terminal' | 'map') {
    web.select(tab)
    web.collapse(false)
  }

  function indexFiles() {
    setOpen(true)
    if (!desktop || !workspace || paths.length) return
    void rpc<string>('project_map').then(map => {
      setPaths(map.split('\n').filter(line => /^\S/.test(line)))
    }).catch(() => setPaths([]))
  }

  const results = web.recent.filter(site =>
    (site.title + ' ' + site.url).toLowerCase().includes(needle)
  ).slice(0, text ? 4 : 6).map(site => ({
    label: site.title, detail: new URL(site.url).hostname, icon: site.icon,
    Icon: Globe, choose: () => visit(site.url)
  }))
  if (text) {
    for (const path of paths.filter(path => path.toLowerCase().includes(needle)).slice(0, 3)) {
      results.push({ label: path, detail: 'Proyecto', icon: '', Icon: Files,
        choose: () => { web.setFileFilter(path); panel('map'); setOpen(false) } })
    }
    results.unshift({ label: ui("Buscar “") + text + '” en la web', detail: '', icon: '', Icon: Search,
      choose: () => visit('https://www.google.com/search?q=' + encodeURIComponent(text)) })
  }

  return <div className="spotlight">
    <div className="search-area" onBlur={event => {
      if (!event.currentTarget.contains(event.relatedTarget)) setOpen(false)
    }}>
      <form className="search-pill" onSubmit={event => {
        event.preventDefault()
        if (open && cursor >= 0 && results[cursor]) results[cursor].choose()
        else if (text) visit(text)
      }}>
        <Search size={20}/>
        <input aria-label={ui("Busca archivos o introduce una URL")} placeholder={ui("Busca archivos o introduce una URL")}
          value={query} autoComplete="off" spellCheck={false} onFocus={indexFiles} onClick={() => setOpen(true)}
          onChange={event => { setQuery(event.target.value); setCursor(-1); setOpen(true) }}
          onKeyDown={event => {
            if (event.key === 'Escape') { setOpen(false); setCursor(-1) }
            if (!results.length || !['ArrowUp','ArrowDown'].includes(event.key)) return
            event.preventDefault()
            setOpen(true)
            setCursor(i => event.key === 'ArrowDown' ? (i + 1) % results.length :
              (i <= 0 ? results.length - 1 : i - 1))
          }}/>
        <button aria-label={ui("Ir")} disabled={!text && cursor < 0}><ArrowRight size={17}/></button>
      </form>
      {open && <div className="suggestions" aria-label={ui("Sugerencias")}>
        {!text && <small>{results.length ? ui("Sitios recientes") : ui("Aún no hay sitios recientes")}</small>}
        {results.map(({ label, detail, Icon, icon, choose }, i) =>
          <button key={i} data-focus={cursor === i} onClick={choose} onMouseEnter={() => setCursor(i)}>
            {icon ? <img src={icon} width="16" height="16" alt=""/> : <Icon size={16}/>}
            <span className="truncate">{label}</span>
            {detail ? <small className="truncate">{detail}</small> : <CornerDownLeft size={14}/>}
          </button>)}
      </div>}
    </div>
    <div className="launchers">
      <button onClick={() => panel('chat')}><PanelLeft/>{ui("Chat lateral")}</button>
      <button onClick={() => panel('terminal')}><Terminal/>Terminal</button>
      <button onClick={() => web.add()}><PanelsTopLeft/>{ui("Página")}</button>
      <button onClick={() => {
        if (!workspace) return folder()
        web.setFileFilter('')
        panel('map')
      }}><Files/>{ui("Archivos")}</button>
    </div>
  </div>
}
