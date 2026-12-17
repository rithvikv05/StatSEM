-- Security hardening: access is based on payments Razorpay confirmed, one
-- free trial per computer, an atomic device limit, and no public RPC access
-- to maintenance functions.

-- ─── Paid period ────────────────────────────────────────────────────────
-- End of the last period Razorpay confirmed as paid (subscription.activated /
-- subscription.charged). current_period_end advances when a new cycle starts,
-- before the renewal charge succeeds, so it must never grant access by itself.
alter table public.subscriptions add column paid_until timestamptz;

update public.subscriptions
   set paid_until = current_period_end
 where status in ('active', 'past_due', 'cancelled')
   and current_period_end is not null;

-- ─── One free trial per computer ────────────────────────────────────────
-- The first account to start a trial on a device fingerprint owns it.
create table public.trial_devices (
  fingerprint text primary key,
  user_id     uuid not null references auth.users (id) on delete cascade,
  created_at  timestamptz not null default now()
);
alter table public.trial_devices enable row level security;
revoke all on public.trial_devices from anon, authenticated;

-- ─── Device limit, enforced atomically ──────────────────────────────────
-- desktop-exchange checks the limit too; this closes the race where two
-- computers sign in at the same moment.
create or replace function public.enforce_device_limit()
returns trigger
language plpgsql
set search_path = public
as $$
begin
  perform pg_advisory_xact_lock(hashtext('devices:' || new.user_id::text));
  if (select count(*) from public.devices
       where user_id = new.user_id and revoked_at is null) >= 2 then
    raise exception 'device_limit' using errcode = 'P0001';
  end if;
  return new;
end;
$$;

create trigger devices_enforce_limit
  before insert on public.devices
  for each row execute function public.enforce_device_limit();

-- ─── Daily safety net, now on the paid period with a 3-day maximum ──────
create or replace function public.expire_lapsed_subscriptions()
returns void
language sql
security definer
set search_path = public
as $$
  update public.subscriptions
     set status = 'expired', updated_at = now()
   where (status in ('active', 'past_due')
          and coalesce(paid_until, current_period_end) < now() - interval '3 days')
      or (status = 'cancelled'
          and coalesce(least(paid_until, current_period_end), current_period_end) < now());

  delete from public.desktop_auth_codes where expires_at < now() - interval '1 day';
$$;

-- Functions in public are callable through the REST API by default.
revoke execute on function public.expire_lapsed_subscriptions() from public, anon, authenticated;
revoke execute on function public.handle_new_user() from public, anon, authenticated;
revoke execute on function public.enforce_device_limit() from public, anon, authenticated;
