'use strict';

const ALLOWED_PUBLISHER = 'gamingwithhomie';
const RELEASE_TAG = /^v\d+\.\d+\.\d+(?:[-+][0-9A-Za-z.-]+)?$/;
const ALLOWED_COMPARISON_STATES = new Set(['ahead', 'identical']);

function evaluateRelease({ actor, tag, comparisonStatus }) {
  if (actor !== ALLOWED_PUBLISHER) {
    return { allowed: false, reason: 'Only the repository owner may publish releases.' };
  }

  if (typeof tag !== 'string' || !RELEASE_TAG.test(tag)) {
    return { allowed: false, reason: 'Release tags must use the protected vMAJOR.MINOR.PATCH format.' };
  }

  if (!ALLOWED_COMPARISON_STATES.has(comparisonStatus)) {
    return { allowed: false, reason: 'The release tag must resolve to a commit already reachable from a protected branch.' };
  }

  return { allowed: true, reason: null };
}

if (require.main === module) {
  const [actor, tag, comparisonStatus] = process.argv.slice(2);
  const result = evaluateRelease({ actor, tag, comparisonStatus });

  if (!result.allowed) {
    console.error(result.reason);
    process.exitCode = 1;
  }
}

module.exports = { evaluateRelease };
