import { desktop, rpc } from './bridge'

export type Page = { id: number; url: string; title: string; icon: string }
type Session = { tabs: Page[]; activeTabId: number }
type SavedSession = { tabs: (Omit<Page, 'icon'> & { favicon: string })[]; activeTabId: number }
const empty: Session = { tabs: [], activeTabId: 0 }
export const tabMime = 'application/x-onyx-browser-tab'

function without(session: Session, id: number): Session {
  const index = session.tabs.findIndex(tab => tab.id === id)
  const tabs = session.tabs.filter(tab => tab.id !== id)
  const neighbor = tabs[index] ?? tabs[index - 1]
  return { tabs, activeTabId: session.activeTabId === id ? neighbor?.id ?? 0 : session.activeTabId }
}

// Native callbacks identify a tab, even after it has moved or its chat is hidden.
export class BrowserSessions {
  private sessions = new Map<string, Session>()
  private owners = new Map<number, string>()
  private serial = 0
  private loading?: Promise<void>
  private writes = Promise.resolve()
  private ready = !desktop

  constructor(private redraw: () => void, private report: (error: string) => void) {}

  async load() {
    if (this.ready) return
    this.loading ??= rpc<Record<string, SavedSession>>('load_chat_browser_state').then(records => {
      for (const [chat, state] of Object.entries(records)) {
        const tabs = state.tabs.map(({ favicon, ...item }) => {
          this.serial = Math.max(this.serial, item.id)
          this.owners.set(item.id, chat)
          return { ...item, icon: favicon }
        })
        this.sessions.set(chat, { ...state, tabs })
      }
      this.ready = true
      this.redraw()
    }).catch(error => {
      this.loading = undefined
      throw error
    })
    await this.loading
  }

  get(chat: string) { return this.sessions.get(chat) ?? empty }
  ids() { return this.owners.keys() }
  owner(id: number) { return this.owners.get(id) }

  create(url = ''): Page {
    return { id: ++this.serial, url, title: '', icon: '' }
  }

  private commit(changes: [string, Session][]) {
    if (!this.ready) {
      this.report('No se pudieron leer las pestañas. Se ha conservado el archivo original.')
      return Promise.resolve()
    }
    for (const [chat] of changes) {
      for (const tab of this.get(chat).tabs) this.owners.delete(tab.id)
    }
    for (const [chat, session] of changes) {
      this.sessions.set(chat, session)
      for (const tab of session.tabs) this.owners.set(tab.id, chat)
    }
    this.redraw()
    if (!desktop) return Promise.resolve()
    const sessions = Object.fromEntries(Array.from(this.sessions, ([chat, state]) => [chat, {
      activeTabId: state.activeTabId,
      tabs: state.tabs.map(({ icon, ...tab }) => ({ ...tab, favicon:icon })),
    }]))
    const write = this.writes.then(() => rpc<void>('save_chat_browser_state', { sessions }))
    this.writes = write.then(() => this.report(''), error => this.report(String(error)))
    return write
  }

  replace(chat: string, tabs: Page[], activeTabId: number) {
    void this.commit([[chat, { tabs, activeTabId }]])
  }

  activate(chat: string, id: number) {
    const state = this.get(chat)
    if (state.activeTabId !== id && (!id || this.owner(id) === chat)) this.replace(chat, state.tabs, id)
  }

  add(chat: string, url = '') {
    if (!chat) return
    const next = this.create(url)
    this.replace(chat, [...this.get(chat).tabs, next], next.id)
  }

  update(id: number, patch: Partial<Omit<Page,'id'>>) {
    const chat = this.owner(id)
    if (!chat) return
    const state = this.get(chat)
    const index = state.tabs.findIndex(item => item.id === id)
    const old = state.tabs[index]
    const navigating = patch.url !== undefined && patch.url !== old.url
    const next = { ...old, ...(navigating ? { title:'', icon:'' } : {}), ...patch }
    if (old.title === next.title && old.url === next.url && old.icon === next.icon) return
    const tabs = state.tabs.slice()
    tabs[index] = next
    this.replace(chat, tabs, state.activeTabId)
  }

  remove(chat: string, id: number) {
    if (this.owner(id) === chat) void this.commit([[chat, without(this.get(chat), id)]])
  }

  move(source: string, destination: string, id: number) {
    if (!this.ready || !destination || source === destination || this.owner(id) !== source) return
    const from = this.get(source)
    const tab = from.tabs.find(item => item.id === id)
    if (!tab) return
    const tabs = [...this.get(destination).tabs, tab]
    return this.commit([[source, without(from, id)], [destination, { tabs, activeTabId: id }]])
  }
}
