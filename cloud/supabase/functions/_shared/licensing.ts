// Looks up a user's entitlement and issues a signed license for one device.

import type { SupabaseClient } from "npm:@supabase/supabase-js@2";
import { computeEntitlement, type Entitlement, type SubscriptionRow } from "./entitlement.ts";
import { nowSeconds, requireEnv } from "./http.ts";
import { buildLicensePayload, importSigningKey, signLicense } from "./license.ts";

export async function loadEntitlement(db: SupabaseClient, userId: string): Promise<{
  entitlement: Entitlement;
  email: string;
}> {
  const [profile, subs] = await Promise.all([
    db.from("profiles").select("email, trial_ends_at").eq("id", userId).maybeSingle(),
    db.from("subscriptions")
      .select("plan, status, current_period_end, paid_until, cancel_at_period_end")
      .eq("user_id", userId),
  ]);
  if (profile.error) throw profile.error;
  if (subs.error) throw subs.error;
  return {
    entitlement: computeEntitlement(profile.data, (subs.data ?? []) as SubscriptionRow[], nowSeconds()),
    email: profile.data?.email ?? "",
  };
}

/** The body desktop-exchange and license-check return to the app. */
export type LicenseResponse =
  | { status: "ok"; license: string }
  | {
    status: "expired" | "no_subscription" | "trial_used";
    plan: string | null;
    ended_at: number | null;
    email: string;
  };

/**
 * One free trial per computer: the first account to start a trial on a
 * fingerprint owns it. Another account on the same computer gets no trial,
 * so making new email addresses does not restart the trial.
 */
async function trialAllowedOnDevice(db: SupabaseClient, userId: string, fingerprint: string): Promise<boolean> {
  const claim = await db
    .from("trial_devices")
    .upsert({ fingerprint, user_id: userId }, { onConflict: "fingerprint", ignoreDuplicates: true });
  if (claim.error) throw claim.error;
  const { data, error } = await db.from("trial_devices").select("user_id").eq("fingerprint", fingerprint).single();
  if (error) throw error;
  return data.user_id === userId;
}

export async function licenseResponse(
  db: SupabaseClient,
  userId: string,
  device: { id: string; fingerprint: string },
): Promise<LicenseResponse> {
  const { entitlement, email } = await loadEntitlement(db, userId);
  if (!entitlement.entitled) {
    return { status: entitlement.reason, plan: entitlement.plan, ended_at: entitlement.endedAt, email };
  }
  if (entitlement.plan === "trial" && !(await trialAllowedOnDevice(db, userId, device.fingerprint))) {
    return { status: "trial_used", plan: "trial", ended_at: null, email };
  }
  const payload = buildLicensePayload({
    userId,
    email,
    plan: entitlement.plan,
    status: entitlement.status,
    deviceId: device.id,
    fingerprint: device.fingerprint,
    entitledUntil: entitlement.entitledUntil,
    paidUntil: entitlement.paidUntil,
    cancelAtPeriodEnd: entitlement.cancelAtPeriodEnd,
    now: nowSeconds(),
  });
  const key = await importSigningKey(requireEnv("LICENSE_SIGNING_KEY"));
  return { status: "ok", license: await signLicense(payload, key) };
}
