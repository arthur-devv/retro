-- People who are signed in publish reviews. Who a review is from, its dates
-- and whether a moderator took it down stay out of reach.

-- As `is_plain`, but with paragraphs.
create function private.is_plain_text(value text) returns boolean
language sql immutable strict parallel safe set search_path = '' as $$
  select private.is_plain(replace(value, E'\n', ' ')) and value !~ E'\n{3}';
$$;

alter table public.reviews
  add constraint reviews_body_plain check (private.is_plain_text(body)),
  add constraint reviews_origin_plain check (private.is_plain(system) and private.is_plain(version));

-- Nobody plays this much. It slows down who would flood the lists.
create function private.guard_review() returns trigger
language plpgsql set search_path = '' as $$
begin
  if (
    select count(*) from public.reviews
    where user_id = new.user_id and created_at > now() - interval '1 hour'
  ) >= 30 then
    raise exception 'too_many_reviews' using errcode = '23514';
  end if;
  return new;
end;
$$;
create trigger guard_review before insert on public.reviews
for each row execute function private.guard_review();

-- One that was taken down stays as it is. Otherwise deleting it and writing it
-- again would bring it back. Deleting the account still removes it.
alter policy "You change your own reviews" on public.reviews
  using (user_id = (select auth.uid()) and not hidden);
alter policy "You remove your own reviews" on public.reviews
  using (user_id = (select auth.uid()) and not hidden);

grant insert (user_id, project, score, body, system, version) on public.reviews to authenticated;
grant update (score, body, system, version) on public.reviews to authenticated;
grant delete on public.reviews to authenticated;

revoke all on function private.is_plain_text(text), private.guard_review()
  from public, anon, authenticated;
grant execute on function private.is_plain_text(text) to authenticated;
