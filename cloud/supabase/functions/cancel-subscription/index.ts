// Website → cancels the user's subscription at the end of the paid period.
// Access continues until then; Razorpay sends subscription.cancelled at the end.

import { json, serve } from "../_shared/http.ts";
import { razorpayClient } from "../_shared/subscriptions.ts";
import { adminClient, requireUser } from "../_shared/supabase.ts";

serve(async (request) => {
  const user = await requireUser(request);
  if (!user) return json(request, { error: "unauthorized" }, 401);

  const db = adminClient();
  const { data: subs, error } = await db
    .from("subscriptions")
    .select("id, razorpay_subscription_id")
    .eq("user_id", user.id)
    .in("status", ["active", "past_due"])
    .eq("cancel_at_period_end", false);
  if (error) throw error;
  if (!subs?.length) return json(request, { error: "no_active_subscription" }, 404);

  for (const sub of subs) {
    await razorpayClient().cancelSubscription(sub.razorpay_subscription_id, true);
    const update = await db
      .from("subscriptions")
      .update({ cancel_at_period_end: true, updated_at: new Date().toISOString() })
      .eq("id", sub.id);
    if (update.error) throw update.error;
  }
  return json(request, { status: "ok" });
});
