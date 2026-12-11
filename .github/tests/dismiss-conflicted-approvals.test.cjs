'use strict';

const test = require('node:test');
const assert = require('node:assert/strict');
const { run, DISMISS_BATCH_SIZE } = require('../scripts/dismiss-conflicted-approvals.cjs');

function fakeFetch({ pages, pullRequests }) {
  const calls = [];
  const dismissed = [];
  let activeNumber;

  const fetchImpl = async (_url, options) => {
    const request = JSON.parse(options.body);
    calls.push(request);
    let data;

    if (request.query.includes('query OpenPullRequests')) {
      const cursor = request.variables.cursor ?? 'first';
      data = { repository: { pullRequests: pages[cursor] } };
    } else if (request.query.includes('query PullRequestForReview')) {
      activeNumber = request.variables.number;
      const snapshots = pullRequests[activeNumber];
      const snapshot = snapshots.length > 1 ? snapshots.shift() : snapshots[0];
      data = { repository: { pullRequest: snapshot ?? null } };
    } else if (request.query.includes('mutation DismissConflictedApprovals')) {
      const reviewIds = Object.keys(request.variables)
        .filter((key) => /^reviewId\d+$/.test(key))
        .sort((a, b) => Number(a.slice(8)) - Number(b.slice(8)))
        .map((key) => request.variables[key]);

      reviewIds.forEach((reviewId, index) => {
        dismissed.push({ reviewId, message: request.variables.message });
        for (const snapshot of pullRequests[activeNumber] ?? []) {
          for (const review of snapshot.latestReviews?.nodes ?? []) {
            if (review.id === reviewId) review.state = 'DISMISSED';
          }
        }
        data ??= {};
        data[`review${index}`] = {
          pullRequestReview: { id: reviewId, state: 'DISMISSED' },
        };
      });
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
      41: [pullRequest('CONFLICTING', [
        approved('review-approved'),
        { id: 'review-commented', state: 'COMMENTED' },
        { id: 'review-changes', state: 'CHANGES_REQUESTED' },
      ])],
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

test('skips a conflict that resolved before the review state is re-checked', async () => {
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

test('re-checks mergeability before starting another dismissal batch', async () => {
  const approvals = Array.from({ length: DISMISS_BATCH_SIZE + 1 }, (_, index) => approved(`review-${index}`));
  const remaining = approvals.slice(DISMISS_BATCH_SIZE);
  const mock = fakeFetch({
    pages: { first: page([{ number: 46, mergeable: 'CONFLICTING' }]) },
    pullRequests: {
      46: [
        pullRequest('CONFLICTING', approvals),
        pullRequest('MERGEABLE', remaining),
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

  assert.deepEqual(result, { conflicted: 1, dismissed: DISMISS_BATCH_SIZE });
  assert.equal(mock.dismissed.length, DISMISS_BATCH_SIZE);
});
