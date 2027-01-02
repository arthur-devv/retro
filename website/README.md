# Rift website

The Astro site builds to static HTML, CSS, images and small client scripts. Use Node 26 from the repository checkout. From this directory run

```sh
npm ci
npm run dev
```

For a production check run

```sh
npx playwright install chromium --only-shell
npm run build
npm test
```

The browser suite serves the production build locally. It intercepts issue navigation before anything reaches GitHub.

## Hosting

- Cloudflare Pages can build from the repository root with `cd website && npm ci && npm run build`. Publish `website/dist`. Set `NODE_VERSION=26` and set `SITE_URL` to the public origin for canonical URLs.
- For GitHub Pages use `BASE_PATH=/rift/ SITE_URL=https://arthur-devv.github.io npm run build` from this directory after installing dependencies. Publish the contents of `website/dist` as a Pages artifact via GitHub Actions. Use the same `BASE_PATH` when running tests. Select GitHub Actions as the Pages source in Settings → Pages. The Website workflow validates pull requests. On main, changes to website files, screenshots, the ports manifest, the issue template or the workflow deploy the tested build to https://arthur-devv.github.io/rift/. Run the workflow manually on main to retry. No branch build or third-party hosting is needed.

## Maintenance

- The browser queries the public GitHub releases API. Each OS uses its newest published Rift release with a compatible package, including betas, which are labelled by their title or by GitHub's pre-release flag. Keep new release tags prefixed with `rift-` and include the OS in archive names. Each system gets one button, for the first format that matches in `src/releases.ts`: AppImage, EXE installer or DMG. The rest is under **Other installation methods**. macOS says **Coming soon** until a release has a DMG. `?os=linux`, `windows` or `macos` selects a system. Update the formats and tests for new packages. No token is needed.
- The build reads the desktop's bundled [ports manifest](../rift/crates/core/src/ports/ports.json). Maintainers review the project, URLs, supported builds and game requirements before adding the matching ID to its game in [games.json](src/games.json). A game is listed once with every project for it. Genre, developer and first release year come from the linked Wikidata item (CC0). Set `added` to the day the project joins; Discover offers **Recently Added** once the dates differ. Set `cover` to the game’s [IGDB](https://www.igdb.com/) image ID, run `node scripts/refresh-covers.mjs` and check the downloaded cover. `focus` moves the 2:3 crop sideways. Run `node scripts/refresh-projects.mjs` and review the changes to `src/project-releases.json` when updating the catalogue. This records upstream release pages and filenames only. Missing data stays unverified. Desktop platform labels are derived from packages, including the OpenGOAL launcher. Guided setup reflects a manifest guide, not independent execution testing.
- The submission form opens a GitHub issue draft using the native project template on the default branch. Nothing fetches, runs or imports submissions. Treat all links and manifests as untrusted during review.
- The site uses Rift's logo and [application screenshots](../docs/ASSET-OWNERSHIP.md). Game artwork visible in screenshots belongs to its respective owners. Discover shows covers from IGDB, stored in `src/covers`. See [their terms](../docs/ASSET-OWNERSHIP.md#website-covers).
- To enable GitHub Sponsors or Ko-fi, confirm the active account belongs to Rift, then set its handle and verified flag in `src/support.ts`. Leave unverified accounts disabled.
- The SVGO overrides keep its selector dependencies on patched versions. Revisit them on Astro upgrades.
