// Website /account → plan status and device management for the signed-in user.
//   { action: "status" }                       → entitlement, latest subscription, devices
//   { action: "revoke_device", device_id }     → signs that computer out

import { MAX_DEVICES } from "../_shared/config.ts";
import { json, readJson, serve, str } from "../_shared/http.ts";
import { loadEntitlement } from "../_shared/licensing.ts";
import { adminClient, requireUser } from "../_shared/supabase.ts";

serve(async (request) => {
  const user = await requireUser(request);
  if (!user) return json(request, { error: "unauthorized" }, 401);
  const body = await readJson(request);
  const db = adminClient();

  if (body.action === "revoke_device") {
    const deviceId = str(body.device_id, 64);
    if (!deviceId) return json(request, { error: "invalid_request" }, 400);
    const update = await db
      .from("devices")
      .update({ revoked_at: new Date().toISOString() })
      .eq("id", deviceId)
      .eq("user_id", user.id)
      .is("revoked_at", null);
    if (update.error) throw update.error;
    return json(request, { status: "ok" });
  }

  const [{ entitlement, email }, subscription, devices] = await Promise.all([
    loadEntitlement(db, user.id),
    db.from("subscriptions")
      .select("plan, status, current_period_end, cancel_at_period_end, created_at")
      .eq("user_id", user.id)
      .neq("status", "created")
      .order("created_at", { ascending: false })
      .limit(1)
      .maybeSingle(),
    db.from("devices")
      .select("id, name, platform, created_at, last_seen_at")
      .eq("user_id", user.id)
      .is("revoked_at", null)
      .order("last_seen_at", { ascending: false }),
  ]);
  if (subscription.error) throw subscription.error;
  if (devices.error) throw devices.error;

  return json(request, {
    email,
    entitlement,
    subscription: subscription.data,
    devices: devices.data ?? [],
    max_devices: MAX_DEVICES,
  });
});
