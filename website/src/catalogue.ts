import type { ImageMetadata } from 'astro';
import snapshots from './project-releases.json';
import list from './games.json';
import { platform, type System } from './releases';
import ports from '../../rift/crates/core/src/ports/ports.json';
const consoles: Record<string, string> = {
  n64: 'Nintendo 64',
  gamecube: 'GameCube',
  wiiu: 'Wii U',
  switch: 'Nintendo Switch',
  ps2: 'PlayStation 2',
  xbox: 'Xbox',
  xbox360: 'Xbox 360',
};
export const desktop: System[] = ['Windows', 'Linux', 'macOS'];
const authors: Record<string, string> = { opengoal: 'OpenGOAL' };

// The desktop manifest owns setup and links. games.json only adds display metadata.
function project(id: string, { kind, added }: Listing) {
  const port = ports.find((p) => p.id === id);
  if (!port) throw Error('games.json lists ' + id + ', which the ports manifest does not have');
  const evidence = snapshots[id as keyof typeof snapshots];
  const release = evidence?.website === port.website ? evidence : undefined;
  const guide = port.guide?.release;
  const fits = (asset?: string) =>
    !!asset && !!release?.assets.some((a) => new RegExp(asset).test(a));
  const guides = [
    ...(fits(guide?.asset) ? ['Linux'] : []),
    ...(fits(port.guide?.windows.asset) ? ['Windows'] : []),
  ];
  const guided = guides.length > 0;
  const copy = port.guide?.copy;
  return {
    id,
    kind,
    added,
    name: port.name,
    website: port.website,
    console: consoles[port.console] ?? port.console,
    author: authors[id] ?? new URL(port.website).pathname.split('/')[1],
    systems: desktop.filter((os) => release?.assets.some((asset) => platform(asset) === os)),
    compatibility: release?.prerelease
      ? 'Experimental build'
      : guided
        ? 'Supported installer'
        : 'Untested in Rift',
    setup: guided ? 'Supported Installer' : guide ? 'Installer Unverified' : 'Manual Setup',
    guided,
    guides,
    releaseUrl: release?.url,
    needs: port.needs,
    limitations: port.limitations,
    accepted: [...new Set(copy && 'accepted' in copy ? copy.accepted?.map((a) => a.name) : [])],
    vulkan: port.guide?.vulkan,
    firstStart: port.guide?.firstStart,
  };
}
type Listing = { kind: string; added: string };
type Entry = Omit<(typeof list)[number], 'projects' | 'focus'> & {
  focus?: string;
  projects: Record<string, Listing>;
};
const covers = import.meta.glob<ImageMetadata>('./covers/*.jpg', {
  eager: true,
  import: 'default',
});
const unique = (list: string[]) => [...new Set(list)];

/** One entry per game, however many native projects it has. */
export const games = (list as unknown as Entry[])
  .map(({ projects: listed, cover: _, ...game }) => {
    const projects = Object.entries(listed).map(([id, extra]) => project(id, extra));
    const cover = covers['./covers/' + game.slug + '.jpg'];
    if (!cover) throw Error('Run scripts/refresh-covers.mjs: no cover for ' + game.slug);
    return {
      ...game,
      cover,
      projects,
      consoles: unique(projects.map((p) => p.console)),
      systems: desktop.filter((os) => projects.some((p) => p.systems.includes(os))),
      added: projects
        .map((p) => p.added)
        .sort()
        .at(-1)!,
    };
  })
  .sort((a, b) => a.title.localeCompare(b.title, 'en', { numeric: true }));
export type Game = (typeof games)[number];

const all = games.flatMap((g) => g.projects);
/** Only what the catalogue holds can be filtered or sorted by. */
export const filters = {
  platforms: desktop.filter((os) => all.some((p) => p.systems.includes(os))),
  genres: unique(games.flatMap((g) => g.genres)).sort(),
  consoles: unique(all.map((p) => p.console)).sort(),
  setups: ['Supported Installer', 'Manual Setup', 'Installer Unverified'].filter((s) =>
    all.some((p) => p.setup === s),
  ),
  // While everything was added on one day there is no order to show.
  recent: unique(games.map((g) => g.added)).length > 1,
};
