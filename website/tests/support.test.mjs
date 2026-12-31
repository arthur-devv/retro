import { test } from 'node:test';
import assert from 'node:assert/strict';
import { supportLinks } from '../src/support.ts';
test('support links require verified handles and fixed hosts', () => {
  const github = { handle: 'example', verified: true };
  const kofi = { handle: 'example_2', verified: true };
  assert.deepEqual(
    supportLinks({ github, kofi }).map((link) => link.url),
    ['https://github.com/sponsors/example', 'https://ko-fi.com/example_2'],
  );
  assert.deepEqual(
    supportLinks({
      github: { ...github, verified: false },
      kofi: { ...kofi, handle: 'https://example.org' },
    }),
    [],
  );
});
