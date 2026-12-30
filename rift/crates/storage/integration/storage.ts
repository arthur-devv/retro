// Mirrors desktop/src/storage.rs, with types generated from Rust.
import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import type * as Storage from "../../crates/storage/bindings";

/** Every function rejects with this. `message` is written for people. */
export type Problem = Storage.Error;
export type Doing = { what: string; done: number; total: number };

export const overview = () => invoke<Storage.Overview>("storage_overview");
export const create = (replace = false) => invoke<Storage.Overview>("storage_create", { replace });
export const setRoot = (folder: string) => invoke<Storage.Overview>("storage_set_root", { folder });
export const setLocation = (category: Storage.Category, folder: string | null) =>
  invoke<Storage.Overview>("storage_set_location", { category, folder });
export const usage = () => invoke<Storage.Usage>("storage_usage");
export const scan = (folder: string, console: string | null = null) =>
  invoke<Storage.Found>("storage_scan", { folder, console });
export const importGames = (folder: string, console: string | null = null) =>
  invoke<Storage.Imported>("storage_import", { folder, console });
export const duplicates = () => invoke<Storage.Duplicates[]>("storage_duplicates");
export const verify = () => invoke<Storage.Verified>("storage_verify");
export const junk = () => invoke<Storage.Junk[]>("storage_junk");
export const clean = () => invoke<Storage.Cleaned>("storage_clean");
export const backUp = () => invoke<Storage.Backup>("storage_back_up");
export const backups = () => invoke<Storage.Backup[]>("storage_backups");
/** First without `replace`. If `differ` is not empty, ask, then pass true. */
export const restore = (id: string, replace = false) => invoke<Storage.Restored>("storage_restore", { id, replace });
/** Moves nothing. Show all of it before offering `move`. */
export const plan = (only: string[] = []) => invoke<Storage.Preview>("storage_plan", { only });
export const move = (id: string) => invoke<Storage.Progress>("storage_move", { id });
export const undo = (id: string) => invoke<Storage.Progress>("storage_undo", { id });
export const recover = () => invoke<Storage.Record | null>("storage_recover");
export const cancel = () => invoke<void>("storage_cancel");

export const onProgress = (handler: (doing: Doing) => void) => listen<Doing>("storage", (e) => handler(e.payload));
