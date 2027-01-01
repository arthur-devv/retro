-- The list of native projects on GitHub, and how far the search for them is.
--
-- Everyone may read it. Only the service in `rift/catalogue` writes, with a key
-- of its own that opens these two tables and nothing else. Supabase's secret
-- key could change every account, so it is not needed on that server.

-- Goes up with every change, so that Rift asks only for what is newer than
-- what it has.
create sequence private.catalogue_revision;

create table public.catalogue (
  -- GitHub's own number, which stays when a project gets another name.
  id bigint primary key check (id > 0),
  node text not null check (char_length(node) <= 100),
  released text not null check (char_length(released) <= 400),
  -- What Rift knows of it. Nothing when it is not to be listed any more; the
  -- row stays, so that Rift hears of it.
  repository jsonb check (
    repository is null or coalesce(
      (repository ->> 'id')::bigint = id
      and repository ->> 'name' ~ '^[A-Za-z0-9_.-]{1,100}/[A-Za-z0-9_.-]{1,100}$'
      and octet_length(repository::text) <= 1048576,
      false)
  ),
  -- When GitHub was asked about it, in seconds since 1970.
  checked bigint not null check (checked >= 0),
  revision bigint not null unique,
  updated_at timestamptz not null default now()
);

-- One row.
create table public.catalogue_status (
  only_one boolean primary key default true check (only_one),
  state text not null check (state in ('searching', 'waiting', 'trouble')),
  note text not null default '' check (char_length(note) <= 500),
  searches integer not null default 0,
  done integer not null default 0,
  looked_at integer not null default 0,
  found integer not null default 0,
  published integer not null default 0,
  began_at timestamptz,
  updated_at timestamptz not null default now()
);

-- The SHA-256 of the key, which is random and long. No row, nobody writes.
create table private.catalogue_writer (
  only_one boolean primary key default true check (only_one),
  key_hash text not null check (key_hash ~ '^[0-9a-f]{64}$')
);

alter table private.catalogue_writer enable row level security;
alter table public.catalogue enable row level security;
alter table public.catalogue_status enable row level security;
revoke all on public.catalogue, public.catalogue_status, private.catalogue_writer
  from public, anon, authenticated, service_role;
revoke all on sequence private.catalogue_revision from public, anon, authenticated, service_role;
grant select on public.catalogue, public.catalogue_status to anon, authenticated, service_role;
create policy "The catalogue is public" on public.catalogue
  for select to anon, authenticated using (true);
create policy "How far the search is, is public" on public.catalogue_status
  for select to anon, authenticated using (true);

-- The service sends its key beside the publishable one.
create function private.check_catalogue_writer() returns void
language plpgsql stable set search_path = '' as $$
declare
  key text := nullif(current_setting('request.headers', true), '')::json ->> 'x-catalogue-key';
begin
  if key is null or not exists (
    select from private.catalogue_writer
    where key_hash = encode(sha256(convert_to(key, 'UTF8')), 'hex')
  ) then
    raise exception 'not_the_catalogue_service' using errcode = '42501';
  end if;
end;
$$;

-- Take in some projects, all or none. What is the same already changes
-- nothing, so sending something twice does no harm. Says how many changed.
create function public.catalogue_put(entries jsonb) returns integer
language plpgsql security definer set search_path = '' as $$
declare
  changed integer;
begin
  perform private.check_catalogue_writer();
  -- One after another. Otherwise a lower revision could show up after a
  -- higher one, and Rift would never ask for it.
  perform pg_catalog.pg_advisory_xact_lock(7305421);
  insert into public.catalogue as c (id, node, released, repository, checked, revision)
  select (e ->> 'id')::bigint, e ->> 'node', e ->> 'released',
    nullif(e -> 'repository', 'null'::jsonb), (e ->> 'checked')::bigint,
    nextval('private.catalogue_revision')
  from jsonb_array_elements(entries) as e
  on conflict (id) do update set
    node = excluded.node, released = excluded.released, repository = excluded.repository,
    checked = excluded.checked, revision = excluded.revision, updated_at = now()
  where c.repository is distinct from excluded.repository and c.checked <= excluded.checked;
  get diagnostics changed = row_count;
  return changed;
end;
$$;

create function public.catalogue_progress(progress jsonb) returns void
language plpgsql security definer set search_path = '' as $$
begin
  perform private.check_catalogue_writer();
  insert into public.catalogue_status
    (state, note, searches, done, looked_at, found, published, began_at)
  select p.state, left(coalesce(p.note, ''), 500), p.searches, p.done, p.looked_at, p.found,
    p.published, to_timestamp(p.began)
  from jsonb_to_record(progress) as p (state text, note text, searches integer, done integer,
    looked_at integer, found integer, published integer, began bigint)
  on conflict (only_one) do update set
    state = excluded.state, note = excluded.note, searches = excluded.searches,
    done = excluded.done, looked_at = excluded.looked_at, found = excluded.found,
    published = excluded.published, began_at = excluded.began_at, updated_at = now();
end;
$$;

revoke all on function public.catalogue_put(jsonb), public.catalogue_progress(jsonb),
  private.check_catalogue_writer() from public, anon, authenticated, service_role;
-- Anyone may call them. They do nothing without the key.
grant execute on function public.catalogue_put(jsonb), public.catalogue_progress(jsonb) to anon;
