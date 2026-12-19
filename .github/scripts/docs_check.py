#!/usr/bin/env python3
"""Repo paths cited in the docs still exist, and cited line numbers are inside the file.

Checks `src/foo.rs`, `src/foo.rs:12`, `src/foo.rs:12-30` in backticks and relative
Markdown link targets. A backtick path counts only when its first folder is a top-level
entry of the repo, so `~/.tavrynecode/...`, `session/new` or `<root>/.venv` are skipped.

  python3 docs_check.py --repo DIR
"""
import argparse
import glob
import os
import re
import sys

DOCS = ["docs/*.md", "README.flux", "CONTRIBUTING.md", "AGENTS.md", "ROADMAP.md"]
# A security review cites lines at the commit it reviewed, so later code moves are expected.
SKIP = "docs/security-review-*.md"
TICK = re.compile(r"`([^`\s]+)`")
LINK = re.compile(r"\]\(([^)\s]+)\)")
LINES = re.compile(r"^(.*?)(?::(\d+)(?:-(\d+))?|#L(\d+)(?:-L(\d+))?)?$")


def cited(text, top):
    """(line number, reference, is a link relative to the doc) for each repo path in text."""
    for n, line in enumerate(text.splitlines(), 1):
        for m in TICK.finditer(line):
            ref = m.group(1)
            # A folder written as `tools/bench/...` means the folder itself.
            ref = ref[:-4] if ref.endswith("/...") else ref
            first = ref.split("/", 1)[0]
            if "/" not in ref or first not in top or re.search(r"[*<>{}$]|\.\.\.", ref):
                continue
            yield n, ref, False
        # `[a link](url)` in a code span is syntax shown to the reader, not a link.
        for m in LINK.finditer(re.sub(r"`[^`]*`", "", line)):
            ref = m.group(1)
            if re.match(r"[a-z][a-z0-9+.-]*:", ref, re.I) or ref.startswith(("#", "/")):
                continue
            if "#L" not in ref:
                ref = ref.split("#")[0]
            if ref:
                yield n, ref, True


def check(repo):
    top = {e for e in os.listdir(repo) if e != ".git"}
    errors, count = [], 0
    skip = set(glob.glob(os.path.join(repo, SKIP)))
    for doc in sorted({p for g in DOCS for p in glob.glob(os.path.join(repo, g))} - skip):
        rel = os.path.relpath(doc, repo)
        with open(doc, encoding="utf-8") as f:
            text = f.read()
        for n, ref, is_link in cited(text, top):
            m = LINES.match(ref)
            path = m.group(1)
            last = int(m.group(3) or m.group(2) or m.group(5) or m.group(4) or 0)
            base = os.path.dirname(doc) if is_link else repo
            full = os.path.normpath(os.path.join(base, path))
            count += 1
            if not os.path.exists(full):
                errors.append(f"{rel}:{n}: `{ref}` does not exist")
            elif last and os.path.isfile(full):
                with open(full, "rb") as f:
                    total = len(f.read().splitlines())
                if last > total:
                    errors.append(f"{rel}:{n}: `{ref}` cites line {last}, file has {total}")
    return count, errors


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("--repo", default=".")
    args = ap.parse_args()
    count, errors = check(args.repo)
    for e in errors:
        print(e)
    print(f"{count} paths checked, {len(errors)} stale")
    sys.exit(1 if errors else 0)


if __name__ == "__main__":
    main()
