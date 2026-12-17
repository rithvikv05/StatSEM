// Desktop app → "Sign out": frees this computer's device slot.

import { sha256Hex } from "../_shared/encoding.ts";
import { json, readJson, serve, str } from "../_shared/http.ts";
import { adminClient } from "../_shared/supabase.ts";

serve(async (request) => {
  const refreshToken = str((await readJson(request)).refresh_token, 128);
  if (!refreshToken) return json(request, { error: "invalid_request" }, 400);
  const update = await adminClient()
    .from("devices")
    .update({ revoked_at: new Date().toISOString() })
    .eq("refresh_token_hash", await sha256Hex(refreshToken))
    .is("revoked_at", null);
  if (update.error) throw update.error;
  return json(request, { status: "ok" });
});
