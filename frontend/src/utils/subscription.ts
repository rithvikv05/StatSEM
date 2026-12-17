// Subscription state from the desktop shell (src-tauri/src/subscription).
// The shell decides; this only mirrors its state and forwards user actions.

import { invoke } from '@tauri-apps/api/core';
import { listen } from '@tauri-apps/api/event';
import { create } from 'zustand';

export interface DeviceInfo {
  name: string;
  platform: string;
  last_seen_at: string;
}

export type SubscriptionState =
  | { state: 'loading' }
  | { state: 'signed_out'; error: string | null }
  | { state: 'signing_in' }
  | {
      state: 'active';
      email: string;
      plan: 'trial' | 'monthly' | 'yearly' | 'developer' | string;
      status: 'trialing' | 'active' | 'past_due' | 'cancelled' | string;
      entitled_until: number;
      paid_until: number;
      valid_until: number;
      cancel_at_period_end: boolean;
      offline: boolean;
    }
  | { state: 'expired'; email: string | null; plan: string | null; ended_at: number | null; reason: 'expired' | 'no_subscription' | 'trial_used' | string }
  | { state: 'verification_required'; email: string | null; reason: 'offline' | 'clock' | string }
  | { state: 'device_limit'; devices: DeviceInfo[]; max_devices: number }
  | { state: 'device_revoked' };

interface SubscriptionStore {
  subscription: SubscriptionState;
  /** A "Check again" request is running. */
  checking: boolean;
  /** The user chose to look at their work while locked (analyses stay disabled). */
  lockDismissed: boolean;
  setLockDismissed: (dismissed: boolean) => void;
}

export const useSubscription = create<SubscriptionStore>()((set) => ({
  subscription: { state: 'loading' },
  checking: false,
  lockDismissed: false,
  setLockDismissed: (lockDismissed) => set({ lockDismissed }),
}));

function apply(subscription: SubscriptionState) {
  const previous = useSubscription.getState().subscription;
  // A new lock (e.g. expiry while the app is open) shows the overlay again.
  const relocked = previous.state !== subscription.state;
  useSubscription.setState(relocked ? { subscription, lockDismissed: false } : { subscription });
}

/** Loads the current state and follows changes. Call once before rendering. */
export async function initializeSubscription(): Promise<void> {
  await listen<SubscriptionState>('subscription://changed', (event) => apply(event.payload));
  apply(await invoke<SubscriptionState>('subscription_status'));
}

export function isUnlocked(s: SubscriptionState): boolean {
  return s.state === 'active';
}

/** States where the app is not signed in at all (sign-in screen). */
export function needsSignIn(s: SubscriptionState): boolean {
  return ['signed_out', 'signing_in', 'device_limit', 'device_revoked'].includes(s.state);
}

export async function signIn(): Promise<void> {
  apply(await invoke<SubscriptionState>('subscription_sign_in'));
}

export async function cancelSignIn(): Promise<void> {
  await invoke('subscription_cancel_sign_in');
}

export async function signOut(): Promise<void> {
  apply(await invoke<SubscriptionState>('subscription_sign_out'));
}

let refreshing: Promise<void> | null = null;
/** "Check again": asks the server now. Concurrent calls share one request. */
export function refreshSubscription(): Promise<void> {
  refreshing ??= (async () => {
    useSubscription.setState({ checking: true });
    try {
      apply(await invoke<SubscriptionState>('subscription_refresh'));
    } finally {
      useSubscription.setState({ checking: false });
      refreshing = null;
    }
  })();
  return refreshing;
}

export function openWebsitePage(page: 'pricing' | 'account' | 'signup'): Promise<void> {
  return invoke('subscription_open_page', { page });
}

export function planLabel(plan: string | null | undefined): string {
  switch (plan) {
    case 'monthly': return 'Monthly';
    case 'yearly': return 'Yearly';
    case 'trial': return 'Free trial';
    case 'developer': return 'Developer';
    default: return 'No plan';
  }
}

export function formatDate(unixSeconds: number | null | undefined): string {
  if (!unixSeconds) return '';
  return new Date(unixSeconds * 1000).toLocaleDateString(undefined, { day: 'numeric', month: 'long', year: 'numeric' });
}

export function daysUntil(unixSeconds: number): number {
  return Math.max(0, Math.ceil((unixSeconds * 1000 - Date.now()) / 86_400_000));
}
