import { test } from 'node:test';
import assert from 'node:assert/strict';
import { detect, latest, installers, published, platform } from '../src/releases.ts';
test('desktop detection excludes phones', () => {
  for (const [ua, expected] of [
    ['X11; Linux x86_64', 'Linux'],
    ['Windows NT 10.0', 'Windows'],
    ['Macintosh; Intel Mac OS X', 'macOS'],
    ['Linux; Android', undefined],
    ['iPhone; like Mac OS X', undefined],
  ])
    assert.equal(detect(ua), expected);
});
const release = (name, date) => ({
  tag_name: 'rift-' + date,
  published_at: date,
  assets: [
    {
      name,
      browser_download_url: 'https://github.com/arthur-devv/rift/releases/download/tag/' + name,
    },
  ],
});
test('select each platform independently, ignoring drafts, legacy and Actions artifacts', () => {
  const linux = release('rift-linux.tar.gz', '2026-03-01');
  const win = release('Rift_amd64-setup.exe', '2026-02-01');
  const mac = release('rift-universal.dmg', '2026-01-01');
  const artifact = release('rift-windows.zip', '2026-05-01');
  artifact.assets[0].browser_download_url =
    'https://github.com/arthur-devv/rift/actions/runs/1/artifacts/22';
  const data = [
    win,
    mac,
    linux,
    artifact,
    { ...win, published_at: '2026-04-01', draft: true },
    release('retro-linux.deb', '2026-06-01'),
    release('rift-source.zip', '2026-07-01'),
  ];
  for (const [os, match] of [
    ['Windows', win],
    ['Linux', linux],
    ['macOS', mac],
  ])
    assert.equal(latest(data, os), match);
  assert.equal(latest([linux, mac, artifact], 'Windows'), undefined);
});
test('follow release pagination and never claim absence on incomplete results', async () => {
  const first = new Response('[]', { headers: { link: '<next>; rel="next"' } });
  const pages = [first.clone(), new Response(JSON.stringify([release('Rift.msi', '2026-01-01')]))];
  assert.ok(latest(await published(() => pages.shift()), 'Windows'));
  await assert.rejects(
    published((url) => (url.endsWith('page=1') ? first : new Response('', { status: 403 }))),
  );
});
test('map upstream binary formats conservatively', () => {
  for (const [name, os] of [
    ['Game-Flatpak.zip', 'Linux'],
    ['Game-Mac.zip', 'macOS'],
    ['Game_Win64.zip', 'Windows'],
    ['game-android.zip', undefined],
    ['Game-mac.dmg.sig', undefined],
  ])
    assert.equal(platform(name), os);
});
test('only official platform packages are offered', () => {
  const assets = [
    'rift-linux.tar.gz',
    'rift-linux-source.zip',
    'rift-windows-x64.zip',
    'Rift.msi',
    'rift-darwin-arm64.dmg',
    'rift-mac.zip.sig',
    'SHA256SUMS',
    'retro-linux.deb',
  ].map((name) => ({
    name,
    browser_download_url: 'https://github.com/arthur-devv/rift/releases/download/test/' + name,
  }));
  assets.push({ name: 'rift-linux.zip', browser_download_url: 'https://example.org/file' });
  assert.deepEqual(installers({ assets }, 'Linux'), [assets[0]]);
  assert.deepEqual(installers({ assets }, 'Windows'), assets.slice(2, 4));
  assert.deepEqual(installers({ assets }, 'macOS'), [assets[4]]);
});

test('a Windows release offers the installer and the portable ZIP', () => {
  const names = [
    'rift-0.2.0-linux-x86_64.tar.gz',
    'SHA256SUMS',
    'Rift_0.2.0_x64-setup.exe',
    'Rift_0.2.0_x64-portable.zip',
    'SHA256SUMS-windows',
  ];
  const assets = names.map((name) => release(name, '2027-01-01').assets[0]);
  const found = { ...release('', '2027-01-01'), assets };
  assert.equal(latest([found], 'Windows'), found);
  assert.deepEqual(installers(found, 'Windows'), assets.slice(2, 4));
  assert.deepEqual(installers(found, 'Linux'), [assets[0]]);
});
