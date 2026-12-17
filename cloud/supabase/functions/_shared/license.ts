// Signed desktop licenses.
//
// Format: base64url(payload JSON) "." base64url(Ed25519 signature over the
// payload JSON bytes). The desktop app and the engine verify it with the
// public key compiled into them (backend-rust/src/license_token.rs). Only this
// server holds the private key.

import { OFFLINE_GRACE_SECONDS, type LicensePlan } from "./config.ts";
import { base64Decode, base64UrlEncode, utf8 } from "./encoding.ts";
import type { EntitlementStatus } from "./entitlement.ts";

export interface LicensePayload {
  v: 1;
  /** Supabase user id. */
  sub: string;
  email: string;
  plan: LicensePlan;
  status: EntitlementStatus;
  device_id: string;
  /** Device fingerprint the license is bound to. */
  fp: string;
  /** Unix seconds. */
  iat: number;
  /** When access ends (unix seconds), including at most 3 days for a renewal to be collected. */
  entitled_until: number;
  /** End of the last paid period, or the trial end: shown as the renewal date. */
  paid_until: number;
  /** The license stops working here: min(entitled_until, iat + offline grace). */
  valid_until: number;
  cancel_at_period_end: boolean;
}

export interface LicenseInput {
  userId: string;
  email: string;
  plan: LicensePlan;
  status: EntitlementStatus;
  deviceId: string;
  fingerprint: string;
  entitledUntil: number;
  paidUntil: number;
  cancelAtPeriodEnd: boolean;
  now: number;
}

export function buildLicensePayload(input: LicenseInput): LicensePayload {
  return {
    v: 1,
    sub: input.userId,
    email: input.email,
    plan: input.plan,
    status: input.status,
    device_id: input.deviceId,
    fp: input.fingerprint,
    iat: input.now,
    entitled_until: input.entitledUntil,
    paid_until: input.paidUntil,
    valid_until: Math.min(input.entitledUntil, input.now + OFFLINE_GRACE_SECONDS),
    cancel_at_period_end: input.cancelAtPeriodEnd,
  };
}

let cachedKey: { source: string; key: CryptoKey } | null = null;

/** Imports a base64 PKCS#8 Ed25519 private key (as made by tools/generate-license-keys.mjs). */
export async function importSigningKey(pkcs8Base64: string): Promise<CryptoKey> {
  if (cachedKey?.source === pkcs8Base64) return cachedKey.key;
  const key = await crypto.subtle.importKey(
    "pkcs8",
    base64Decode(pkcs8Base64),
    { name: "Ed25519" },
    false,
    ["sign"],
  );
  cachedKey = { source: pkcs8Base64, key };
  return key;
}

export async function signLicense(payload: LicensePayload, key: CryptoKey): Promise<string> {
  const body = utf8(JSON.stringify(payload));
  const signature = new Uint8Array(await crypto.subtle.sign({ name: "Ed25519" }, key, body));
  return `${base64UrlEncode(body)}.${base64UrlEncode(signature)}`;
}
