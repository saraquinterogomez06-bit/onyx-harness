import { ui } from './i18n'
import { useRef, useState } from 'react'
import Markdown from 'react-markdown'
import remarkGfm from 'remark-gfm'
import {
  Check, ChevronDown, ChevronRight, CircleAlert, Copy, FileCode2, FilePenLine,
  GitBranch, Layers, LoaderCircle, Search, ShieldCheck, Undo2, Wrench,
} from 'lucide-react'
import type { Phase, Turn } from './bridge'
import { money } from './bridge'
import { Mark } from './Landscape'

const phases: Record<string, [string, typeof Check]> = {
  creating_checkpoint: ['Guardando punto de control', Layers],
  scouting: ['Explorando', Search],
  drafting: ['Preparando respuesta', FilePenLine],
  applying_patches: ['Parcheando', FilePenLine],
  verifying: ['Verificando', ShieldCheck],
  guarding: ['Comprobando regresiones', ShieldCheck],
  swarming: ['Comparando estrategias', GitBranch],
  self_healing: ['Corrigiendo', Wrench],
  circuit_breaker: ['Corrección detenida', CircleAlert],
}

function PhaseCard({ phase, active, failed }: { phase: Phase; active: boolean; failed: boolean }) {
  const [name, Icon] = phases[phase.name] ?? [phase.name, Layers]
  return <li className={'phase ' + (active ? 'live' : failed ? 'failed' : '')}>
    <Icon size={16}/>
    <div className="min-w-0 flex-1">
      {ui(name)}{phase.attempt && ' · ' + phase.attempt + '/3'}
      {phase.files?.map(path =>
        <code key={path} className="block truncate mt-1 text-[11px] text-muted" title={path}>{path}</code>)}
    </div>
    {active ? <LoaderCircle className="animate-spin ml-auto" size={15}/> :
      failed ? <CircleAlert className="ml-auto" size={15}/> : <Check className="ml-auto text-sage" size={15}/>}
  </li>
}

export function Diff({ path, patch }: { path: string; patch: string }) {
  const lines = patch.replace(/\n$/, '').split('\n')
  const start = lines.findIndex(line => line.startsWith('@@'))
  const count = (sign: string) => lines.filter((line, i) => i >= start && line.startsWith(sign)).length
  return <details className="file">
    <summary className="row gap-2">
      <ChevronRight className="caret" size={15}/><FileCode2 size={16}/>
      <span className="truncate flex-1" title={path}>{path}</span>
      <span className="text-sage">+{count('+')}</span>
      <span className="text-rose-300">−{count('-')}</span>
    </summary>
    {patch ? <pre>{lines.map((line, i) =>
      <span key={i} className={i < start ? 'hidden' : line.startsWith('+') ? 'ins' : line.startsWith('-') ? 'del' :
        line.startsWith('@@') ? 'hunk' : ''}>{line}{'\n'}</span>)}</pre> :
      <p className="p-3 text-muted">{ui("Sin diferencias de contenido.")}</p>}
  </details>
}

function CodeBlock({ children }: { children?: React.ReactNode }) {
  const pre = useRef<HTMLPreElement>(null)
  const [status, setStatus] = useState('Copy')
  return <div className="code-block">
    <button onClick={async () => {
      const code = pre.current?.textContent ?? ''
      try {
        await navigator.clipboard.writeText(code.replace(/\n$/, ''))
        setStatus('Copied ✓')
      } catch { setStatus(ui('Error al copiar')) }
      window.setTimeout(() => setStatus('Copy'), 1800)
    }}>{status}</button>
    <pre ref={pre}>{children}</pre>
  </div>
}

export function ResponseCard({ turn, canUndo, undo, recover }: {
  turn: Turn; canUndo: boolean; undo: () => void; recover?: () => void
}) {
  const [expanded, setExpanded] = useState<boolean>()
  const [copied, setCopied] = useState(false)
  const { steps, text, usage, done, changes } = turn
  const showing = expanded ?? (done === undefined)
  const pending = done === undefined
  const total = usage && usage.input + usage.output
  return <article className="turn">
    <div className="request">{turn.prompt}</div>
    <div className="row gap-2.5 font-bold mb-4"><Mark size={23}/>{ui("OnyxHarness")}
      {pending && <LoaderCircle size={15} className="animate-spin text-onyx"/>}
      {text && <button className="icon ml-auto" title={ui("Copiar respuesta")} onClick={async () => {
        try {
          await navigator.clipboard.writeText(text)
          setCopied(true)
          setTimeout(() => setCopied(false), 1800)
        } catch { setCopied(false) }
      }}>{copied ? <Check/> : <Copy/>}</button>}
    </div>
    {steps.length > 0 && <div className="mb-4">
      <button className="row gap-2 text-muted hover:text-ivory text-xs font-semibold"
        aria-expanded={showing} onClick={() => setExpanded(!showing)}>
        {showing ? <ChevronDown size={16}/> : <ChevronRight size={16}/>}
        {pending ? ui(phases[steps[steps.length - 1].name]?.[0] ?? '') : done ? ui("Proceso completado") : ui("Proceso interrumpido")}
        <span>· {steps.length} {ui("pasos")}</span>
      </button>
      {showing && <ol className="timeline">
        {steps.map((phase, i) => <PhaseCard key={i} phase={phase}
          active={pending && i === steps.length - 1} failed={done === false && i === steps.length - 1}/>)}
      </ol>}
    </div>}
    <div className="prose">
      <Markdown remarkPlugins={[remarkGfm]} components={{
        pre: CodeBlock,
        img: ({alt}) => <span>{alt}</span>,
        a: ({children, href}) => <span title={href} className="text-onyx">{children}</span>
      }}>{text}</Markdown>
    </div>
    {turn.error && <pre className="problem">{turn.error}</pre>}
    {recover && <button className="secondary my-3" onClick={recover}>
      <Undo2 size={15}/>{ui("Preparar continuación")}
    </button>}
    {turn.checkpoint && <section className="diff">
      <div className="row gap-2 px-4 py-3">
        <strong className="mr-auto">{changes ? changes.length === 1 ? '1 archivo modificado' : changes.length + ' archivos modificados' : ui("Cambios de la tarea")}</strong>
        {turn.undone ? <span className="text-sage">{ui("Restaurado")}</span> :
          canUndo && <button className="secondary" onClick={undo}><Undo2 size={15}/>Undo</button>}
      </div>
      {changes?.map(([path, patch]) => <Diff key={path} path={path} patch={patch}/>)}
    </section>}
    {usage?.partial && !total && <p className="usage">{ui("El proveedor no informó del uso de tokens.")}</p>}
    {usage && !!total && <div className="usage" title={ui("Tokens de entrada reutilizados desde la caché del proveedor")}>
      <span className="token-badge">{total.toLocaleString()} tokens</span>
      <span>{usage.partial ? ui("Uso parcial ·") : ''}{usage.input.toLocaleString('es')} {ui("de entrada")}</span>
      <span>{usage.output.toLocaleString('es')} {ui("de salida")}</span>
      {usage.savings && turn.baseline !== undefined &&
        <span className="text-sage">{ui("Ahorro del turno ·")} {money(usage.savings[0] - turn.baseline)}</span>}
      {usage.cached > 0 && <span className="text-sage">
        {usage.cached.toLocaleString('es')} {ui("tokens reutilizados de la caché")}
      </span>}
    </div>}
    {!text && !turn.error && done && <p className="text-muted">{ui("Tarea finalizada.")}</p>}
  </article>
}
