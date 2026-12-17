// Website /desktop-login → issues a one-time code for the signed-in user. The
// browser passes it to the desktop app's loopback listener; the app redeems it
// with its PKCE verifier in desktop-exchange.

import { DESKTOP_CODE_TTL_SECONDS } from "../_shared/config.ts";
import { randomToken, sha256Hex } from "../_shared/encoding.ts";
import { json, readJson, serve } from "../_shared/http.ts";
import { isValidChallenge } from "../_shared/pkce.ts";
import { adminClient, requireUser } from "../_shared/supabase.ts";

serve(async (request) => {
  const user = await requireUser(request);
  if (!user) return json(request, { error: "unauthorized" }, 401);

  const { code_challenge } = await readJson(request);
  if (!isValidChallenge(code_challenge)) return json(request, { error: "invalid_challenge" }, 400);

  const code = randomToken();
  const insert = await adminClient().from("desktop_auth_codes").insert({
    code_hash: await sha256Hex(code),
    user_id: user.id,
    code_challenge,
    expires_at: new Date(Date.now() + DESKTOP_CODE_TTL_SECONDS * 1000).toISOString(),
  });
  if (insert.error) throw insert.error;
  return json(request, { code });
});
