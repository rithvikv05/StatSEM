import { useState } from 'react'
import { useNavigate, useSearchParams } from 'react-router-dom'
import { useAuth } from '../lib/auth'
import { callFunction, safeNext, type Plan } from '../lib/supabase'

declare global {
  interface Window {
    Razorpay?: new (options: Record<string, unknown>) => { open: () => void; on: (event: string, cb: (r: unknown) => void) => void }
  }
}

function loadCheckout(): Promise<void> {
  if (window.Razorpay) return Promise.resolve()
  return new Promise((resolve, reject) => {
    const script = document.createElement('script')
    script.src = 'https://checkout.razorpay.com/v1/checkout.js'
    script.onload = () => resolve()
    script.onerror = () => reject(new Error('Could not load Razorpay Checkout'))
    document.body.appendChild(script)
  })
}

const PLANS: Array<{ id: Plan; name: string; price: string; period: string; note?: string }> = [
  { id: 'monthly', name: 'Monthly', price: import.meta.env.VITE_PRICE_MONTHLY ?? '', period: 'per month' },
  { id: 'yearly', name: 'Yearly', price: import.meta.env.VITE_PRICE_YEARLY ?? '', period: 'per year', note: 'Best value' },
]

const ERRORS: Record<string, string> = {
  already_subscribed: 'You already have an active subscription. Manage it from your account page.',
  unauthorized: 'Please sign in again.',
}

export default function PricingPage() {
  const { session } = useAuth()
  const navigate = useNavigate()
  const [params] = useSearchParams()
  const next = safeNext(params.get('next'), '/account?welcome=1')
  const [busy, setBusy] = useState<Plan | null>(null)
  const [error, setError] = useState('')

  const subscribe = async (plan: Plan) => {
    if (!session) {
      navigate(`/signup?next=${encodeURIComponent(`/pricing${window.location.search}`)}`)
      return
    }
    setBusy(plan)
    setError('')
    try {
      await loadCheckout()
      const { subscription_id, key_id, email } = await callFunction<{ subscription_id: string; key_id: string; email: string }>(
        'create-subscription', { plan },
      )
      const checkout = new window.Razorpay!({
        key: key_id,
        subscription_id,
        name: 'StatSEM',
        description: `StatSEM ${plan === 'monthly' ? 'Monthly' : 'Yearly'} subscription`,
        prefill: { email },
        theme: { color: '#2563eb' },
        handler: async (response: Record<string, string>) => {
          try {
            await callFunction('confirm-subscription', response)
          } catch {
            // The webhook will still activate the subscription shortly.
          }
          navigate(next, { replace: true })
        },
        modal: { ondismiss: () => setBusy(null) },
      })
      checkout.on('payment.failed', () => setError('The payment did not go through. Please try again.'))
      checkout.open()
    } catch (e) {
      const code = e instanceof Error ? e.message : String(e)
      setError(ERRORS[code] ?? 'Something went wrong starting checkout. Please try again.')
      setBusy(null)
    }
  }

  return (
    <div>
      <h1 className="center">Choose your plan</h1>
      <p className="center muted">Every new account starts with a 14-day free trial. Cancel any time.</p>
      <div className="plans">
        {PLANS.map(plan => (
          <div key={plan.id} className={`card plan ${plan.note ? 'featured' : ''}`}>
            {plan.note && <span className="badge">{plan.note}</span>}
            <h2>{plan.name}</h2>
            <p className="price">{plan.price}<span className="muted"> {plan.period}</span></p>
            <ul>
              <li>All PLS-SEM and CB-SEM analyses</li>
              <li>Use on up to 2 computers</li>
              <li>Works offline between checks</li>
            </ul>
            <button className="btn wide" disabled={busy !== null} onClick={() => subscribe(plan.id)}>
              {busy === plan.id ? 'Opening checkout…' : `Subscribe ${plan.name.toLowerCase()}`}
            </button>
          </div>
        ))}
      </div>
      {error && <p className="error center">{error}</p>}
    </div>
  )
}
