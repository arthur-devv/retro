# Security

## Reporting a vulnerability

On the project’s GitHub page, open **Security → Report a vulnerability**. If the form is unavailable, use an existing private channel to contact the maintainer. Keep vulnerability details out of public issues.

Describe the Rift version, operating system and affected operation. Include a small synthetic fixture if it helps reproduce the issue. Remove credentials, personal file paths, ROMs and saves before submitting. Keep details private while a fix is being prepared.

## Supported versions

Security fixes target the current `main` branch and the newest Rift release. Retro 1.0.x, the earlier version, gets security fixes too.

## Trust boundaries

Native library settings select local executables and arguments. Keep that file under your control. Use `--trust-legacy-launch` only with a legacy export you generated and inspected. Any executable selected by either configuration runs with your account permissions.

Rift reads the configured ROM directories and artwork folders, and writes progress and cover selections under its XDG configuration directory. Emulators manage their own save locations. The iiDB cover picker sends your search queries and image requests to iiDB when you use it. The API key stays in memory for the current Rift session. To complete your library, Rift fetches lists of games from the libretro database on GitHub, compares your files with them on your computer, asks Wikidata, Wikipedia, libretro and Steam about the games it recognised, and sends Steam the titles of PC games you added yourself. You can turn this off under **Settings → Appearance**. If you add a SteamGridDB key, Rift also sends SteamGridDB the names of games that still lack artwork and stores that key in its configuration directory, readable only by your user.

### Emulators

Rift never runs as root. Package installs and removals go through `pkexec` after you confirm them, with package names that are fixed in Rift’s source. Official releases are downloaded over HTTPS and must match the SHA-256 that GitHub publishes for the file. That detects a damaged or replaced download, not a compromised project account. AUR packages run build scripts from other users, and Rift says so before using them. Installed emulators run with your account permissions.

A game is passed to an emulator as one argument, never through a shell. A Pegasus export can select a managed emulator only through its console ID. Its own launch commands stay disabled without `--trust-legacy-launch`.

Update checks contact archlinux.org, aur.archlinux.org, flathub.org and api.github.com, at most once a day unless you ask. They contain package names only. You can turn them off.

### Accounts

A Rift account is optional. Signing in happens in your browser, and Rift never sees the password of your Google or GitHub account. What is kept to stay signed in is in the keyring of your system, or in a file that only your user can read if there is none. The server has your email address, which others cannot see, your public profile, and the reviews you publish, with the specs of your computer if you leave them in. Nothing of your library, saves or progress is sent.

The key for the server in Rift is public. What someone may do is decided by the rules of the database, which are [in this repository](supabase/migrations) and [explained here](docs/ACCOUNTS.md#who-may-do-what). Never publish the secret or `service_role` key of the project.

### Discover

Discover installs programs that other people publish on GitHub, after you confirm it. Rift checks that the download is the file GitHub has. It does not review the program, which runs with your account permissions. Searching sends general words, or the title of one game when you look for its versions. A GitHub sign-in is optional and is stored in a file that only your user can read. The list of projects comes from a file on the `catalogue` branch of this repository. It is not trusted with installs: Rift asks GitHub for the release and checksum again each time.

External artwork previews and imports are limited to supported raster formats. Rift uses the distribution's WebKitGTK, GTK and SDL libraries, and Retro uses its Qt and SDL. OpenSSL is part of Rift itself, so its fixes arrive with a new Rift release. Apply security updates through your package manager. [Debian Qt Base security tracker](https://security-tracker.debian.org/tracker/source-package/qt6-base) · [Debian Qt SVG security tracker](https://security-tracker.debian.org/tracker/source-package/qt6-svg)
