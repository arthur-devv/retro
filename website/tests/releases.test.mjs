import { test } from 'node:test';
import assert from 'node:assert/strict';
import { detect, latest, installers } from '../src/releases.ts';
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
test('published Rift releases, including beta, take precedence over legacy builds', () => {
  const release = { tag_name: 'rift-example', published_at: '2026-01-01', assets: [] };
  assert.equal(
    latest([
      { ...release, tag_name: 'v1', published_at: '2026-03-01' },
      { ...release, draft: true, published_at: '2026-04-01' },
      release,
      { ...release, published_at: '2025-01-01' },
    ]),
    release,
  );
  assert.equal(latest([]), undefined);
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
