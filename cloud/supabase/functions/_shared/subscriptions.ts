// Writes Razorpay subscription state into public.subscriptions.

import type { SupabaseClient } from "npm:@supabase/supabase-js@2";
import { isPlan, type Plan } from "./config.ts";
import { requireEnv } from "./http.ts";
import { mapSubscription, RazorpayClient, type RazorpaySubscription, subscriptionUserId } from "./razorpay.ts";

export function razorpayClient(): RazorpayClient {
  return new RazorpayClient(requireEnv("RAZORPAY_KEY_ID"), requireEnv("RAZORPAY_KEY_SECRET"));
}

export function planIdFor(plan: Plan): string {
  return requireEnv(plan === "monthly" ? "RAZORPAY_PLAN_MONTHLY" : "RAZORPAY_PLAN_YEARLY");
}

export function planForId(planId: string): Plan | null {
  if (planId === Deno.env.get("RAZORPAY_PLAN_MONTHLY")) return "monthly";
  if (planId === Deno.env.get("RAZORPAY_PLAN_YEARLY")) return "yearly";
  return null;
}

/**
 * End of the period this entity proves was paid, or null. Only events that
 * report a successful charge (subscription.activated / subscription.charged,
 * or an active subscription fetched right after checkout) may move it.
 */
export function paidThrough(entity: RazorpaySubscription, paymentConfirmed: boolean): string | null {
  if (!paymentConfirmed || entity.status !== "active") return null;
  if (typeof entity.paid_count === "number" && entity.paid_count < 1) return null;
  const end = entity.current_end;
  return typeof end === "number" && end > 0 ? new Date(end * 1000).toISOString() : null;
}

/**
 * Applies `entity` unless a newer event was already applied. Returns false if
 * the subscription is unknown and cannot be attributed to a user.
 * `paymentConfirmed`: this event reports a successful charge.
 */
export async function applySubscription(
  db: SupabaseClient,
  entity: RazorpaySubscription,
  eventAt: Date,
  paymentConfirmed = false,
): Promise<boolean> {
  const mapped = mapSubscription(entity);
  const paid = paidThrough(entity, paymentConfirmed);
  const { data: existing, error } = await db
    .from("subscriptions")
    .select("id, last_event_at, paid_until")
    .eq("razorpay_subscription_id", entity.id)
    .maybeSingle();
  if (error) throw error;

  if (!existing) {
    const userId = subscriptionUserId(entity);
    const plan = planForId(entity.plan_id);
    if (!userId || !plan || !isPlan(plan)) return false;
    const insert = await db.from("subscriptions").insert({
      user_id: userId,
      plan,
      razorpay_subscription_id: entity.id,
      ...mapped,
      paid_until: paid,
      last_event_at: eventAt.toISOString(),
    });
    if (insert.error) throw insert.error;
    return true;
  }

  // paid_until only ever moves forward, whatever order events arrive in.
  const paidUntil = [existing.paid_until, paid]
    .filter((v): v is string => !!v)
    .sort((a, b) => Date.parse(b) - Date.parse(a))[0] ?? null;
  if (existing.last_event_at && Date.parse(existing.last_event_at) > eventAt.getTime()) {
    // Stale, out-of-order event: keep the newer status, but record a payment it proves.
    if (paidUntil !== existing.paid_until) {
      const update = await db.from("subscriptions").update({ paid_until: paidUntil }).eq("id", existing.id);
      if (update.error) throw update.error;
    }
    return true;
  }
  const patch = { ...mapped, paid_until: paidUntil };
  const update = await db
    .from("subscriptions")
    .update({ ...patch, last_event_at: eventAt.toISOString(), updated_at: new Date().toISOString() })
    .eq("id", existing.id);
  if (update.error) throw update.error;
  return true;
}
