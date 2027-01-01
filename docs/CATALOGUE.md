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

You need a Debian 12 or 13 server, x86-64 or ARM64, with systemd. The service only calls out, over HTTPS, to `api.github.com`, `raw.githubusercontent.com` and the Supabase project. **Forward no port for it.** systemd forbids it to open one.

1. **Create the tables.** Run [`20270104000000_catalogue.sql`](../supabase/migrations/20270104000000_catalogue.sql) in Supabase's SQL editor, or `supabase db push --remote`.
2. **Make a GitHub token** for the service alone: a [fine-grained token](https://github.com/settings/personal-access-tokens/new) with **Public repositories** and no permissions. Note when it expires: after that the log says that GitHub does not accept the token, and the list stays as it is.
3. **Download the service** from the newest run of [Catalogue service](https://github.com/arthur-devv/rift/actions/workflows/catalogue-service.yml) on `main`, and install it. It asks for the GitHub token and makes the key for the database itself.

   ```sh
   sha256sum -c SHA256SUMS
   tar -xzf rift-catalogue-x86_64.tar.gz
   sudo ./rift-catalogue-x86_64/install.sh
   ```

4. **Let it write.** The installer ends with the fingerprint of its key. Run this in the SQL editor with that fingerprint:

   ```sql
   insert into private.catalogue_writer (key_hash) values ('FINGERPRINT')
   on conflict (only_one) do update set key_hash = excluded.key_hash;
   ```

5. When the first search is done, set the repository variable `CATALOGUE_SOURCE` to `supabase`. The workflow then takes the list from the database and searches only when the service is away.

To update, do step 3 again. It goes on where it was. For a new GitHub token, first run `sudo rm /etc/rift-catalogue/github-token`. To remove the service:

```sh
sudo systemctl disable --now rift-catalogue
sudo rm -r /etc/systemd/system/rift-catalogue.service /usr/local/bin/rift-catalogue /etc/rift-catalogue /var/lib/private/rift-catalogue
```

To take its right to write away, run `delete from private.catalogue_writer;`.

## Watch it

```sh
sudo journalctl -fu rift-catalogue
sudo STATE_DIRECTORY=/var/lib/private/rift-catalogue rift-catalogue status
```

`status` ends with 0 when all is well and with 1 otherwise, for a monitor of your own.

- **On the server:** systemd starts it with the system, and again ten seconds after a crash. When it hangs, its watchdog restarts it.
- **From outside:** it writes to the table `catalogue_status` at least every five minutes, which anyone can read. When that is two hours old, the workflow searches instead and its scheduled run fails, so GitHub sends an email.

## When the server is off

Rift and the website never ask it for anything. Rift reads from Supabase and from the published file, and the website is made of files. The list only stops growing until the workflow takes over, within six hours.

## How it works

- **Nothing is lost.** A change reaches the database whole or not at all, and rows are never deleted. When more than a tenth of the projects would go at once, nothing is sent. Its place is in `/var/lib/rift-catalogue`: what was found, which searches are done and what the database has. Stopped at any point, it goes on there. What is sent twice changes nothing. Before each search it also takes in what the workflow published, and the workflow keeps what the database has not heard of yet. If that folder is lost, it starts from the published file.
- **Only what changed.** Each known project is asked about in groups of 100. Only those with a new release, a push or another name are read in full.
- **GitHub's limits.** Searches, code searches and everything else have allowances of their own, and using up one does not hold back the others. When GitHub asks for a pause, everything pauses for that long. After trouble it tries again after one to five minutes.
- **What is listed.** A project has to be about a game and have a build for Linux or Windows. Forks without work of their own are skipped. A project that is deleted, or no longer fits, stays as an empty row, so that Rift hears of it. Archived projects stay and are hidden until you filter for them.
- **Who may write.** Only who has the key of the service. It opens two functions that change the catalogue, and nothing else: no accounts, no reviews. Supabase's secret key is not needed, and the service refuses it. The list decides nothing about installs: Rift asks GitHub for the release and checksum each time.

`REST_SECONDS` sets the pause after a whole search, 1800 by default.
