import React, { useState } from 'react';
import statsemWhiteLogo from '../assets/statsem-white.svg';
import { startWindowDrag } from '../utils/window-drag';
import {
  cancelSignIn,
  daysUntil,
  formatDate,
  isUnlocked,
  needsSignIn,
  openWebsitePage,
  refreshSubscription,
  signIn,
  signOut,
  useSubscription,
  type SubscriptionState,
} from '../utils/subscription';
import '../subscription.css';

function Logo() {
  return <img className="sub-logo" src={statsemWhiteLogo} alt="StatSEM" />;
}

function Spinner() {
  return <span className="material-symbols-outlined settings-spin sub-spinner" aria-hidden="true">progress_activity</span>;
}

/** Drag area for the frameless title bar on full-screen gate pages. */
function DragStrip() {
  return <div className="sub-drag-strip window-drag" data-window-drag-surface onMouseDown={startWindowDrag} />;
}

// ─── Sign-in screen ─────────────────────────────────────────────────────

function SignInScreen({ subscription }: { subscription: SubscriptionState }) {
  const start = () => { void signIn(); };
  let body: React.ReactNode;

  if (subscription.state === 'signing_in') {
    body = (
      <>
        <h1>Finish signing in in your browser</h1>
        <p className="sub-muted">We opened StatSEM's sign-in page in your web browser. After you sign in, you'll come back here automatically.</p>
        <div className="sub-waiting"><Spinner /> Waiting for your browser…</div>
        <div className="sub-actions">
          <button className="sub-btn sub-btn--secondary" onClick={() => { void cancelSignIn(); }}>Cancel</button>
          <button className="sub-btn sub-btn--link" onClick={start}>Open the browser again</button>
        </div>
      </>
    );
  } else if (subscription.state === 'device_limit') {
    body = (
      <>
        <h1>Your account is in use on {subscription.max_devices} computers</h1>
        <p className="sub-muted">Each subscription can be used on {subscription.max_devices} computers. Sign out one of them on your account page, then sign in here again.</p>
        <ul className="sub-devices">
          {subscription.devices.map((d, i) => (
            <li key={i}><span className="material-symbols-outlined">computer</span>{d.name}<span className="sub-muted"> · {d.platform} · last used {new Date(d.last_seen_at).toLocaleDateString()}</span></li>
          ))}
        </ul>
        <div className="sub-actions">
          <button className="sub-btn" onClick={() => { void openWebsitePage('account'); }}>Manage computers</button>
          <button className="sub-btn sub-btn--secondary" onClick={start}>Try again</button>
        </div>
      </>
    );
  } else {
    const revoked = subscription.state === 'device_revoked';
    const error = subscription.state === 'signed_out' ? subscription.error : null;
    body = (
      <>
        <h1>{revoked ? 'This computer was signed out' : 'Welcome to StatSEM'}</h1>
        <p className="sub-muted">
          {revoked
            ? 'Your account was signed out on this computer from the account page. Sign in again to continue.'
            : 'Sign in with your StatSEM account to continue. New accounts get a 14-day free trial.'}
        </p>
        {error && <p className="sub-error">{error}</p>}
        <div className="sub-actions sub-actions--stack">
          <button className="sub-btn sub-btn--wide" onClick={start}>Sign in</button>
          <button className="sub-btn sub-btn--secondary sub-btn--wide" onClick={start}>Create a free account</button>
        </div>
        <p className="sub-muted sub-small">Sign-in opens in your web browser. You can use email, Google or Microsoft.</p>
      </>
    );
  }

  return (
    <div className="sub-screen">
      <DragStrip />
      <div className="sub-card">
        <Logo />
        {body}
      </div>
    </div>
  );
}

// ─── Lock overlay (subscription ended / needs verification) ─────────────

function LockOverlay({ subscription }: { subscription: SubscriptionState }) {
  const { checking, setLockDismissed } = useSubscription();
  const checkAgain = () => { void refreshSubscription(); };
  let title: string;
  let message: React.ReactNode;
  let primary: React.ReactNode = null;

  if (subscription.state === 'expired') {
    const trial = subscription.plan === 'trial';
    const noPlan = subscription.reason === 'no_subscription' || subscription.reason === 'trial_used';
    title = subscription.reason === 'trial_used'
      ? 'This computer has already used a free trial'
      : noPlan
      ? 'Choose a plan to use StatSEM'
      : trial ? 'Your free trial has ended' : 'Your subscription has ended';
    message = subscription.reason === 'trial_used'
      ? 'Each computer gets one free trial. Subscribe to keep running analyses on this computer.'
      : noPlan
      ? 'Subscribe to run analyses in StatSEM.'
      : <>Your {trial ? 'trial' : 'subscription'} ended{subscription.ended_at ? <> on <strong>{formatDate(subscription.ended_at)}</strong></> : null}. Renew to keep running analyses.</>;
    primary = <button className="sub-btn" onClick={() => { void openWebsitePage('pricing'); }}>{trial || noPlan ? 'See plans' : 'Renew subscription'}</button>;
  } else if (subscription.state === 'verification_required' && subscription.reason === 'clock') {
    title = "Your computer's date looks wrong";
    message = "StatSEM couldn't confirm your subscription because the system clock seems to have been set back. Correct your computer's date and time, connect to the internet, then check again.";
  } else if (subscription.state === 'verification_required') {
    title = 'Connect to the internet to continue';
    message = 'StatSEM needs to confirm your subscription every few days and has been offline for too long. Connect to the internet and it will continue automatically.';
  } else {
    title = 'Checking your subscription…';
    message = <span className="sub-waiting"><Spinner /> One moment.</span>;
  }

  const isChecking = subscription.state === 'loading';
  return (
    <div className="sub-overlay" role="dialog" aria-modal="true" aria-labelledby="sub-lock-title">
      <div className="sub-card">
        <Logo />
        <h1 id="sub-lock-title">{title}</h1>
        <p className="sub-muted">{message}</p>
        {!isChecking && (
          <>
            <div className="sub-actions">
              {primary}
              <button className="sub-btn sub-btn--secondary" onClick={checkAgain} disabled={checking}>
                {checking ? <><Spinner /> Checking…</> : 'Check again'}
              </button>
            </div>
            <p className="sub-muted sub-small">
              Your projects are saved. <button className="sub-btn--link" onClick={() => setLockDismissed(true)}>View my work</button> to open and export it. Analyses stay off until your subscription is active.
            </p>
            <button className="sub-btn--link sub-small" onClick={() => { void signOut(); }}>Sign out</button>
          </>
        )}
      </div>
    </div>
  );
}

