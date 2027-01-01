// The migrations on a real Postgres, asked the way the API asks: as `anon`, or
// as `authenticated` with the ID of who signed in.
import { PGlite } from "@electric-sql/pglite";
import assert from "node:assert/strict";
import { readdirSync, readFileSync } from "node:fs";
import { beforeEach, test } from "node:test";

const here = new URL(".", import.meta.url);
const migrations = new URL("../migrations/", here);
const ANN = "00000000-0000-4000-8000-00000000000a";
const BOB = "00000000-0000-4000-8000-00000000000b";
const picture = (id, n = 1) => `${id}/10000000-0000-4000-8000-00000000000${n}.jpg`;

let db;
beforeEach(async () => {
  db = new PGlite();
  await db.exec(readFileSync(new URL("stand-in.sql", here), "utf8"));
  for (const file of readdirSync(migrations).sort()) await db.exec(readFileSync(new URL(file, migrations), "utf8"));
  await db.query("insert into auth.users (id, email) values ($1, 'ann@example.com'), ($2, 'bob@example.com')", [ANN, BOB]);
});

/** Ask as someone, or as nobody. */
const as = (who, sql, values = []) =>
  db.transaction(async (tx) => {
    await tx.query("select set_config('request.jwt.claim.sub', $1, true)", [who ?? ""]);
    await tx.exec(`set local role ${who ? "authenticated" : "anon"}`);
    return (await tx.query(sql, values)).rows;
  });
const refused = (who, sql, values, why) => assert.rejects(as(who, sql, values), why);
const join = (who, username, name = username) =>
  as(who, "insert into profiles (id, username, display_name) values ($1, $2, $3) returning id", [who, username, name]);
const DENIED = /permission denied/;
const POLICY = /row-level security/;

test("everyone sees a profile, but no email address and nothing internal", async () => {
  await join(ANN, "ann_plays", "Ann");
  const [row] = await as(null, "select id, username, display_name, bio, avatar_path, is_official, created_at from profiles");
  assert.equal(row.username, "ann_plays");
  await refused(null, "select * from profiles", [], DENIED);
  await refused(ANN, "select email from auth.users", [], DENIED);
  await refused(null, "select private.is_reserved('x')", [], DENIED);
});

test("you change your own profile and no other", async () => {
  await join(ANN, "ann");
  await refused(BOB, "insert into profiles (id, username, display_name) values ($1, 'bob', 'Bob')", [ANN], POLICY);
  await refused(null, "insert into profiles (id, username, display_name) values ($1, 'bob', 'Bob')", [BOB], DENIED);
  await join(BOB, "bob");
  assert.equal((await as(BOB, "update profiles set bio = 'mine' where id = $1 returning id", [ANN])).length, 0);
  assert.equal((await as(ANN, "update profiles set bio = 'mine' where id = $1 returning id", [ANN])).length, 1);
  await refused(null, "update profiles set bio = 'x'", [], DENIED);
  await refused(ANN, "delete from profiles", [], DENIED);
});

test("nobody gives themselves a badge, another date or another identity", async () => {
  await join(ANN, "ann");
  for (const change of ["is_official = true", "created_at = '2000-01-01'", `id = '${BOB}'`, "username_key = 'x'", "updated_at = now()"])
    await refused(ANN, `update profiles set ${change}`, [], /permission denied|can only be updated to DEFAULT/);
  await refused(BOB, "insert into profiles (id, username, display_name, is_official) values ($1, 'bob', 'Bob', true)", [BOB], DENIED);
});

test("a username is unique, also one that only looks the same", async () => {
  await join(ANN, "paul_rn1");
  const state = async (name, who = BOB) => (await as(who, "select username_state($1) as it", [name]))[0].it;
  for (const same of ["paul_rn1", "pau1_rnl", "paulrn1", "p4ul_mi"]) {
    assert.equal(await state(same), "taken", same);
    await refused(BOB, "insert into profiles (id, username, display_name) values ($1, $2, 'B')", [BOB, same], /profiles_username_taken/);
  }
  assert.equal(await state("paul_rn1", ANN), "free", "it is already yours");
  assert.equal(await state("269"), "free");
  assert.equal(await state("Paul"), "invalid");
  await refused(null, "select username_state('x')", [], DENIED);
  await refused(ANN, "update profiles set username = 'Ann B'", [], /check constraint/);
});

test("nobody passes for Rift", async () => {
  for (const name of ["rift", "r1ft", "ri_ft", "admin", "adm1n", "rift_support", "official_rift", "rlft_team", "moderator", "help"])
    await refused(ANN, "insert into profiles (id, username, display_name) values ($1, $2, 'Ann')", [ANN, name], /username_reserved/);
  for (const name of ["Rift", "RIFT Official", "Rіft", "R.i.f.t", "Ríft Support", "Admin", "R1ft ✓ Team"])
    await refused(ANN, "insert into profiles (id, username, display_name) values ($1, 'ann', $2)", [ANN, name], /display_name_reserved/);
  for (const name of ["drifter", "swift", "helpful_ann", "teamwork"]) {
    await join(ANN, name, name);
    await db.exec("delete from profiles");
  }
  await join(ANN, "ann", "Ann 日本 é");
  await refused(ANN, "update profiles set display_name = 'Rift'", [], /display_name_reserved/);
});

test("an official account can have such a name and still be edited", async () => {
  await join(ANN, "ann");
  await db.query("update profiles set is_official = true, username = 'rift', display_name = 'Rift' where id = $1", [ANN]);
  await as(ANN, "update profiles set bio = 'News about Rift' where id = $1", [ANN]);
  assert.equal((await as(ANN, "select username_state('rift') as it"))[0].it, "free");
  await assert.rejects(db.query("update profiles set is_official = false where id = $1", [ANN]), /reserved/, "no badge, no name");
});

