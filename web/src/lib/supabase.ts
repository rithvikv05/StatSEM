import { createClient } from '@supabase/supabase-js'

const url = import.meta.env.VITE_SUPABASE_URL as string | undefined
const anonKey = import.meta.env.VITE_SUPABASE_ANON_KEY as string | undefined
if (!url || !anonKey) {
  throw new Error('Set VITE_SUPABASE_URL and VITE_SUPABASE_ANON_KEY in web/.env.local')
}

export const supabase = createClient(url, anonKey, {
  auth: { flowType: 'pkce', detectSessionInUrl: true, persistSession: true },
})

/** Calls an Edge Function as the signed-in user. Throws with the function's error code. */
export async function callFunction<T>(name: string, body: Record<string, unknown> = {}): Promise<T> {
  const { data, error } = await supabase.functions.invoke(name, { body })
  if (error) {
    let code = error.message
    const context = (error as { context?: Response }).context
    if (context?.status === 401) {
      // The session was ended elsewhere (signed out in another tab or browser).
      // Forget it here too, so the page sends the user to the login screen.
      await supabase.auth.signOut({ scope: 'local' })
      throw new Error('unauthorized')
    }
    if (context && typeof context.json === 'function') {
      try {
        const parsed = await context.json()
        if (parsed?.error) code = parsed.error
      } catch { /* keep message */ }
    }
    throw new Error(code)
  }
  return data as T
}

export type Plan = 'monthly' | 'yearly'

export type Entitlement =
  | { entitled: true; plan: Plan | 'trial'; status: 'trialing' | 'active' | 'past_due' | 'cancelled'; entitledUntil: number; paidUntil?: number; cancelAtPeriodEnd: boolean }
  | { entitled: false; reason: 'expired' | 'no_subscription'; plan: Plan | 'trial' | null; endedAt: number | null }

export interface AccountStatus {
  email: string
  entitlement: Entitlement
  subscription: { plan: Plan; status: string; current_period_end: string | null; cancel_at_period_end: boolean } | null
  devices: Array<{ id: string; name: string; platform: string; created_at: string; last_seen_at: string }>
  max_devices: number
}

export const getAccountStatus = () => callFunction<AccountStatus>('account', { action: 'status' })

/** Only same-site relative paths are allowed as post-login destinations. */
export function safeNext(next: string | null, fallback = '/account'): string {
  return next && next.startsWith('/') && !next.startsWith('//') ? next : fallback
}

export function formatDate(unixSeconds: number | null | undefined): string {
  if (!unixSeconds) return '—'
  return new Date(unixSeconds * 1000).toLocaleDateString(undefined, { day: 'numeric', month: 'long', year: 'numeric' })
}
