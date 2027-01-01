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
  await db.query("insert into reviews (user_id, project, verdict) values ($1, 'a/b', 'great'), ($2, 'a/b', 'broken')", [ANN, BOB]);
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

const review = (who, project = "a/b", verdict = "great", body = "", specs = "") =>
  as(who, "insert into reviews (user_id, project, verdict, body, specs) values ($1, $2, $3, $4, $5) returning id", [who, project, verdict, body, specs]);

test("you publish one review for each project, and only as yourself", async () => {
  await assert.rejects(review(ANN), /foreign key/, "no profile yet");
  await join(ANN, "ann");
  await join(BOB, "bob");
  await review(ANN);
  await refused(null, "insert into reviews (user_id, project, verdict) values ($1, 'c/d', 'great')", [ANN], DENIED);
  await refused(BOB, "insert into reviews (user_id, project, verdict) values ($1, 'c/d', 'great')", [ANN], POLICY);
  await assert.rejects(review(ANN), /reviews_user_id_project_key/);
  assert.equal((await as(BOB, "update reviews set verdict = 'broken' returning id")).length, 0);
  assert.equal((await as(BOB, "delete from reviews returning id")).length, 0);
  assert.equal((await as(ANN, "update reviews set verdict = 'problems', specs = 'Ryzen', body = 'Runs well' returning id")).length, 1);
  await review(BOB, "a/b", "broken");
  assert.deepEqual(await as(null, "select * from project_ratings"), [{ project: "a/b", great: 0, problems: 1, broken: 1, reviews: 2 }]);
  assert.equal((await as(ANN, "delete from reviews returning id")).length, 1);
});

test("nobody sets what belongs to the server", async () => {
  await join(ANN, "ann");
  await refused(ANN, "insert into reviews (user_id, project, verdict, hidden) values ($1, 'a/b', 'great', false)", [ANN], DENIED);
  await refused(ANN, "insert into reviews (user_id, project, verdict, created_at) values ($1, 'a/b', 'great', '2000-01-01')", [ANN], DENIED);
  await review(ANN);
  for (const change of ["hidden = false", "created_at = now()", "updated_at = now()", "project = 'c/d'", `user_id = '${BOB}'`])
    await refused(ANN, `update reviews set ${change}`, [], DENIED);
});

test("a review that was taken down stays down", async () => {
  await join(ANN, "ann");
  await join(BOB, "bob");
  await review(ANN);
  await db.exec("update reviews set hidden = true");
  assert.equal((await as(null, "select id from reviews")).length, 0);
  assert.equal((await as(BOB, "select id from reviews")).length, 0);
  assert.equal((await as(ANN, "select id from reviews")).length, 1, "you see why it is gone");
  assert.deepEqual(await as(ANN, "select * from project_ratings"), []);
  assert.equal((await as(ANN, "update reviews set body = 'again' returning id")).length, 0);
  assert.equal((await as(ANN, "delete from reviews returning id")).length, 0);
  await assert.rejects(review(ANN), /reviews_user_id_project_key/);
  await as(ANN, "select delete_account()");
  assert.equal((await db.query("select id from reviews")).rows.length, 0);
});

test("reviews are plain, short and not too many", async () => {
  await join(ANN, "ann");
  await review(ANN, "a/b", "problems", "Two parts.\n\nIt runs – 日本 é 🎮", "AMD Ryzen 7 · 32 GB");
  for (const body of ["x".repeat(2001), " x", "x\n", "a\n\n\nb", "a\u202eb", "a\u200bb", "a\tb"])
    await assert.rejects(review(ANN, "c/d", "great", body), /check constraint/, JSON.stringify(body));
  for (const verdict of ["", "good", "Great"]) await assert.rejects(review(ANN, "c/d", verdict), /check constraint/);
  for (const specs of ["x".repeat(201), "a\nb"]) await assert.rejects(review(ANN, "c/d", "great", "", specs), /check constraint/);
  for (const project of ["A/b", "a", "a/b/c", "a b/c", ""]) await assert.rejects(review(ANN, project), /check constraint/, project);
  for (let n = 1; n < 30; n++) await review(ANN, `a/b${n}`);
  await assert.rejects(review(ANN, "a/more"), /too_many_reviews/);
});

test("synchronisation is closed", async () => {
  await join(ANN, "ann");
  await refused(ANN, "select * from sync_records", [], DENIED);
  await refused(ANN, "insert into sync_records (user_id, kind, key) values ($1, 'status', 'x')", [ANN], DENIED);
  await join(BOB, "bob");
  await db.exec("grant all on sync_records to authenticated");
  await as(ANN, "insert into sync_records (user_id, kind, key) values ($1, 'status', 'x')", [ANN]);
  assert.equal((await as(BOB, "select * from sync_records")).length, 0, "the rules hold once it is granted");
});

