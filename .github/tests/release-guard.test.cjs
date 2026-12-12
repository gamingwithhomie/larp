'use strict';

const assert = require('node:assert/strict');
const test = require('node:test');
const { evaluateRelease } = require('../scripts/release-guard.cjs');

test('allows a release-manager-controlled version tag already on a protected release branch', () => {
  assert.deepEqual(
    evaluateRelease({ tag: 'v1.3.1', comparisonStatus: 'ahead' }),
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
    evaluateRelease({ tag: 'v1.3.1', comparisonStatus: 'identical' }).allowed,
    true,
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
      evaluateRelease({ tag: 'v1.3.1', comparisonStatus }).allowed,
      false,
      String(comparisonStatus),
    );
  }
});

test('rejects missing tag metadata', () => {
  assert.equal(evaluateRelease({ tag: null, comparisonStatus: 'ahead' }).allowed, false);
});
