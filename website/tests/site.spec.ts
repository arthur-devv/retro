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
test('the hero links to GitHub and Discord', async ({ page }) => {
  await page.goto('./');
  const actions = page.locator('.hero .actions');
  await expect(actions.getByRole('link', { name: 'GitHub' })).toHaveAttribute(
    'href',
    'https://github.com/arthur-devv/rift',
  );
  await expect(actions.getByRole('link', { name: 'Join Discord' })).toHaveAttribute(
    'href',
    'https://discord.gg/kwhmEfx2vA',
  );
});
test('rate limit keeps a link to releases', async ({ page }) => {
  await page.route('https://api.github.com/**', (r) => r.fulfill({ status: 403 }));
  await page.goto('./#download');
  await expect(page.locator('#status')).toContainText('Couldn’t');
  const rift = 'https://github.com/arthur-devv/rift/releases?q=Rift&expanded=true';
  await expect(page.locator('#primary')).toHaveAttribute('href', rift);
  await expect(page.getByRole('link', { name: /GitHub releases/ })).toHaveAttribute('href', rift);
});
test('discover search, combined filters and shareable state', async ({ page }) => {
  await page.goto('discover/');
  const cards = page.locator('.game:visible');
  const total = await cards.count();
  await expect(page.locator('.heading .count')).toHaveText(total + ' games');
  const titles = await cards.locator('h2').allTextContents();
  expect(new Set(titles).size).toBe(total);
  await page.getByRole('searchbox').fill('star fox');
  await expect(cards).toHaveCount(1);
  await expect(cards).toContainText('2 projects');
  await expect(cards).toContainText('Starfox 64: Recompiled, Starship');
  await expect(cards.getByRole('img', { name: 'Windows, Linux, macOS' })).toBeVisible();
  await page.getByLabel('Setup type').selectOption('Manual Setup');
  await expect(cards).toHaveCount(1);
  // Only the guided project has a macOS build, so no single project matches both.
  await page.getByLabel('Platform').selectOption('macOS');
  await expect(cards).toHaveCount(0);
  await expect(page.locator('.empty')).toBeVisible();
  await page.getByRole('button', { name: 'Clear filters' }).click();
  await expect(cards).toHaveCount(total);
  await page.getByLabel('Genre').selectOption('Racing');
  await expect(cards).toHaveCount(1);
  await cards.click();
  await expect(page.getByRole('heading', { level: 1 })).toHaveText('Mario Kart 64');
  await page.goBack();
  await expect(page.getByLabel('Genre')).toHaveValue('Racing');
  await expect(cards).toHaveCount(1);
});
test('every filter option matches a game', async ({ page }) => {
  await page.goto('discover/');
  for (const select of await page.locator('.panel select').all())
    for (const value of await select
      .locator('option')
      .evaluateAll((o) => o.map((x) => (x as HTMLOptionElement).value))) {
      await select.selectOption(value);
      expect(await page.locator('.game:visible').count()).toBeGreaterThan(0);
      await select.selectOption('');
    }
});
test('covers load at 2:3, seven to a desktop row', async ({ page }) => {
  await page.setViewportSize({ width: 1440, height: 900 });
  await page.goto('discover/');
  const boxes = await page
    .locator('.game .cover')
    .evaluateAll((all) => all.map((c) => c.getBoundingClientRect().toJSON()));
  expect(boxes.filter((b) => b.top === boxes[0].top)).toHaveLength(7);
  for (const { width, height } of boxes) expect(height / width).toBeCloseTo(1.5, 1);
  for (const image of await page.locator('.game img').all()) {
    await image.scrollIntoViewIfNeeded();
    await expect
      .poll(() => image.evaluate((i: HTMLImageElement) => i.naturalWidth))
      .toBeGreaterThan(0);
  }
});
test('thousands of games are shown in batches', async ({ page }) => {
  await page.route('**/discover/', async (route) => {
    const response = await route.fetch();
    const html = await response.text();
    const start = html.indexOf('<a class="game"');
    const end = html.indexOf('</a>', html.lastIndexOf('<a class="game"')) + 4;
    await route.fulfill({
      response,
      body: html.slice(0, end) + html.slice(start, end).repeat(199) + html.slice(end),
    });
  });
  await page.goto('discover/');
  const cards = page.locator('.game:visible');
  await expect(page.locator('.game')).toHaveCount(3200);
  await expect(cards).toHaveCount(84);
  await page.getByRole('button', { name: 'Show more games' }).click();
  await expect(cards).toHaveCount(168);
  await expect(cards.nth(84)).toBeFocused();
  await page.getByRole('searchbox').fill('halo');
  await expect(page.getByRole('status')).toHaveText('200 games');
  await expect(cards).toHaveCount(84);
});
test('the old catalogue address leads to Discover', async ({ page, baseURL }) => {
  await page.goto('catalogue/');
  await page.waitForURL('**/discover/');
  expect(new URL(page.url()).pathname).toBe(new URL(baseURL!).pathname + 'discover/');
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
    for (const path of ['./', 'discover/', 'discover/star-fox-64/', 'submit/']) {
      await page.goto(path);
      await page.evaluate(() => document.fonts.ready);
      if (path === './')
        await page.locator('.frame img:visible').evaluate((img: HTMLImageElement) => img.decode());
      expect(await page.evaluate(() => document.documentElement.scrollWidth)).toBeLessThanOrEqual(
        width,
      );
      if (process.env.SHOTS)
        await page.screenshot({
          path: '/tmp/rift' + width + path.replaceAll('/', '') + '.png',
          animations: 'disabled',
        });
    }
  });
