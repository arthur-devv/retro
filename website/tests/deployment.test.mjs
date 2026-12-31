import { test } from 'node:test';
import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import { parse } from 'yaml';

test('only main can upload and deploy the tested website', () => {
  const workflow = parse(readFileSync('../.github/workflows/website.yml', 'utf8'));
  const { check, deploy } = workflow.jobs;
  assert.deepEqual(workflow.on.push.branches, ['main']);
  for (const path of ['website/**', 'rift/crates/core/src/ports/ports.json'])
    assert.ok(workflow.on.push.paths.includes(path));
  assert.equal(check.env.SITE_URL + check.env.BASE_PATH, 'https://arthur-devv.github.io/rift/');
  assert.equal(deploy.needs, 'check');
  assert.equal(deploy.if, "github.ref == 'refs/heads/main' && github.event_name != 'pull_request'");
  assert.equal(check.steps.at(-1).if, deploy.if);
  assert.equal(check.steps.at(-1).with.path, 'website/dist');
  assert.deepEqual(workflow.permissions, { contents: 'read' });
  assert.equal(deploy.permissions.pages, 'write');
});
