// Only read public release metadata. Never download or execute project assets.
import { readFile, writeFile } from 'node:fs/promises';
const ports = JSON.parse(
  await readFile(new URL('../../rift/crates/core/src/ports/ports.json', import.meta.url), 'utf8'),
);
const out = new URL('../src/project-releases.json', import.meta.url);
const snapshot = JSON.parse(await readFile(out, 'utf8'));
for (const { id, website } of ports) {
  const slug =
    id === 'opengoal'
      ? 'open-goal/launcher'
      : website.match(/^https:\/\/github\.com\/([\w.-]+\/[\w.-]+)\/?$/)?.[1];
  if (!slug) continue;
  try {
    const response = await fetch('https://api.github.com/repos/' + slug + '/releases?per_page=10', {
      signal: AbortSignal.timeout(10000),
      headers: process.env.GITHUB_TOKEN
        ? { Authorization: 'Bearer ' + process.env.GITHUB_TOKEN }
        : {},
    });
    if (!response.ok) throw Error('HTTP ' + response.status);
    const release = (await response.json())
      .filter((r) => !r.draft && r.published_at && r.assets.length)
      .sort((a, b) => Date.parse(b.published_at) - Date.parse(a.published_at))[0];
    if (!release || !release.html_url.startsWith('https://github.com/' + slug + '/releases/tag/'))
      throw Error('Check upstream URL and publication');
    snapshot[id] = {
      website,
      url: release.html_url,
      prerelease: release.prerelease,
      assets: release.assets.filter((a) => a.state === 'uploaded').map((a) => a.name),
    };
    console.log(id, release.html_url);
  } catch (error) {
    console.warn(id, error.message, 'Keeping previous evidence.');
  }
}
await writeFile(out, JSON.stringify(snapshot, null, 2) + '\n');
