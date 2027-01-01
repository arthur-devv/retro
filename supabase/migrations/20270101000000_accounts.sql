-- Rift accounts: public profiles and their pictures.
--
-- What someone may do is decided here and never in the application, because
-- anyone can read the publishable key and send requests without Rift.
-- Every table has Row Level Security, and column grants on top of it: nobody
-- can set a date, an official badge or someone else's row.

-- ── helpers the API does not show ────────────────────────────────────

create schema if not exists private;
revoke all on schema private from public;
-- Policies and triggers run as the person who asks.
grant usage on schema private to authenticated;

-- What a name looks like at a glance: `R1ft_` and `rift` are the same.
create function private.look_alike(name text) returns text
language sql immutable strict parallel safe set search_path = '' as $$
  select replace(replace(
    regexp_replace(
      translate(
        lower(normalize(name, nfkd)),
        -- Digits, then Cyrillic and Greek letters that pass for Latin ones.
        '0134578lабсԁеһіјкморѕтухѵԝοριταεκνυχ',
        'oieastbiabcdehijkmopstyxvwopitaekvux'
      ),
      '[^a-z]', '', 'g'),
    'rn', 'm'), 'vv', 'w');
$$;

-- Names that would pass for Rift itself or the people who run it.
create function private.is_reserved(name text) returns boolean
language sql immutable strict parallel safe set search_path = '' as $$
  with seen as (select private.look_alike(name) as it)
  select
    it in (
      select private.look_alike(word) from unnest(array[
        'rift', 'riftapp', 'riftlauncher', 'riftgames', 'getrift', 'therift',
        'retro', 'arthurdevv', 'admin', 'administrator', 'moderator', 'mod',
        'staff', 'team', 'official', 'support', 'help', 'helpdesk', 'security',
        'system', 'root', 'owner', 'developer', 'contact', 'billing', 'abuse',
        'anonymous', 'deleted', 'everyone', 'unknown', 'null', 'undefined'
      ]) as word)
    or (it like '%rift%' and exists (
      select from unnest(array[
        'official', 'team', 'support', 'staff', 'admin', 'moderator', 'help',
        'security', 'developer', 'account', 'verified'
      ]) as word
      where it like '%' || private.look_alike(word) || '%'))
  from seen;
$$;

-- Control characters, and marks that are invisible or turn text round.
create function private.is_plain(value text) returns boolean
language sql immutable strict parallel safe set search_path = '' as $$
  select value = btrim(value)
    and value !~ U&'[\0001-\001F\007F-\009F\00AD\061C\115F\1160\180E\200B-\200F\2028-\202E\2060-\206F\3164\FEFF\FFA0]';
$$;

-- ── profiles ─────────────────────────────────────────────────────────

create table public.profiles (
  id uuid primary key references auth.users (id) on delete cascade,
  username text not null check (username ~ '^[a-z0-9][a-z0-9_]{1,18}[a-z0-9]$'),
  -- Unique, so that nobody can take a name that looks like yours.
  username_key text generated always as (
    case when private.look_alike(username) = '' then username else private.look_alike(username) end
  ) stored not null,
  display_name text not null check (
    char_length(display_name) between 1 and 40 and private.is_plain(display_name)
  ),
  bio text not null default '' check (char_length(bio) <= 200 and private.is_plain(bio)),
  -- In the bucket `avatars`, always in your own folder.
  avatar_path text check (
    avatar_path ~ '^[0-9a-f-]{36}/[0-9a-f-]{36}\.jpg$' and split_part(avatar_path, '/', 1) = id::text
  ),
  -- Only from the SQL editor: see docs/ACCOUNTS.md.
  is_official boolean not null default false,
  created_at timestamptz not null default now(),
  updated_at timestamptz not null default now(),
  constraint profiles_username_taken unique (username_key)
);
comment on table public.profiles is 'What everyone may see of an account. Never an email address.';

create function private.guard_profile() returns trigger
language plpgsql set search_path = '' as $$
begin
  if not new.is_official then
    if (tg_op = 'INSERT' or new.username <> old.username or old.is_official)
      and private.is_reserved(new.username) then
      raise exception 'username_reserved' using errcode = '23514';
    end if;
    if (tg_op = 'INSERT' or new.display_name <> old.display_name or old.is_official)
      and private.is_reserved(new.display_name) then
      raise exception 'display_name_reserved' using errcode = '23514';
    end if;
  end if;
  new.updated_at := now();
  return new;
