import { defineConfig } from '@playwright/test';
const baseURL = 'http://127.0.0.1:4398' + (process.env.BASE_PATH || '/');
export default defineConfig({
  testDir: 'tests',
  testMatch: '**/*.spec.ts',
  use: { baseURL },
  webServer: { command: 'astro preview --ignore-lock --host 127.0.0.1 --port 4398', url: baseURL },
});