test("every table in public has Row Level Security, and no function is open to strangers", async () => {
  const open = await db.query("select relname from pg_class where relnamespace = 'public'::regnamespace and relkind = 'r' and not relrowsecurity");
  assert.deepEqual(open.rows, []);
  const callable = await db.query(`select p.proname from pg_proc p where p.pronamespace in ('public'::regnamespace, 'private'::regnamespace)
    and has_function_privilege('anon', p.oid, 'execute') order by 1`);
  // These two want the key of the service.
  assert.deepEqual(callable.rows.map((r) => r.proname), ["catalogue_progress", "catalogue_put"]);
});

/** Ask as the service does: with the publishable key and its own. */
const KEY = "a-long-random-key";
const service = (sql, values = [], key = KEY) =>
  db.transaction(async (tx) => {
    await tx.query("select set_config('request.headers', $1, true)", [JSON.stringify(key ? { "x-catalogue-key": key } : {})]);
    await tx.exec("set local role anon");
    return (await tx.query(sql, values)).rows;
  });
const allow = () =>
  db.query("insert into private.catalogue_writer (key_hash) values (encode(sha256(convert_to($1, 'UTF8')), 'hex'))", [KEY]);
const project = (id, more = {}, checked = 10) => ({
  id, node: `R_${id}`, released: "2027", checked, repository: { id, name: `someone/star-${id}`, about: "Star", ...more },
});
const put = async (...entries) =>
  (await service("select catalogue_put($1) as it", [JSON.stringify(entries)]))[0].it;
const since = (revision) =>
  as(null, "select id, repository, revision from catalogue where revision > $1 order by revision", [revision]);

test("only the service writes the catalogue, and everyone reads it", async () => {
  const closed = /not_the_catalogue_service/;
  await assert.rejects(put(project(1)), closed, "nobody writes before a key is set");
  await allow();
  for (const wrong of [null, "", "another-key", KEY + " "])
    for (const call of ["catalogue_put('[]')", "catalogue_progress('{}')"])
      await assert.rejects(service(`select ${call}`, [], wrong), closed);
  assert.equal(await put(project(1), project(2)), 2);
  assert.deepEqual((await since(0)).map((r) => Number(r.id)), [1, 2]);
  for (const who of [null, ANN]) {
    await refused(who, "select catalogue_put('[]')", [], who ? DENIED : closed);
    await refused(who, "select nextval('private.catalogue_revision')", [], DENIED);
    await refused(who, "select * from private.catalogue_writer", [], DENIED);
    await refused(who, "update catalogue set released = ''", [], DENIED);
    await refused(who, "delete from catalogue", [], DENIED);
    await refused(who, "insert into catalogue_status (state) values ('waiting')", [], DENIED);
  }
  // The key opens nothing else.
  for (const sql of ["delete from catalogue", "update catalogue set node = ''", "delete from reviews", "update profiles set bio = 'x'", "delete from profiles"])
    await assert.rejects(service(sql), DENIED);
});

test("only what changed gets a new revision", async () => {
  await allow();
  await put(project(1), project(2), project(3));
  const last = Number((await since(0)).at(-1).revision);
  assert.equal(await put(project(1), project(2, { about: "New" }, 20), project(3, {}, 20)), 1);
  const news = await since(last);
  assert.deepEqual(news.map((r) => [Number(r.id), r.repository.about]), [[2, "New"]]);
  // An older look does not undo a newer one.
  assert.equal(await put(project(2, { about: "Old" }, 15)), 0);
  // What is gone is still told.
  assert.equal(await put({ ...project(1, {}, 30), repository: null }), 1);
  const gone = await since(Number(news[0].revision));
  assert.deepEqual(gone.map((r) => [Number(r.id), r.repository]), [[1, null]]);
});

test("a wrong project is refused with everything sent beside it", async () => {
  await allow();
  for (const wrong of [
    { ...project(5), repository: { id: 6, name: "a/b" } },
    { ...project(5), repository: { id: 5, name: "a/b/c" } },
    { ...project(5), id: -5 },
    { ...project(5), repository: { id: 5 } },
  ])
    await assert.rejects(put(project(4), wrong), /check constraint/);
  assert.equal((await since(0)).length, 0);
});

test("the progress is one row that everyone can read", async () => {
  await allow();
  const say = (found) =>
    service("select catalogue_progress($1)", [
      JSON.stringify({ state: "searching", note: "", searches: 40, done: 2, looked_at: 9, found, published: 3, began: 100 }),
    ]);
  await say(5);
  await say(7);
  const rows = await as(ANN, "select state, found, published from catalogue_status");
  assert.deepEqual(rows, [{ state: "searching", found: 7, published: 3 }]);
});
