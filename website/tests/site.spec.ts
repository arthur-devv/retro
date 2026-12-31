import { donations } from '../src/support';
import { readFileSync } from 'node:fs';
import { parse } from 'yaml';
import { test, expect } from '@playwright/test';
const url =
  'https://github.com/arthur-devv/rift/releases/download/rift-test/rift-test-linux-x86_64.tar.gz';
test('release, screenshot and platform selection', async ({ page }) => {
  await page.route('https://api.github.com/**', (route) =>
    route.fulfill({
      json: [
        {
          tag_name: 'rift-test',
          published_at: '2026-01-01',
          assets: [{ name: url.split('/').pop(), browser_download_url: url }],
          prerelease: true,
          body: '<b>Changelog</b>',
        },
      ],
    }),
  );
  await page.goto('./');
  await expect(page.locator('#version')).toContainText('test beta');
  await page.locator('.platforms').getByText('Windows').click();
  await expect(page.locator('#notes')).toBeHidden();
  await expect(page.locator('#files')).toHaveText('Windows · Coming Soon');
  await page.getByRole('dialog').getByRole('button', { name: 'Linux' }).click();
  await expect(page.locator('#files a')).toHaveAttribute('href', url);
  await page.keyboard.press('Escape');
  await expect(page.locator('#primary')).toHaveAttribute('href', url);
  await page.getByRole('button', { name: 'Next screenshot' }).click();
  await expect(page.locator('.frame img:visible')).toHaveAttribute('alt', /shelf/);
  await page.locator('#version').click();
  await expect(page.locator('#notes')).toHaveText('<b>Changelog</b>');
});
test('rate limit keeps a link to releases', async ({ page }) => {
  await page.route('https://api.github.com/**', (r) => r.fulfill({ status: 403 }));
  await page.goto('./#download');
  await expect(page.locator('#status')).toContainText('Couldn’t');
  await expect(page.locator('#primary')).toHaveAttribute('href', /\/releases$/);
});
test('catalogue search and combined filters', async ({ page }) => {
  await page.goto('catalogue/');
  await page.getByRole('searchbox').fill('star fox');
  await expect(page.locator('article:visible')).toHaveCount(2);
  await page.getByLabel('Operating system').selectOption('macOS');
  await expect(page.locator('article:visible')).toHaveCount(1);
  await page.getByLabel('Rift compatibility').selectOption('Manual setup');
  await expect(page.getByRole('status')).toContainText('No matches');
});
test('issue draft requires OS and includes form data', async ({ page }) => {
  await page.route('https://github.com/**', (r) => r.fulfill({ body: 'draft' }));
  await page.goto('submit/');
  await expect(page.getByText('A free GitHub account is required.')).toBeVisible();
  const template = readFileSync('../.github/ISSUE_TEMPLATE/native_project.md', 'utf8');
  const metadata = parse(template.split('---')[1]);
  expect(metadata.name).toBe('Native project');
  expect(metadata.about).toContain('maintainer review');
  for (const [field, value] of [
    ['Game title', 'Example & Test'],
    ['Project name', 'A #1'],
    ['GitHub repository', 'https://example.org'],
    ['Original platform', 'N64'],
    ['Setup instructions', 'Bring a copy.'],
    ['Additional information', 'More'],
  ])
    await page.getByLabel(field).fill(value);
  await page.getByLabel('Project type').selectOption('Native port');
  await page.getByRole('button', { name: 'Review on GitHub' }).click();
  await expect(page.getByRole('alert')).toContainText('operating system');
  await page.getByLabel('Linux').check();
  await page.getByLabel('Windows').check();
  await page.getByRole('button', { name: 'Review on GitHub' }).click();
  await page.waitForURL('https://github.com/**');
  const params = new URL(page.url()).searchParams;
  expect(new URL(page.url()).pathname).toBe('/arthur-devv/rift/issues/new');
  expect(params.get('title')).toBe(metadata.title + 'A #1 — Example & Test');
  expect(params.get('body')?.match(/^### .+$/gm)).toEqual(template.match(/^### .+$/gm));
  expect(params.get('template')).toBe('native_project.md');
  for (const value of [
    'Example & Test',
    'A #1',
    'Linux, Windows',
    'Bring a copy.',
    'More',
    'Native port',
    'N64',
    'https://example.org',
  ])
    expect(params.get('body')).toContain(value);
});
for (const width of [1440, 1024, 390, 320])
  test('layout ' + width, async ({ page }) => {
    await page.setViewportSize({ width, height: 900 });
    await page.route('https://api.github.com/**', (r) => r.abort());
    for (const path of ['./', 'catalogue/', 'submit/']) {
      await page.goto(path);
      await page.evaluate(() => document.fonts.ready);
      if (path === './')
        await page.locator('.frame img:visible').evaluate((img: HTMLImageElement) => img.decode());
      expect(await page.evaluate(() => document.documentElement.scrollWidth)).toBeLessThanOrEqual(
        width,
      );
      if (process.env.SHOTS)
        await page.screenshot({
          path: '/tmp/rift' + width + path.split('/')[0] + '.png',
          animations: 'disabled',
        });
    }
  });
test('production navigation respects the deployment base', async ({ page, baseURL }) => {
  await page.goto('catalogue/');
  await expect(page.getByRole('link', { name: 'Home', exact: true })).toHaveAttribute(
    'href',
    new URL(baseURL!).pathname,
  );
  await page.getByRole('link', { name: 'Download', exact: true }).click();
  await expect(page.getByRole('dialog')).toBeVisible();
  await expect(page.locator('.brand img').first()).toHaveJSProperty('complete', true);
});
for (const [ua, os, tag] of [
  ['Linux x86_64', 'Linux', 'new beta'],
  ['Windows NT 10.0', 'Windows', 'previous'],
  ['Macintosh', 'macOS', 'older'],
]) {
  test('automatic selection and switching from ' + os, async ({ browser, baseURL }) => {
    const page = await browser.newPage({ userAgent: ua, baseURL });
    const releases = ['rift-linux.AppImage', 'rift-win64.zip', 'Rift.dmg'].map((name, i) => ({
      tag_name: 'rift-' + ['new', 'previous', 'older'][i],
      published_at: '2026-01-0' + (3 - i),
      prerelease: i === 0,
      body: 'Notes ' + i,
      assets: [
        {
          name,
          browser_download_url: 'https://github.com/arthur-devv/rift/releases/download/tag/' + name,
        },
      ],
    }));
    await page.route('https://api.github.com/**', (route) => route.fulfill({ json: releases }));
    await page.goto('./');
    await expect(page.locator('#primary')).toHaveText('Download for ' + os);
    await expect(page.locator('#version')).toHaveText(tag + ' · Release notes');
    await page.locator('#version').click();
    const dialog = page.getByRole('dialog');
    for (const [i, system] of ['macOS', 'Windows', 'Linux'].entries()) {
      await dialog.getByRole('button', { name: system }).click();
      await expect(dialog.locator('#status')).toHaveText(
        system + ' · ' + ['older', 'previous', 'new beta'][i],
      );
      await expect(dialog.locator('#notes')).toHaveText('Notes ' + (2 - i));
      await expect(dialog.locator('#files a')).toHaveAttribute(
        'href',
        releases[2 - i].assets[0].browser_download_url,
      );
    }
    await page.close();
  });
}
test('mobile navigation and free support links', async ({ page }) => {
  await page.setViewportSize({ width: 360, height: 800 });
  await page.route('https://api.github.com/**', (r) => r.fulfill({ json: [] }));
  await page.goto('./');
  await page.getByRole('button', { name: 'Toggle navigation' }).click();
  await page.locator('nav').getByText('Submit a recomp').click();
  await expect(page.locator('#proposal')).toBeVisible();
  await page.locator('footer').getByText('Support Rift').click();
  await expect(page.locator('#support')).toBeInViewport();
  await expect(page.locator('a[href*="ko-fi.com"],a[href*="github.com/sponsors/"]')).toHaveCount(
    donations.length,
  );
  await page.locator('.platforms').getByText('macOS').click();
  await expect(page.locator('#files')).toHaveText('macOS · Coming Soon');
  await expect(page.locator('dialog')).toBeInViewport();
});
test('catalogue separates installer support from upstream project builds', async ({ page }) => {
  await page.goto('catalogue/');
  const projects = page.locator('.project');
  for (const project of await projects.all()) {
    await expect(project.locator('a').first()).toHaveAttribute('href', /^https:\/\//);
    await expect(project.locator('details a')).toHaveAttribute(
      'href',
      /^https:\/\/github\.com\/[^/]+\/[^/]+\/releases\/tag\//,
    );
  }
  await expect(projects.filter({ hasText: 'Ship of Harkinian' })).toContainText(
    'Supported installer',
  );
  await expect(projects.filter({ hasText: 'Zelda WWHD Recomp' })).toContainText(
    'Experimental build',
  );
  await expect(projects.filter({ hasText: 'Unleashed Recompiled' })).toContainText(
    'Untested in Rift',
  );
});
