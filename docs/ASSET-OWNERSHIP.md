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

- **Commercial covers and logos** appear as thumbnails in the interface. They come from community artwork databases such as [libretro thumbnails](https://thumbnails.libretro.com/), [SteamGridDB](https://www.steamgriddb.com/) and [iiDB](https://iidb.iisu.network/), and from Steam and Wikipedia. Descriptions from Wikipedia are [CC BY-SA 4.0](https://creativecommons.org/licenses/by-sa/4.0/), the facts from Wikidata are CC0, and those from the [libretro database](https://github.com/libretro/libretro-database) CC BY-SA 4.0. Copyright remains with the respective rights holders.

### Website covers

The [Discover page](https://arthur-devv.github.io/rift/discover/) identifies games by their covers, stored in `website/src/covers/`. They come from [IGDB](https://www.igdb.com/), whose API is free for non-commercial projects and [asks them to store and serve its data themselves](https://api-docs.igdb.com/#faq). Copyright remains with the respective rights holders. To have a cover removed, [open an issue](https://github.com/arthur-devv/rift/issues). The Linux and Apple marks on the page are from [Simple Icons](https://simpleicons.org/) (CC0) and remain trademarks of their owners.

Rift’s MIT licence excludes the emulator icons, the website covers and third-party artwork visible in the screenshots. Neither implies publisher affiliation or endorsement. The apps include no standalone game artwork, ROMs, BIOS files or saves.

Development included AI-assisted coding and design. The [MIT licence](../LICENSE) covers Rift’s original contributions. See [third-party notices](THIRD-PARTY-NOTICES.md) for dependency and data-source terms.
