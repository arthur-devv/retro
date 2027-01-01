# Rift roadmap

Rift is in beta and focuses on reliable local libraries and launching games on Linux and Windows x86-64. These priorities are open for feedback. They are not release dates or promises.

## Now · Out of beta

- Collect and fix reports from the [public beta](https://github.com/arthur-devv/rift/releases/tag/rift-v0.3.0), on Windows, Debian 13 and Arch Linux.
- Back up emulator saves, the last thing on the [migration list](docs/ARCHITECTURE.md#audit).
- [Test iiDB end to end](https://github.com/arthur-devv/rift/issues/3). Keep the experimental label until authenticated search, previews, download and restart have been checked with the live service.
- [Test controller handoff](https://github.com/arthur-devv/rift/issues/4). Record physical controller results on Wayland and X11, including reconnects and return from an emulator.

## Next · Make setup editable in the app

- Add and edit consoles from inside Rift, using the same checks as `rift --check`.
- Raise the emulators that only [start](docs/EMULATORS.md#what-has-been-tested) to tested, with firmware and games their testers own.

## Later · Play inside Rift

- Add a native Libretro provider beside the standalone one. The [provider boundary](docs/EMULATORS.md#for-contributors) is in place; no core support exists yet.

## Before expanding platform support

Keep fresh-install tests passing on Arch Linux and Debian 13. Review reproducible reports, especially lost progress, launch failures and artwork regressions. A new platform needs a repeatable build, an installation test and a maintainer willing to verify updates.

Start with the [contribution guide](CONTRIBUTING.md), [choose an issue](https://github.com/arthur-devv/rift/issues) or [discuss priorities](https://github.com/arthur-devv/rift/discussions).
