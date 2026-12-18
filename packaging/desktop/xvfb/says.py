#!/usr/bin/env python3
"""Whether an app's window says every one of some words, through AT-SPI
(first.sh): `says.py APP WORDS...`. A page's paragraphs are text to AT-SPI,
not names, so click.py's labels don't have them. Exits 1, with the text it
read, when one is missing."""
import sys

import pyatspi

app_name, words = sys.argv[1], sys.argv[2:]


def walk(node, depth=0):
    if node is None or depth > 60:
        return
    yield node
    try:
        children = list(node)
    except Exception:
        return
    for c in children:
        yield from walk(c, depth + 1)


text = []
for app in pyatspi.Registry.getDesktop(0):
    if app is None or app_name not in (app.name or "").lower():
        continue
    for node in walk(app):
        try:
            t = node.queryText()
            text.append(t.getText(0, t.characterCount))
        except Exception:
            pass
page = " ".join(text)
missing = [w for w in words if w not in page]
if missing:
    sys.exit(f"no {missing} in {app_name}; read: {page[:400]!r}")
