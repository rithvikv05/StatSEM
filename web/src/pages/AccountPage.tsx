import { useCallback, useEffect, useState } from 'react'
import { Link, useSearchParams } from 'react-router-dom'
import { callFunction, formatDate, getAccountStatus, supabase, type AccountStatus } from '../lib/supabase'

function planLabel(plan: string | null | undefined) {
  return plan === 'monthly' ? 'Monthly' : plan === 'yearly' ? 'Yearly' : plan === 'trial' ? 'Free trial' : 'No plan'
}

export default function AccountPage() {
  const [params] = useSearchParams()
  const [status, setStatus] = useState<AccountStatus | null>(null)
  const [error, setError] = useState('')
  const [busy, setBusy] = useState(false)

  const load = useCallback(() => {
    getAccountStatus().then(setStatus).catch(() => setError('Could not load your account. Please refresh.'))
  }, [])
  useEffect(load, [load])

  // Right after checkout the webhook may still be on its way: poll briefly.
  useEffect(() => {
    if (!params.get('welcome')) return
    const timer = setInterval(load, 3000)
    const stop = setTimeout(() => clearInterval(timer), 30000)
    return () => { clearInterval(timer); clearTimeout(stop) }
  }, [params, load])

  const cancel = async () => {
    if (!confirm('Cancel your subscription? You keep access until the end of the current billing period.')) return
    setBusy(true)
    try { await callFunction('cancel-subscription'); load() } catch { setError('Could not cancel. Please try again.') }
    setBusy(false)
  }

  const revoke = async (deviceId: string, name: string) => {
    if (!confirm(`Sign out "${name}"? StatSEM on that computer will ask to sign in again.`)) return
    try { await callFunction('account', { action: 'revoke_device', device_id: deviceId }); load() } catch { setError('Could not sign out that device.') }
  }

  if (!status) return <div className="card">{error ? <p className="error">{error}</p> : <p className="muted">Loading…</p>}</div>

  const e = status.entitlement
  const isPaid = e.entitled && e.plan !== 'trial'
  const downloads = [
    ['macOS', import.meta.env.VITE_DOWNLOAD_MAC],
    ['Windows', import.meta.env.VITE_DOWNLOAD_WINDOWS],
  ].filter(([, url]) => url)

  return (
    <div className="stack">
      {params.get('welcome') && isPaid && <div className="notice success">Thanks! Your subscription is active. Open StatSEM and click “Check again” if it is already open.</div>}
      {error && <p className="error">{error}</p>}

      <div className="card">
        <h2>Subscription</h2>
        <p className="muted">{status.email}</p>
        <div className="row">
          <div>
            <p className="big">{planLabel(e.plan)}</p>
            {e.entitled ? (
              <p>
                {e.status === 'trialing' && <>Trial ends on <strong>{formatDate(e.entitledUntil)}</strong></>}
                {e.status === 'active' && <>Renews on <strong>{formatDate(e.paidUntil ?? e.entitledUntil)}</strong></>}
                {e.status === 'cancelled' && <>Cancelled. Access until <strong>{formatDate(e.entitledUntil)}</strong></>}
                {e.status === 'past_due' && <span className="error">Your last payment failed. Razorpay will retry; update your payment method, or access stops on {formatDate(e.entitledUntil)}.</span>}
              </p>
            ) : (
              <p className="error">{e.reason === 'expired' ? `Ended on ${formatDate(e.endedAt)}.` : 'You do not have a plan yet.'}</p>
            )}
          </div>
          <div className="actions">
            {(!isPaid || (e.entitled && e.status === 'cancelled')) && <Link className="btn" to="/pricing">{isPaid ? 'Resubscribe' : 'Choose a plan'}</Link>}
            {isPaid && e.entitled && e.status !== 'cancelled' && <button className="btn secondary" disabled={busy} onClick={cancel}>Cancel subscription</button>}
          </div>
        </div>
      </div>

      <div className="card">
        <h2>Computers ({status.devices.length}/{status.max_devices})</h2>
        {status.devices.length === 0 ? <p className="muted">StatSEM is not signed in on any computer yet.</p> : (
          <table>
            <thead><tr><th>Name</th><th>System</th><th>Last used</th><th /></tr></thead>
            <tbody>
              {status.devices.map(d => (
                <tr key={d.id}>
                  <td>{d.name}</td>
                  <td>{d.platform}</td>
                  <td>{new Date(d.last_seen_at).toLocaleString()}</td>
                  <td><button className="link" onClick={() => revoke(d.id, d.name)}>Sign out</button></td>
                </tr>
              ))}
            </tbody>
          </table>
        )}
      </div>

      {downloads.length > 0 && (
        <div className="card">
          <h2>Download StatSEM</h2>
          <div className="actions">{downloads.map(([name, url]) => <a key={name} className="btn secondary" href={url}>{name}</a>)}</div>
        </div>
      )}

      <p className="center"><button className="link" onClick={() => supabase.auth.signOut({ scope: 'local' })}>Sign out of the website</button></p>
    </div>
  )
}
