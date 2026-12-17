// Unit tests for the runtime-neutral shared modules.
// Run: node --test cloud/supabase/functions/tests/   (Node 23+; also works with `deno test`)

import assert from "node:assert/strict";
import { generateKeyPairSync, verify as nodeVerify } from "node:crypto";
import { test } from "node:test";
import { OFFLINE_GRACE_SECONDS, PAST_DUE_GRACE_SECONDS } from "../_shared/config.ts";
import { base64UrlDecode, base64UrlEncode, hmacSha256Hex, randomToken } from "../_shared/encoding.ts";
import { computeEntitlement, type SubscriptionRow } from "../_shared/entitlement.ts";
import { buildLicensePayload, importSigningKey, signLicense } from "../_shared/license.ts";
import { challengeFor, isValidChallenge, verifyPkce } from "../_shared/pkce.ts";
import { paidThrough } from "../_shared/subscriptions.ts";
import { mapSubscription, subscriptionUserId, verifyCheckoutSignature, verifyWebhookSignature } from "../_shared/razorpay.ts";

const NOW = 1_800_000_000;
const iso = (s: number) => new Date(s * 1000).toISOString();
const DAY = 86_400;

function sub(partial: Partial<SubscriptionRow>): SubscriptionRow {
  return {
    plan: "monthly",
    status: "active",
    current_period_end: iso(NOW + 10 * DAY),
    paid_until: iso(NOW + 10 * DAY),
    cancel_at_period_end: false,
    ...partial,
  };
}

test("base64url round-trips arbitrary bytes", () => {
  const bytes = new Uint8Array([0, 255, 62, 63, 250, 1, 2]);
  assert.deepEqual(base64UrlDecode(base64UrlEncode(bytes)), bytes);
  assert.match(randomToken(), /^[A-Za-z0-9_-]{43}$/);
});

test("entitlement: new user is in trial", () => {
  const e = computeEntitlement({ trial_ends_at: iso(NOW + 5 * DAY) }, [], NOW);
  assert.equal(e.entitled, true);
  if (e.entitled) {
    assert.equal(e.plan, "trial");
    assert.equal(e.status, "trialing");
    assert.equal(e.entitledUntil, NOW + 5 * DAY);
  }
});

test("entitlement: trial over and never paid → expired trial", () => {
  const e = computeEntitlement({ trial_ends_at: iso(NOW - DAY) }, [], NOW);
  assert.deepEqual(e, { entitled: false, reason: "expired", plan: "trial", endedAt: NOW - DAY });
});

test("entitlement: no profile, no subscription", () => {
  assert.deepEqual(computeEntitlement(null, [], NOW), {
    entitled: false, reason: "no_subscription", plan: null, endedAt: null,
  });
});

test("entitlement: active subscription wins over trial; renewal date is the paid date", () => {
  const e = computeEntitlement({ trial_ends_at: iso(NOW + 5 * DAY) }, [sub({ plan: "yearly" })], NOW);
  assert.ok(e.entitled && e.plan === "yearly" && e.status === "active");
  if (e.entitled) {
    assert.equal(e.paidUntil, NOW + 10 * DAY);
    assert.equal(e.entitledUntil, NOW + 10 * DAY + PAST_DUE_GRACE_SECONDS);
  }
});

test("entitlement: grace after the paid period is 3 days at most", () => {
  assert.equal(PAST_DUE_GRACE_SECONDS, 3 * DAY);
  for (const status of ["active", "past_due"] as const) {
    const e = computeEntitlement(null, [sub({ status, paid_until: iso(NOW - DAY) })], NOW);
    assert.ok(e.entitled && e.status === "past_due" && e.entitledUntil === NOW + 2 * DAY, status);
    const later = computeEntitlement(null, [sub({ status, paid_until: iso(NOW - 3 * DAY - 1) })], NOW);
    assert.equal(later.entitled, false, status);
  }
});

