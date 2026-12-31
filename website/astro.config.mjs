import { defineConfig } from 'astro/config';
const base = process.env.BASE_PATH || '/';
export default defineConfig({
  base,
  redirects: { '/catalogue/': base + 'discover/' },
  site: process.env.SITE_URL,
  trailingSlash: 'always',
});
