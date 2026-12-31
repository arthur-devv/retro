import { afterEach, expect, test, vi } from "vitest";

afterEach(() => {
  vi.unstubAllGlobals();
  vi.resetModules();
});

test.each([
  ["Windows NT 10.0; Win64; x64", "windows", "http://rift.localhost"],
  ["X11; Linux x86_64", "linux", "rift://localhost"],
])("uses the native catalogue filter and artwork protocol for %s", async (os, system, origin) => {
  vi.stubGlobal("navigator", { userAgent: `Mozilla/5.0 (${os})` });
  const platform = await import("./platform");
  expect(platform.system).toBe(system);
  expect(platform.artworkOrigin).toBe(origin);
});
