# Subscriptions and licensing

StatSEM is sold as a monthly or yearly subscription, with a 14-day free trial
that needs no card. The desktop app works only while the trial or subscription
is live. Without one, users can still open, save and export their projects, but
analyses are off.

## How it works

```
Website (web/)            Supabase (cloud/supabase/)              Desktop app
signup/login ───────────► Auth (email, Google, Microsoft)
pricing → Razorpay ─────► razorpay-webhook → subscriptions table
                          desktop-authorize / desktop-exchange ◄── "Sign in" (browser + loopback + PKCE)
                          license-check → SIGNED license ──────► shell verifies (Ed25519 public key built in)
                                                                  ├─ every 60 s: local expiry check (offline OK)
                                                                  ├─ every 6 h / on wake: server re-check
                                                                  └─ LICENSE line → engine refuses analyses if invalid
```

- **License.** `base64url(JSON).base64url(Ed25519 signature)`, signed by the
  server. It carries `valid_until = min(subscription end, now + 3 days)`. Only
  the server has the private key.
- **Offline.** The app runs on its last license for up to 3 days without
  internet. After that, or once the subscription has ended, it locks.
- **Left open.** A local timer checks `valid_until` every minute. The server is
  asked every 6 hours and whenever the computer wakes from sleep. Expiry
  therefore locks the app within a minute offline, or by the next check online.
- **Clock tampering.** The app remembers the latest time it has seen. If the
  clock moves back by more than a day, or a license appears to be issued in the
  future, it asks the server before continuing.
- **Enforcement.**
  - The engine verifies the license itself. Analyses, bootstrap, power, MGA,
    statistics and data derivation return HTTP 402 without one.
  - Workspace and project open/save/import/export always work.
  - The allowlist is `requires_license` in `backend-rust/src/server.rs`, so any
    new endpoint needs a license by default.
- **Devices.** Up to 2 computers per account (also enforced by a database
  trigger, so two simultaneous sign-ins cannot exceed it). At most 4 new
  computers may join an account in 30 days, so one subscription cannot be
  rotated across many PCs. Users sign a computer out from the account page or
  with **Sign out** in Settings.
- **Trial.** Starts at signup (`profiles.trial_ends_at`) and stops counting once
  the user has paid. **One trial per computer** (`trial_devices`): a new email
  address on the same computer gets no trial.
- **Paid access.** Based on `subscriptions.paid_until`, which only
  `subscription.activated` / `subscription.charged` (or a verified checkout)
  can move forward. Razorpay's `current_end` is never trusted for access: it
  advances when a cycle starts, before the renewal charge succeeds.
- **Payment failure / late renewal.** Access continues for **at most 3 days**
  after the paid period, then stops. The offline license never extends past
  that, because `valid_until = min(entitled_until, issued + 3 days)`.
- **Cancellation.** Access ends exactly at the end of the paid period (no grace).
- **Clock tampering.** The app and the engine count real elapsed time with the
  monotonic clock, so setting the clock back or freezing it offline does not
  keep a license alive.
- **Development switch.** `STATSEM_LICENSE_DISABLED=1` is ignored by any app or
  engine built with the production key.

## Code map

| Part | Where |
|---|---|
| Database schema, row-level security, daily expiry job | `cloud/supabase/migrations/` |
| Edge Functions | `cloud/supabase/functions/*/index.ts` |
| Shared server logic (entitlement, license signing, Razorpay, PKCE) | `cloud/supabase/functions/_shared/` |
| Website | `web/` |
| License format and verification (engine + shell) | `backend-rust/src/license_token.rs` |
| Engine enforcement | `backend-rust/src/server.rs` (`requires_license`, `apply_license_line`) |
| Desktop sign-in, monitor and state | `src-tauri/src/subscription/` |
| Frontend gate, lock overlay, banners | `frontend/src/components/SubscriptionGate.tsx`, `AccountSection.tsx`, `utils/subscription.ts` |

## One-time setup (production)

### 1. License keys

```sh
node tools/generate-license-keys.mjs prod --out ~/statsem-secrets.env
```

- The private key (`LICENSE_SIGNING_KEY`) goes into `~/statsem-secrets.env`, a
  private file outside the repository. It is never printed.
- The public key (`STATSEM_LICENSE_PUBLIC_KEY`) is printed. It is not secret;
  set it when building the app.

Back up `~/statsem-secrets.env` in a password manager. Losing the private key
means every installed app must be updated with a new public key.

### 2. Supabase

1. Create a project at supabase.com and install the Supabase CLI.
2. Run:
   ```sh
   cd cloud
   supabase link --project-ref <your-project-ref>
   supabase db push --remote
   ```
