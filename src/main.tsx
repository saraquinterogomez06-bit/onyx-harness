import { createRoot } from 'react-dom/client'
import '@fontsource-variable/manrope/index.css'
import '@fontsource-variable/jetbrains-mono/index.css'
import './styles.css'
import './split.css'
import { getCurrentWebview } from '@tauri-apps/api/webview'
import { desktop } from './bridge'
import { PromptWindow } from './AgentPrompt'
import App from './App'

createRoot(document.getElementById('root')!).render(
  desktop && getCurrentWebview().label.startsWith('onyx-question-') ? <PromptWindow/> : <App />
)
