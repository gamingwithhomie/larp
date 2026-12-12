#!/usr/bin/env node
'use strict';

const GRAPHQL_URL = 'https://api.github.com/graphql';
const DISMISSAL_MESSAGE =
  'Dismissed automatically because GitHub reports this pull request has merge conflicts. Resolve the conflicts and request a fresh review.';
const DISMISS_BATCH_SIZE = 25;

const OPEN_PULL_REQUESTS_QUERY = `
query OpenPullRequests($owner: String!, $name: String!, $cursor: String) {
  repository(owner: $owner, name: $name) {
    pullRequests(first: 100, states: [OPEN], after: $cursor) {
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
query PullRequestForReview($owner: String!, $name: String!, $number: Int!, $cursor: String) {
  repository(owner: $owner, name: $name) {
    pullRequest(number: $number) {
      state
      mergeable
      latestReviews(first: 100, after: $cursor) {
        nodes {
          id
          state
        }
        pageInfo {
          hasNextPage
          endCursor
        }
      }
    }
  }
}`;

function buildDismissMutation(approvals) {
  const reviewVariables = approvals.map((_, index) => `$reviewId${index}: ID!`);
  const reviewFields = approvals.map((_, index) => `
  review${index}: dismissPullRequestReview(input: {
    pullRequestReviewId: $reviewId${index}
    message: $message
  }) {
    pullRequestReview {
      id
      state
    }
  }`).join('');

  return `
mutation DismissConflictedApprovals(${['$message: String!', ...reviewVariables].join(', ')}) {
  ${reviewFields}
}`;
}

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
    const error = new Error('GitHub GraphQL returned errors: ' + messages);
    error.graphqlErrors = payload.errors;
    error.graphqlData = payload.data;
    throw error;
  }
  return payload.data;
}

function isDismissalUnavailable(error) {
  return (error.graphqlErrors ?? []).some((graphqlError) => {
    const message = String(graphqlError.message ?? '');
    const type = graphqlError.type ?? graphqlError.extensions?.code;
    const forbidden = type === 'FORBIDDEN'
      || /disabled|not allowed|not permitted|permission/i.test(message);
    return forbidden && /review.*dismiss|dismiss.*review/i.test(message);
  });
}

function countConfirmedDismissals(data, approvals) {
  return approvals.reduce((count, approval, index) => {
    const review = data?.['review' + index]?.pullRequestReview;
    return count + (review?.id === approval.id && review.state === 'DISMISSED' ? 1 : 0);
  }, 0);
}

async function getPullRequest(owner, repo, number, token, fetchImpl) {
  const latestReviews = [];
  let cursor = null;
  let pullRequest = null;

  do {
    const data = await graphql(
      PULL_REQUEST_QUERY,
      { owner, name: repo, number, cursor },
      token,
      fetchImpl,
    );
    pullRequest = data.repository?.pullRequest ?? null;
    if (!pullRequest) return null;

    // A conflict may resolve while review pages are being read. Stop immediately
    // rather than acting on an incomplete or no-longer-actionable snapshot.
    if (pullRequest.state !== 'OPEN' || pullRequest.mergeable !== 'CONFLICTING') {
      return { ...pullRequest, latestReviews: { nodes: latestReviews } };
    }

    const connection = pullRequest.latestReviews;
    if (!connection) throw new Error(`GitHub did not return latest reviews for #${number}.`);
    latestReviews.push(...(connection.nodes ?? []));

    if (!connection.pageInfo?.hasNextPage) {
      cursor = null;
    } else {
      cursor = connection.pageInfo.endCursor;
      if (!cursor) throw new Error(`GitHub indicated another review page without an end cursor on #${number}.`);
    }
  } while (cursor);

  return { ...pullRequest, latestReviews: { nodes: latestReviews } };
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
    // Re-fetch before every batch. UNKNOWN, resolved conflicts, and closed PRs fail closed.
    while (true) {
      const current = await getPullRequest(owner, repo, number, token, fetchImpl);
      if (!current || current.state !== 'OPEN' || current.mergeable !== 'CONFLICTING') {
        log(`#${number}: skipped or stopped; mergeability is not confirmed as conflicting.`);
        break;
      }

      const approvals = (current.latestReviews?.nodes ?? [])
        .filter((review) => review.state === 'APPROVED' && review.id)
        .slice(0, DISMISS_BATCH_SIZE);
      if (approvals.length === 0) break;

      const variables = { message: DISMISSAL_MESSAGE };
      approvals.forEach((approval, index) => {
        variables[`reviewId${index}`] = approval.id;
      });

      let data;
      try {
        data = await graphql(
          buildDismissMutation(approvals),
          variables,
          token,
          fetchImpl,
        );
      } catch (error) {
        if (!isDismissalUnavailable(error)) throw error;

        const confirmed = countConfirmedDismissals(error.graphqlData, approvals);
        dismissed += confirmed;
        if (confirmed > 0) {
          log('#' + number + ': GitHub confirmed ' + confirmed + ' dismissal(s) before refusing the remaining batch.');
        }
        log(
          "#" + number + ": no-op; GitHub denied review dismissal. Verify the repository's \"Dismiss stale reviews\" setting is enabled and the workflow token retains pull-requests:write.",
        );
        log('Finished: ' + conflicted.length + ' conflicted PR(s) checked; ' + dismissed + ' approval(s) dismissed.');
        return { conflicted: conflicted.length, dismissed };
      }

      for (let index = 0; index < approvals.length; index += 1) {
        const review = data[`review${index}`]?.pullRequestReview;
        if (!review || review.id !== approvals[index].id || review.state !== 'DISMISSED') {
          throw new Error(`GitHub did not confirm dismissal of review ${approvals[index].id} on #${number}.`);
        }
      }

      dismissed += approvals.length;
      log(`#${number}: dismissed ${approvals.length} stale approval(s).`);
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
  DISMISS_BATCH_SIZE,
  OPEN_PULL_REQUESTS_QUERY,
  PULL_REQUEST_QUERY,
  buildDismissMutation,
  graphql,
  run,
};
