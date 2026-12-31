// Fetch covers that are not stored yet from IGDB's image server, by the image ID in games.json.
import { access, readFile, writeFile } from 'node:fs/promises';
const games = JSON.parse(await readFile(new URL('../src/games.json', import.meta.url), 'utf8'));
for (const { slug, cover } of games) {
  const file = new URL('../src/covers/' + slug + '.jpg', import.meta.url);
  if (
    !process.argv.includes('--all') &&
    (await access(file).then(
      () => true,
      () => false,
    ))
  )
    continue;
  if (!/^[a-z0-9]+$/.test(cover)) throw Error('Check the cover ID of ' + slug);
  const response = await fetch(
    'https://images.igdb.com/igdb/image/upload/t_cover_big_2x/' + cover + '.jpg',
    { signal: AbortSignal.timeout(20000) },
  );
  if (!response.ok || response.headers.get('content-type') !== 'image/jpeg')
    throw Error(slug + ': HTTP ' + response.status);
  await writeFile(file, Buffer.from(await response.arrayBuffer()));
  console.log(slug);
}
