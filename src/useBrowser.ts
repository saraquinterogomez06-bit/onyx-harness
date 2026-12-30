import { BrowserSessions, type Page } from './browserSessions'
import { ui } from './i18n'
import { useCallback, useEffect, useRef, useState } from 'react'
import { listen } from '@tauri-apps/api/event'
import { desktop, rpc } from './bridge'

export type Pane = 'chat' | 'diff' | 'map' | 'terminal'
export type Snapshot = { jpeg: string; origin: string }
export const clamp = (n: number) => Math.min(80, Math.max(25, n))
const preference = 'onyx.browser.percent'
export function initialWidth() {
  try {
    const n = Number(localStorage.getItem(preference))
    return Number.isFinite(n) && n > 0 ? clamp(n) : 55
  } catch { return 55 }
}

export function asUrl(input: string) {
  const query = input.trim()
  if (!query) throw new Error(ui("Escribe una búsqueda o una dirección"))
  const direct = /^(?:[a-z][a-z+.-]*:|localhost(?:[/?#]|$)|\[::1\]|[^\s/?#]+\.[^\s/?#]+)/i.test(query)
  const clean = direct && (!/\s/.test(query) || /^https?:\/\//i.test(query)) ? query : 'https://www.google.com/search?q=' + encodeURIComponent(query)
  const url = new URL(/^[a-z]+:\/\//i.test(clean) ? clean :
    (/^(localhost|127\.0\.0\.1|\[::1\])(:|\/|$)/i.test(clean) ? 'http://' : 'https://') + clean)
  if (/^[a-z][a-z+.-]*:(?!\/\/)/i.test(clean) && !/^(?:localhost|127\.0\.0\.1):[0-9]+/i.test(clean)) {
    throw new Error(ui("Solo se admite HTTP o HTTPS"))
  }
  if (!['http:', 'https:'].includes(url.protocol) || url.username || url.password ||
      url.hostname.endsWith('.localhost') || url.port === '1420' && isLocal(url.hostname)) {
    throw new Error(ui("Dirección reservada o protocolo incompatible"))
  }
  return url.href
}

const isLocal = (host: string) => ['localhost','127.0.0.1','[::1]'].includes(host)
export function endpoints(text: string) {
  const found = new Set<string>()
  const pattern = /(?:^|[\s(`"'=<])((?:https?:\/\/)?(?:localhost|127\.0\.0\.1|\[::1\]|0\.0\.0\.0):\d{2,5})(?=[/\s?#),.;"'<>\]`]|$)/gi
  for (const match of text.matchAll(pattern)) {
    try {
      const url = new URL(asUrl(match[1].replace('0.0.0.0','127.0.0.1')))
      if (isLocal(url.hostname) && Number(url.port) >= 1024) found.add(url.href)
    } catch { continue }
    if (found.size >= 8) break
  }
  return Array.from(found)
}

type Action = 'navigate' | 'layout' | 'back' | 'forward' | 'reload' | 'hide' | 'close' | 'location' | 'external' | 'extract' | 'metadata'
type Bounds = { left: number; top: number; width: number; height: number; personal: boolean }
// Zero is the React workspace. Native children always receive positive IDs.
const workspacePage: Page = { id: 0, url: '', title: 'Onyx', icon: '' }
const profileKey = 'onyx.browser.profile'
type Profile = 'personal' | 'guest'
export const googleLogin = 'https://accounts.google.com/'

function initialProfile(): Profile | undefined {
  try {
    if (localStorage.getItem(profileKey) === 'personal') return 'personal'
  } catch { /* Ask again if storage is unavailable. */ }
}

let queue: Promise<void> = Promise.resolve()
let geometry = 0
export function native(tab: number, action: Action, url?: string, area?: Bounds) {
  // Drop superseded rectangles without delaying creation, navigation or close.
  if (action === 'close' || action === 'hide') geometry++
  const ticket = action === 'layout' ? ++geometry : 0
  const job = queue.then(() => {
    if (ticket && ticket !== geometry) return ''
    return rpc<string>('preview', { tab, action, url: url ?? null, area: area ?? null })
  })
  queue = job.then(() => {}, () => {})
  return job
}

const historyKey = 'onyx.browser.recent'
const png = /^data:image\/png;base64,[a-z0-9+/=]{1,12000}$/i
export type Visit = Omit<Page, 'id'>

function recentSites(): Visit[] {
  try {
    const saved: Visit[] = JSON.parse(localStorage.getItem(historyKey) || '[]')
    return saved.filter(item => {
      try {
        return typeof item.title === 'string' && asUrl(item.url) === item.url &&
          (!item.icon || png.test(item.icon))
      } catch { return false }
    }).slice(0, 20)
  } catch { return [] }
}

export function useBrowser(chatId: string) {
  const [, render] = useState(0)
  const [sessionError, setSessionError] = useState('')
  const [sessions] = useState(() => new BrowserSessions(() => render(n => n + 1), setSessionError))
  const activeChat = useRef(chatId)
  activeChat.current = chatId
  const { tabs: sites, activeTabId: selected } = sessions.get(chatId)
  const [tab, select] = useState<Pane>('chat')
  const [fileFilter, setFileFilter] = useState('')
  const [percent, setPercent] = useState(initialWidth)
  const [collapsed, collapse] = useState(true)
  const [profile, setProfile] = useState(initialProfile)
  const [recent, setRecent] = useState(() => profile === 'personal' ? recentSites() : [])
  const [locals, setLocals] = useState<string[]>([])
  const current = sites.find(item => item.id === selected) ?? workspacePage
  const workspace = current.id === workspacePage.id
  // Selecting the workspace and resizing the split must preserve the tab.
  const pages = [workspacePage, ...sites]
  const [mobile, setMobile] = useState(false)
  const target = current.url
  const [problem, setProblem] = useState('')
  const [drag, setDrag] = useState(false)
  const [capturing, setCapturing] = useState(false)
  const sequence = useRef(0)
  const attempts = useRef(new Set<string>())
  const tools = useRef(new Set<string>())
  useEffect(() => {
    sequence.current++
    setFileFilter('')
    tools.current.clear()
    attempts.current.clear()
    setLocals([])
    setProblem('')
    setMobile(false)
    setDrag(false)
    select('chat')
  }, [chatId])

  const change = useCallback((id: number, patch: Partial<Omit<Page,'id'>>) => {
    sessions.update(id, patch)
  }, [sessions])

  const activate = useCallback((id: number) => {
    sessions.activate(activeChat.current, id)
    setDrag(false)
    setProblem('')
    if (!id) select('chat')
  }, [sessions])

  const lastSite = useRef(0)
  useEffect(() => {
    if (current.id) lastSite.current = current.id
  }, [current.id])

  function toggleBrowser() {
    if (!workspace) openWorkspace()
    else if (sites.length) activate(sites.find(site => site.id === lastSite.current)?.id ?? sites[0].id)
    else add()
  }

  function openWorkspace() {
    activate(workspacePage.id)
  }

  const add = useCallback((url = '') => {
    const chat = activeChat.current
    if (!chat) return
    if (!url || !sessions.get(chat).tabs.length) collapse(true)
    sessions.add(chat, url)
    setDrag(false)
    setProblem('')
  }, [sessions])

  function chooseProfile(next: Profile) {
    if (next === profile) return
    // A native child cannot change its data store. Recreate it lazily under the chosen profile.
    if (desktop && (profile || next === 'personal')) {
      for (const id of sessions.ids()) void native(id, 'close').catch(e => setProblem(String(e)))
    }
    setProfile(next)
    setRecent(next === 'personal' ? recentSites() : [])
    try {
      if (next === 'personal') localStorage.setItem(profileKey, next)
      else localStorage.removeItem(profileKey)
    } catch { /* The choice still applies while Onyx is open. */ }
    if (next === 'personal') {
      if (current.url) add(googleLogin)
      else change(current.id, { url: googleLogin })
    }
  }

  function home() {
    if (workspace || !current.url) return
    const replacement = sessions.create()
    sessions.replace(chatId, sites.map(item => item.id === current.id ? replacement : item), replacement.id)
    if (desktop && current.url) void native(current.id, 'close').catch(e => setProblem(String(e)))
    setProblem('')
  }

  function remove(id: number) {
    if (id === workspacePage.id) return
    const index = sites.findIndex(item => item.id === id)
    if (index < 0) return
    if (sites.length === 1) { close(); return }
    if (desktop && sites[index].url) void native(id, 'close').catch(e => setProblem(String(e)))
    sessions.remove(chatId, id)
    setProblem('')
  }

  function close() {
    sequence.current++
    for (const item of sites) if (desktop && item.url) void native(item.id,'close').catch(e => setProblem(String(e)))
    sessions.replace(chatId, [], 0)
    select('chat')
    collapse(true)
    setMobile(false)
  }

  const remember = useCallback((url: string, auto: boolean, explicit = false) => {
    if (!tools.current.has(url)) {
      tools.current.add(url)
      setLocals([...tools.current].slice(-12).reverse())
      if (auto) {
        if (!sessions.get(activeChat.current).tabs.length || explicit || !document.querySelector('.web-slot')) add(url)
      }
    }
  }, [add, sessions])

  const probe = useCallback((text: string) => {
    const turn = sequence.current
    for (const href of endpoints(text)) {
      if (attempts.current.has(href)) continue
      attempts.current.add(href)
      const port = Number(new URL(href).port)
      void (async () => {
        for (const delay of [0, 550, 1700, 3500]) {
          if (delay) await new Promise(resolve => setTimeout(resolve, delay))
          if (turn !== sequence.current || tools.current.has(href)) return
          if (await rpc<boolean>('local_online', { port })) {
            if (turn === sequence.current) remember(href, true)
            return
          }
        }
      })().catch(() => undefined).finally(() => attempts.current.delete(href))
    }
  }, [remember])

  useEffect(() => {
    const save = setTimeout(() => {
      try { localStorage.setItem(preference, String(percent)) } catch { /* private profile */ }
    }, 140)
    return () => clearTimeout(save)
  }, [percent])
  useEffect(() => {
    if (!desktop) return
    const off = ['browser-title','browser-location'].map(name =>
      listen<[string,string]>(name, ({ payload: [label, value] }) => {
        const id = Number(label.split('-').at(-1))
        if (name === 'browser-title') change(id, { title: value })
        else if (/^https?:/.test(value)) change(id, { url: value })
      }))
    off.push(listen<string>('browser-hide', ({payload}) => {
      const session = sessions.get(activeChat.current)
      if (session.activeTabId === Number(payload.split('-').at(-1))) activate(0)
    }))
    off.push(listen<[string,string]>('browser-open', ({payload: [label, url]}) => {
      const owner = sessions.owner(Number(label.split('-').at(-1)))
      if (owner) sessions.add(owner, url)
    }))
    return () => { for (const job of off) void job.then(dispose => dispose()) }
  }, [activate, change, sessions])

  useEffect(() => {
    if (workspace || !target || !desktop || drag) return
    let disposed = false
    let running = false
    const refresh = async () => {
      if (running || document.hidden) return
      running = true
      try {
        const data = JSON.parse(await native(selected, 'metadata'))
        if (!disposed && /^https?:/.test(data.url)) {
          const icon = typeof data.icon === 'string' && png.test(data.icon) ? data.icon : ''
          change(selected, { url: data.url, title: String(data.title || '').slice(0,200), icon })
        }
      } catch { /* navigating */ }
      finally { running = false }
    }
    const first = window.setTimeout(refresh, 450)
    const timer = window.setInterval(refresh, 1800)
    return () => { disposed = true; clearTimeout(first); clearInterval(timer) }
  }, [workspace, selected, target, drag, change])

  useEffect(() => {
    if (profile !== 'personal' || !target || (!current.title && !current.icon)) return
    const url = new URL(target)
    if (url.hostname === 'accounts.google.com') return
    url.hash = ''
    // Do not store query strings that may contain tokens.
    if (url.search) return
    setRecent(previous => {
      const match = previous.find(item => item.url === url.href)
      const visit = { url: url.href, title: current.title || match?.title || url.hostname,
        icon: current.icon || match?.icon || '' }
      return [visit, ...previous.filter(item => item.url !== visit.url)].slice(0, 20)
    })
  }, [profile, target, current.title, current.icon])

  useEffect(() => {
    if (profile !== 'personal') return
    try { localStorage.setItem(historyKey, JSON.stringify(recent)) }
    catch { /* History remains available for this session. */ }
  }, [profile, recent])

  function reset() {
    sequence.current++
    setFileFilter('')
    tools.current.clear()
    setLocals([])
  }
  const effectiveProfile: Profile | undefined = profile ?? (target ? 'guest' : undefined)
  return { sessions, sessionError, profile: effectiveProfile, chooseProfile, fileFilter, setFileFilter, show:add, close, reset, tab, select, percent, setPercent, locals, target, location: target,
    pages, current, workspace, openWorkspace, toggleBrowser, recent, mobile, setMobile, activate, remove, home, add, change, collapsed, collapse, problem, setProblem, drag,
    setDrag, remember, probe, capturing, setCapturing }
}
export type BrowserState = ReturnType<typeof useBrowser>
