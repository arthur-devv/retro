// WebView2 serves Tauri's custom protocols through virtual HTTP hosts.
export const windows = typeof navigator !== "undefined" && /Windows NT/i.test(navigator.userAgent);
export const system = windows ? "windows" : "linux";
export const systemName = windows ? "Windows" : "Linux";
export const artworkOrigin = windows ? "http://rift.localhost" : "rift://localhost";
