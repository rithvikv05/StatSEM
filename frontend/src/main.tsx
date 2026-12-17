import './shims'
import './assets/fonts/fonts.css'
import { StrictMode } from 'react'
import { createRoot } from 'react-dom/client'
import App from './App.tsx'
import { initializeBackend } from './utils/api.ts'
import { initializeSubscription } from './utils/subscription.ts'
import SubscriptionGate from './components/SubscriptionGate.tsx'
import { startCatalogSync } from './utils/study-catalog.ts'
import { invoke } from '@tauri-apps/api/core'
import './index.css'
import './styles.css'
import './model-canvas.css'
import './results.css'

// External links open in the system browser; the app window never navigates away.
document.addEventListener('click', (event) => {
  const anchor = (event.target as Element | null)?.closest?.('a[href]') as HTMLAnchorElement | null
  if (!anchor) return
  const href = anchor.getAttribute('href') || ''
  if (/^(?:https?:|mailto:)/i.test(href)) {
    event.preventDefault()
    void import('./utils/api.ts').then(({ api }) => api.openExternalUrl(href))
  }
}, true)

// The desktop app supplies its own context menus. Suppress the webview's
// browser menu without stopping propagation to the app's menu handlers.
if ('__TAURI_INTERNALS__' in window) {
  document.addEventListener('contextmenu', (event) => event.preventDefault())
}

const prepareDesktopPlatform = async () => {
  let platform = 'browser'
  if ('__TAURI_INTERNALS__' in window) {
    try {
      platform = await invoke<string>('desktop_platform')
    } catch {
      platform = navigator.platform.toLowerCase().includes('mac') ? 'macos' : 'other'
    }
  }
  document.documentElement.dataset.desktopPlatform = platform
}

Promise.all([initializeBackend(), prepareDesktopPlatform(), initializeSubscription()]).then(() => {
  startCatalogSync()
  createRoot(document.getElementById('root')!).render(
    <StrictMode>
      <SubscriptionGate>
        <App />
      </SubscriptionGate>
    </StrictMode>,
  )
}).catch((error) => {
  document.getElementById('root')!.textContent = `Could not start the Rust backend: ${String(error)}`
})
