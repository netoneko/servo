#!/usr/bin/env python3
# STAGE(akuma): replaces `export_name = "?Name"` in src/*.rs with the C++ symbol
# that the bindgen declaration `Name` links to, so hand-written definitions
# need not spell mangled names. Fails on an unknown or ambiguous name.
# AI-generated with Claude Opus 5.5 (Anthropic). MPL-2.0.
import re, sys, pathlib
sys.path.insert(0, str(pathlib.Path(__file__).parent))
from gen_stubs import extern_items, GENERATED, SRC

syms = {}
for f in ("jsapi.rs", "gluebindings.rs"):
    for sym, name, kind, _ in extern_items((GENERATED / f).read_text()):
        syms.setdefault(name, set()).add(sym)
bad = 0
for p in SRC.glob("*.rs"):
    text = p.read_text()
    def fix(m):
        global bad
        found = syms.get(m.group(1), set())
        if len(found) != 1:
            print(f"{p.name}: {m.group(1)}: {sorted(found) or 'not declared'}", file=sys.stderr)
            bad += 1
            return m.group(0)
        return f'export_name = "{found.pop()}"'
    new = re.sub(r'export_name = "\?(\w+)"', fix, text)
    if new != text:
        p.write_text(new)
sys.exit(1 if bad else 0)
