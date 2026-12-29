#!/usr/bin/env python3
"""Checks, function by function, what a ported crate covers.

Usage:
  functions.py list CHROMIUM_SRC MANIFEST CRATE_DIR FILE...   writes CRATE_DIR/PORTED.tsv
  functions.py check CRATE_DIR...   checks it and counts the lines that are ported
  functions.py index CRATE_DIR...   lists the crate of each C++ file

MANIFEST comes from tools/line-count.

PORTED.tsv has one row per C++ function: file, function, what it became. `list`
leaves the last column empty and keeps rows that are already filled in. The
porter then writes one of these:

  name or Type::name   the Rust function, method, macro or trait method
  field name           a getter or setter that is now a public field
  builtin what         a constructor, destructor, operator or similar that Rust
                       has by itself (Drop, Default, derives, From, Debug)
  test only            a function only for tests, with ForTest in its name
  other-system name    only compiled for Windows, Apple, Android or Fuchsia, and
                       not ported
  missing why          not ported

A file counts as ported when every row is filled in and no function is missing or
other-system. `check` also
says how many lines would count without the other-system rows. Its first row, with the
function `(file)`, says what became of code outside functions, such as constants
and types. `list` needs the tree-sitter and tree-sitter-cpp packages.
"""

import collections
import os
import re
import sys

HEADER = "# C++ file\tlines\tfunction\tin Rust\n"
SPECIAL = re.compile(r"(^|::)(~|operator)|^(swap|PrintTo|AbslHashValue|hash_value|begin|end|cbegin|cend)$"
                     r"|::(swap|begin|end|cbegin|cend|rbegin|rend|Clone|AbslHashValue)$")


def functions(text):
    """Returns the qualified name of each C++ function."""
    import tree_sitter_cpp
    from tree_sitter import Language, Parser
    # Macros that confuse the parser.
    text = re.sub(rb"\b(COMPONENT_EXPORT|TRIVIAL_ABI|[A-Z][A-Z0-9_]*_EXPORT(_PRIVATE|_TEMPLATE_\w+)?)\b"
                  rb"(\(\w+\))?", b"", text)
    text = re.sub(rb"\b(ABSL_\w+BOUND|GSL_POINTER|GSL_OWNER|STACK_ALLOCATED\(\);?|LIFETIME_BOUND|LOGICALLY_CONST|NOINLINE"
                  rb"|ALWAYS_INLINE|DISABLE_CFI_\w+|NO_SANITIZE\([^)]*\))", b"", text)
    # A friend of another namespace or class is a function of another file.
    text = re.sub(rb"\bfriend\s[^;{}()]*::\w+\([^;{}]*\);", b"", text)
    # Annotations for the checks of locks and sequences.
    text = re.sub(rb"\b(LOCKS_EXCLUDED|(EXCLUSIVE|SHARED)_LOCKS_REQUIRED|(EXCLUSIVE|SHARED)_LOCK_FUNCTION|UNLOCK_FUNCTION"
                  rb"|LOCK_RETURNED|(PT_)?GUARDED_BY(_CONTEXT)?|VALID_CONTEXT_REQUIRED|ACQUIRED_(BEFORE|AFTER))\([^()]*(\([^()]*\))?[^()]*\)"
                  rb"|\bNO_THREAD_SAFETY_ANALYSIS\b", b"", text)
    text = re.sub(rb"\b(class|struct)((?:\s+[A-Z][A-Z0-9_]+(?:\(\w+\))?)+)(\s+(?!final\b)\w+)", rb"\1\3", text)
    parser = Parser(Language(tree_sitter_cpp.language()))

    def name_of(node):
        while node is not None and node.type != "function_declarator":
            node = node.child_by_field_name("declarator") or next(
                (c for c in node.children if c.type.endswith("_declarator")), None)
        inner = node and node.child_by_field_name("declarator")
        if inner is None:
            return None
        name = re.sub(r"\s+", " ", inner.text.decode(errors="replace"))
        return re.sub(r"<[^<>]*>(?=::)", "", name)

    def walk(node, scope):
        for child in node.children:
            inner = scope
            if child.type in ("class_specifier", "struct_specifier", "union_specifier"):
                name = child.child_by_field_name("name")
                if name is not None:
                    inner = scope + [re.sub(r"\s+", " ", name.text.decode(errors="replace"))]
            elif child.type == "function_definition":
                name = name_of(child)
                text = child.text.decode(errors="replace")
                if name and not re.search(r"=\s*(delete|default)\s*;$", text):
                    yield "::".join(scope + [name])
                continue
            elif child.type == "field_declaration" and re.search(
                    rb"=\s*0\s*;$", child.text):
                name = name_of(child)
                if name:
                    yield "::".join(scope + [name])
                continue
            yield from walk(child, inner)

    # A condition in the middle of a statement breaks the parser. So does removing
    # the condition around two versions of a line. Keep what finds more.
    without = re.sub(rb"^[ \t]*#[ \t]*(if|ifdef|ifndef|else|elif|endif)\b.*$", b"", text, flags=re.M)
    return max((list(walk(parser.parse(t).root_node, [])) for t in (text, without)), key=len)


