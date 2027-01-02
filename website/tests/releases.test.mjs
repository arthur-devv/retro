import { test } from 'node:test';
import assert from 'node:assert/strict';
import { beta, detect, latest, installers, method, published, platform } from '../src/releases.ts';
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
test('a beta is recognised by its title too', () => {
  assert.ok(beta({ prerelease: true }));
  assert.ok(beta({ prerelease: false, name: 'Rift v0.9.1 — Public Beta' }));
  assert.ok(!beta({ prerelease: false, name: 'Rift v1.0.0' }));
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

test('the recommended file of each system comes first', () => {
  const names = [
    'rift-0.8.0-linux-x86_64.tar.gz',
    'rift-0.8.0-linux-x86_64.update',
    'Rift-x86_64.AppImage',
    'rift-0.8.0-linux-x86_64-appimage.update',
    'SHA256SUMS',
    'Rift_0.8.0_x64-portable.zip',
    'Rift_0.8.0_x64-setup.exe',
    'rift-0.8.0-windows-x86_64.update',
    'SHA256SUMS-windows',
  ];
  const assets = names.map((name) => release(name, '2027-01-01').assets[0]);
  const found = { ...release('', '2027-01-01'), assets };
  const offered = (os) => installers(found, os).map((a) => a.name);
  assert.deepEqual(offered('Linux'), [names[2], names[0]]);
  assert.deepEqual(offered('Windows'), [names[6], names[5]]);
  assert.deepEqual(offered('macOS'), []);
  assert.equal(method(names[2]).name, 'AppImage');
  assert.equal(method(names[5]).name, 'Portable ZIP');
});
