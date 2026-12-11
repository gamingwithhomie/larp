#!/usr/bin/env node
'use strict';

const GRAPHQL_URL = 'https://api.github.com/graphql';
const DISMISSAL_MESSAGE =
  'Dismissed automatically because GitHub reports this pull request has merge conflicts. Resolve the conflicts and request a fresh review.';

const OPEN_PULL_REQUESTS_QUERY = `
query OpenPullRequests($owner: String!, $name: String!, $cursor: String) {
  repository(owner: $owner, name: $name) {
    pullRequests(first: 100, states: OPEN, after: $cursor) {
      nodes {
        number
        mergeable
      }
      pageInfo {
        hasNextPage
        endCursor
      }
    }
  }
}`;

const PULL_REQUEST_QUERY = `
query PullRequestForReview($owner: String!, $name: String!, $number: Int!) {
  repository(owner: $owner, name: $name) {
    pullRequest(number: $number) {
      state
      mergeable
      latestReviews(first: 100) {
        nodes {
          id
          state
        }
      }
    }
  }
}`;

const DISMISS_REVIEW_MUTATION = `
mutation DismissConflictedApproval($reviewId: ID!, $message: String!) {
  dismissPullRequestReview(input: {
    pullRequestReviewId: $reviewId
    message: $message
  }) {
    pullRequestReview {
      id
      state
    }
  }
}`;

async function graphql(query, variables, token, fetchImpl) {
  const response = await fetchImpl(GRAPHQL_URL, {
    method: 'POST',
    headers: {
      authorization: `Bearer ${token}`,
      'content-type': 'application/json',
      accept: 'application/vnd.github+json',
    },
    body: JSON.stringify({ query, variables }),
  });

  const payload = await response.json();
  if (!response.ok) {
    throw new Error(`GitHub GraphQL request failed (HTTP ${response.status}).`);
  }
  if (payload.errors?.length) {
    const messages = payload.errors.map((error) => error.message).join('; ');
    throw new Error(`GitHub GraphQL returned errors: ${messages}`);
  }
  return payload.data;
}

async function getPullRequest(owner, repo, number, token, fetchImpl) {
  const data = await graphql(
    PULL_REQUEST_QUERY,
    { owner, name: repo, number },
    token,
    fetchImpl,
  );
  return data.repository?.pullRequest ?? null;
}

async function run({ token, owner, repo, fetchImpl = fetch, log = console.log }) {
  if (!token) throw new Error('GITHUB_TOKEN is required.');
  if (!owner || !repo) throw new Error('A GitHub owner and repository are required.');

  const conflicted = [];
  let cursor = null;

  do {
    const data = await graphql(
      OPEN_PULL_REQUESTS_QUERY,
      { owner, name: repo, cursor },
      token,
      fetchImpl,
    );
    const connection = data.repository?.pullRequests;
    if (!connection) throw new Error('GitHub did not return the open pull request connection.');

    for (const pullRequest of connection.nodes ?? []) {
      if (pullRequest.mergeable === 'CONFLICTING') conflicted.push(pullRequest.number);
    }

    if (!connection.pageInfo?.hasNextPage) {
      cursor = null;
    } else {
      cursor = connection.pageInfo.endCursor;
      if (!cursor) throw new Error('GitHub indicated another page without an end cursor.');
    }
  } while (cursor);

  let dismissed = 0;
  for (const number of conflicted) {
    const current = await getPullRequest(owner, repo, number, token, fetchImpl);
    if (!current || current.state !== 'OPEN' || current.mergeable !== 'CONFLICTING') {
      log(`#${number}: skipped; mergeability is no longer confirmed as conflicting.`);
      continue;
    }

    const approvals = (current.latestReviews?.nodes ?? [])
      .filter((review) => review.state === 'APPROVED' && review.id);

    for (const approval of approvals) {
      // Re-read immediately before each mutation. UNKNOWN, resolved conflicts, closed PRs,
      // and reviews that are no longer the reviewer's latest approval all fail closed.
      const fresh = await getPullRequest(owner, repo, number, token, fetchImpl);
      if (!fresh || fresh.state !== 'OPEN' || fresh.mergeable !== 'CONFLICTING') {
        log(`#${number}: stopped; mergeability changed before dismissal.`);
        break;
      }

      const stillApproved = (fresh.latestReviews?.nodes ?? [])
        .some((review) => review.id === approval.id && review.state === 'APPROVED');
      if (!stillApproved) continue;

      const data = await graphql(
        DISMISS_REVIEW_MUTATION,
        { reviewId: approval.id, message: DISMISSAL_MESSAGE },
        token,
        fetchImpl,
      );
      const dismissedReview = data.dismissPullRequestReview?.pullRequestReview;
      if (!dismissedReview || dismissedReview.id !== approval.id || dismissedReview.state !== 'DISMISSED') {
        throw new Error(`GitHub did not confirm dismissal of review ${approval.id} on #${number}.`);
      }

      dismissed += 1;
      log(`#${number}: dismissed stale approval ${approval.id}.`);
    }
  }

  log(`Finished: ${conflicted.length} conflicted PR(s) checked; ${dismissed} approval(s) dismissed.`);
  return { conflicted: conflicted.length, dismissed };
}

if (require.main === module) {
  const [owner, repo] = (process.env.GITHUB_REPOSITORY ?? '').split('/');
  run({ token: process.env.GITHUB_TOKEN, owner, repo }).catch((error) => {
    console.error(error.message);
    process.exitCode = 1;
  });
}

module.exports = {
  DISMISSAL_MESSAGE,
  OPEN_PULL_REQUESTS_QUERY,
  PULL_REQUEST_QUERY,
  DISMISS_REVIEW_MUTATION,
  graphql,
  run,
};
