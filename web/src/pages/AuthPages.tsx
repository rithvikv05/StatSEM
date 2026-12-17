import { useState, type FormEvent } from 'react'
import { Link, useNavigate, useSearchParams } from 'react-router-dom'
import { signInWithProvider, type OAuthProvider } from '../lib/auth'
import { safeNext, supabase } from '../lib/supabase'

function ProviderButtons({ next }: { next: string }) {
  const [error, setError] = useState('')
  const go = async (provider: OAuthProvider) => {
    const { error } = await signInWithProvider(provider, next)
    if (error) setError(error.message)
  }
  return (
    <>
      <button type="button" className="btn secondary wide" onClick={() => go('google')}>Continue with Google</button>
      <button type="button" className="btn secondary wide" onClick={() => go('azure')}>Continue with Microsoft</button>
      {error && <p className="error">{error}</p>}
      <div className="divider"><span>or</span></div>
    </>
  )
}

export function LoginPage() {
  const [params] = useSearchParams()
  const next = safeNext(params.get('next'))
  const navigate = useNavigate()
  const [email, setEmail] = useState('')
  const [password, setPassword] = useState('')
  const [error, setError] = useState('')
  const [busy, setBusy] = useState(false)

  const submit = async (event: FormEvent) => {
    event.preventDefault()
    setBusy(true)
    setError('')
    const { error } = await supabase.auth.signInWithPassword({ email, password })
    setBusy(false)
    if (error) setError(error.message)
    else navigate(next, { replace: true })
  }

  return (
    <div className="card narrow">
      <h1>Sign in to StatSEM</h1>
      <ProviderButtons next={next} />
      <form onSubmit={submit}>
        <label>Email<input type="email" required autoComplete="email" value={email} onChange={e => setEmail(e.target.value)} /></label>
        <label>Password<input type="password" required autoComplete="current-password" value={password} onChange={e => setPassword(e.target.value)} /></label>
        {error && <p className="error">{error}</p>}
        <button className="btn wide" disabled={busy}>{busy ? 'Signing in…' : 'Sign in'}</button>
      </form>
      <p className="muted small">
        <Link to="/forgot-password">Forgot password?</Link> · New here? <Link to={`/signup?next=${encodeURIComponent(next)}`}>Create an account</Link>
      </p>
    </div>
  )
}

export function SignupPage() {
  const [params] = useSearchParams()
  const next = safeNext(params.get('next'))
  const [name, setName] = useState('')
  const [email, setEmail] = useState('')
  const [password, setPassword] = useState('')
  const [error, setError] = useState('')
  const [sent, setSent] = useState(false)
  const [busy, setBusy] = useState(false)
  const navigate = useNavigate()

  const submit = async (event: FormEvent) => {
    event.preventDefault()
    if (password.length < 8) return setError('Use at least 8 characters for your password.')
    setBusy(true)
    setError('')
    const { data, error } = await supabase.auth.signUp({
      email,
      password,
      options: { data: { full_name: name }, emailRedirectTo: `${window.location.origin}${next}` },
    })
    setBusy(false)
    if (error) return setError(error.message)
    if (data.session) navigate(next, { replace: true })
    else setSent(true)
  }

  if (sent) {
    return (
      <div className="card narrow">
        <h1>Check your email</h1>
        <p>We sent a confirmation link to <strong>{email}</strong>. Open it to finish creating your account.</p>
      </div>
    )
  }

  return (
    <div className="card narrow">
      <h1>Create your account</h1>
      <p className="muted">Includes a 14-day free trial. No card needed.</p>
      <ProviderButtons next={next} />
      <form onSubmit={submit}>
        <label>Full name<input required autoComplete="name" value={name} onChange={e => setName(e.target.value)} /></label>
        <label>Email<input type="email" required autoComplete="email" value={email} onChange={e => setEmail(e.target.value)} /></label>
        <label>Password<input type="password" required minLength={8} autoComplete="new-password" value={password} onChange={e => setPassword(e.target.value)} /></label>
        {error && <p className="error">{error}</p>}
        <button className="btn wide" disabled={busy}>{busy ? 'Creating account…' : 'Create account'}</button>
      </form>
      <p className="muted small">Already have an account? <Link to={`/login?next=${encodeURIComponent(next)}`}>Sign in</Link></p>
    </div>
  )
}

export function ForgotPasswordPage() {
  const [email, setEmail] = useState('')
  const [sent, setSent] = useState(false)
  const [error, setError] = useState('')
  const submit = async (event: FormEvent) => {
    event.preventDefault()
    const { error } = await supabase.auth.resetPasswordForEmail(email, {
      redirectTo: `${window.location.origin}/reset-password`,
    })
    if (error) setError(error.message)
    else setSent(true)
  }
  return (
    <div className="card narrow">
      <h1>Reset your password</h1>
      {sent ? (
        <p>If an account exists for <strong>{email}</strong>, a reset link is on its way.</p>
      ) : (
        <form onSubmit={submit}>
          <label>Email<input type="email" required value={email} onChange={e => setEmail(e.target.value)} /></label>
          {error && <p className="error">{error}</p>}
          <button className="btn wide">Send reset link</button>
        </form>
      )}
    </div>
  )
}

export function ResetPasswordPage() {
  const [password, setPassword] = useState('')
  const [error, setError] = useState('')
  const navigate = useNavigate()
  const submit = async (event: FormEvent) => {
    event.preventDefault()
    if (password.length < 8) return setError('Use at least 8 characters.')
    const { error } = await supabase.auth.updateUser({ password })
    if (error) setError(error.message)
    else navigate('/account', { replace: true })
  }
  return (
    <div className="card narrow">
      <h1>Choose a new password</h1>
      <form onSubmit={submit}>
        <label>New password<input type="password" required minLength={8} autoComplete="new-password" value={password} onChange={e => setPassword(e.target.value)} /></label>
        {error && <p className="error">{error}</p>}
        <button className="btn wide">Save password</button>
      </form>
    </div>
  )
}
