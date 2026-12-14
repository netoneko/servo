#!/usr/bin/env python3
# STAGE(akuma): prints `#[export_name] pub unsafe extern "C" fn` templates for
# the named bindgen declarations (all overloads), to start an implementation.
# AI-generated with Claude Opus 5.5 (Anthropic). MPL-2.0.
import re, sys, pathlib
sys.path.insert(0, str(pathlib.Path(__file__).parent))
from gen_stubs import extern_items, GENERATED
for f in ("jsapi.rs", "gluebindings.rs"):
    for sym, name, kind, decl in extern_items((GENERATED / f).read_text()):
        if name in sys.argv[1:] and kind == "fn":
            d = re.sub(r"\s+", " ", decl).replace("pub fn ", 'pub unsafe extern "C" fn ', 1)
            d = re.sub(r", \.\.\.\)", ")", d)
            print(f'#[export_name = "{sym}"]\n{d} {{\n}}')