test("names and texts are plain and short", async () => {
  for (const name of ["", " Ann", "A‮nn", "A\nnn", "​", "x".repeat(41)])
    await refused(ANN, "insert into profiles (id, username, display_name) values ($1, 'ann', $2)", [ANN, name], /check constraint/);
  await join(ANN, "ann");
  await refused(ANN, "update profiles set bio = $1", ["x".repeat(201)], /check constraint/);
});

test("pictures go into your own folder only", async () => {
  const add = (who, name) => as(who, "insert into storage.objects (bucket_id, name) values ('avatars', $1)", [name]);
  await assert.rejects(add(ANN, picture(ANN)), POLICY, "no profile yet");
  await join(ANN, "ann");
  await join(BOB, "bob");
  await add(ANN, picture(ANN));
  await assert.rejects(add(BOB, picture(ANN, 2)), POLICY);
  await assert.rejects(add(null, picture(ANN, 2)), POLICY);
  await assert.rejects(add(ANN, `${ANN}/evil.html`), POLICY);
  await assert.rejects(add(ANN, `${ANN}/../${BOB}/x.jpg`), POLICY);
  await refused(ANN, "update profiles set avatar_path = $1", [picture(BOB)], /check constraint/);
  await as(ANN, "update profiles set avatar_path = $1 where id = $2", [picture(ANN), ANN]);
  assert.equal((await as(BOB, "select name from storage.objects")).length, 0);
  assert.equal((await as(BOB, "delete from storage.objects returning id")).length, 0);
  assert.equal((await as(BOB, "update storage.objects set name = 'x' returning id")).length, 0);
  for (const n of [2, 3, 4, 5]) await add(ANN, picture(ANN, n));
  await assert.rejects(add(ANN, picture(ANN, 6)), POLICY, "not free storage");
  assert.equal((await as(ANN, "delete from storage.objects returning id")).length, 5);
  const [bucket] = (await db.query("select * from storage.buckets")).rows;
  assert.deepEqual([bucket.allowed_mime_types, Number(bucket.file_size_limit)], [["image/jpeg"], 524288]);
});

test("you delete your own account with everything in it", async () => {
  await join(ANN, "ann");
  await join(BOB, "bob");
  await db.query("insert into reviews (user_id, project, score) values ($1, 'a/b', 90), ($2, 'a/b', 50)", [ANN, BOB]);
  await db.query("insert into sync_records (user_id, kind, key) values ($1, 'status', 'x')", [ANN]);
  await as(ANN, "insert into storage.objects (bucket_id, name) values ('avatars', $1)", [picture(ANN)]);
  await refused(null, "select delete_account()", [], DENIED);
  await refused(ANN, "select delete_account()", [], /pictures_remain/);
  await as(ANN, "delete from storage.objects");
  await as(ANN, "select delete_account()");
  const count = async (table) => (await db.query(`select count(*)::int as n from ${table}`)).rows[0].n;
  assert.deepEqual([await count("auth.users"), await count("profiles"), await count("reviews"), await count("sync_records")], [1, 1, 1, 0]);
  assert.equal(await as(ANN, "select id from profiles where id = $1", [ANN]).then((r) => r.length), 0);
});

test("reviews can be read but not written yet, and synchronisation is closed", async () => {
  await join(ANN, "ann");
  await refused(ANN, "insert into reviews (user_id, project, score) values ($1, 'a/b', 90)", [ANN], DENIED);
  await refused(ANN, "select * from sync_records", [], DENIED);
  await refused(ANN, "insert into sync_records (user_id, kind, key) values ($1, 'status', 'x')", [ANN], DENIED);
  await join(BOB, "bob");
  await db.query("insert into reviews (user_id, project, score, hidden) values ($1, 'a/b', 90, false), ($2, 'a/b', 10, true)", [ANN, BOB]);
  assert.deepEqual(await as(null, "select * from project_ratings"), [{ project: "a/b", score: 90, reviews: 1 }]);
  assert.equal((await as(null, "select id from reviews")).length, 1);
  assert.equal((await as(BOB, "select id from reviews")).length, 2, "your own, also when it is hidden");
});

test("the rules for writing hold once a feature grants it", async () => {
  await join(ANN, "ann");
  await join(BOB, "bob");
  await db.exec("grant insert, update, delete on reviews to authenticated; grant all on sync_records to authenticated");
  await refused(BOB, "insert into reviews (user_id, project, score) values ($1, 'a/b', 90)", [ANN], POLICY);
  await as(ANN, "insert into reviews (user_id, project, score) values ($1, 'a/b', 90)", [ANN]);
  await refused(ANN, "insert into reviews (user_id, project, score) values ($1, 'a/b', 10)", [ANN], /duplicate key/);
  assert.equal((await as(BOB, "update reviews set score = 0 returning id")).length, 0);
  assert.equal((await as(BOB, "delete from reviews returning id")).length, 0);
  await as(ANN, "insert into sync_records (user_id, kind, key) values ($1, 'status', 'x')", [ANN]);
  assert.equal((await as(BOB, "select * from sync_records")).length, 0);
});

test("every table in public has Row Level Security, and no function is open to strangers", async () => {
  const open = await db.query("select relname from pg_class where relnamespace = 'public'::regnamespace and relkind = 'r' and not relrowsecurity");
  assert.deepEqual(open.rows, []);
  const callable = await db.query(`select p.proname from pg_proc p where p.pronamespace in ('public'::regnamespace, 'private'::regnamespace)
    and has_function_privilege('anon', p.oid, 'execute')`);
  assert.deepEqual(callable.rows, []);
});
