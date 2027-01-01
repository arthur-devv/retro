-- Room for what comes next: ratings, written reviews and synchronisation.
--
-- Rift does not use any of it yet. The rules are in place, but nobody is
-- granted to write: each feature brings a migration with its own grants.

-- ── ratings and reviews ──────────────────────────────────────────────

-- A rating is a review without text. One for each person and project.
create table public.reviews (
  id uuid primary key default gen_random_uuid(),
  user_id uuid not null references public.profiles (id) on delete cascade,
  -- The repository on GitHub, in small letters, as in Rift's reviews.json.
  project text not null check (project ~ '^[a-z0-9_.-]{1,39}/[a-z0-9_.-]{1,100}$'),
  score smallint not null check (score between 0 and 100),
  body text not null default '' check (char_length(body) <= 2000),
  system text not null default '' check (char_length(system) <= 40),
  version text not null default '' check (char_length(version) <= 40),
  -- A moderator took it down.
  hidden boolean not null default false,
  created_at timestamptz not null default now(),
  updated_at timestamptz not null default now(),
  unique (user_id, project)
);
create index reviews_of_a_project on public.reviews (project, created_at desc) where not hidden;

create function private.touch() returns trigger
language plpgsql set search_path = '' as $$
begin
  new.updated_at := now();
  return new;
end;
$$;
create trigger touch before update on public.reviews
for each row execute function private.touch();

alter table public.reviews enable row level security;
revoke all on public.reviews from public, anon, authenticated;
grant select on public.reviews to anon, authenticated;
create policy "Reviews are public unless hidden" on public.reviews
  for select to anon, authenticated using (not hidden);
create policy "You see your own reviews" on public.reviews
  for select to authenticated using (user_id = (select auth.uid()));
create policy "You write your own reviews" on public.reviews
  for insert to authenticated with check (user_id = (select auth.uid()));
create policy "You change your own reviews" on public.reviews
  for update to authenticated
  using (user_id = (select auth.uid())) with check (user_id = (select auth.uid()));
create policy "You remove your own reviews" on public.reviews
  for delete to authenticated using (user_id = (select auth.uid()));

-- As the person who asks, so it counts only what they may see.
create view public.project_ratings with (security_invoker = true) as
  select project, round(avg(score))::int as score, count(*)::int as reviews
  from public.reviews where not hidden group by project;
revoke all on public.project_ratings from public, anon, authenticated;
grant select on public.project_ratings to anon, authenticated;

-- ── synchronisation ──────────────────────────────────────────────────

-- Small records such as a game's status, by what they are and their key.
-- `revision` lets a device see that another one was faster, and a deleted
-- record stays as a mark so that no device brings it back.
create table public.sync_records (
  user_id uuid not null references auth.users (id) on delete cascade,
  kind text not null check (kind ~ '^[a-z_]{1,40}$'),
  key text not null check (char_length(key) between 1 and 300),
  value jsonb not null default '{}' check (octet_length(value::text) <= 16384),
  revision bigint not null default 1 check (revision > 0),
  deleted boolean not null default false,
  updated_at timestamptz not null default now(),
  primary key (user_id, kind, key)
);
create index sync_records_changed on public.sync_records (user_id, updated_at);

alter table public.sync_records enable row level security;
-- Not even to read: synchronisation does not exist yet.
revoke all on public.sync_records from public, anon, authenticated;
create policy "Only you reach your own records" on public.sync_records
  for all to authenticated
  using (user_id = (select auth.uid())) with check (user_id = (select auth.uid()));

revoke all on function private.touch() from public, anon, authenticated;
