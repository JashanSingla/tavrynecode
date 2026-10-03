"""Check a translation file against i18n/source.tsv.

    python -I i18n/check.py fr     (or ms, vi, zh)

Every line of i18n/<lang>.tsv is `English<TAB>translation`, matching rows in
source.tsv in order with the same English text, the same {placeholders}, and a
non-empty translation. A pack may cover only part of source.tsv; missing rows
fall back to English. Escapes: \\n for a newline, \\t for a tab, \\\\ for a backslash.
"""
import os
import re
import sys

HERE = os.path.dirname(os.path.abspath(__file__))
lang = sys.argv[1]
src = [l.rstrip("\n").split("\t") for l in open(os.path.join(HERE, "source.tsv"), encoding="utf-8")]
path = os.path.join(HERE, f"{lang}.tsv")
if not os.path.exists(path):
    sys.exit(f"missing {path}")
got = [l.rstrip("\n") for l in open(path, encoding="utf-8")]
errors = []
ph = re.compile(r"\{[A-Za-z0-9_]*\}")
pos = {}
for i, row in enumerate(src, 1):
    if len(row) != 2:
        errors.append(f"source line {i}: needs exactly one tab")
        continue
    if row[0] in pos:
        errors.append(f"source line {i}: duplicate English text: {row[0][:60]!r}")
        continue
    pos[row[0]] = len(pos)
last = -1
seen = set()
for i, line in enumerate(got, 1):
    parts = line.split("\t")
    if len(parts) != 2:
        errors.append(f"line {i}: needs exactly one tab")
        continue
    en, tr = parts
    if en not in pos:
        errors.append(f"line {i}: English text not in source.tsv: {en[:60]!r}")
        continue
    if en in seen:
        errors.append(f"line {i}: duplicate English text: {en[:60]!r}")
        continue
    seen.add(en)
    idx = pos[en]
    if idx <= last:
        errors.append(f"line {i}: out of source.tsv order: {en[:60]!r}")
    last = idx
    if not tr.strip():
        errors.append(f"line {i}: empty translation")
    if sorted(ph.findall(en)) != sorted(ph.findall(tr)):
        errors.append(f"line {i}: placeholders differ: {ph.findall(en)} vs {ph.findall(tr)}")
    if en.count("\\n") != tr.count("\\n") and "\\n" in en:
        errors.append(f"line {i}: line breaks (\\n) differ")
for e in errors[:60]:
    print(e)
print(f"{lang}: {len(got)} lines, {len(errors)} problems")
sys.exit(1 if errors else 0)
