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
  await page.getByText('All platforms').click();
  await page.getByRole('button', { name: 'Windows' }).click();
  await expect(page.locator('#files')).toHaveText('Windows · Coming Soon');
  await page.getByRole('button', { name: 'Linux' }).click();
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
