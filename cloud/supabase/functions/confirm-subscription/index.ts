// Website → called by Razorpay Checkout's success handler so the account shows
// the new plan immediately instead of waiting for the webhook. The webhook
// remains the source of truth; this only fetches the same state earlier.

import { json, readJson, requireEnv, serve, str } from "../_shared/http.ts";
import { verifyCheckoutSignature } from "../_shared/razorpay.ts";
import { applySubscription, razorpayClient } from "../_shared/subscriptions.ts";
import { adminClient, requireUser } from "../_shared/supabase.ts";

serve(async (request) => {
  const user = await requireUser(request);
  if (!user) return json(request, { error: "unauthorized" }, 401);

  const body = await readJson(request);
  const paymentId = str(body.razorpay_payment_id, 64);
  const subscriptionId = str(body.razorpay_subscription_id, 64);
  const signature = str(body.razorpay_signature, 128);
  if (!paymentId || !subscriptionId || !signature) {
    return json(request, { error: "invalid_request" }, 400);
  }
  const valid = await verifyCheckoutSignature(
    paymentId,
    subscriptionId,
    signature,
    requireEnv("RAZORPAY_KEY_SECRET"),
  );
  if (!valid) return json(request, { error: "invalid_signature" }, 400);

  const db = adminClient();
  const { data: row, error } = await db
    .from("subscriptions")
    .select("user_id")
    .eq("razorpay_subscription_id", subscriptionId)
    .maybeSingle();
  if (error) throw error;
  if (!row || row.user_id !== user.id) return json(request, { error: "not_found" }, 404);

  // The verified checkout signature proves this payment; Razorpay's own record
  // (fetched with our secret key) says which period it paid for.
  const entity = await razorpayClient().fetchSubscription(subscriptionId);
  await applySubscription(db, entity, new Date(), true);
  return json(request, { status: "ok" });
});
