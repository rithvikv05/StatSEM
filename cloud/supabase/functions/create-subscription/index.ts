// Website → starts a Razorpay subscription for the signed-in user and returns
// what Razorpay Checkout needs. Access begins when Razorpay confirms payment.

import { isPlan, TOTAL_COUNT } from "../_shared/config.ts";
import { json, readJson, requireEnv, serve } from "../_shared/http.ts";
import { loadEntitlement } from "../_shared/licensing.ts";
import { planIdFor, razorpayClient } from "../_shared/subscriptions.ts";
import { adminClient, requireUser } from "../_shared/supabase.ts";

serve(async (request) => {
  const user = await requireUser(request);
  if (!user) return json(request, { error: "unauthorized" }, 401);

  const { plan } = await readJson(request);
  if (!isPlan(plan)) return json(request, { error: "invalid_plan" }, 400);

  const db = adminClient();
  const { entitlement } = await loadEntitlement(db, user.id);
  if (entitlement.entitled && entitlement.plan !== "trial" && !entitlement.cancelAtPeriodEnd) {
    return json(request, { error: "already_subscribed" }, 409);
  }

  const subscription = await razorpayClient().createSubscription({
    planId: planIdFor(plan),
    totalCount: TOTAL_COUNT[plan],
    userId: user.id,
    email: user.email ?? "",
  });

  const insert = await db.from("subscriptions").insert({
    user_id: user.id,
    plan,
    status: "created",
    razorpay_subscription_id: subscription.id,
  });
  if (insert.error) throw insert.error;

  return json(request, {
    subscription_id: subscription.id,
    key_id: requireEnv("RAZORPAY_KEY_ID"),
    email: user.email ?? "",
  });
});
