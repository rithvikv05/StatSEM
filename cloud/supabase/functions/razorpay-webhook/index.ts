// Razorpay → subscription lifecycle events. Verifies the HMAC signature and
// processes each event id once. Configure in Razorpay Dashboard → Webhooks with
// the subscription.* events and RAZORPAY_WEBHOOK_SECRET.

import { json, requireEnv, serve } from "../_shared/http.ts";
import { type RazorpaySubscription, verifyWebhookSignature } from "../_shared/razorpay.ts";
import { applySubscription } from "../_shared/subscriptions.ts";
import { adminClient } from "../_shared/supabase.ts";

interface WebhookEvent {
  event: string;
  created_at?: number;
  payload?: { subscription?: { entity?: RazorpaySubscription } };
}

serve(async (request) => {
  const raw = await request.text();
  const valid = await verifyWebhookSignature(
    raw,
    request.headers.get("X-Razorpay-Signature"),
    requireEnv("RAZORPAY_WEBHOOK_SECRET"),
  );
  if (!valid) return json(request, { error: "invalid_signature" }, 400);

  const event = JSON.parse(raw) as WebhookEvent;
  const eventId = request.headers.get("X-Razorpay-Event-Id") ?? "";
  const db = adminClient();

  if (eventId) {
    const seen = await db.from("payment_events").select("razorpay_event_id").eq("razorpay_event_id", eventId)
      .maybeSingle();
    if (seen.error) throw seen.error;
    if (seen.data) return json(request, { status: "duplicate" });
  }

  const entity = event.payload?.subscription?.entity;
  if (event.event.startsWith("subscription.") && entity?.id) {
    const eventAt = new Date((event.created_at ?? Math.floor(Date.now() / 1000)) * 1000);
    // Only these events report a successful charge; they alone extend paid access.
    const paymentConfirmed = event.event === "subscription.activated" || event.event === "subscription.charged";
    const applied = await applySubscription(db, entity, eventAt, paymentConfirmed);
    if (!applied) console.warn(`Unattributed Razorpay subscription ${entity.id} (${event.event})`);
  }

  // Record after processing so a failure makes Razorpay retry the event.
  if (eventId) {
    const record = await db.from("payment_events").upsert({
      razorpay_event_id: eventId,
      type: event.event,
      payload: event,
    });
    if (record.error) throw record.error;
  }
  return json(request, { status: "ok" });
});
