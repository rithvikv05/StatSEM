// Supabase clients for the Edge Functions.

import { createClient, type SupabaseClient, type User } from "npm:@supabase/supabase-js@2";
import { requireEnv } from "./http.ts";

let admin: SupabaseClient | null = null;

/** Service-role client: bypasses row-level security. Server-side only. */
export function adminClient(): SupabaseClient {
  admin ??= createClient(requireEnv("SUPABASE_URL"), requireEnv("SUPABASE_SERVICE_ROLE_KEY"), {
    auth: { persistSession: false, autoRefreshToken: false },
  });
  return admin;
}

/** The signed-in website user from the request's `Authorization: Bearer <jwt>`. */
export async function requireUser(request: Request): Promise<User | null> {
  const header = request.headers.get("Authorization") ?? "";
  const jwt = header.startsWith("Bearer ") ? header.slice(7) : "";
  if (!jwt) return null;
  const { data, error } = await adminClient().auth.getUser(jwt);
  return error || !data.user ? null : data.user;
}
