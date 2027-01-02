import { ui } from './i18n'
import type { Turn } from './bridge'

export type Chat = { id: string; workspace: string; updated: number; turns: Turn[] }
export const blank = (workspace: string): Chat => ({
  id: crypto.randomUUID(), workspace, updated: Date.now(), turns: []
})

// Only prepare editable text. Tool output and credentials stay out of the draft.
export function recoveryDraft(turn: Turn, es: boolean) {
  const files = [...new Set(turn.steps.flatMap(step => step.files ?? []))]
  const lines = [
    es ? 'Revisa el estado actual y continúa solo el trabajo pendiente. Antes de repetir una acción, comprueba su resultado y pregúntame si hay dudas.'
       : 'Check the current state and continue only unfinished work. Verify earlier actions before repeating them and ask me if the outcome is uncertain.',
  ]
  if (files.length) {
    lines.push((es ? 'Archivos a revisar' : 'Files to check') + '\n' + files.slice(0, 12).map(path => '- ' + path).join('\n'))
  }
  lines.push((es ? 'Solicitud original' : 'Original request') + '\n' + turn.prompt)
  return lines.join('\n\n')
}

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