// ─── Banners ────────────────────────────────────────────────────────────

function bannerFor(subscription: SubscriptionState, lockDismissed: boolean): { text: React.ReactNode; action?: { label: string; run: () => void }; tone: 'warn' | 'info' } | null {
  if (!isUnlocked(subscription)) {
    if (!lockDismissed) return null;
    return {
      tone: 'warn',
      text: 'Analyses are turned off because your subscription is not active.',
      action: subscription.state === 'expired'
        ? { label: 'Renew', run: () => { void openWebsitePage('pricing'); } }
        : { label: 'Check again', run: () => { void refreshSubscription(); } },
    };
  }
  if (subscription.state !== 'active' || subscription.plan === 'developer') return null;
  const now = Date.now() / 1000;
  if (subscription.status === 'past_due') {
    return { tone: 'warn', text: 'Your last payment failed. Update your payment method to keep using StatSEM.', action: { label: 'Manage', run: () => { void openWebsitePage('account'); } } };
  }
  if (subscription.offline && subscription.valid_until - now < 2 * 86_400) {
    return { tone: 'warn', text: `You're offline. Connect to the internet within ${Math.max(1, Math.round((subscription.valid_until - now) / 3600))} hours to keep using StatSEM.` };
  }
  if (subscription.status === 'trialing' && daysUntil(subscription.entitled_until) <= 3) {
    const days = daysUntil(subscription.entitled_until);
    return { tone: 'info', text: `Your free trial ends ${days <= 0 ? 'today' : `in ${days} day${days === 1 ? '' : 's'}`}.`, action: { label: 'Choose a plan', run: () => { void openWebsitePage('pricing'); } } };
  }
  if (subscription.cancel_at_period_end && daysUntil(subscription.entitled_until) <= 7) {
    return { tone: 'info', text: `Your subscription ends on ${formatDate(subscription.entitled_until)}.`, action: { label: 'Resubscribe', run: () => { void openWebsitePage('pricing'); } } };
  }
  return null;
}

function SubscriptionBanner() {
  const { subscription, lockDismissed } = useSubscription();
  const banner = bannerFor(subscription, lockDismissed);
  const [hidden, setHidden] = useState<string | null>(null);
  const key = banner ? `${subscription.state}:${String(banner.text)}` : null;
  if (!banner || hidden === key) return null;
  return (
    <div className={`sub-banner sub-banner--${banner.tone}`} role="status">
      <span className="material-symbols-outlined">{banner.tone === 'warn' ? 'warning' : 'info'}</span>
      <span>{banner.text}</span>
      {banner.action && <button className="sub-banner__action" onClick={banner.action.run}>{banner.action.label}</button>}
      {isUnlocked(subscription) && (
        <button className="sub-banner__close" aria-label="Dismiss" onClick={() => setHidden(key)}>
          <span className="material-symbols-outlined">close</span>
        </button>
      )}
    </div>
  );
}

// ─── Gate ───────────────────────────────────────────────────────────────

/** Shows sign-in until the user is signed in, then the app with lock overlay/banners. */
export function SubscriptionGate({ children }: { children: React.ReactNode }) {
  const { subscription, lockDismissed } = useSubscription();
  // Once the app has been shown, a later "loading" (re-check) keeps it mounted.
  const [appShown, setAppShown] = useState(false);
  const signInNeeded = needsSignIn(subscription);
  const startupLoading = subscription.state === 'loading' && !appShown;
  if (!signInNeeded && !startupLoading && !appShown) setAppShown(true);
  if (signInNeeded && appShown) setAppShown(false);

  if (signInNeeded) return <SignInScreen subscription={subscription} />;
  if (startupLoading) {
    return (
      <div className="sub-screen">
        <DragStrip />
        <div className="sub-waiting"><Spinner /> Checking your subscription…</div>
      </div>
    );
  }
  const locked = !isUnlocked(subscription);
  return (
    <>
      {children}
      <SubscriptionBanner />
      {locked && !lockDismissed && <LockOverlay subscription={subscription} />}
    </>
  );
}

export default SubscriptionGate;
