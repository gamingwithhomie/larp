'use strict';

const test = require('node:test');
const assert = require('node:assert/strict');
const { run, buildDismissMutation } = require('../scripts/dismiss-conflicted-approvals.cjs');

function fakeFetch({ pages, pullRequests, mutationErrors = null }) {
  const calls = [];
  const dismissed = [];
  let activeNumber;
  let activeSnapshot;
  const activeSnapshotIndexes = new Map();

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
      const cursor = request.variables.cursor ?? null;
      const snapshotIndex = activeSnapshotIndexes.get(activeNumber) ?? 0;
      const snapshot = snapshots[Math.min(snapshotIndex, snapshots.length - 1)];
      activeSnapshotIndexes.set(activeNumber, snapshotIndex + 1);
      activeSnapshot = snapshot;
      const latestReviews = cursor
        ? snapshot?.reviewPages?.[cursor]
        : snapshot?.latestReviews;
      data = {
        repository: {
          pullRequest: snapshot
            ? { state: snapshot.state, mergeable: snapshot.mergeable, latestReviews }
            : null,
        },
      };
    } else if (request.query.includes('mutation DismissConflictedApprovals')) {
      if (mutationErrors) {
        return {
          ok: true,
          status: 200,
          json: async () => ({ data: mutationErrors.data ?? null, errors: mutationErrors.errors }),
        };
      }
      const reviewIds = Object.keys(request.variables)
        .filter((key) => /^reviewId\d+$/.test(key))
        .sort((a, b) => Number(a.slice(8)) - Number(b.slice(8)))
        .map((key) => request.variables[key]);

      reviewIds.forEach((reviewId, index) => {
        dismissed.push({ reviewId, message: request.variables.message });
        for (const snapshot of new Set([activeSnapshot, ...(pullRequests[activeNumber] ?? [])])) {
          const connections = [
            snapshot?.latestReviews,
            ...Object.values(snapshot?.reviewPages ?? {}),
          ];
          for (const connection of connections) {
            for (const review of connection?.nodes ?? []) {
              if (review.id === reviewId) review.state = 'DISMISSED';
            }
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

function pullRequest(mergeable, reviews = [], state = 'OPEN', nextReviews = null) {
  return {
    mergeable,
    state,
    latestReviews: page(reviews, Boolean(nextReviews), nextReviews?.cursor ?? null),
    reviewPages: nextReviews ? { [nextReviews.cursor]: page(nextReviews.nodes) } : {},
  };
}

const approved = (id) => ({ id, state: 'APPROVED' });

test('builds dismissal mutations for exactly one review', () => {
  assert.throws(
    () => buildDismissMutation([approved('review-0'), approved('review-1')]),
    /Exactly one review must be dismissed per mutation/,
  );
});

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

test('paginates latest reviews and dismisses an approval beyond the first page', async () => {
  const firstPage = Array.from({ length: 100 }, (_, index) => ({
    id: `review-commented-${index}`,
    state: 'COMMENTED',
  }));
  const mock = fakeFetch({
    pages: { first: page([{ number: 47, mergeable: 'CONFLICTING' }]) },
    pullRequests: {
      47: [pullRequest('CONFLICTING', firstPage, 'OPEN', {
        cursor: 'reviews-page-2',
        nodes: [approved('review-100')],
      })],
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
  assert.deepEqual(mock.dismissed.map((entry) => entry.reviewId), ['review-100']);
  const reviewQueries = mock.calls.filter((call) => call.query.includes('query PullRequestForReview'));
  assert.equal(reviewQueries.length, 4);
  assert.equal(reviewQueries[1].variables.cursor, 'reviews-page-2');
  assert.equal(reviewQueries[2].variables.cursor, null);
  assert.equal(reviewQueries[3].variables.cursor, 'reviews-page-2');
});

test('logs a no-op when GitHub disables review dismissal', async () => {
  const logs = [];
  const mock = fakeFetch({
    pages: { first: page([{ number: 48, mergeable: 'CONFLICTING' }]) },
    pullRequests: {
      48: [pullRequest('CONFLICTING', [approved('review-approved')])],
    },
    mutationErrors: {
      errors: [{
        type: 'FORBIDDEN',
        message: 'Review dismissal is disabled by repository settings.',
      }],
    },
  });

  const result = await run({
    token: 'test-token',
    owner: 'larpcity',
    repo: 'larp',
    fetchImpl: mock.fetchImpl,
    log: (message) => logs.push(message),
  });

  assert.deepEqual(result, { conflicted: 1, dismissed: 0 });
  assert.deepEqual(mock.dismissed, []);
  assert.ok(logs.some((message) => /no-op/i.test(message)));
  assert.ok(logs.some((message) => /Dismiss stale reviews/i.test(message)));
});

test('does not swallow unrelated GraphQL errors during dismissal', async () => {
  const mock = fakeFetch({
    pages: { first: page([{ number: 49, mergeable: 'CONFLICTING' }]) },
    pullRequests: {
      49: [pullRequest('CONFLICTING', [approved('review-approved')])],
    },
    mutationErrors: {
      errors: [{
        type: 'RATE_LIMITED',
        message: 'API rate limit exceeded.',
      }],
    },
  });

  await assert.rejects(
    run({
      token: 'test-token',
      owner: 'larpcity',
      repo: 'larp',
      fetchImpl: mock.fetchImpl,
      log: () => {},
    }),
    /GitHub GraphQL returned errors: API rate limit exceeded/,
  );
});

test('fails closed when the write token is missing', async () => {
  await assert.rejects(
    run({ owner: 'larpcity', repo: 'larp', fetchImpl: async () => assert.fail('must not call API') }),
    /GITHUB_TOKEN is required/,
  );
});

test('stops review pagination when a conflict resolves between pages', async () => {
  const firstPage = Array.from({ length: 100 }, (_, index) => ({
    id: `review-commented-${index}`,
    state: 'COMMENTED',
  }));
  const mock = fakeFetch({
    pages: { first: page([{ number: 50, mergeable: 'CONFLICTING' }]) },
    pullRequests: {
      50: [
        pullRequest('CONFLICTING', firstPage, 'OPEN', {
          cursor: 'reviews-page-2',
          nodes: [approved('review-after-conflict-resolves')],
        }),
        pullRequest('MERGEABLE', [approved('review-after-conflict-resolves')]),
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
  const reviewQueries = mock.calls.filter((call) => call.query.includes('query PullRequestForReview'));
  assert.equal(reviewQueries.length, 2);
  assert.equal(reviewQueries[1].variables.cursor, 'reviews-page-2');
});

test('re-checks mergeability before each individual dismissal and stops when the conflict resolves', async () => {
  const approvals = [approved('review-0'), approved('review-1')];
  const mock = fakeFetch({
    pages: { first: page([{ number: 46, mergeable: 'CONFLICTING' }]) },
    pullRequests: {
      46: [
        pullRequest('CONFLICTING', approvals),
        pullRequest('CONFLICTING', approvals),
        pullRequest('MERGEABLE', [approved('review-1')]),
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
  assert.deepEqual(mock.dismissed.map(({ reviewId }) => reviewId), ['review-0']);
  const reviewQueries = mock.calls.filter((call) => call.query.includes('query PullRequestForReview'));
  assert.equal(reviewQueries.length, 3);
  const mutations = mock.calls.filter((call) => call.query.includes('mutation DismissConflictedApprovals'));
  assert.equal(mutations.length, 1);
  assert.deepEqual(
    Object.keys(mutations[0].variables).filter((key) => /^reviewId\d+$/.test(key)),
    ['reviewId0'],
  );
});

test('skips approvals replaced by newer COMMENTED or CHANGES_REQUESTED reviews', async () => {
  const initialApprovals = [
    approved('old-commented-review'),
    approved('old-changes-requested-review'),
    approved('still-latest-review'),
  ];
  const latestReviews = [
    { id: 'new-commented-review', state: 'COMMENTED' },
    { id: 'new-changes-requested-review', state: 'CHANGES_REQUESTED' },
    approved('still-latest-review'),
  ];
  const mock = fakeFetch({
    pages: { first: page([{ number: 47, mergeable: 'CONFLICTING' }]) },
    pullRequests: {
      47: [
        pullRequest('CONFLICTING', initialApprovals),
        pullRequest('CONFLICTING', latestReviews),
        pullRequest('CONFLICTING', latestReviews),
        pullRequest('CONFLICTING', latestReviews),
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
  assert.deepEqual(mock.dismissed.map(({ reviewId }) => reviewId), ['still-latest-review']);
  const reviewQueries = mock.calls.filter((call) => call.query.includes('query PullRequestForReview'));
  assert.equal(reviewQueries.length, 4);
  const mutations = mock.calls.filter((call) => call.query.includes('mutation DismissConflictedApprovals'));
  assert.equal(mutations.length, 1);
  assert.deepEqual(
    Object.keys(mutations[0].variables).filter((key) => /^reviewId\d+$/.test(key)),
    ['reviewId0'],
  );
});
