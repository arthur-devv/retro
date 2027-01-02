// Would the website offer this release? `website_offers.mjs TAG` reads a list
// of releases and asks the website's own code.
import { readFileSync } from 'node:fs';
import { installers, latest } from '../../website/src/releases.ts';

const tag = process.argv[2];
const list = JSON.parse(readFileSync(0, 'utf8'));
const expected = { Linux: [/\.AppImage$/, /\.tar\.gz$/], Windows: [/-setup\.exe$/, /-portable\.zip$/] };
for (const [system, files] of Object.entries(expected)) {
  const release = latest(list, system);
  const names = release ? installers(release, system).map((file) => file.name) : [];
  if (release?.tag_name !== tag || names.length !== files.length || !files.every((f, i) => f.test(names[i]))) {
    console.error(`The website would offer ${release?.tag_name}: ${names} for ${system}`);
    process.exit(1);
  }
  console.log(`The website offers ${names.join(' and ')} for ${system}.`);
}