end;
$$;
create trigger guard_profile before insert or update on public.profiles
for each row execute function private.guard_profile();

alter table public.profiles enable row level security;
-- New Supabase projects may still grant everything on a new table.
revoke all on public.profiles from public, anon, authenticated;
grant select (id, username, display_name, bio, avatar_path, is_official, created_at)
  on public.profiles to anon, authenticated;
grant insert (id, username, display_name, bio) on public.profiles to authenticated;
grant update (username, display_name, bio, avatar_path) on public.profiles to authenticated;

create policy "Profiles are public" on public.profiles
  for select to anon, authenticated using (true);
create policy "You make your own profile" on public.profiles
  for insert to authenticated with check (id = (select auth.uid()));
create policy "You change your own profile" on public.profiles
  for update to authenticated
  using (id = (select auth.uid())) with check (id = (select auth.uid()));

-- To say while you type whether a name can be had. Saving decides.
create function public.username_state(wanted text) returns text
language sql stable security definer set search_path = '' as $$
  select case
    when wanted !~ '^[a-z0-9][a-z0-9_]{1,18}[a-z0-9]$' then 'invalid'
    when private.is_reserved(wanted)
      and not exists (select from public.profiles where id = auth.uid() and is_official) then 'reserved'
    when exists (
      select from public.profiles
      where username_key = coalesce(nullif(private.look_alike(wanted), ''), wanted)
        and id is distinct from auth.uid()
    ) then 'taken'
    else 'free'
  end;
$$;

-- ── pictures ─────────────────────────────────────────────────────────

-- Anyone can see a picture. Rift draws it again before it is sent, without
-- the place and time a photo carries, and the server takes nothing else.
insert into storage.buckets (id, name, public, file_size_limit, allowed_mime_types)
values ('avatars', 'avatars', true, 524288, array['image/jpeg'])
on conflict (id) do update set
  public = excluded.public,
  file_size_limit = excluded.file_size_limit,
  allowed_mime_types = excluded.allowed_mime_types;

-- A new picture has a new name, and the old one goes after it is replaced.
-- A few may be there at once; more would use Rift as free storage.
create function private.may_add_avatar(wanted text) returns boolean
language sql stable security definer set search_path = '' as $$
  select wanted ~ '^[0-9a-f-]{36}/[0-9a-f-]{36}\.jpg$'
    and split_part(wanted, '/', 1) = auth.uid()::text
    and exists (select from public.profiles where id = auth.uid())
    and (
      select count(*) from storage.objects
      where bucket_id = 'avatars' and name like auth.uid()::text || '/%'
    ) < 5;
$$;

create policy "You add your own picture" on storage.objects
  for insert to authenticated
  with check (bucket_id = 'avatars' and private.may_add_avatar(name));
create policy "You list your own pictures" on storage.objects
  for select to authenticated
  using (bucket_id = 'avatars' and (storage.foldername(name))[1] = (select auth.uid())::text);
create policy "You remove your own pictures" on storage.objects
  for delete to authenticated
  using (bucket_id = 'avatars' and (storage.foldername(name))[1] = (select auth.uid())::text);

-- ── leaving ──────────────────────────────────────────────────────────

-- Removes the sign-in, and with it everything that refers to it. It takes no
-- argument, so it can only ever be your own account. Files cannot be removed
-- from here, so Rift removes your pictures first.
create function public.delete_account() returns void
language plpgsql security definer set search_path = '' as $$
declare
  me uuid := auth.uid();
begin
  if me is null then
    raise exception 'not_signed_in' using errcode = '28000';
  end if;
  if exists (
    select from storage.objects where bucket_id = 'avatars' and name like me::text || '/%'
  ) then
    raise exception 'pictures_remain' using errcode = '55000';
  end if;
  delete from auth.users where id = me;
end;
$$;

-- Everyone may run a new function unless told otherwise.
revoke all on all functions in schema private from public, anon, authenticated;
grant execute on function private.look_alike(text), private.is_reserved(text),
  private.is_plain(text), private.may_add_avatar(text) to authenticated;
revoke all on function public.username_state(text), public.delete_account()
  from public, anon, authenticated;
grant execute on function public.username_state(text), public.delete_account() to authenticated;
