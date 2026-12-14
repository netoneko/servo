#!/usr/bin/env python3
# STAGE(akuma): writes src/stubs_{jsapi,glue}.rs, one Rust definition per C++
# function or static that the bindgen output declares, exported under the
# declared symbol so the bindings link. A stub aborts naming the function;
# symbols defined by hand under src/ (an `export_name`/`no_mangle` item) are
# skipped, so rerun this after implementing one. Names in inert.txt get a
# stub that does nothing instead.
# AI-generated with Claude Opus 5.5 (Anthropic). MPL-2.0.
import pathlib
import re

HERE = pathlib.Path(__file__).resolve().parent
SRC = HERE / "src"
GENERATED = HERE.parent / "mozjs_sys_boa" / "src" / "generated"


def implemented():
    names, where = set(), {}
    for p in SRC.rglob("*.rs"):
        if p.name.startswith("stubs_"):
            continue
        text = p.read_text()
        for sym in re.findall(r'export_name\s*=\s*"([^"]+)"', text):
            # Two definitions of one symbol pass `cargo check` and fail only at link time.
            if sym in where:
                raise SystemExit(f"gen_stubs: {sym} is exported by both {where[sym]} and {p.name}")
            where[sym] = p.name
            names.add(sym)
        for m in re.finditer(r"#\[(?:unsafe\()?no_mangle\)?\]\s*pub\s+(?:unsafe\s+)?extern\s+\"C\"\s+fn\s+(\w+)", text):
            names.add(m.group(1))
    return names


def extern_items(text):
    """(symbol, rust name, kind, declaration) for every item of every extern block."""
    for m in re.finditer(r'extern "C" \{', text):
        i, depth = m.end(), 1
        while depth:
            c = text[i]
            depth += c == "{"
            depth -= c == "}"
            i += 1
        body = text[m.end() : i - 1]
        link = None
        j = 0
        while j < len(body):
            lm = re.match(r'\s*#\[link_name = "\\u\{1\}([^"]+)"\]', body[j:])
            if lm:
                link = lm.group(1)
                j += lm.end()
                continue
            am = re.match(r'\s*#\[(?:"(?:[^"\\]|\\.)*"|[^\]"])*\]', body[j:])
            if am:
                j += am.end()
                continue
            im = re.match(r"\s*pub (fn|static mut|static) (\w+)", body[j:])
            if not im:
                break
            # The declaration runs to the `;` at bracket depth 0.
            k, d = j + im.end(), 0
            while body[k] != ";" or d:
                d += body[k] in "(<["
                d -= body[k] in ")>]"
                if body[k] == "-" and body[k + 1] == ">":
                    d += 1  # `->` is not a closing bracket
                k += 1
            decl = body[j + im.start(1) - 4 : k].strip()
            kind, name = im.group(1), im.group(2)
            yield (link or name), name, kind, decl
            link = None
            j = k + 1


def inert():
    out = {}
    for line in (HERE / "inert.txt").read_text().splitlines():
        line = line.split("#", 1)[0].split()
        if line:
            out[line[0]] = line[1:] == ["true"]
    return out


INERT = inert()


def stub(n, sym, name, kind, decl):
    if kind == "fn":
        m = re.match(r"pub fn \w+\s*\((.*)\)\s*(->\s*.*)?$", decl, re.S)
        args, ret = m.group(1), (m.group(2) or "").strip()
        params = []
        depth, cur = 0, ""
        for c in args:
            if c == "," and depth == 0:
                params.append(cur)
                cur = ""
                continue
            depth += c in "(<["
            depth -= c in ")>]"
            cur += c
        params.append(cur)
        types = []
        for p in params:
            p = p.strip()
            if not p or p == "...":
                continue
            types.append(p.split(":", 1)[1].strip())
        sig = ", ".join(f"_: {t}" for t in types)
        if name in INERT and ret != "-> !":
            body = "true" if INERT[name] else ("unsafe { ::core::mem::zeroed() }" if ret else "")
        else:
            body = f'crate::missing("{name}")'
        return (
            f'#[unsafe(export_name = "{sym}")]\n'
            f"pub unsafe extern \"C\" fn s{n}({sig}) {ret} {{\n"
            f"    {body}\n}}\n"
        )
    ty = decl.split(":", 1)[1].strip()
    return (
        f'#[unsafe(export_name = "{sym}")]\n'
        f"pub static mut S{n}: {ty} = unsafe {{ ::core::mem::MaybeUninit::zeroed().assume_init() }};\n"
    )


def jsapi_names():
    text = (GENERATED / "jsapi.rs").read_text()
    return set(re.findall(r"\bpub (?:struct|type|enum|union|mod|fn|static mut|static|const) (\w+)", text))


def glue_paths(text, names):
    """`root::a::B` -> the public path: jsapi when jsapi.rs defines `B`, else the glue."""

    def fix(m):
        path = m.group(1)
        last = path.split("::")[-1]
        crate = "mozjs_sys::jsapi" if last in names else "mozjs_sys::glue"
        return f"{crate}::{path}"

    return re.sub(r"\broot::((?:\w+::)*\w+)", fix, text)


def write(src, out, root):
    done = implemented()
    names = jsapi_names()
    seen = set()
    parts = [
        "// Generated by gen_stubs.py: do not edit. STAGE(akuma)\n"
        "#![allow(non_upper_case_globals, unused_imports, improper_ctypes_definitions, clippy::all)]\n"
        f"use {root};\n\n"
    ]
    count = 0
    for sym, name, kind, decl in extern_items((GENERATED / src).read_text()):
        if sym in done or sym in seen:
            continue
        # A plain-named static in the C++ headers is a class member bindgen
        # could not name (`index`, `Scalar`): exporting it would shadow libc.
        if kind != "fn" and not sym.startswith("_Z") and sym != "gWantToMeasure":
            continue
        seen.add(sym)
        item = stub(count, sym, name, kind, decl)
        if src == "gluebindings.rs":
            item = glue_paths(item, names)
        parts.append(item)
        count += 1
    (SRC / out).write_text("".join(parts))
    print(f"{out}: {count} stubs")


if __name__ == "__main__":
    write("jsapi.rs", "stubs_jsapi.rs", "mozjs_sys::jsapi as root")
    write("gluebindings.rs", "stubs_glue.rs", "mozjs_sys::jsapi as root")
