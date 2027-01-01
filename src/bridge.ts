import { ui } from './i18n'
import { invoke, isTauri } from '@tauri-apps/api/core'
import { listen } from '@tauri-apps/api/event'

export type Provider = {
  name: string
  available: boolean
  has_key: boolean
  oauth?: boolean
  format: string
  base_url: string
}

export type Config = import('./Pools').PoolSettings & {
  ask_approval?: boolean
  stage: 'license' | 'connect' | 'workspace' | 'nda' | 'tour'
  workspace: string
  providers: Provider[]
  roles: [string, string, string, string]
  eula_accepted: boolean
  nda_accepted: boolean
  pro: boolean
  license: string | null
  pro_expires_at?: string | null
  warning: string | null
  savings: [number, number] | null
}

export type Summary = { workspace: string; files: number; languages: string[] }
export type Agreements = { eula: string; nda: string; phrase: string }
export type FileDiff = [string, string]
export type Choice =
  | { action: 'accept' | 'cancel' | 'add' }
  | { action: 'toggle' | 'remove'; value: number }
  | { action: 'value'; value: string }
export type Question = {
  type: 'dialog'
  dialog_id: number
  mode: 'confirm' | 'credential' | 'input' | 'list'
  title: string
  detail: string
  rows: string[]
}
export type AgentPrompt = {
  dialog_id: number
  question: string
  options: string[]
  context: string
}
export type Usage = {
  input: number
  output: number
  cached: number
  partial: boolean
  savings: Config['savings']
}
export type Phase = { files?: string[]; name: string; attempt?: number }
export type HarnessEvent = { task_id: number } & (
  | { type: 'progress'; state: Phase }
  | { type: 'text'; text: string }
  | { type: 'pool_draft'; delta: string | null }
  | Question
  | ({ type: 'ask_user_prompt'; floating: boolean } & AgentPrompt)
  | { type: 'prompt_closed'; dialog_id: number }
  | { type: 'ready'; savings_percent: number | null }
  | { type: 'file_changed'; path: string }
  | { type: 'local_server'; url: string }
  | { type: 'local_output'; text: string }
  | { type: 'checkpoint'; id: string }
  | { type: 'intervention'; detail: string }
  | ({ type: 'usage' } & Usage)
  | { type: 'finished'; success: boolean; workspace?: string | null }
)
export type Turn = {
  id: number
  prompt: string
  text: string
  steps: Phase[]
  done?: boolean
  error?: string
  baseline?: number
  usage?: Usage
  changes?: FileDiff[]
  checkpoint?: string
  undone?: boolean
  restoring?: string
}

export const desktop = isTauri()
export const rpc = <T>(name: string, args?: Record<string, unknown>) => invoke<T>(name, args)
export const subscribe = (receive: (payload: HarnessEvent) => void) =>
  listen<HarnessEvent>('harness-event', e => receive(e.payload))

export function advance(turn: Turn, event: HarnessEvent): Turn {
  switch (event.type) {
    case 'progress':
      return { ...turn, steps: [...turn.steps, event.state] }
    case 'text':
      return { ...turn, text: turn.text + event.text }
    case 'file_changed': {
      const current = turn.steps.at(-1)
      if (!current || current.files?.includes(event.path)) return turn
      const step = { ...current, files: [...(current.files ?? []), event.path] }
      return { ...turn, steps: [...turn.steps.slice(0, -1), step] }
    }
    case 'checkpoint':
      return { ...turn, checkpoint: event.id }
    case 'usage':
      return { ...turn, usage: event }
    case 'intervention':
      return { ...turn, error: event.detail }
    case 'finished':
      return { ...turn, done: event.success }
    default:
      return turn
  }
}

export function projectName(path: string) {
  return path.split(/[\\/]/).filter(Boolean).pop() || ui("Abrir proyecto")
}

export function money(value: number) {
  return (value < 0 ? '−$' : '$') + Math.abs(value).toFixed(2)
}
