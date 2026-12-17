// Hand-off page the desktop app opens in the system browser:
//   /desktop-login?port=<loopback port>&state=<csrf state>&challenge=<PKCE S256>
// After the user signs in, it issues a one-time code and redirects to the
// app's loopback listener at http://127.0.0.1:<port>/callback.

import { useEffect, useMemo, useState } from 'react'
import { Link, useLocation, useSearchParams } from 'react-router-dom'
import { callFunction, formatDate, getAccountStatus, type AccountStatus } from '../lib/supabase'

const TOKEN = /^[A-Za-z0-9_-]{16,128}$/

export default function DesktopLoginPage() {
  const [params] = useSearchParams()
  const location = useLocation()
  const port = Number(params.get('port'))
  const state = params.get('state') ?? ''
  const challenge = params.get('challenge') ?? ''
  const valid = useMemo(
    () => Number.isInteger(port) && port >= 1024 && port <= 65535 && TOKEN.test(state) && /^[A-Za-z0-9_-]{43}$/.test(challenge),
    [port, state, challenge],
  )
  const [account, setAccount] = useState<AccountStatus | null>(null)
  const [phase, setPhase] = useState<'loading' | 'choose' | 'redirecting' | 'done' | 'error'>('loading')

  useEffect(() => {
    if (!valid) { setPhase('error'); return }
    getAccountStatus()
      .then(a => { setAccount(a); setPhase('choose') })
      .catch(() => setPhase('error'))
  }, [valid])

  const continueToApp = async () => {
    setPhase('redirecting')
    try {
      const { code } = await callFunction<{ code: string }>('desktop-authorize', { code_challenge: challenge })
      const target = new URL(`http://127.0.0.1:${port}/callback`)
      target.searchParams.set('code', code)
      target.searchParams.set('state', state)
      window.location.replace(target.toString())
      setTimeout(() => setPhase('done'), 1500)
    } catch {
      setPhase('error')
    }
  }

  // Signed-in users with access go straight back to the app.
  useEffect(() => {
    if (phase === 'choose' && account?.entitlement.entitled) void continueToApp()
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [phase, account])

  if (phase === 'error') {
    return (
      <div className="card narrow">
        <h1>Sign-in link expired</h1>
        <p>Go back to StatSEM and click <strong>Sign in</strong> again.</p>
      </div>
    )
  }
  if (phase === 'done') {
    return (
      <div className="card narrow">
        <h1>You're signed in</h1>
        <p>Return to the StatSEM app. You can close this tab.</p>
      </div>
    )
  }
  if (phase === 'choose' && account && !account.entitlement.entitled) {
    const e = account.entitlement
    const here = encodeURIComponent(location.pathname + location.search)
    return (
      <div className="card narrow">
        <h1>{e.reason === 'expired' ? 'Your access has ended' : 'Choose a plan'}</h1>
        <p>
          {e.reason === 'expired'
            ? `Your ${e.plan === 'trial' ? 'free trial' : 'subscription'} ended on ${formatDate(e.endedAt)}. Subscribe to keep using StatSEM.`
            : 'Subscribe to start using StatSEM.'}
        </p>
        <Link className="btn wide" to={`/pricing?next=${here}`}>See plans</Link>
        <button className="btn secondary wide" onClick={continueToApp}>Continue to the app without a plan</button>
      </div>
    )
  }
  return <div className="card narrow"><p className="muted">Signing you in to StatSEM…</p></div>
}
