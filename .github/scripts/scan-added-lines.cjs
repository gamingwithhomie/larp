'use strict';

const { execFileSync } = require('node:child_process');
const { scanAddedDiff } = require('./anti-malware-guard.cjs');

const [base, head] = process.argv.slice(2);
if (!/^[0-9a-f]{40}$/i.test(base || '') || !/^[0-9a-f]{40}$/i.test(head || '')) {
  console.error('Usage: node scan-added-lines.cjs <base-sha> <head-sha>');
  process.exit(2);
}

const diff = execFileSync('git', ['diff', '--no-ext-diff', '--no-color', '--unified=0', base, head, '--'], {
  encoding: 'utf8',
  maxBuffer: 32 * 1024 * 1024,
});
const findings = scanAddedDiff(diff);
if (findings.length) {
  for (const finding of findings) {
    console.error(`::error file=${finding.file}::Added content matched blocked security signature (${finding.pattern}).`);
  }
  process.exit(1);
}
console.log('Added PR content passed the canonical anti-malware signature scan.');
