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
- For GitHub Pages use `BASE_PATH=/rift/ SITE_URL=https://arthur-devv.github.io npm run build` from this directory after installing dependencies. Publish the contents of `website/dist` as a Pages artifact via GitHub Actions. Use the same `BASE_PATH` when running tests. The website check workflow only validates the site.

## Maintenance

- The browser queries the public GitHub releases API. The latest published Rift release by publication date wins, including prereleases because the repository also hosts legacy Retro releases. Keep new release tags prefixed with `rift-` and include the OS in archive names. Update the allowlist and tests for new packaging formats. No token is needed.
- The build reads the desktop's bundled [ports manifest](../rift/crates/core/src/ports/ports.json). Maintainers review the project, URLs, supported builds and game requirements before adding the matching ID and display data in [catalogue.ts](src/catalogue.ts). Check project release assets when updating desktop OS labels. Guided setup reflects a manifest guide, not independent execution testing.
- The submission form opens a GitHub issue draft using the native project template on the default branch. Nothing fetches, runs or imports submissions. Treat all links and manifests as untrusted during review.
- The site uses Rift's logo and [application screenshots](../docs/ASSET-OWNERSHIP.md). Game artwork visible in screenshots belongs to its respective owners. The catalogue uses original illustrated title covers.
- The SVGO overrides keep its selector dependencies on patched versions. Revisit them on Astro upgrades.
