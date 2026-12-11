const assert = require('node:assert/strict');
const { execFileSync } = require('node:child_process');
const { test } = require('node:test');

const workflow = '.github/workflows/issue-triage.yml';
const script = execFileSync('ruby', ['-ryaml', '-e', `
  steps = YAML.load_file(ARGV.fetch(0)).fetch("jobs").fetch("issue-triage").fetch("steps")
  print steps.find { |step| step["uses"].to_s.start_with?("actions/github-script@") }.fetch("with").fetch("script")
`, workflow], { encoding: 'utf8' });
const runTriage = new Function('context', 'github', 'core', 'return (async () => {\n' + script + '\n})();');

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

/// An issue body as GitHub renders the bug report form: each field's label
/// as a `###` heading, then the answer.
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
