// Desktop app → redeems the one-time code (with its PKCE verifier), registers
// this computer (max MAX_DEVICES per account) and returns a refresh token plus
// the first signed license.

import { MAX_DEVICES, MAX_NEW_DEVICES_PER_30_DAYS } from "../_shared/config.ts";
import { randomToken, sha256Hex } from "../_shared/encoding.ts";
import { json, readJson, serve, str } from "../_shared/http.ts";
import { licenseResponse } from "../_shared/licensing.ts";
import { verifyPkce } from "../_shared/pkce.ts";
import { adminClient } from "../_shared/supabase.ts";

const FINGERPRINT = /^[0-9a-f]{64}$/;

serve(async (request) => {
  const body = await readJson(request);
  const code = str(body.code, 128);
  const fingerprint = str(body.fingerprint, 64);
  const name = (str(body.device_name, 100) ?? "Computer").slice(0, 100);
  const platform = (str(body.platform, 20) ?? "unknown").slice(0, 20);
  if (!code || !fingerprint || !FINGERPRINT.test(fingerprint)) {
    return json(request, { error: "invalid_request" }, 400);
  }

  const db = adminClient();
  // Atomically claim the code so it can be used once.
  const { data: claimed, error: claimError } = await db
    .from("desktop_auth_codes")
    .update({ used_at: new Date().toISOString() })
    .eq("code_hash", await sha256Hex(code))
    .is("used_at", null)
    .gt("expires_at", new Date().toISOString())
    .select("user_id, code_challenge")
    .maybeSingle();
  if (claimError) throw claimError;
  if (!claimed || !(await verifyPkce(body.code_verifier, claimed.code_challenge))) {
    return json(request, { error: "invalid_code" }, 400);
  }
  const userId: string = claimed.user_id;

  const { data: devices, error: devicesError } = await db
    .from("devices")
    .select("id, fingerprint, name, platform, last_seen_at")
    .eq("user_id", userId)
    .is("revoked_at", null)
    .order("last_seen_at", { ascending: false });
  if (devicesError) throw devicesError;

  const refreshToken = randomToken();
  const refreshTokenHash = await sha256Hex(refreshToken);
  let deviceId: string;
  const same = devices?.find((d) => d.fingerprint === fingerprint);
  if (same) {
    // Signing in again on the same computer: rotate its token, keep its slot.
    const update = await db
      .from("devices")
      .update({ refresh_token_hash: refreshTokenHash, name, platform, last_seen_at: new Date().toISOString() })
      .eq("id", same.id);
    if (update.error) throw update.error;
    deviceId = same.id;
  } else {
    if ((devices?.length ?? 0) >= MAX_DEVICES) {
      return json(request, {
        status: "device_limit",
        max_devices: MAX_DEVICES,
        devices: devices!.map(({ name, platform, last_seen_at }) => ({ name, platform, last_seen_at })),
      });
    }
    // Signing out one computer and in on another frees a slot; cap how often a
    // new computer can join so one subscription cannot rotate across many PCs.
    const { count, error: countError } = await db
      .from("devices")
      .select("id", { count: "exact", head: true })
      .eq("user_id", userId)
      .gt("created_at", new Date(Date.now() - 30 * 24 * 3600 * 1000).toISOString());
    if (countError) throw countError;
    const knownComputer = await db
      .from("devices")
      .select("id", { count: "exact", head: true })
      .eq("user_id", userId)
      .eq("fingerprint", fingerprint);
    if (knownComputer.error) throw knownComputer.error;
    if ((count ?? 0) >= MAX_NEW_DEVICES_PER_30_DAYS && !knownComputer.count) {
      return json(request, { error: "too_many_new_devices" }, 429);
    }
    const insert = await db
      .from("devices")
      .insert({ user_id: userId, fingerprint, name, platform, refresh_token_hash: refreshTokenHash })
      .select("id")
      .single();
    if (insert.error) {
      // The database trigger enforces MAX_DEVICES atomically (two sign-ins at once).
      if (insert.error.message?.includes("device_limit")) {
        return json(request, { status: "device_limit", max_devices: MAX_DEVICES, devices: [] });
      }
      throw insert.error;
    }
    deviceId = insert.data.id;
  }

  const license = await licenseResponse(db, userId, { id: deviceId, fingerprint });
  return json(request, { refresh_token: refreshToken, device_id: deviceId, ...license });
});
