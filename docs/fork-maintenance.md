# ArgenLARP fork maintenance

[Project documentation](../README.md) · [Source and change provenance](argenlarp-changes.md)

The current checkout uses `bashhie/Argenlarp` as its remote. Historical reports
refer to `bashhie/larp` and `bashhie/Amerilarp`; those names identify earlier
publication stages. Keep their pinned commits and measurements intact. The local
`feat/argenlarp-runtime-center` branch contains interface development on top of
the integration base; its documentation does not establish a release or runtime
validation of that work.

This personal fork keeps the official `larpcity/larp` history and GPL-3.0-or-later
license, copyright and contributor notices. Original fork changes are identified
by their individual commits; existing upstream improvements are not attributed to
the fork's author. No game content or generated caches belong in Git.

- `main` tracks official main. Only reviewed upstream updates go there.
- `integration/optimization` contains integrated ports; consult each change's
  report for the exact automated and hardware validation performed.
- `sync/upstream-main` contains official main for a proposed synchronization PR.
- Feature branches may hold one coherent change before integration.

The fork's default branch is `integration/optimization`: GitHub runs scheduled
workflows only from the default branch. This keeps fork maintenance configuration
off the reference `main` branch. The configured check runs at 06:23 UTC and supports
manual execution from Actions. It fetches only the verified official repository,
advances the dedicated synchronization branch with a regular push, and opens or
updates a PR into integration when official commits are missing. It never merges
that PR or pushes to integration. Divergent synchronization history stops the job.
Conflicting files appear in the open PR and job summary for manual resolution.

The workflow requests only `contents: write` and `pull-requests: write` from
`GITHUB_TOKEN`. GitHub must enable Actions for this fork and permit Actions to
create pull requests (Settings → Actions → General). Organization policy can deny
that setting; a permission failure is a blocker, not successful synchronization.
Fork schedules can be disabled after inactivity. A successful manual run verifies
the configuration; it does not establish that a scheduled run has occurred.

Before any push, review both staged and unstaged diffs and the full staged content.
Only source, tests, documentation and legitimate configuration may be published.
Keep runtime captures, user settings, saves, assets and generated caches outside
this checkout. Preserve native Windows adapter/driver/PIX cache scoping and all
upstream changes when resolving a synchronization PR.
