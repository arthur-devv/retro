import snapshots from './project-releases.json';
import { platform, systems as desktop } from './releases';
import ports from '../../rift/crates/core/src/ports/ports.json';
const platforms: Record<string, string> = {
  n64: 'Nintendo 64',
  gamecube: 'GameCube',
  wiiu: 'Wii U',
  switch: 'Nintendo Switch',
  ps2: 'PlayStation 2',
  xbox: 'Xbox',
  xbox360: 'Xbox 360',
};
// Display metadata for reviewed projects only. The desktop manifest owns setup and links.
const zelda = 'The Legend of Zelda: ';
const games: Record<string, [string, string, number, string?]> = {
  soh: [zelda + 'Ocarina of Time', 'Ocarina of Time', 162],
  zelda64recomp: [zelda + 'Majora’s Mask', 'Majora’s Mask', 275],
  '2ship': [zelda + 'Majora’s Mask', 'Majora’s Mask', 275],
  ghostship: ['Super Mario 64', 'Super Mario 64', 8],
  spaghettikart: ['Mario Kart 64', 'Mario Kart 64', 38],
  starfox64recomp: ['Star Fox 64', 'Star Fox 64', 212],
  battleship: ['Super Smash Bros.', 'Super Smash Bros.', 346],
  banjorecomp: ['Banjo-Kazooie', 'Banjo-Kazooie', 31],
  dusklight: [zelda + 'Twilight Princess', 'Twilight Princess', 186],
  wwhd: [zelda + 'The Wind Waker HD', 'Wind Waker HD', 199],
  odysseyrecomp: ['Super Mario Odyssey', 'Mario Odyssey', 354],
  opengoal: [
    'Jak and Daxter: The Precursor Legacy, Jak II & Jak 3',
    'Jak and Daxter',
    82,
    'OpenGOAL',
  ],
  opence: ['Halo: Combat Evolved', 'Halo', 148],
  unleashedrecomp: ['Sonic Unleashed', 'Sonic Unleashed', 232],
  starship: ['Star Fox 64', 'Star Fox 64', 212],
  lmrecomp: ['Luigi’s Mansion', 'Luigi’s Mansion', 116],
};
export const projects = ports
  .filter((p) => Object.hasOwn(games, p.id))
  .map((p) => {
    const [title, cover, hue, author] = games[p.id];
    const evidence = snapshots[p.id as keyof typeof snapshots];
    const release = evidence?.website === p.website ? evidence : undefined;
    const systems = desktop.filter((os) => release?.assets.some((asset) => platform(asset) === os));
    const guide = p.guide?.release;
    const guided = guide && release?.assets.some((asset) => new RegExp(guide.asset).test(asset));
    const compatibility = release?.prerelease
      ? 'Experimental build'
      : guided
        ? 'Supported installer'
        : 'Untested in Rift';
    return {
      ...p,
      title,
      cover,
      hue,
      systems,
      compatibility,
      releaseUrl: release?.url,
      author: author ?? new URL(p.website).pathname.split('/')[1],
      platform: platforms[p.console] ?? p.console,
      status: guided ? 'Guided install' : guide ? 'Installer unverified' : 'Manual setup',
    };
  });
