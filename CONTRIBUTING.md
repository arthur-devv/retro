# Contributing to Rift

[Starter tasks](https://github.com/arthur-devv/rift/labels/good%20first%20issue) · [Roadmap](ROADMAP.md) · [Discussions](https://github.com/arthur-devv/rift/discussions)

Use Discussions for setup questions, proposals and hardware reports. [File a bug](https://github.com/arthur-devv/rift/issues/new/choose) with the package filename or commit, distribution, steps, expected result and actual result. For suspected vulnerabilities use [private reporting](SECURITY.md).

## Pick an issue

New to Rift? Start with a [good first issue](https://github.com/arthur-devv/rift/labels/good%20first%20issue). Each one lists the relevant files and acceptance criteria. Larger tasks are labelled [help wanted](https://github.com/arthur-devv/rift/labels/help%20wanted).

Comment on the issue before you start so others know it is taken. Ask questions there too. The suggested approach in an issue is a starting point. If you see a simpler or better solution, describe it in the issue or your pull request.

## Build and test

For Windows builds, follow the [Windows test guide](docs/WINDOWS.md). Before publishing the next Rift release, [check the Windows release requirements](docs/WINDOWS.md#release-assets) for the installer and portable ZIP.

Fork the repository, clone your fork and create a topic branch. New work belongs in [`rift/`](rift). Install [its build tools](docs/INSTALL.md#build-from-source), then run these commands from the checkout.

```sh
npm --prefix rift/ui ci
npm --prefix rift/ui run build
cd rift
cargo build --release -p rift --features custom-protocol
./target/release/rift --config ../examples/sample/library.json
```

The first build takes several minutes, later ones about one. The last command opens the bundled sample, which needs no emulator or game. To keep your own data out of it, set `XDG_CONFIG_HOME`, `XDG_DATA_HOME` and `XDG_CACHE_HOME` to a temporary folder.

While you work, run `rift/check.sh`. It tests only what you changed since `main`, usually in under 10 seconds.

| Command | Tests |
| --- | --- |
| `rift/check.sh` | What you changed |
| `rift/check.sh artwork` | One group: a file in `rift/crates/core/tests/`, or `ui` |
| `rift/check.sh all` | Everything in `rift/`. You rarely need it, because GitHub does this |

If you run Cargo yourself, use `--workspace --test NAME` and not `-p rift-core`, which builds the dependencies a second time.

### What GitHub checks

| Change | Checks |
| --- | --- |
| Documentation | Links, headings and installed files |
| Interface, core or window of Rift | The tests of those parts |
| Dependencies or packaging | Those, plus packages that are started on clean systems: the archive on Debian 13 and Arch Linux, the AppImage also on Ubuntu and Fedora |
| The Qt app | Its tests on both systems |
| Anything merged to `main` | Every app that changed is also packaged and started on both systems |

[`changes.py`](.github/scripts/changes.py) holds these rules. A file it does not know runs everything. A failing test is a bug in the test or in Rift: fix it, do not rerun it until it passes. Let a test wait for what should happen, not for a guessed amount of time.

### Releasing Rift

1. Raise the version in `rift/Cargo.toml` and set `channel` there to `beta` or `stable`, update `CHANGELOG.md` and merge.
2. Wait for **All checks passed** on that commit on `main`.
3. Publish the archive, AppImage and `SHA256SUMS` that run built and tested, not local builds: `gh run download RUN -n rift-linux-x86_64`. Tag the same commit `rift-vVERSION`.
4. Attach the [Windows files](docs/WINDOWS.md#release-assets) to the draft before you publish it. GitHub then puts a **Download Rift** section with links to the files at the top of the notes, so don't write one yourself. It fails if a file is missing. Attach the file, then run **Release notes** again with the tag.

## Where to work

| Area | Starting point |
| --- | --- |
| Library, emulators, native versions, saves and artwork | `rift/crates/core/src/`, tests in `rift/crates/core/tests/` |
| Window, controller and command line | `rift/desktop/src/` |
| Interface | `rift/ui/src/` |

The [architecture](docs/ARCHITECTURE.md) lists what each module does. After changing a type that the interface uses, run `RIFT_BINDINGS=write cargo test`.

### The earlier Qt app

Retro lives in `src/` and `qml/`. New features belong in Rift. To fix something in Retro, install [its dependencies](docs/INSTALL.md#build-it-from-source), then run:

```sh
cmake -S . -B build -G Ninja -DCMAKE_BUILD_TYPE=Debug
cmake --build build
ctest --test-dir build --output-on-failure
git diff --check
```

For an isolated UI session, use a temporary profile and a placeholder file. No emulator or game download is needed.

```sh
sample=$(mktemp -d)
mkdir "$sample/games"
touch "$sample/games/Example.demo"
echo '{"systems":[{"id":"demo","name":"Demo","directory":"games","extensions":["demo"]}]}' > "$sample/library.json"
XDG_CONFIG_HOME="$sample/config" XDG_DATA_HOME="$sample/data" XDG_CACHE_HOME="$sample/cache" \
  build/retro --config "$sample/library.json" --qml "$PWD/qml"
```

`--qml` loads the interface from your checkout, so QML changes need only a restart, not a rebuild. `./run` rebuilds and then starts the app this way, and passes any further options through. To capture the interface without opening a window, add `--window-size 960x540 --shot /tmp/retro.png` to the command above. Prefix it with `QT_QPA_PLATFORM=offscreen QT_QUICK_BACKEND=software` on a headless machine.

You can also try the bundled two-console sample with `build/retro --config examples/sample/library.json --qml "$PWD/qml"`.

| Area | Starting point | Test |
| --- | --- | --- |
| Scanning, titles, artwork discovery, imports and launch arguments | `src/Scanner.cpp`, `src/Titles.cpp`, `src/Library.cpp`, `src/Launcher.cpp`, `src/Check.cpp` | `library_tests` |
| Emulators, installation and updates ([overview](docs/EMULATORS.md#for-contributors)) | `src/emulators/`, `qml/ui/EmulatorsPage.qml` | `emulator_tests`, `ui_tests` |
| Progress, collections and artwork | `src/Api.cpp`, `src/Catalogue.cpp`, `src/Covers.cpp`, `src/IiDB.cpp`, `src/Portraits.cpp` | `metadata_tests` |
| Navigation and controller input | `qml/Shell.qml`, `qml/ui/`, `src/Gamepad.cpp` | `ui_tests`, `gamepad_tests` |
| Installed files and startup | `CMakeLists.txt`, `tests/installed_smoke.py` | `installed_smoke` |

Run one suite with `ctest --test-dir build -R ui_tests --output-on-failure`. Disconnect physical pads for the isolated SDL virtual controller tests. Keep network tests offline with simulated replies.

## Pull requests

- Keep changes focused. Link the issue, explain the user-visible change and list the checks you ran. Add a regression test for new behaviour.
- Follow the style of the surrounding code. Start commit subjects with a type, as in the history: `fix:`, `feat:`, `docs:` or `test:`.
- Update `docs/GUIDE.md` when you change a control, option or configuration field.
- For interface or controller changes, describe window size, display session, input device and results. Include a screenshot with synthetic data when helpful.
- Record the origin and redistribution terms of outside contributions. Keep ROMs, BIOS files, game covers, personal library exports, credentials, private paths and saves out of issues and Git.

## Review workflow

Every open pull request carries one status label so anyone can see where it stands. The labels only summarise. GitHub's own review state (**Approved**, **Changes requested**) and the check results on the pull request are the source of truth. If a label disagrees with them, trust GitHub and fix the label.

| Label | Meaning |
| --- | --- |
| [`in progress`](https://github.com/arthur-devv/rift/labels/in%20progress) | A draft, or the author is still working on it. Not ready for review. |
| [`under review`](https://github.com/arthur-devv/rift/labels/under%20review) | Ready for review, waiting for or receiving a maintainer's review. |
| [`changes requested`](https://github.com/arthur-devv/rift/labels/changes%20requested) | A maintainer submitted a GitHub review that requests changes. |
| [`approved`](https://github.com/arthur-devv/rift/labels/approved) | A maintainer approved it in a GitHub review and all checks pass. |
| [`on hold`](https://github.com/arthur-devv/rift/labels/on%20hold) | Paused by a maintainer. The reason is in a comment. |

### For contributors

Maintainers set the labels, so you don't need to. Open your pull request as a draft while you are still working on it, and mark it **Ready for review** when it is done. After a review that requests changes, push your fixes, reply to the comments and use **Re-request review**. Your pull request then goes back to `under review`.

### For maintainers

- Keep exactly one status label on each open pull request. When the status changes, remove the old label in the same edit as you add the new one.
- Label a pull request only with the status it has now:
  - `in progress`: it is a draft, or the author has said it isn't ready.
  - `under review`: it is ready for review, or the author has pushed changes and asked for another review.
  - `changes requested`: only after you submit a GitHub review with **Request changes**.
  - `approved`: only after you submit a GitHub review with **Approve** and every check has passed.
  - `on hold`: you have paused it deliberately and left a comment saying why and what would resume it.
- Approve and request changes with GitHub's review feature, never with a label alone. Merging depends on an approving review and passing checks, not on the label.
- If new commits arrive or a check fails after approval, move the pull request back to `under review` until it is reviewed again and the checks pass.
- When taking a pull request off hold, replace `on hold` with the label that matches its GitHub review state.
- Checks for a first-time contributor's pull request wait for a maintainer to approve the workflow run. Approve the run after reading the changes, and don't treat checks that haven't run as passing.
- Remove the status label when a pull request is merged or closed.
- Status labels are for pull requests only. Issues are claimed by commenting on them.
