// Desktop app → periodic subscription check. Returns a fresh signed license,
// or why the app must lock (expired / no_subscription / device_revoked).

import { sha256Hex } from "../_shared/encoding.ts";
import { json, readJson, serve, str } from "../_shared/http.ts";
import { licenseResponse } from "../_shared/licensing.ts";
import { adminClient } from "../_shared/supabase.ts";

serve(async (request) => {
  const body = await readJson(request);
  const refreshToken = str(body.refresh_token, 128);
  const fingerprint = str(body.fingerprint, 64);
  if (!refreshToken || !fingerprint) return json(request, { error: "invalid_request" }, 400);

  const db = adminClient();
  const { data: device, error } = await db
    .from("devices")
    .select("id, user_id, fingerprint, revoked_at")
    .eq("refresh_token_hash", await sha256Hex(refreshToken))
    .maybeSingle();
  if (error) throw error;
  if (!device || device.revoked_at || device.fingerprint !== fingerprint) {
    return json(request, { status: "device_revoked" });
  }

  const touch = await db.from("devices").update({ last_seen_at: new Date().toISOString() }).eq("id", device.id);
  if (touch.error) throw touch.error;

  return json(request, await licenseResponse(db, device.user_id, { id: device.id, fingerprint }));
});
