// Decides whether a user may use the desktop app right now, and until when.

import { PAST_DUE_GRACE_SECONDS, type LicensePlan, type Plan } from "./config.ts";

export type SubscriptionStatus = "created" | "active" | "past_due" | "cancelled" | "expired";

export interface ProfileRow {
  trial_ends_at: string;
}

export interface SubscriptionRow {
  plan: Plan;
  status: SubscriptionStatus;
  current_period_end: string | null;
  /**
   * End of the last period Razorpay confirmed as PAID (set only from
   * subscription.activated / subscription.charged). Access is based on this,
   * never on current_period_end: Razorpay advances current_end when a new
   * cycle starts, before the renewal charge has succeeded.
   */
  paid_until: string | null;
  cancel_at_period_end: boolean;
}

/** What the license and the account page report. */
export type EntitlementStatus = "trialing" | "active" | "past_due" | "cancelled";

export type Entitlement =
  | {
    entitled: true;
    plan: LicensePlan;
    status: EntitlementStatus;
    /** Unix seconds: access ends here unless renewed (≤ 3 days after paidUntil). */
    entitledUntil: number;
    /** Unix seconds: end of the paid period (or trial). Shown as the renewal date. */
    paidUntil: number;
    cancelAtPeriodEnd: boolean;
  }
  | {
    entitled: false;
    /** "expired" if the user once had a trial or plan that ended. */
    reason: "expired" | "no_subscription";
    plan: LicensePlan | null;
    /** Unix seconds when access ended, if known. */
    endedAt: number | null;
  };

function seconds(iso: string | null): number | null {
  if (!iso) return null;
  const ms = Date.parse(iso);
  return Number.isFinite(ms) ? Math.floor(ms / 1000) : null;
}

/** Last moment this subscription row grants access, or null if it never does. */
function subscriptionUntil(sub: SubscriptionRow): number | null {
  const paid = seconds(sub.paid_until);
  if (paid === null) return null; // never paid: no access
  switch (sub.status) {
    case "active":
      // Cancelled by the user: no renewal coming, so access ends with the paid period.
      if (sub.cancel_at_period_end) return paid;
      // Renewal due: at most 3 days for the charge/webhook to arrive.
      return paid + PAST_DUE_GRACE_SECONDS;
    case "past_due":
      return paid + PAST_DUE_GRACE_SECONDS;
    case "cancelled": {
      // Ends with the paid period, or earlier if cancelled immediately.
      const end = seconds(sub.current_period_end);
      return end === null ? paid : Math.min(paid, end);
    }
    default:
      return null;
  }
}

export function computeEntitlement(
  profile: ProfileRow | null,
  subscriptions: SubscriptionRow[],
  now: number,
): Entitlement {
  // The paid subscription granting the longest access wins.
  let best: { sub: SubscriptionRow; until: number } | null = null;
  let lastEnded: { sub: SubscriptionRow; until: number } | null = null;
  for (const sub of subscriptions) {
    // Rows that were never paid (abandoned checkouts) are ignored entirely.
    const paid = seconds(sub.paid_until);
    if (paid === null) continue;
    const granted = subscriptionUntil(sub);
    const until = granted ?? Math.min(paid, seconds(sub.current_period_end) ?? paid);
    const grants = granted !== null && until > now;
    if (grants && (!best || until > best.until)) best = { sub, until };
    if (!grants && (!lastEnded || until > lastEnded.until)) lastEnded = { sub, until };
  }

  if (best) {
    const paidEnd = seconds(best.sub.paid_until)!;
    const status: EntitlementStatus = best.sub.status === "past_due" ||
        (best.sub.status === "active" && paidEnd <= now)
      ? "past_due"
      : best.sub.status === "cancelled" || best.sub.cancel_at_period_end
      ? "cancelled"
      : "active";
    return {
      entitled: true,
      plan: best.sub.plan,
      status,
      entitledUntil: best.until,
      paidUntil: Math.min(paidEnd, best.until),
      cancelAtPeriodEnd: best.sub.cancel_at_period_end || best.sub.status === "cancelled",
    };
  }

  const trialEnd = seconds(profile?.trial_ends_at ?? null);
  // A trial only counts while the user has never paid.
  if (trialEnd !== null && trialEnd > now && !lastEnded) {
    return {
      entitled: true,
      plan: "trial",
      status: "trialing",
      entitledUntil: trialEnd,
      paidUntil: trialEnd,
      cancelAtPeriodEnd: false,
    };
  }

  if (lastEnded) {
    return { entitled: false, reason: "expired", plan: lastEnded.sub.plan, endedAt: lastEnded.until };
  }
  if (trialEnd !== null) {
    return { entitled: false, reason: "expired", plan: "trial", endedAt: trialEnd };
  }
  return { entitled: false, reason: "no_subscription", plan: null, endedAt: null };
}