def read(crate):
    path = os.path.join(crate, "PORTED.tsv")
    if not os.path.exists(path):
        return []
    return [line.rstrip("\n").split("\t") for line in open(path) if not line.startswith("#")]


def write_list(src, crate, paths, lines):
    old = collections.defaultdict(list)
    for file, _, name, became in read(crate):
        old[(file, name)].append(became)
    with open(os.path.join(crate, "PORTED.tsv"), "w") as out:
        out.write(HEADER)
        for path in paths:
            names = ["(file)", *functions(open(os.path.join(src, path), "rb").read())]
            for name in names:
                kept = old[(path, name)]
                out.write(f"{path}\t{lines[path]}\t{name}\t{kept.pop(0) if kept else ''}\n")


def check(crate):
    """Prints problems, and returns (files with lines, ported files, ported lines,
    lines of files that only lack other systems, problems)."""
    code = ""
    for folder, _, names in os.walk(os.path.join(crate, "src")):
        for name in names:
            if name.endswith(".rs"):
                code += open(os.path.join(folder, name)).read()
    defined = set(re.findall(r"\b(?:fn|macro_rules!|struct|enum|static|type|trait)\s+(?:r#)?(\w+)", code))
    defined |= set(re.findall(r"\bconst\s+(\w+)\s*:", code))
    fields = set(re.findall(r"^\s*(?:pub(?:\([\w ]+\))?\s+)?(?:r#)?(\w+)\s*:", code, re.M))
    problems, size, missing, other = [], {}, collections.Counter(), collections.Counter()
    root = open(os.path.join(crate, "src", "lib.rs")).read()
    if len(os.listdir(os.path.join(crate, "src"))) > 1 and not re.search(r"^\s*(?:pub(?:\([\w ]+\))?\s+)?mod\s", root, re.M):
        problems.append("lib.rs declares no modules, so the other files are not compiled")
    for row in read(crate):
        if len(row) != 4:
            problems.append(f"bad row: {row}")
            continue
        file, lines, name, became = row
        size[file] = int(lines)
        words = became.split()
        where = f"{file}: {name}"
        if not words:
            problems.append(f"{where}: not filled in")
            missing[file] += 1
        elif words[0] == "missing":
            missing[file] += 1
            if len(words) < 2:
                problems.append(f"{where}: say why it is missing")
        elif words[0] == "other-system":
            other[file] += 1
            if len(words) < 2 or words[1] not in ("Windows", "Apple", "Android", "Fuchsia"):
                problems.append(f"{where}: name the system: Windows, Apple, Android or Fuchsia")
        elif name == "(file)":
            pass
        elif words[0] == "field":
            if len(words) != 2 or words[1] not in fields:
                problems.append(f"{where}: no such field: {became}")
        elif words[0] == "builtin":
            last = name.split("::")
            constructor = len(last) > 1 and last[-1] == last[-2]
            if not constructor and not SPECIAL.search(name):
                problems.append(f"{where}: only constructors, destructors and operators can be builtin")
        elif words[0] == "test":
            if not re.search(r"ForTest|ForUnit|Testing", name):
                problems.append(f"{where}: this function is not only for tests")
        elif words[0].split("::")[-1].removeprefix("r#").rstrip("!") not in defined:
            problems.append(f"{where}: no such Rust item: {became}")
    if not size:
        problems.append("PORTED.tsv is empty or not there")
    ported = [file for file in size if not missing[file] and not other[file]]
    only_other = sum(size[file] for file in size if other[file] and not missing[file])
    return size, ported, sum(size[file] for file in ported), only_other, problems


def main():
    command, rest = sys.argv[1], sys.argv[2:]
    if command == "list":
        src, manifest, crate, *paths = rest
        lines = dict(line.rstrip("\n").split("\t")[:2] for line in open(manifest)
                     if not line.startswith("#"))
        write_list(src, crate, paths, lines)
        return
    failed = False
    for crate in rest:
        size, ported, lines, only_other, problems = check(crate)
        name = os.path.basename(os.path.normpath(crate))
        if command == "index":
            for file in size:
                print(file, name, "ported" if file in ported else "partly", sep="\t")
            continue
        for problem in problems[:40]:
            print("FAILED:", problem)
        if len(problems) > 40:
            print(f"and {len(problems) - 40} more")
        total = sum(size.values())
        print(f"{name}: {len(ported)} of {len(size)} files and {lines} of {total} lines "
              f"fully ported ({100 * lines // max(total, 1)}%)"
              + (f"; {only_other} more lines only lack code for other systems" if only_other else ""))
        failed |= bool(problems)
    sys.exit(failed)


if __name__ == "__main__":
    main()
