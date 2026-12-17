-- StatSEM accounts, subscriptions, desktop devices and licensing.
-- Every write goes through Edge Functions using the service role; signed-in
-- users can only read their own rows.

create extension if not exists pgcrypto;

-- ─── Profiles ───────────────────────────────────────────────────────────
create table public.profiles (
  id            uuid primary key references auth.users (id) on delete cascade,
  email         text not null,
  full_name     text,
  trial_ends_at timestamptz not null default (now() + interval '14 days'),
  created_at    timestamptz not null default now()
);

-- Every new account starts a 14-day trial.
create or replace function public.handle_new_user()
returns trigger
language plpgsql
security definer
set search_path = public
as $$
begin
  insert into public.profiles (id, email, full_name)
  values (
    new.id,
    coalesce(new.email, ''),
    coalesce(new.raw_user_meta_data ->> 'full_name', new.raw_user_meta_data ->> 'name')
  )
  on conflict (id) do nothing;
  return new;
end;
$$;

create trigger on_auth_user_created
  after insert on auth.users
  for each row execute function public.handle_new_user();

-- ─── Subscriptions (mirrors Razorpay, updated by webhooks) ──────────────
create table public.subscriptions (
  id                       uuid primary key default gen_random_uuid(),
  user_id                  uuid not null references auth.users (id) on delete cascade,
  plan                     text not null check (plan in ('monthly', 'yearly')),
  status                   text not null default 'created'
                           check (status in ('created', 'active', 'past_due', 'cancelled', 'expired')),
  current_period_end       timestamptz,
  cancel_at_period_end     boolean not null default false,
  razorpay_subscription_id text not null unique,
  razorpay_customer_id     text,
  -- Razorpay may deliver events out of order; older events never overwrite newer state.
  last_event_at            timestamptz,
  created_at               timestamptz not null default now(),
  updated_at               timestamptz not null default now()
);
create index subscriptions_user_idx on public.subscriptions (user_id);

-- ─── Desktop devices (max 2 active per user, enforced in desktop-exchange) ─
create table public.devices (
  id                 uuid primary key default gen_random_uuid(),
  user_id            uuid not null references auth.users (id) on delete cascade,
  fingerprint        text not null,
  name               text not null default 'Computer',
  platform           text not null default 'unknown',
  -- SHA-256 of the device's refresh token; the token itself is never stored.
  refresh_token_hash text not null unique,
  created_at         timestamptz not null default now(),
  last_seen_at       timestamptz not null default now(),
  revoked_at         timestamptz
);
create index devices_user_idx on public.devices (user_id) where revoked_at is null;

-- ─── One-time codes for the desktop sign-in hand-off (PKCE) ─────────────
create table public.desktop_auth_codes (
  code_hash      text primary key,
  user_id        uuid not null references auth.users (id) on delete cascade,
  code_challenge text not null,
  expires_at     timestamptz not null,
  used_at        timestamptz,
  created_at     timestamptz not null default now()
);

-- ─── Webhook log (unique event id makes processing idempotent) ──────────
create table public.payment_events (
  razorpay_event_id text primary key,
  type              text not null,
  payload           jsonb not null,
  received_at       timestamptz not null default now()
);

-- ─── Row-level security ─────────────────────────────────────────────────
alter table public.profiles enable row level security;
alter table public.subscriptions enable row level security;
alter table public.devices enable row level security;
alter table public.desktop_auth_codes enable row level security;
alter table public.payment_events enable row level security;

create policy "read own profile" on public.profiles
  for select using (auth.uid() = id);
create policy "read own subscriptions" on public.subscriptions
  for select using (auth.uid() = user_id);
create policy "read own devices" on public.devices
  for select using (auth.uid() = user_id);
-- desktop_auth_codes and payment_events: no policies, service role only.

-- Devices: never expose the refresh-token hash or fingerprint to the browser.
-- (A column-level revoke is ignored while a table-level grant exists, so
-- revoke the table and grant back only the safe columns.)
revoke all on public.devices from anon, authenticated;
grant select (id, user_id, name, platform, created_at, last_seen_at, revoked_at)
  on public.devices to authenticated;
revoke all on public.desktop_auth_codes, public.payment_events from anon, authenticated;

-- ─── Daily safety net: expire subscriptions whose period has ended ──────
-- Covers a lost webhook. past_due keeps a 5-day grace (matches entitlement.ts).
create or replace function public.expire_lapsed_subscriptions()
returns void
language sql
security definer
set search_path = public
as $$
  update public.subscriptions
     set status = 'expired', updated_at = now()
   where (status in ('active', 'cancelled') and current_period_end < now())
      or (status = 'past_due' and current_period_end < now() - interval '5 days');

  delete from public.desktop_auth_codes where expires_at < now() - interval '1 day';
$$;

create extension if not exists pg_cron;
select cron.schedule('expire-lapsed-subscriptions', '15 3 * * *',
                     $$select public.expire_lapsed_subscriptions()$$);