3. In the dashboard, go to **Database → Extensions** and enable `pg_cron`
   before `db push` if the migration reports it missing. (Supabase CLI 3+
   targets the local stack by default; `--remote` pushes to the linked project.)
4. Under **Authentication → Providers**:
   - **Email:** enable, with "Confirm email" on.
   - **Google:** create an OAuth client in Google Cloud Console. Use the
     redirect URI Supabase shows, `https://<ref>.supabase.co/auth/v1/callback`.
   - **Azure (Microsoft):** create an app registration in the Microsoft Entra
     admin center with the same redirect URI. Account types: "Any organizational
     directory and personal Microsoft accounts". Leave the tenant URL as `common`.
5. Under **Authentication → URL Configuration**:
   - Site URL: your website, e.g. `https://app.statsem.org`.
   - Redirect URLs: `https://app.statsem.org/**`.

### 3. Razorpay

1. Under **Subscriptions → Plans**, create two plans: Monthly (period monthly,
   interval 1) and Yearly (period yearly, interval 1). Note their `plan_...` ids.
2. Under **Account & Settings → API Keys**, generate keys. Start with
   `rzp_test_` keys.
3. Under **Webhooks**, add `https://<ref>.supabase.co/functions/v1/razorpay-webhook`:
   - Set a secret.
   - Select all `subscription.*` events.

### 4. Secrets and functions

Add the Razorpay values and `WEB_ORIGINS` to `~/statsem-secrets.env` (one
`NAME=value` per line, as in `cloud/supabase/functions/.env.example`), then run:

```sh
supabase secrets set --env-file ~/statsem-secrets.env
supabase functions deploy
```

`config.toml` already disables Supabase JWT checks for the four functions that
authenticate themselves: the webhook, desktop-exchange, license-check and
device-signout.

### 5. Website

1. Copy `web/.env.example` to `web/.env.local` and fill in:
   - the Supabase URL and anon key
   - the display prices (the amount actually charged is set on the Razorpay plan)
   - the download links
2. Run `npm --prefix web run build` and deploy `web/dist` to any static host.
   SPA rewrites for Vercel, Netlify and Cloudflare Pages are included.

### 6. Desktop release build

A release build refuses to compile without these three settings, so it can
never ship pointing at the development server:

```sh
export STATSEM_LICENSE_PUBLIC_KEY=<public key from step 1>
export STATSEM_API_URL=https://<ref>.supabase.co/functions/v1
export STATSEM_WEB_URL=https://app.statsem.org
npm run build
```

## Local development

- **Without the license server:**
  ```sh
  STATSEM_LICENSE_DISABLED=1 npm run dev
  ```
  This skips sign-in and lets the engine run analyses. It is honoured only by
  debug builds; release builds strip the variable.
- **With a local server** (needs Docker and the Supabase CLI):
  ```sh
  node tools/generate-license-keys.mjs dev   # once; writes cloud/supabase/functions/.env
  cd cloud && supabase start && supabase functions serve --env-file supabase/functions/.env
  npm --prefix web run dev                   # http://localhost:5190
  npm run dev                                # debug builds use the local URLs and the dev key
  ```
  Copy the anon key that `supabase start` prints into `web/.env.local`. Add
  Razorpay test keys and plan ids to `cloud/supabase/functions/.env`. To test
  webhooks locally, expose port 54321 with a tunnel (e.g. `ngrok`) and point a
  test-mode Razorpay webhook at it.
- **Faster re-checks while testing:**
  ```sh
  STATSEM_RECHECK_SECONDS=30 npm run dev
  ```
  Debug builds only.
- **Release build against the dev server:**
  ```sh
  STATSEM_ALLOW_DEV_LICENSING=1 npm run build
  ```

## Tests

```sh
npm --prefix cloud test                               # entitlement, signing, PKCE, Razorpay mapping
cargo test --manifest-path backend-rust/Cargo.toml license
cargo test --manifest-path src-tauri/Cargo.toml       # sign-in callback, state rules, verification
```

## Known limits

- **Refunds.** A refund does not end access by itself. Cancel the subscription
  in the Razorpay dashboard when refunding, and the `subscription.cancelled`
  webhook ends access.
- **Trial abuse.** Limited to one trial per computer fingerprint. Someone who
  can change their machine ID (e.g. a fresh VM) can still get another trial.
- **Offline file tampering.** The "latest time seen" is stored in
  `subscription.json`; someone who edits it before each launch while staying
  offline can stretch a license. It still needs a license issued while paid,
  and any online check ends it.
- **Cracking.** Any offline check can be defeated by patching the binaries.
  These checks keep honest users honest. They are not DRM.
- **Linux.** The refresh token is stored in the kernel keyring and is lost on
  reboot, so Linux users sign in again after restarting.
