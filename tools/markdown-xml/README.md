# Markdown without XML-forbidden control characters

GitHub builds the `releases.atom` feed from the release notes. XML 1.0 allows
only tab, LF and CR of the C0 control characters (0x00 to 0x1F), so one other
such byte in a release body makes the whole feed invalid, and strict feed
readers refuse it (#4971: a form feed, 0x0C, where the `\f` of `bin\fsr` was
meant). Needs Python 3.9 or newer.

    python check_markdown_xml.py              # every tracked *.md file
    python check_markdown_xml.py a.md b.md    # the files named
    python check_markdown_xml.py - < notes    # text on stdin
    python -m unittest

Each character found is printed as a GitHub annotation with its line and
column, and the exit code is 1.

- The Hygiene job of the `CI` workflow checks the tracked Markdown files.
- The `Release notes` workflow checks a release's body when it is published or
  edited, so a broken body shows up as a failed run instead of a broken feed.
  It only reads the body; fixing it is an edit of the release.
