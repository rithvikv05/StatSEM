import React from 'react';
import {
  formatDate,
  openWebsitePage,
  planLabel,
  refreshSubscription,
  signOut,
  useSubscription,
  type SubscriptionState,
} from '../utils/subscription';
import '../subscription.css';

function statusLine(s: SubscriptionState): { text: string; ok: boolean } {
  switch (s.state) {
    case 'active':
      if (s.plan === 'developer') return { text: 'Development build: subscription checks are off', ok: true };
      if (s.status === 'trialing') return { text: `Trial ends ${formatDate(s.entitled_until)}`, ok: true };
      if (s.status === 'past_due') return { text: 'Payment failed: update your payment method', ok: false };
      if (s.cancel_at_period_end) return { text: `Ends ${formatDate(s.entitled_until)}`, ok: true };
      if (s.status === 'past_due') return { text: `Payment due: access ends ${formatDate(s.entitled_until)}`, ok: false };
      return { text: `Renews ${formatDate(s.paid_until)}`, ok: true };
    case 'expired':
      return { text: s.ended_at ? `Ended ${formatDate(s.ended_at)}` : 'No active plan', ok: false };
    case 'verification_required':
      return { text: s.reason === 'clock' ? 'Check your computer’s date and time' : 'Connect to the internet to verify', ok: false };
    case 'loading':
      return { text: 'Checking…', ok: true };
    default:
      return { text: 'Not signed in', ok: false };
  }
}

export const AccountSection: React.FC = () => {
  const { subscription, checking } = useSubscription();
  const email = 'email' in subscription ? subscription.email : null;
  const plan = subscription.state === 'active' || subscription.state === 'expired' ? subscription.plan : null;
  const status = statusLine(subscription);
  const isDeveloper = subscription.state === 'active' && subscription.plan === 'developer';

  const handleSignOut = () => {
    if (window.confirm('Sign out of StatSEM on this computer? Your projects stay on this computer.')) {
      void signOut();
    }
  };

  return (
    <div className="settings-section" id="settings-account-section">
      <div className="settings-section__header">Account</div>
      {email && !isDeveloper && (
        <div className="settings-row">
          <div className="settings-row__label">Signed in as</div>
          <div className="sub-account-value">{email}</div>
        </div>
      )}
      <div className="settings-row">
        <div>
          <div className="settings-row__label">Plan</div>
          <div className="settings-row__desc" style={{ color: status.ok ? undefined : 'var(--color-red)' }}>{status.text}</div>
        </div>
        <div className="sub-account-value">{planLabel(plan)}</div>
      </div>
      {!isDeveloper && (
        <div className="settings-row">
          <div className="settings-row__label">Subscription</div>
          <div className="sub-account-actions">
            <button type="button" className="settings-update-btn" onClick={() => { void refreshSubscription(); }} disabled={checking}>
              <span className={`material-symbols-outlined ${checking ? 'settings-spin' : ''}`} style={{ fontSize: '14px' }}>sync</span>
              {checking ? 'Checking…' : 'Check again'}
            </button>
            <button type="button" className="settings-update-btn" onClick={() => { void openWebsitePage(plan === 'monthly' || plan === 'yearly' ? 'account' : 'pricing'); }}>
              <span className="material-symbols-outlined" style={{ fontSize: '14px' }}>open_in_new</span>
              {plan === 'monthly' || plan === 'yearly' ? 'Manage account' : 'See plans'}
            </button>
            <button type="button" className="settings-update-btn" onClick={handleSignOut}>
              <span className="material-symbols-outlined" style={{ fontSize: '14px' }}>logout</span>
              Sign out
            </button>
          </div>
        </div>
      )}
    </div>
  );
};

export default AccountSection;
