export const systems = ['Linux', 'Windows', 'macOS'] as const;
export type System = (typeof systems)[number];
type Asset = { state?: string; name: string; browser_download_url: string };
export type Release = {
  tag_name: string;
  draft: boolean;
  prerelease: boolean;
  published_at: string;
  assets: Asset[];
  body: string | null;
};
export function detect(ua: string): System | undefined {
  if (/android|iphone|ipad|ipod|cros/i.test(ua)) return;
  if (/windows|win32/i.test(ua)) return 'Windows';
  if (/macintosh|mac os x/i.test(ua)) return 'macOS';
  if (/linux/i.test(ua)) return 'Linux';
}
export function latest(data: Release[], system: System) {
  return data
    .filter(
      (r) =>
        !r.draft && Number.isFinite(Date.parse(r.published_at)) && installers(r, system).length > 0,
    )
    .sort((a, b) => Date.parse(b.published_at) - Date.parse(a.published_at))
    .at(0);
}

// Follow the release list through older pages before declaring any platform unavailable.
export async function published(fetchPage = fetch) {
  const data: Release[] = [];
  const signal = AbortSignal.timeout(12000);
  for (let page = 1; ; page++) {
    const response = await fetchPage(
      'https://api.github.com/repos/arthur-devv/rift/releases?per_page=100&page=' + page,
      { signal },
    );
    if (!response.ok) throw Error('GitHub releases unavailable');
    const batch: Release[] = await response.json();
    if (!Array.isArray(batch)) throw Error('Invalid release list');
    data.push(...batch);
    if (!response.headers.get('link')?.includes('rel="next"')) return data;
  }
}

export function platform(name: string): System | undefined {
  const file = name.replaceAll('_', '-');
  if (/\b(source|src|debug|symbols|checksums?|sha256sums?|android|ios)\b/i.test(file)) return;
  if (/\.(appimage|deb|rpm|flatpak|snap)$/i.test(file)) return 'Linux';
  if (/\.(exe|msi|msix)$/i.test(file)) return 'Windows';
  if (/\.(dmg|pkg)$/i.test(file)) return 'macOS';
  if (!/\.(zip|7z|tar\.(gz|xz|zst|bz2))$/i.test(file)) return;
  if (/\b(linux|ubuntu|debian|arch|flatpak)\b/i.test(file)) return 'Linux';
  if (/\b(win(32|64|dows)?)\b/i.test(file)) return 'Windows';
  if (/\b(mac(os|osx)?|darwin|osx)\b/i.test(file)) return 'macOS';
}

// Rift's Windows ZIP is named for its architecture only: Rift_VERSION_x64-portable.zip.
const windowsPortable = /^rift[-_. ].*x64-portable\.zip$/i;

export function installers(release: Release, os: System) {
  return release.assets.filter(
    ({ state, name, browser_download_url }) =>
      (!state || state === 'uploaded') &&
      /^https:\/\/github\.com\/arthur-devv\/rift\/releases\/download\/[^/]+\/[^/]+$/.test(
        browser_download_url,
      ) &&
      /^rift[-_. ]/i.test(name) &&
      (windowsPortable.test(name) ? 'Windows' : platform(name)) === os,
  );
}
