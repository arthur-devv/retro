export const systems = ['Linux', 'Windows', 'macOS'] as const;
export type System = (typeof systems)[number];
type Asset = { name: string; browser_download_url: string };
type Release = {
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
export function latest(data: Release[]) {
  return data
    .filter(
      (r) =>
        !r.draft &&
        r.published_at &&
        (/^rift[-_v]/i.test(r.tag_name) || r.assets.some((a) => /^rift[-_.]/i.test(a.name))),
    )
    .sort((a, b) => Date.parse(b.published_at) - Date.parse(a.published_at))[0];
}
export function installers(release: Release, os: System) {
  const patterns = {
    Linux: /\.(appimage|deb|rpm|flatpak|snap)$|\b(linux|ubuntu|debian|arch)\b/i,
    Windows: /\.(exe|msi|msix)$|\b(win(32|64|dows)?)\b/i,
    macOS: /\.(dmg|pkg)$|\b(mac(os|osx)?|darwin|osx)\b/i,
  };
  return release.assets.filter(({ name, browser_download_url }) => {
    const normalized = name.replaceAll('_', '-');
    return (
      browser_download_url.startsWith('https://github.com/arthur-devv/rift/releases/download/') &&
      /^rift[-.]/i.test(normalized) &&
      !/\b(source|src|debug|symbols|checksums?|sha256sums?)\b/i.test(normalized) &&
      /\.(zip|tar\.(gz|xz|zst|bz2)|appimage|deb|rpm|flatpak|snap|exe|msi|msix|dmg|pkg)$/i.test(
        name,
      ) &&
      patterns[os].test(normalized)
    );
  });
}
