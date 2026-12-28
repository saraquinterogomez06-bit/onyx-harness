import { ui } from './i18n'
import type { Turn } from './bridge'

export type Chat = { id: string; workspace: string; updated: number; turns: Turn[] }
export const blank = (workspace: string): Chat => ({
  id: crypto.randomUUID(), workspace, updated: Date.now(), turns: []
})

let connection: Promise<IDBDatabase> | undefined
function database() {
  if (!connection) connection = new Promise<IDBDatabase>((resolve, reject) => {
    const request = indexedDB.open('onyx.conversations', 1)
    request.onupgradeneeded = () => {
      const chats = request.result.createObjectStore('chats', { keyPath:'id' })
      chats.createIndex('workspace', 'workspace')
    }
    request.onsuccess = () => resolve(request.result)
    request.onerror = () => { connection = undefined; reject(request.error) }
  })
  return connection
}

export async function historyFor(workspace: string): Promise<Chat[]> {
  const db = await database()
  const records = await new Promise<Chat[]>((resolve, reject) => {
    const request = db.transaction('chats').objectStore('chats').index('workspace').getAll(workspace)
    request.onsuccess = () => resolve(request.result)
    request.onerror = () => reject(request.error)
  })
  return records.sort((a,b) => b.updated - a.updated).map(chat => ({
    ...chat,
    turns: chat.turns.map(turn => turn.done === undefined ?
      { ...turn, done:false, error:ui("La aplicación se cerró durante esta tarea.") } : turn)
  }))
}

export async function persist(chat: Chat) {
  const db = await database()
  return new Promise<void>((resolve, reject) => {
    const tx = db.transaction('chats', 'readwrite')
    tx.oncomplete = () => resolve()
    tx.onabort = () => reject(tx.error)
    tx.objectStore('chats').put(chat)
  })
}
