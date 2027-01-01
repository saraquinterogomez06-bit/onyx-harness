import { useState } from 'react'
import { ChevronRight, Download, Undo2 } from 'lucide-react'
import { rpc, type Config, type Turn } from './bridge'
import { ui } from './i18n'
import type { Save } from './Panels'
import { Mark } from './Landscape'

export function needsProvider(config: Config) {
  return !config.providers.some(provider => {
    if (!provider.available) return false
    const assigned = config.roles[0] === provider.name || config.roles[2] === provider.name
    return (provider.format === "pool" && assigned) || provider.oauth || provider.has_key || (provider.format === 'ollama' && assigned)
  })
}

export function QuickStart({ save, configure, busy }: { save: Save; configure: () => void; busy: boolean }) {
  return <div className="welcome">
    <section className="quick-start">
      <Mark size={36}/>
      <h2>OnyxHarness</h2>
      {['ChatGPT', 'Claude'].map(provider =>
        <button key={provider} disabled={busy} className="secondary"
          onClick={() => save('start_oauth_login', { provider })}>
          Sign in with {provider}
        </button>)}
      <button className="secondary" disabled={busy} onClick={configure}>Configure Free API / Ollama</button>
    </section>
  </div>
}

export function ChangedFiles({ turn, busy, undo }: { turn: Turn; busy: boolean; undo: () => void }) {
  const files = turn.changes
  if (!files?.length) return null
  return <div className="changed-files">
    <details>
      <summary className="row gap-2"><ChevronRight size={14}/>{files.length} {ui(files.length === 1 ? 'archivo modificado' : 'archivos modificados')}</summary>
      <ul>{files.map(([path]) => <li key={path} title={path}>{path}</li>)}</ul>
    </details>
    <button disabled={busy} className="row gap-1" onClick={undo}><Undo2 size={13}/>/undo</button>
  </div>
}

export function ExportChat({ turns, report }: { turns: Turn[]; report: (status: string) => void }) {
  const [saving, setSaving] = useState(false)
  const label = ui('Exportar chat a Markdown')
  async function save() {
    const markdown = turns.map(turn => [
      '## ' + ui('Usuario'), turn.prompt, '## OnyxHarness', turn.text, turn.error,
      turn.undone && ui('Restaurado'),
      ...(turn.changes ?? []).map(([path, patch]) => '### ' + path + '\n\n' +
        patch.split('\n').map(line => '    ' + line).join('\n')),
    ].filter(Boolean).join('\n\n')).join('\n\n---\n\n')
    setSaving(true)
    try {
      if (await rpc<boolean>('export_chat', { markdown: '# OnyxHarness\n\n' + markdown + '\n' })) {
        report(ui('Chat exportado'))
      }
    } catch (e) { report(String(e)) }
    finally { setSaving(false) }
  }
  return <button className="icon" title={label} aria-label={label} disabled={saving || !turns.length} onClick={save}>
    <Download/>
  </button>
}
