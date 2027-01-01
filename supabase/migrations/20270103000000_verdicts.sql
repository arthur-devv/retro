-- A review says how a project runs, in one of three ways, and on what computer.
-- Nobody had published a score yet. If someone had, this would stop here.

drop view public.project_ratings;
alter table public.reviews
  drop column score,
  add column verdict text not null check (verdict in ('great', 'problems', 'broken')),
  -- What the author lets others see of their computer, or nothing.
  add column specs text not null default ''
    constraint reviews_specs_plain check (char_length(specs) <= 200 and private.is_plain(specs));
grant insert (verdict, specs), update (verdict, specs) on public.reviews to authenticated;

-- As the person who asks, so it counts only what they may see.
create view public.project_ratings with (security_invoker = true) as
  select project,
    count(*) filter (where verdict = 'great')::int as great,
    count(*) filter (where verdict = 'problems')::int as problems,
    count(*) filter (where verdict = 'broken')::int as broken,
    count(*)::int as reviews
  from public.reviews where not hidden group by project;
revoke all on public.project_ratings from public, anon, authenticated;
grant select on public.project_ratings to anon, authenticated;
