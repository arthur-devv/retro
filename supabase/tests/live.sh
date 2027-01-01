#!/bin/sh
# Try the real Supabase project with Rift's own code. It makes two accounts
# without sending an email, and removes them again, also after a failure.
# Needs the Supabase CLI, signed in and linked to the project.
set -eu
cd "$(dirname "$0")/../.."
supabase=${SUPABASE:-supabase}
tag=$(od -An -N4 -tx1 /dev/urandom | tr -d ' \n' | tr '[0-9]' '[g-p]')
code=$(od -An -N4 -tu4 /dev/urandom | tr -d ' \n' | awk '{ printf "%08d", $1 % 100000000 }')
query() { "$supabase" db query --remote --yes "$1" </dev/null; }

clean() {
  query "delete from auth.users where email in ('ann-$tag@example.com', 'bob-$tag@example.com')" >/dev/null
}
trap clean EXIT
# What signing in by email leaves behind, with a code we know.
query "
  with made as (
    insert into auth.users (instance_id, id, aud, role, email, raw_app_meta_data, raw_user_meta_data,
      created_at, updated_at, email_confirmed_at, recovery_sent_at, recovery_token,
      confirmation_token, email_change, email_change_token_new)
    select '00000000-0000-0000-0000-000000000000', gen_random_uuid(), 'authenticated', 'authenticated', email,
      '{\"provider\":\"email\",\"providers\":[\"email\"]}', '{}', now(), now(), now(), now(),
      encode(sha224(convert_to(email || '$code', 'UTF8')), 'hex'), '', '', ''
    from unnest(array['ann-$tag@example.com', 'bob-$tag@example.com']) as email
    returning id, email)
  insert into auth.identities (provider_id, user_id, identity_data, provider, last_sign_in_at, created_at, updated_at)
  select id::text, id, jsonb_build_object('sub', id::text, 'email', email), 'email', now(), now(), now() from made
" >/dev/null
RIFT_LIVE_TAG=$tag RIFT_LIVE_CODE=$code \
  cargo test --locked --workspace --manifest-path rift/Cargo.toml --lib the_real_server_keeps_its_rules -- --ignored
