'use strict';

const test = require('node:test');
const assert = require('node:assert/strict');
const { run } = require('../scripts/dismiss-conflicted-approvals.cjs');

function fakeFetch({ pages, pullRequests }) {
  const calls = [];
  const dismissed = [];
  const fetchImpl = async (_url, options) => {
    const request = JSON.parse(options.body);
    calls.push(request);
    let data;

    if (request.query.includes('query OpenPullRequests')) {
      const cursor = request.variables.cursor ?? 'first';
      data = { repository: { pullRequests: pages[cursor] } };
    } else if (request.query.includes('query PullRequestForReview')) {
      const number = request.variables.number;
      const snapshots = pullRequests[number];
      const snapshot = snapshots.length > 1 ? snapshots.shift() : snapshots[0];
      data = { repository: { pullRequest: snapshot ?? null } };
    } else if (request.query.includes('mutation DismissConflictedApproval')) {
      const reviewId = request.variables.reviewId;
      dismissed.push({ reviewId, message: request.variables.message });
      data = {
        dismissPullRequestReview: {
          pullRequestReview: { id: reviewId, state: 'DISMISSED' },
        },
      };
    } else {
      throw new Error('Unexpected GraphQL operation in test.');
    }

    return {
      ok: true,
      status: 200,
      json: async () => ({ data }),
    };
  };

  return { fetchImpl, calls, dismissed };
}

function page(nodes, hasNextPage = false, endCursor = null) {
  return { nodes, pageInfo: { hasNextPage, endCursor } };
}

function pullRequest(mergeable, reviews = [], state = 'OPEN') {
  return { mergeable, state, latestReviews: { nodes: reviews } };
}

const approved = (id) => ({ id, state: 'APPROVED' });

test('dismisses only latest APPROVED reviews on a confirmed conflict', async () => {
  const mock = fakeFetch({
    pages: { first: page([{ number: 41, mergeable: 'CONFLICTING' }]) },
    pullRequests: {
      41: [
        pullRequest('CONFLICTING', [
          approved('review-approved'),
          { id: 'review-commented', state: 'COMMENTED' },
          { id: 'review-changes', state: 'CHANGES_REQUESTED' },
        ]),
        pullRequest('CONFLICTING', [
          approved('review-approved'),
          { id: 'review-commented', state: 'COMMENTED' },
          { id: 'review-changes', state: 'CHANGES_REQUESTED' },
        ]),
      ],
    },
  });

  const result = await run({
    token: 'test-token',
    owner: 'larpcity',
    repo: 'larp',
    fetchImpl: mock.fetchImpl,
    log: () => {},
  });

  assert.deepEqual(result, { conflicted: 1, dismissed: 1 });
  assert.deepEqual(mock.dismissed.map((entry) => entry.reviewId), ['review-approved']);
  assert.match(mock.dismissed[0].message, /merge conflicts/i);
});

test('does not inspect or dismiss approvals on MERGEABLE or UNKNOWN pull requests', async () => {
  const mock = fakeFetch({
    pages: {
      first: page([
        { number: 10, mergeable: 'MERGEABLE' },
        { number: 11, mergeable: 'UNKNOWN' },
      ]),
    },
    pullRequests: {},
  });

  const result = await run({
    token: 'test-token',
    owner: 'larpcity',
    repo: 'larp',
    fetchImpl: mock.fetchImpl,
    log: () => {},
  });

  assert.deepEqual(result, { conflicted: 0, dismissed: 0 });
  assert.equal(mock.calls.length, 1);
  assert.deepEqual(mock.dismissed, []);
});

test('re-checks mergeability and skips a conflict that resolved before dismissal', async () => {
  const mock = fakeFetch({
    pages: { first: page([{ number: 42, mergeable: 'CONFLICTING' }]) },
    pullRequests: {
      42: [pullRequest('MERGEABLE', [approved('review-old')])],
    },
  });

  const result = await run({
    token: 'test-token',
    owner: 'larpcity',
    repo: 'larp',
    fetchImpl: mock.fetchImpl,
    log: () => {},
  });

  assert.deepEqual(result, { conflicted: 1, dismissed: 0 });
  assert.deepEqual(mock.dismissed, []);
});

test('does nothing when a conflicted pull request has no current approvals', async () => {
  const mock = fakeFetch({
    pages: { first: page([{ number: 43, mergeable: 'CONFLICTING' }]) },
    pullRequests: {
      43: [pullRequest('CONFLICTING', [])],
    },
  });

  const result = await run({
    token: 'test-token',
    owner: 'larpcity',
    repo: 'larp',
    fetchImpl: mock.fetchImpl,
    log: () => {},
  });

  assert.deepEqual(result, { conflicted: 1, dismissed: 0 });
  assert.deepEqual(mock.dismissed, []);
});

test('paginates the open pull request list', async () => {
  const mock = fakeFetch({
    pages: {
      first: page([{ number: 44, mergeable: 'MERGEABLE' }], true, 'cursor-2'),
      'cursor-2': page([{ number: 45, mergeable: 'UNKNOWN' }]),
    },
    pullRequests: {},
  });

  const result = await run({
    token: 'test-token',
    owner: 'larpcity',
    repo: 'larp',
    fetchImpl: mock.fetchImpl,
    log: () => {},
  });

  assert.deepEqual(result, { conflicted: 0, dismissed: 0 });
  assert.equal(mock.calls.length, 2);
  assert.equal(mock.calls[1].variables.cursor, 'cursor-2');
});

test('fails closed when the write token is missing', async () => {
  await assert.rejects(
    run({ owner: 'larpcity', repo: 'larp', fetchImpl: async () => assert.fail('must not call API') }),
    /GITHUB_TOKEN is required/,
  );
});


test('re-checks mergeability before every dismissal', async () => {
  const mock = fakeFetch({
    pages: { first: page([{ number: 46, mergeable: 'CONFLICTING' }]) },
    pullRequests: {
      46: [
        pullRequest('CONFLICTING', [approved('review-one'), approved('review-two')]),
        pullRequest('CONFLICTING', [approved('review-one'), approved('review-two')]),
        pullRequest('MERGEABLE', [approved('review-two')]),
      ],
    },
  });

  const result = await run({
    token: 'test-token',
    owner: 'larpcity',
    repo: 'larp',
    fetchImpl: mock.fetchImpl,
    log: () => {},
  });

  assert.deepEqual(result, { conflicted: 1, dismissed: 1 });
  assert.deepEqual(mock.dismissed.map((entry) => entry.reviewId), ['review-one']);
});

test('does not dismiss an approval that is no longer the latest approved review', async () => {
  const mock = fakeFetch({
    pages: { first: page([{ number: 47, mergeable: 'CONFLICTING' }]) },
    pullRequests: {
      47: [
        pullRequest('CONFLICTING', [approved('review-changed')]),
        pullRequest('CONFLICTING', [{ id: 'review-changed', state: 'COMMENTED' }]),
      ],
    },
  });

  const result = await run({
    token: 'test-token',
    owner: 'larpcity',
    repo: 'larp',
    fetchImpl: mock.fetchImpl,
    log: () => {},
  });

  assert.deepEqual(result, { conflicted: 1, dismissed: 0 });
  assert.deepEqual(mock.dismissed, []);
});
