// HTTP helpers for the Edge Functions.

/** Browser origins allowed to call website-facing functions (comma-separated). */
function allowedOrigins(): string[] {
  return (Deno.env.get("WEB_ORIGINS") ?? "http://localhost:5190")
    .split(",")
    .map((o) => o.trim())
    .filter(Boolean);
}

export function corsHeaders(request: Request): Record<string, string> {
  const origin = request.headers.get("Origin") ?? "";
  const headers: Record<string, string> = {
    "Access-Control-Allow-Headers": "authorization, apikey, content-type, x-client-info",
    "Access-Control-Allow-Methods": "POST, OPTIONS",
    Vary: "Origin",
  };
  if (allowedOrigins().includes(origin)) headers["Access-Control-Allow-Origin"] = origin;
  return headers;
}

export function json(request: Request, body: unknown, status = 200): Response {
  return new Response(JSON.stringify(body), {
    status,
    headers: { ...corsHeaders(request), "Content-Type": "application/json" },
  });
}

export function preflight(request: Request): Response | null {
  return request.method === "OPTIONS" ? new Response(null, { headers: corsHeaders(request) }) : null;
}

export async function readJson(request: Request): Promise<Record<string, unknown>> {
  try {
    const body = await request.json();
    return body && typeof body === "object" && !Array.isArray(body) ? body : {};
  } catch {
    return {};
  }
}

export function requireEnv(name: string): string {
  const value = Deno.env.get(name);
  if (!value) throw new Error(`Missing environment variable ${name}`);
  return value;
}

export function str(value: unknown, max = 512): string | null {
  return typeof value === "string" && value.length > 0 && value.length <= max ? value : null;
}

export function nowSeconds(): number {
  return Math.floor(Date.now() / 1000);
}

/** Wraps a handler: OPTIONS preflight, POST only, and errors become 500 without leaking details. */
export function serve(handler: (request: Request) => Promise<Response>): void {
  Deno.serve(async (request) => {
    const pre = preflight(request);
    if (pre) return pre;
    if (request.method !== "POST") return json(request, { error: "method_not_allowed" }, 405);
    try {
      return await handler(request);
    } catch (error) {
      console.error(error);
      return json(request, { error: "server_error" }, 500);
    }
  });
}