test('production navigation respects the deployment base', async ({ page, baseURL }) => {
  await page.goto('discover/');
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
    if (os === 'Windows')
      await expect(page.locator('#primary')).toHaveAttribute('href', '#download');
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
test('game pages separate installer support from upstream project builds', async ({ page }) => {
  await page.goto('discover/');
  const links = await page
    .locator('.game')
    .evaluateAll((all) => all.map((a) => (a as HTMLAnchorElement).href));
  for (const link of links) {
    await page.goto(link);
    for (const version of await page.locator('.version').all()) {
      await expect(version.getByRole('link', { name: /^Official/ })).toHaveAttribute(
        'href',
        /^https:\/\//,
      );
      await expect(version.getByRole('link', { name: 'Upstream release' })).toHaveAttribute(
        'href',
        /^https:\/\/github\.com\/[^/]+\/[^/]+\/releases\/tag\//,
      );
    }
  }
  for (const [slug, project, text] of [
    ['the-legend-of-zelda-ocarina-of-time', 'Ship of Harkinian', 'Supported Installer'],
    ['the-legend-of-zelda-the-wind-waker-hd', 'Zelda WWHD Recomp', 'Experimental build'],
    ['sonic-unleashed', 'Unleashed Recompiled', 'Untested in Rift'],
  ]) {
    await page.goto('discover/' + slug + '/');
    await expect(page.locator('.version').filter({ hasText: project })).toContainText(text);
  }
});

test('Windows shows the warning and recommends setup even when ZIP is first', async ({ page }) => {
  const assets = ['Rift_0.4.0_x64-portable.zip', 'Rift_0.4.0_x64-setup.exe'].map((name) => ({
    name,
    browser_download_url:
      'https://github.com/arthur-devv/rift/releases/download/rift-v0.4.0/' + name,
  }));
  await page.route('https://api.github.com/**', (route) =>
    route.fulfill({ json: [{ tag_name: 'rift-v0.4.0', published_at: '2026-12-01', assets }] }),
  );
  await page.goto('./');
  await expect(page.getByText(/On Linux, Rift installs emulators for 22 consoles/)).toContainText(
    'On Windows, it installs only DuckStation, melonDS and xemu automatically',
  );
  await page.locator('.platforms').getByText('Windows').click();
  const dialog = page.getByRole('dialog');
  await expect(dialog.getByText(/experimental and unsigned/)).toBeVisible();
  const links = dialog.locator('#files a');
  await expect(links.first()).toContainText('Installer (recommended)');
  await expect(links.first()).toHaveAttribute('href', assets[1].browser_download_url);
  await expect(links.last()).toContainText('Portable ZIP');
  await expect(links.last()).toHaveAttribute('href', assets[0].browser_download_url);
  await dialog.getByRole('button', { name: 'Linux' }).click();
  await expect(dialog.getByText(/experimental and unsigned/)).toBeHidden();
});
