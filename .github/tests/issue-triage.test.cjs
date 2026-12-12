const assert = require('node:assert/strict');
const { readFileSync } = require('node:fs');
const { test } = require('node:test');

const workflow = '.github/workflows/issue-triage.yml';
const workflowText = readFileSync(workflow, 'utf8');
const triageStart = workflowText.indexOf('  issue-triage:');
const scriptMarker = workflowText.indexOf('          script: |', triageStart);
assert.notEqual(scriptMarker, -1, 'issue-triage script block exists');
const scriptBodyStart = workflowText.indexOf('\n', scriptMarker) + 1;
const scriptLines = workflowText.slice(scriptBodyStart).split(/\r?\n/);
const script = [];
for (const line of scriptLines) {
  if (line && !line.startsWith('            ')) break;
  script.push(line ? line.slice(12) : '');
}
const scriptSource = script.join('\n').replace(/\n+$/, '');
const runTriage = new Function('context', 'github', 'core', 'return (async () => {\n' + scriptSource + '\n})();');

async function triage(title, body) {
  const result = { labels: [], comments: [] };
  const context = {
    repo: { owner: 'owner', repo: 'repo' },
    payload: { issue: { number: 1, title, body, labels: [{ name: 'bug' }, { name: 'triage' }] } },
  };
  const issues = {
    createComment: async ({ body }) => { result.comments.push(body); },
    addLabels: async ({ labels }) => { result.labels = labels; },
  };
  await runTriage(context, { rest: { issues } }, { info() {} });
  return result;
}

// An issue body as GitHub renders the bug report form: each field's label
// as a `###` heading, then the answer.
function formBody(logs) {
  return [
    '### Platform & Release Channel', '', 'Windows (NVIDIA) [Stable]', '',
    '### Larp Version & Build Commit', '', 'v1.3.0', '',
    '### Hardware, Driver & OS', '', 'RTX 3070 Ti 8 GB', '',
    '### What Happened & Steps to Reproduce', '', 'It crashed in the menu.', '',
    '### Logs (`bin\\larp.exe zip-logs` or `play.log`)', '', logs, '',
    '### Pre-Submission Checklist', '', '- [X] I searched open issues and confirmed this is not a duplicate.',
  ].join('\n');
}

test('a form report without a log is asked for one', async () => {
  for (const logs of ['none', '_No response_', 'I could not find it']) {
    const { labels, comments } = await triage('[Bug]: crash', formBody(logs));
    assert.ok(labels.includes('needs-logs'), logs);
    assert.equal(comments.length, 1, logs);
  }
});

test('a form report with a log is not asked for one', async () => {
  for (const logs of [
    '[larp-logs-1765400000.zip](https://github.com/user-attachments/files/123/larp-logs-1765400000.zip)',
    '[play.log](https://github.com/user-attachments/files/124/play.log)',
  ]) {
    const { labels, comments } = await triage('[Bug]: crash', formBody(logs));
    assert.ok(!labels.includes('needs-logs'), logs);
    assert.equal(comments.length, 0, logs);
  }
});


test('only the exact generated Logs heading is ignored', async () => {
  const generated = '### Logs (`bin\\larp.exe zip-logs` or `play.log`)';
  const customHeading = formBody('none').replace(
    generated,
    '### Logs from a custom run\n\n[play.log](https://example.invalid/play.log)',
  );
  const { labels: customLabels, comments: customComments } = await triage('[Bug]: crash', customHeading);
  assert.ok(!customLabels.includes('needs-logs'));
  assert.equal(customComments.length, 0);

  const overview = formBody('none').replace(generated, '### Logs overview\n\n' + generated);
  const { labels: overviewLabels, comments: overviewComments } = await triage('[Bug]: crash', overview);
  assert.ok(overviewLabels.includes('needs-logs'));
  assert.equal(overviewComments.length, 1);
});

test('generated heading matching handles CRLF bodies and attached archives', async () => {
  const body = formBody('[logs](https://github.com/user-attachments/files/123/larp-logs.zip)').replace(/\n/g, '\r\n');
  const { labels, comments } = await triage('[Bug]: crash', body);
  assert.ok(!labels.includes('needs-logs'));
  assert.equal(comments.length, 0);
});


test('generated Logs heading matching tolerates trailing whitespace', async () => {
  const generated = '### Logs (`bin\\larp.exe zip-logs` or `play.log`)';
  const body = formBody('none').replace(generated, generated + '   ');
  const { labels, comments } = await triage('[Bug]: crash', body);
  assert.ok(labels.includes('needs-logs'));
  assert.equal(comments.length, 1);
});
