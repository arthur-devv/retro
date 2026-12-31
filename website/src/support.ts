// Set a handle and confirm ownership and active donation acceptance before enabling.
type Account = { handle: string; verified: boolean };
const accounts: Record<'github' | 'kofi', Account> = {
  github: { handle: '', verified: false },
  kofi: { handle: '', verified: false },
};
export function supportLinks({ github, kofi }: typeof accounts) {
  const links = [];
  if (github.verified && /^[a-z0-9](?:[a-z0-9]|-(?=[a-z0-9])){0,38}$/i.test(github.handle))
    links.push({ name: 'GitHub Sponsors', url: 'https://github.com/sponsors/' + github.handle });
  if (kofi.verified && /^[a-z0-9_]{3,30}$/i.test(kofi.handle))
    links.push({ name: 'Ko-fi', url: 'https://ko-fi.com/' + kofi.handle });
  return links;
}
export const donations = supportLinks(accounts);
