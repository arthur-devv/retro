# The catalogue service

Discover shows a list of native projects on GitHub. This page is for whoever runs the service that makes it. For what Rift does with the list, see the [guide](GUIDE.md#the-catalogue).

| Part | Does |
| --- | --- |
| `rift-catalogue`, on a server | Searches GitHub all the time and sends each change to the database within seconds |
| Supabase | Has the list (`catalogue`) and how far the search is (`catalogue_status`) |
| [`catalogue.yml`](../.github/workflows/catalogue.yml) | Puts the whole list into one file on the branch `catalogue`, which costs the database nothing to hand out |
| Rift | Takes the file the first time, then asks the database every hour for what changed |

Releases of Rift and the catalogue do not wait for each other. Without the service, the workflow searches GitHub itself. Without the database, Rift uses the file once a day. Without either, it keeps what it has.

## Set it up

You need a Debian 12 or 13 server, x86-64 or ARM64, that can reach the internet. It needs no open port.

1. **Create the tables.** Run [`20270104000000_catalogue.sql`](../supabase/migrations/20270104000000_catalogue.sql) in Supabase's SQL editor, or `supabase db push`.
2. **Make a GitHub token** for the service alone: a [fine-grained token](https://github.com/settings/personal-access-tokens/new) with **Public repositories** and no permissions.
3. **Make a secret key** for the service alone under **Project Settings → API Keys** in Supabase. It can change everything in the project, so it belongs on the server only.
4. **Download the service** from the newest run of [Catalogue service](https://github.com/arthur-devv/rift/actions/workflows/catalogue-service.yml) on `main`, and install it. It asks for the two secrets.

   ```sh
   sha256sum -c SHA256SUMS
   tar -xzf rift-catalogue-x86_64.tar.gz
   sudo ./rift-catalogue-x86_64/install.sh
   ```

5. When the first search is done, set the repository variable `CATALOGUE_SOURCE` to `supabase`. The workflow then takes the list from the database and no longer searches.

To update, do step 4 again. It goes on where it was.

## Watch it

```sh
journalctl -fu rift-catalogue
sudo STATE_DIRECTORY=/var/lib/private/rift-catalogue rift-catalogue status
```

Anyone can read the progress from the table `catalogue_status`. When `updated_at` is old while `state` is `searching`, the service has stopped.

## How it works

- **Nothing is lost.** Everything is in `/var/lib/rift-catalogue`: what was found, which searches are done and what the database has. Stopped at any point, it goes on there. What is sent twice changes nothing. If that folder is lost, it starts from the published file.
- **Only what changed.** Each known project is asked about in groups of 100. Only those with a new release, a push or another name are read in full.
- **GitHub's limits.** Searches, code searches and everything else have allowances of their own, and using up one does not hold back the others. When GitHub asks for a pause, everything pauses for that long. After trouble it tries again after one to five minutes.
- **What is listed.** A project has to be about a game and have a build for Linux or Windows. Forks without work of their own are skipped. A project that is deleted, or no longer fits, stays as an empty row, so that Rift hears of it. Archived projects stay and are hidden until you filter for them.
- **Who may write.** Only the secret key. The list decides nothing about installs: Rift asks GitHub for the release and checksum each time.

`REST_SECONDS` sets the pause after a whole search, 1800 by default.
