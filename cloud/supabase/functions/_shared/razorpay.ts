// Razorpay: signature checks, subscription state mapping and a tiny REST client.
// Docs: https://razorpay.com/docs/api/payments/subscriptions/

import { hmacSha256Hex, timingSafeEqual } from "./encoding.ts";
import type { SubscriptionStatus } from "./entitlement.ts";

/** Webhook bodies are signed with HMAC-SHA256(webhook secret, raw body). */
export async function verifyWebhookSignature(
  rawBody: string,
  signature: string | null,
  webhookSecret: string,
): Promise<boolean> {
  if (!signature || !webhookSecret) return false;
  return timingSafeEqual(await hmacSha256Hex(webhookSecret, rawBody), signature);
}

/** Checkout success handler signature: HMAC-SHA256(key secret, "payment_id|subscription_id"). */
export async function verifyCheckoutSignature(
  paymentId: string,
  subscriptionId: string,
  signature: string,
  keySecret: string,
): Promise<boolean> {
  if (!paymentId || !subscriptionId || !signature || !keySecret) return false;
  const expected = await hmacSha256Hex(keySecret, `${paymentId}|${subscriptionId}`);
  return timingSafeEqual(expected, signature);
}

/** The subset of Razorpay's subscription entity we use. */
export interface RazorpaySubscription {
  id: string;
  plan_id: string;
  customer_id?: string | null;
  status: string;
  current_end?: number | null;
  ended_at?: number | null;
  paid_count?: number | null;
  notes?: Record<string, string> | unknown[] | null;
}

export interface SubscriptionPatch {
  status: SubscriptionStatus;
  current_period_end: string | null;
  razorpay_customer_id: string | null;
  cancel_at_period_end?: boolean;
}

function iso(unixSeconds: number | null | undefined): string | null {
  return typeof unixSeconds === "number" && unixSeconds > 0
    ? new Date(unixSeconds * 1000).toISOString()
    : null;
}

/**
 * Maps Razorpay's subscription status onto ours.
 *   created/authenticated → created (no access yet: first charge pending)
 *   active                → active (access until current_end)
 *   pending               → past_due (renewal failed, Razorpay retrying)
 *   halted                → expired (retries exhausted)
 *   cancelled             → cancelled (access until it actually ended)
 *   completed/expired     → expired
 */
export function mapSubscription(entity: RazorpaySubscription): SubscriptionPatch {
  const customer = entity.customer_id ?? null;
  const periodEnd = iso(entity.current_end);
  switch (entity.status) {
    case "active":
      return { status: "active", current_period_end: periodEnd, razorpay_customer_id: customer };
    case "pending":
      return { status: "past_due", current_period_end: periodEnd, razorpay_customer_id: customer };
    case "cancelled": {
      // Immediate cancellation ends access at ended_at; a cycle-end cancellation
      // arrives at the end of the paid period, so ended_at ≈ current_end.
      const ends = [entity.current_end, entity.ended_at].filter(
        (v): v is number => typeof v === "number" && v > 0,
      );
      return {
        status: "cancelled",
        current_period_end: ends.length ? iso(Math.min(...ends)) : null,
        razorpay_customer_id: customer,
        cancel_at_period_end: true,
      };
    }
    case "halted":
    case "completed":
    case "expired":
      return {
        status: "expired",
        current_period_end: iso(entity.ended_at ?? entity.current_end),
        razorpay_customer_id: customer,
      };
    default: // created, authenticated, paused
      return { status: "created", current_period_end: periodEnd, razorpay_customer_id: customer };
  }
}

/** Reads `notes.user_id` that create-subscription attaches to every subscription. */
export function subscriptionUserId(entity: RazorpaySubscription): string | null {
  const notes = entity.notes;
  if (notes && !Array.isArray(notes) && typeof notes.user_id === "string") return notes.user_id;
  return null;
}

export class RazorpayClient {
  private readonly auth: string;
  private readonly fetcher: typeof fetch;
  constructor(keyId: string, keySecret: string, fetcher: typeof fetch = fetch) {
    this.auth = "Basic " + btoa(`${keyId}:${keySecret}`);
    this.fetcher = fetcher;
  }

  private async request<T>(method: string, path: string, body?: unknown): Promise<T> {
    const response = await this.fetcher(`https://api.razorpay.com/v1${path}`, {
      method,
      headers: { Authorization: this.auth, "Content-Type": "application/json" },
      body: body === undefined ? undefined : JSON.stringify(body),
    });
    const data = await response.json().catch(() => ({}));
    if (!response.ok) {
      const description = (data as { error?: { description?: string } })?.error?.description;
      throw new Error(`Razorpay ${method} ${path} failed (${response.status}): ${description ?? "unknown error"}`);
    }
    return data as T;
  }

  createSubscription(input: {
    planId: string;
    totalCount: number;
    userId: string;
    email: string;
  }): Promise<RazorpaySubscription & { short_url?: string }> {
    return this.request("POST", "/subscriptions", {
      plan_id: input.planId,
      total_count: input.totalCount,
      quantity: 1,
      customer_notify: 1,
      notes: { user_id: input.userId, email: input.email },
    });
  }

  fetchSubscription(id: string): Promise<RazorpaySubscription> {
    return this.request("GET", `/subscriptions/${encodeURIComponent(id)}`);
  }

  cancelSubscription(id: string, atCycleEnd: boolean): Promise<RazorpaySubscription> {
    return this.request("POST", `/subscriptions/${encodeURIComponent(id)}/cancel`, {
      cancel_at_cycle_end: atCycleEnd ? 1 : 0,
    });
  }
}
