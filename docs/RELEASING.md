# Releasing Rift

```sh
gh workflow run release.yml -f version=0.9.1
```

Or on GitHub: **Actions → Release → Run workflow**. That is all. Nobody has to watch it. GitHub sends an email if it fails, and nothing is published in that case.

It releases the newest commit of `main`. Before you start, describe what changed under `## Unreleased` at the top of `CHANGELOG.md`. That text becomes the release notes.

| Option | What it does |
| --- | --- |
| `-f version=0.9.1` | The version. It must be higher than the last release |
| `-f hotfix=true` | [For an urgent fix](#an-urgent-fix) |
| `-f note="Rift starts again on Fedora."` | Adds a change that is not in the changelog |
| `-f rehearse=true` | Does everything except publish |

## What happens

1. **Version and notes.** Checks the version, and writes it and the closed changelog into the source. It fails here, within a minute, if something is missing.
2. **Tests** and **Packages** run at the same time, on Linux and Windows. The packages are started on clean systems.
3. **Sign and publish.** Compares the packages with the checksums of the builds, signs the automatic updates and uploads everything to a draft. Once GitHub has every file, and the website's own code finds the downloads, the draft is published and becomes GitHub's **Latest** release.

Publishing is one step at the very end, so people see all files or none. Rift and the website read GitHub's list of releases, so automatic updates and the download buttons need nothing else.

`main` only changes through pull requests, and a release does not need one. The version is in a commit that only the tag `rift-vVERSION` points to, one step after `main`. So `rift/Cargo.toml` and the changelog on `main` may be behind. To bring them up to date in any later pull request, run `python3 .github/scripts/release.py record`. The next release works either way.

The channel, `beta` or `stable`, is in `rift/Cargo.toml`. Change it with a pull request. It decides whether the title, the notes, the app and the website say beta. Every release becomes **Latest** either way, so after the first stable one, do not release betas with this workflow: everyone would get them.

Never change the **pre-release** setting of a published release. Rift checks the signature of an update against it and would refuse the update. Releases through 0.9.0 are signed as pre-releases, later ones are not.

## An urgent fix

Merge the fix, then run:

```sh
gh workflow run release.yml -f version=0.9.2 -f hotfix=true -f note="Rift starts again."
```

It still runs all tests and builds, signs and starts every package. It starts the archive only on Debian 13 and the AppImage only on Ubuntu 24.04, so trouble with another distribution's servers cannot hold up the fix. It releases all of `main`, not just the fix.

## When something fails

| Problem | What to do |
| --- | --- |
| A download or a machine failed | `gh run rerun RUN --failed`. What was already built is used again |
| Rift itself has a bug | Merge a fix and start the release again with the same version |
| It was published, and the last step is red | Look at the [releases](https://github.com/arthur-devv/rift/releases). Run the failed job again: it changes nothing and only tries the downloads |
| The tag exists, but no release | Run the failed job again. If you need another commit, delete the tag first |
| A published release is bad | Publish a higher version. Rift never goes back to a lower one |

## The signing key

Rift installs only updates signed with one Ed25519 key. It is the secret `RIFT_UPDATE_KEY` in the environment `release`, which only workflows on `main` can use. Rehearsals and pull requests make a key of their own instead, which no copy of Rift accepts. Keep a backup outside GitHub: a secret cannot be read again, and without the key every user would have to update by hand.

To set it up once, as an owner of the repository:

```sh
gh api -X PUT repos/arthur-devv/rift/environments/release \
  -F 'deployment_branch_policy[protected_branches]=false' \
  -F 'deployment_branch_policy[custom_branch_policies]=true'
gh api -X POST repos/arthur-devv/rift/environments/release/deployment-branch-policies -f name=main
gh secret set RIFT_UPDATE_KEY --env release --repo arthur-devv/rift < /path/to/update.pem
```
