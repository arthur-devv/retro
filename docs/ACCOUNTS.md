# Rift accounts

Accounts are optional. They run on [Supabase](https://supabase.com): sign-in, one Postgres database and one bucket for profile pictures. This page is for whoever runs that project. For using an account, see the [guide](GUIDE.md#rift-account).

## Set up the Supabase project

### 1. Create the tables

Open **SQL Editor**, then paste and run these files in this order:

1. [`supabase/migrations/20270101000000_accounts.sql`](../supabase/migrations/20270101000000_accounts.sql)
2. [`supabase/migrations/20270101000100_community.sql`](../supabase/migrations/20270101000100_community.sql)
3. [`supabase/migrations/20270102000000_reviews.sql`](../supabase/migrations/20270102000000_reviews.sql)
4. [`supabase/migrations/20270103000000_verdicts.sql`](../supabase/migrations/20270103000000_verdicts.sql)
5. [`supabase/migrations/20270104000000_catalogue.sql`](../supabase/migrations/20270104000000_catalogue.sql), for the [catalogue service](CATALOGUE.md)

With the Supabase CLI, `supabase link` and `supabase db push --remote` do the same.

### 2. Allow the way back to Rift

Under **Authentication → URL Configuration**:

| Field | Value |
| --- | --- |
| Site URL | `https://arthur-devv.github.io/rift/` |
| Redirect URLs | `http://127.0.0.1:*/callback` |

The browser hands the sign-in back to Rift on this computer. The port is another one each time.

### 3. Google

1. In the [Google Cloud console](https://console.cloud.google.com/auth/overview), set up the consent screen: app name, support address, audience **External**. Rift needs only the scopes `openid`, `email` and `profile`.
2. Under **Clients**, create an OAuth client of type **Web application**. Its authorised redirect URI is `https://PROJECT.supabase.co/auth/v1/callback`.
3. Under **Authentication → Sign In / Providers → Google** in Supabase, turn Google on and enter the client ID and secret.
4. Publish the app on Google's **Audience** page. Until then only the test users you list there can sign in.

### 4. Email

Email needs your own mail service. Supabase's built-in one sends only to members of the project, two messages an hour, and on the free plan its templates cannot be changed, so it sends a link where Rift needs a code.

1. Under **Sign In / Providers → Email**, keep **Email** and **Confirm email** on.
2. Under **Emails → SMTP Settings**, enter your mail service.
3. Under **Emails → Templates**, paste [`supabase/templates/code.html`](../supabase/templates/code.html) into both **Magic link or OTP** and **Confirm sign up**. New addresses get the second one.

### 5. GitHub, if you want it

Create an [OAuth app](https://github.com/settings/developers) with the callback `https://PROJECT.supabase.co/auth/v1/callback`, then turn GitHub on in Supabase with its client ID and secret. Rift shows the button only while it is on. This has nothing to do with the GitHub account that Discover can use.

### 6. Turn off what Rift does not use

Keep **Anonymous sign-ins** and **Manual linking** off.

### 7. Connect Rift

Put two public values from **Project Settings → API Keys** into [`project.json`](../rift/crates/core/src/account/project.json):

```json
{
  "url": "https://PROJECT.supabase.co",
  "key": "sb_publishable_…"
}
```

Without them, Rift says that accounts are not set up. To try another project without a new build, start Rift with `RIFT_SUPABASE_URL` and `RIFT_SUPABASE_KEY`.

To see whether the project is ready, run `cargo test --workspace --lib the_real_server_is_ready -- --ignored` in `rift/`. It only reads.

The publishable key is made to be public. **Never put the secret key, the `service_role` key, the database password or a provider's client secret in this repository or in Rift.** Nothing here needs them, not even the [catalogue service](CATALOGUE.md). Rift refuses a key that is not publishable, and a test checks the file.

## Official accounts

Names such as `rift`, `admin` and `support`, and names that look like them, are refused. To give one to an account of ours, sign up with any username and run this in the SQL editor:

```sql
update public.profiles
set is_official = true, username = 'rift', display_name = 'Rift'
where username = 'the_name_you_chose';
```

The profile then shows **Official**. Nobody can set this from Rift or through the API.

## Take a review down

Run this in the SQL editor:

```sql
update public.reviews set hidden = true
where project = 'owner/name'
  and user_id = (select id from public.profiles where username = 'their_name');
```

Only its author still sees it, and it no longer counts for the project. They cannot change it, or delete it to write it again. Rift has no button to report a review yet.

## Who may do what

The database decides. Anyone can take the publishable key out of Rift and send requests of their own.

| | Everyone | Signed in |
| --- | --- | --- |
| `profiles` | Read | Create and change your own, but not its date or badge |
| `avatars` | See a picture by its address | Add, list and remove your own: JPEG, 512 KB, five at most |
| `reviews` | Read those that are not hidden | The same, and write, change and remove your own: one for each project, 30 new ones an hour |
| `project_ratings` | Read how many say what of each project | The same |
| `catalogue`, `catalogue_status` | Read | The same. Only the [service](CATALOGUE.md) writes, with a key of its own |
| `sync_records` | Nothing | Nothing yet |
| `username_state()` | Nothing | Ask whether a name can be had |
| `delete_account()` | Nothing | Delete your own account |

- **Alike names.** Usernames are unique by what they look like: `paul` and `pau1` are the same.
- **Email addresses** stay in `auth.users`, which the API does not show.
- **Synchronisation** has a table and rules, but nobody may use it yet. That feature adds its `grant` in a migration of its own.

Test the rules on a real Postgres, without Docker or a Supabase project:

```sh
cd supabase/tests && npm ci && npm test
```

`supabase/tests/live.sh` tries the real project with Rift's own code. It makes two accounts, without sending an email, and removes them again. It needs the Supabase CLI, signed in and linked with `supabase link`.

## In Rift

| Module | Does |
| --- | --- |
| `account` | Who is signed in, the profile, and renewing the sign-in before it runs out |
| `account/server` | The requests to Supabase, and what its errors mean |
| `account/callback` | The address on this computer that the browser comes back to |
| `account/keeper` | Keeps the sign-in between starts |
| `account/reviews` | Published reviews, and how many say what of each project |

- **Browser.** Signing in uses PKCE: a code that is caught on the way is worth nothing without the secret Rift kept. Rift listens on `127.0.0.1` only while you sign in, and never sees your Google or GitHub password.
- **Email.** A code instead of a password, so there is no password to lose.
- **Secret.** Only the refresh token is stored: in the Secret Service on Linux, Credential Manager on Windows or Keychain on macOS. Without one it goes into `~/.local/share/rift/session`, readable by you only, and Settings says so. The access token stays in memory.
- **Offline.** `~/.local/share/rift/account.json` has the profile, so that it shows without a connection. Only an answer that the sign-in has ended signs you out.
- **Pictures** are drawn again as a 512 × 512 JPEG before they are sent. Where and when a photo was taken is not in it.
- **Reviews** are published only when you choose **Publish**. Your own verdict and notes in Discover stay in `reviews.json` on this computer. The specs are text the author can change or leave out.
- **Without an account** Rift contacts Supabase to show ratings and reviews of native versions, and when you open the sign-in window or a profile. It asks for the ratings of all projects at once, so lists do not tell the server which ones you see. Opening a project asks for its reviews.