test("entitlement: a failed renewal cannot borrow the next period (current_end advanced, not paid)", () => {
  // Razorpay moved current_end a month ahead when the cycle started, but the charge failed.
  const e = computeEntitlement(null, [
    sub({ status: "past_due", current_period_end: iso(NOW + 29 * DAY), paid_until: iso(NOW - 2 * DAY) }),
  ], NOW);
  assert.ok(e.entitled && e.entitledUntil === NOW + DAY);
  const gone = computeEntitlement(null, [
    sub({ status: "active", current_period_end: iso(NOW + 26 * DAY), paid_until: iso(NOW - 4 * DAY) }),
  ], NOW);
  assert.equal(gone.entitled, false);
});

test("entitlement: cancelled keeps access until the paid period ends, with no grace", () => {
  const e = computeEntitlement(null, [sub({ status: "active", cancel_at_period_end: true })], NOW);
  assert.ok(e.entitled && e.status === "cancelled" && e.cancelAtPeriodEnd && e.entitledUntil === NOW + 10 * DAY);
  const over = computeEntitlement(null, [sub({ status: "active", cancel_at_period_end: true, paid_until: iso(NOW - 1) })], NOW);
  assert.equal(over.entitled, false);
  const ended = computeEntitlement(null, [sub({ status: "cancelled", current_period_end: iso(NOW - 1), paid_until: iso(NOW - 1) })], NOW);
  assert.deepEqual(ended, { entitled: false, reason: "expired", plan: "monthly", endedAt: NOW - 1 });
  // Cancelled immediately: ends then, not at the end of the paid period.
  const immediate = computeEntitlement(null, [sub({ status: "cancelled", current_period_end: iso(NOW - 1) })], NOW);
  assert.equal(immediate.entitled, false);
});

test("entitlement: expired subscription does not restore an unused trial", () => {
  const e = computeEntitlement(
    { trial_ends_at: iso(NOW + DAY) },
    [sub({ status: "expired", current_period_end: iso(NOW - DAY), paid_until: iso(NOW - DAY) })],
    NOW,
  );
  assert.equal(e.entitled, false);
});

test("entitlement: rows never paid grant nothing, whatever their status says", () => {
  for (const status of ["created", "active", "past_due", "cancelled"] as const) {
    const e = computeEntitlement({ trial_ends_at: iso(NOW - DAY) }, [sub({ status, paid_until: null })], NOW);
    assert.equal(e.entitled, false, status);
  }
  // …and an abandoned checkout does not cancel a running trial.
  const trial = computeEntitlement({ trial_ends_at: iso(NOW + DAY) }, [sub({ status: "created", paid_until: null })], NOW);
  assert.ok(trial.entitled && trial.plan === "trial");
});

test("payments: only confirmed charges move the paid date", () => {
  const entity = { id: "sub_1", plan_id: "plan_m", status: "active", current_end: NOW + 30 * DAY, paid_count: 1 };
  assert.equal(paidThrough(entity, true), iso(NOW + 30 * DAY));
  assert.equal(paidThrough(entity, false), null);
  assert.equal(paidThrough({ ...entity, status: "pending" }, true), null);
  assert.equal(paidThrough({ ...entity, paid_count: 0 }, true), null);
});

test("license: valid_until is capped by offline grace and by entitlement", () => {
  const base = {
    userId: "u", email: "a@b.c", plan: "monthly" as const, status: "active" as const,
    deviceId: "d", fingerprint: "f".repeat(64), paidUntil: NOW, cancelAtPeriodEnd: false, now: NOW,
  };
  assert.equal(buildLicensePayload({ ...base, entitledUntil: NOW + 30 * DAY }).valid_until, NOW + OFFLINE_GRACE_SECONDS);
  assert.equal(buildLicensePayload({ ...base, entitledUntil: NOW + 3600 }).valid_until, NOW + 3600);
});

