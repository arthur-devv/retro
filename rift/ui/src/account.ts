// What a username may be, and how someone without a picture is shown. The
// database has the last word on names.

/** As you type: what cannot be in one is changed or left out. */
export const asUsername = (text: string) =>
  text
    .toLowerCase()
    .replace(/[\s.-]+/g, "_")
    .replace(/[^a-z0-9_]/g, "")
    .slice(0, 20);

/** Why this cannot be a username, or empty. */
export function usernameProblem(name: string): string {
  if (name.length < 3) return "Use 3 to 20 letters, digits and underscores.";
  if (/^_|_$/.test(name)) return "Start and end with a letter or a digit.";
  return "";
}

/** One letter, or two of a name with several words. */
export function initials(name: string): string {
  const words = name.trim().split(/\s+/).filter(Boolean);
  const first = (word = "") => [...word][0] ?? "";
  return (first(words[0]) + (words.length > 1 ? first(words.at(-1)) : "")).toUpperCase() || "?";
}

export const PROVIDERS: Record<string, string> = { google: "Google", github: "GitHub", email: "Email" };
