import { useEffect, useRef, useState } from 'react'
import { ArrowUp, X } from 'lucide-react'
import { rpc, type AgentPrompt } from './bridge'
import { ui } from './i18n'

export function PromptWindow() {
  const [data, setData] = useState<AgentPrompt>()
  const [error, setError] = useState('')
  useEffect(() => {
    void rpc<AgentPrompt>('agent_prompt_data').then(setData).catch(e => setError(String(e)))
  }, [])
  if (!data) return <div role="status">{error}</div>
  return <PromptCard data={data} send={answer => rpc<void>('answer_agent_prompt', { answer })}/>
}

export function PromptCard({ data, send }: {
  data: AgentPrompt
  send: (answer: string | null) => Promise<void>
}) {
  const [text, setText] = useState('')
  const [error, setError] = useState('')
  const [waiting, setWaiting] = useState(false)
  const sending = useRef(false)
  async function reply(answer: string | null) {
    if (sending.current || answer === '') return
    sending.current = true
    setWaiting(true)
    try { await send(answer) }
    catch (e) {
      sending.current = false
      setError(String(e))
      setWaiting(false)
    }
  }

  return <section role="region" aria-labelledby="agent-question" className="agent-question rounded-2xl">
    <div className="row gap-2 text-xs">
      <span className="agent-live"/>OnyxHarness
      <button className="icon ml-auto" aria-label={ui("Omitir pregunta")} disabled={waiting}
        onClick={() => void reply(null)}><X size={15}/></button>
    </div>
    <div className="question-scroll" aria-live="polite">
      <strong id="agent-question">{data.question}</strong>
      {data.context && <p>{data.context}</p>}
      <div className="flex flex-wrap gap-2">
        {data.options.map((option, i) => <button key={i} disabled={waiting}
          onClick={() => void reply(option)}>{option}</button>)}
      </div>
      {error && <p role="alert">{error}</p>}
    </div>
    <form className="row gap-2" onSubmit={event => {
      event.preventDefault()
      void reply(text.trim())
    }}>
      <input value={text} onChange={event => setText(event.target.value)} maxLength={1500}
        disabled={waiting} autoComplete="off" placeholder={ui("Respuesta rápida")} aria-label={ui("Respuesta rápida")}/>
      <button className="icon" aria-label={ui("Enviar")} disabled={!text.trim() || waiting}><ArrowUp size={18}/></button>
    </form>
  </section>
}