test("license: signature verifies with the raw public key", async () => {
  const { privateKey, publicKey } = generateKeyPairSync("ed25519");
  const pkcs8 = privateKey.export({ format: "der", type: "pkcs8" }).toString("base64");
  const key = await importSigningKey(pkcs8);
  const payload = buildLicensePayload({
    userId: "u", email: "a@b.c", plan: "trial", status: "trialing", deviceId: "d",
    fingerprint: "a".repeat(64), entitledUntil: NOW + DAY, paidUntil: NOW + DAY, cancelAtPeriodEnd: false, now: NOW,
  });
  const token = await signLicense(payload, key);
  const [body, sig] = token.split(".");
  assert.deepEqual(JSON.parse(new TextDecoder().decode(base64UrlDecode(body))), payload);
  assert.ok(nodeVerify(null, base64UrlDecode(body), publicKey, base64UrlDecode(sig)));

  // The desktop embeds the raw 32-byte key: the last 32 bytes of the SPKI DER.
  const raw = publicKey.export({ format: "der", type: "spki" }).subarray(-32);
  assert.equal(raw.length, 32);

  const tampered = base64UrlEncode(new TextEncoder().encode(JSON.stringify({ ...payload, valid_until: NOW + 999 * DAY })));
  assert.ok(!nodeVerify(null, base64UrlDecode(tampered), publicKey, base64UrlDecode(sig)));
});

test("pkce: S256 challenge verification", async () => {
  const verifier = randomToken(48);
  const challenge = await challengeFor(verifier);
  assert.ok(isValidChallenge(challenge));
  assert.ok(await verifyPkce(verifier, challenge));
  assert.ok(!(await verifyPkce(randomToken(48), challenge)));
  assert.ok(!(await verifyPkce("short", challenge)));
  assert.ok(!(await verifyPkce(undefined, challenge)));
  // RFC 7636 appendix B test vector.
  assert.equal(await challengeFor("dBjftJeZ4CVP-mB92K27uhbUJU1p1r_wW1gFWFOEjXk"), "E9Melhoa2OwvFrEMTJguCHaoeK1t8URWbuGJSstw-cM");
});

test("razorpay: webhook and checkout signatures", async () => {
  const body = '{"event":"subscription.activated"}';
  const sig = await hmacSha256Hex("whsec", body);
  assert.ok(await verifyWebhookSignature(body, sig, "whsec"));
  assert.ok(!(await verifyWebhookSignature(body + " ", sig, "whsec")));
  assert.ok(!(await verifyWebhookSignature(body, null, "whsec")));
  assert.ok(!(await verifyWebhookSignature(body, sig, "")));

  const checkoutSig = await hmacSha256Hex("keysecret", "pay_1|sub_1");
  assert.ok(await verifyCheckoutSignature("pay_1", "sub_1", checkoutSig, "keysecret"));
  assert.ok(!(await verifyCheckoutSignature("pay_2", "sub_1", checkoutSig, "keysecret")));
});

test("razorpay: status mapping", () => {
  const base = { id: "sub_1", plan_id: "plan_m", customer_id: "cust_1", current_end: NOW + 30 * DAY };
  assert.deepEqual(mapSubscription({ ...base, status: "active" }), {
    status: "active", current_period_end: iso(NOW + 30 * DAY), razorpay_customer_id: "cust_1",
  });
  assert.equal(mapSubscription({ ...base, status: "pending" }).status, "past_due");
  assert.equal(mapSubscription({ ...base, status: "halted" }).status, "expired");
  assert.equal(mapSubscription({ ...base, status: "completed" }).status, "expired");
  assert.equal(mapSubscription({ ...base, status: "authenticated" }).status, "created");
  const cancelledNow = mapSubscription({ ...base, status: "cancelled", ended_at: NOW });
  assert.equal(cancelledNow.status, "cancelled");
  assert.equal(cancelledNow.current_period_end, iso(NOW));
  assert.equal(subscriptionUserId({ ...base, status: "active", notes: { user_id: "u1" } }), "u1");
  assert.equal(subscriptionUserId({ ...base, status: "active", notes: [] }), null);
});
