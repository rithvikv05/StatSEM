// PKCE (RFC 7636, S256) for the desktop sign-in hand-off: the desktop app keeps
// the verifier; only its SHA-256 (the challenge) passes through the browser.

import { base64UrlEncode, sha256, timingSafeEqual, utf8 } from "./encoding.ts";

const VERIFIER = /^[A-Za-z0-9\-._~]{43,128}$/;
const CHALLENGE = /^[A-Za-z0-9\-_]{43}$/;

export function isValidChallenge(challenge: unknown): challenge is string {
  return typeof challenge === "string" && CHALLENGE.test(challenge);
}

export async function challengeFor(verifier: string): Promise<string> {
  return base64UrlEncode(await sha256(utf8(verifier)));
}

export async function verifyPkce(verifier: unknown, challenge: string): Promise<boolean> {
  if (typeof verifier !== "string" || !VERIFIER.test(verifier)) return false;
  return timingSafeEqual(await challengeFor(verifier), challenge);
}
