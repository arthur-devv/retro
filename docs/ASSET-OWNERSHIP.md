# Rift source and art credits

## Interface and library tools

Rift, first released as Retro, grew out of **Obsidian**, a custom interface developed locally for use with Pegasus Frontend. The project’s development records show individual creation of the QML components and JavaScript, followed by transfer of the local theme into the standalone application and migration to Qt 6. The layout takes visual inspiration from iiSU. Rift uses its own navigation glyphs.

The local tools **pegasus-library** and **pegasus-launchbox** were developed alongside that interface. Rift implements compatible title matching, data formats and display conventions. Neither script ships with Rift. Pegasus Frontend, its Grid theme and the separately installed Clean Covers Desktop theme are separate works. The source review found no code imported from those projects into this distribution.

## Artwork

- The **Retro logo** in [`desktop/retro.svg`](../desktop/retro.svg) is an original blue R with a play symbol cut out of the letter and a stepped leg. The earlier Qt app uses it.
- The **Rift logo** in [`rift/ui/public/logo.svg`](../rift/ui/public/logo.svg) is an original drawing of a controller.
- The **sample library** covers in `examples/sample/` are original drawings generated for Rift. The sample games are fictional placeholder files.
- The **Games** glyph in `qml/ui/icons/` is a custom SVG drawing. The release contains no iiDB sidebar SVGs or Asset Tool drawables.
- The **emulator icons** in `qml/ui/icons/emulators/` belong to their projects and are not covered by Rift’s licence. See [emulator icons](THIRD-PARTY-NOTICES.md#emulator-icons) for sources and terms.

### README screenshots

The screenshots show the Rift beta with the maintainer's own library, without its Switch games.

- **Commercial covers and logos** appear as thumbnails in the interface. They come from community artwork databases such as [SteamGridDB](https://www.steamgriddb.com/) and [iiDB](https://iidb.iisu.network/). Copyright remains with the respective rights holders.

Rift’s MIT licence excludes the emulator icons and third-party artwork visible in the screenshots. The screenshots do not imply publisher affiliation or endorsement. No standalone game artwork, ROMs, BIOS files or saves are included.

Development included AI-assisted coding and design. The [MIT licence](../LICENSE) covers Rift’s original contributions. See [third-party notices](THIRD-PARTY-NOTICES.md) for dependency and data-source terms.
