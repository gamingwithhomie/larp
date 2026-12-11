'use strict';

const assert = require('node:assert/strict');
const test = require('node:test');
const { evaluateRelease } = require('../scripts/release-guard.cjs');

test('allows the repository owner to publish a version tag already on a protected release branch', () => {
  assert.deepEqual(
    evaluateRelease({ actor: 'gamingwithhomie', tag: 'v1.3.1', comparisonStatus: 'ahead' }),
    { allowed: true, reason: null },
  );
});

test('allows the existing platform and prerelease suffixes', () => {
  for (const tag of [
    'v1.3.1-amd-rc.1',
    'v1.3.1-arc-rc.1',
    'v1.3.1-linux-rc.1',
    'v2026.12.05-enhanced-v5',
  ]) {
    assert.equal(
      evaluateRelease({ actor: 'gamingwithhomie', tag, comparisonStatus: 'ahead' }).allowed,
      true,
      tag,
    );
  }
});

test('allows a release tag that exactly matches a protected branch head', () => {
  assert.equal(
    evaluateRelease({ actor: 'gamingwithhomie', tag: 'v1.3.1', comparisonStatus: 'identical' }).allowed,
    true,
  );
});

test('rejects a release published by a non-owner', () => {
  assert.equal(
    evaluateRelease({ actor: 'trusted-contributor', tag: 'v1.3.1', comparisonStatus: 'ahead' }).allowed,
    false,
  );
});

test('rejects tags outside the protected semantic-version namespace', () => {
  for (const tag of ['latest', 'release-1', 'v1.3', 'v1c2a608-stock-original']) {
    assert.equal(
      evaluateRelease({ actor: 'gamingwithhomie', tag, comparisonStatus: 'ahead' }).allowed,
      false,
      tag,
    );
  }
});

test('rejects tags not reachable from any protected branch', () => {
  for (const comparisonStatus of ['behind', 'diverged', 'missing', 'unavailable', 'unknown', null]) {
    assert.equal(
      evaluateRelease({ actor: 'gamingwithhomie', tag: 'v1.3.1', comparisonStatus }).allowed,
      false,
      String(comparisonStatus),
    );
  }
});

test('rejects missing publisher and tag metadata', () => {
  assert.equal(evaluateRelease({ actor: null, tag: null, comparisonStatus: 'ahead' }).allowed, false);
});
