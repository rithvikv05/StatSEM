// Business rules shared by every function. Keep in sync with the desktop app
// (src-tauri/src/subscription/config.rs) and the SQL safety-net job.

export const TRIAL_DAYS = 14;
export const MAX_DEVICES = 2;
/**
 * The most access anyone gets after the last PAID period ends: covers a late
 * renewal webhook or Razorpay retrying a failed card. Never more than 3 days.
 */
export const PAST_DUE_GRACE_SECONDS = 3 * 24 * 3600;
/** One free trial per computer. */
export const TRIAL_DEVICE_LIMIT_MESSAGE = "This computer has already used a StatSEM free trial.";
/** New computers an account may register in 30 days (limits rotating one account across many PCs). */
export const MAX_NEW_DEVICES_PER_30_DAYS = 4;
/** How long a signed license works without reaching the server. */
export const OFFLINE_GRACE_SECONDS = 3 * 24 * 3600;
/** Lifetime of the one-time desktop sign-in code. */
export const DESKTOP_CODE_TTL_SECONDS = 5 * 60;
/** Razorpay billing cycles per subscription before it must be renewed manually. */
export const TOTAL_COUNT = { monthly: 120, yearly: 10 } as const;

export type Plan = "monthly" | "yearly";
export type LicensePlan = Plan | "trial";

export function isPlan(value: unknown): value is Plan {
  return value === "monthly" || value === "yearly";
}
