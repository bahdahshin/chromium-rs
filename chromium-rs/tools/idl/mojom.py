#!/usr/bin/env python3
"""Generates crates/chromium-mojom from .mojom files.

Usage: mojom.py CHROMIUM_SRC CRATE_DIR LIST

LIST names one .mojom file per line. The files they import are added. Parses with
Chromium's own mojom library, which must be in CHROMIUM_SRC, and needs ply.
"""

import os
import re
import sys

from common import HEADER, camel, ident, module_path, snake, write_tree

# This script has the same name as the library.
sys.path = [p for p in sys.path if os.path.abspath(p) != os.path.dirname(os.path.abspath(__file__))]
sys.modules.pop("mojom", None)
sys.path.insert(0, os.path.join(sys.argv[1], "mojo/public/tools/mojom"))

import mojom.generate.module as m  # noqa: E402
from mojom.generate import translate  # noqa: E402
from mojom.parse import ast, conditional_features, parser  # noqa: E402

# Definitions for other systems are left out. The rest are all kept, for Linux
# and ChromeOS together, since the candidate files include both.
OTHER_SYSTEMS = {"is_win", "is_mac", "is_apple", "is_ios", "is_android", "is_fuchsia",
                 "is_ios_iphoneos", "is_ios_tvos", "is_cast_android"}
# Mojom types that have a better Rust type.
BASE = "mojo/public/mojom/base/"
MAPPED = {
    BASE + "time.mojom Time": "chromium_base::time::Time",
    BASE + "time.mojom TimeDelta": "chromium_base::time::TimeDelta",
    BASE + "time.mojom TimeTicks": "chromium_base::time::TimeTicks",
    BASE + "values.mojom Value": "chromium_base::value::Value",
    BASE + "values.mojom DictionaryValue": "chromium_base::value::Dict",
    BASE + "values.mojom ListValue": "chromium_base::value::List",
    BASE + "string16.mojom String16": "String",
    BASE + "string16.mojom BigString16": "String",
    BASE + "big_string.mojom BigString": "String",
    BASE + "big_buffer.mojom BigBuffer": "Vec<u8>",
    BASE + "byte_string.mojom ByteString": "Vec<u8>",
    BASE + "read_only_buffer.mojom ReadOnlyBuffer": "Vec<u8>",
    BASE + "ref_counted_memory.mojom RefCountedMemory": "Vec<u8>",
}
ONLY_EQ = {"Value", "Dict", "List"}  # These contain floats.
SCALARS = {"b": "bool", "i8": "i8", "i16": "i16", "i32": "i32", "i64": "i64", "u8": "u8",
           "u16": "u16", "u32": "u32", "u64": "u64", "f": "f32", "d": "f64", "s": "String",
           "h:d:c": "bindings::DataPipeConsumer", "h:d:p": "bindings::DataPipeProducer",
           "h": "bindings::Handle", "h:m": "bindings::Handle", "h:s": "bindings::Handle",
           "h:p": "bindings::Handle"}
ENDS = {m.PendingRemote: "PendingRemote", m.PendingReceiver: "PendingReceiver",
        m.PendingAssociatedRemote: "PendingRemote", m.PendingAssociatedReceiver: "PendingReceiver"}
ALL = frozenset(["Clone", "Default", "PartialEq", "Eq", "Ord"])


def features_used(node, found):
    """Collects the names in every EnableIf attribute."""
    if isinstance(node, ast.Attribute) and node.key.name.startswith("EnableIf"):
        items = node.value if isinstance(node.value, ast.NodeListBase) else [node.value]
        found.update(item.name for item in items)
    for value in list(vars(node).values()) if hasattr(node, "__dict__") else []:
        for item in value if isinstance(value, (list, tuple)) else [value]:
            if isinstance(item, ast.NodeBase):
                features_used(item, found)
    return found


def load(src, roots):
    """Parses the files and what they import. Returns {path: module}."""
    modules, active = {}, set()

    def visit(path):
        if path in modules:
            return
        if path in active:
            sys.exit(f"{path}: imports itself")
        active.add(path)
        tree = parser.Parse(open(os.path.join(src, path)).read(), path)
        enabled = features_used(tree, set()) - OTHER_SYSTEMS
        conditional_features.RemoveDisabledDefinitions(tree, enabled)
        imports = [item.import_filename for item in tree.import_list]
        for item in imports:
            visit(item)
        modules[path] = translate.OrderedModule(
            tree, path, {item: modules[item] for item in imports},
            translate.ExtensibleEnumMode.RELAXED_FOR_BACKWARDS_COMPAT_CHECK)

    for root in roots:
        try:
            visit(root)
        except Exception as error:  # A file for another system, mostly.
            print(f"skipped {root}: {error}", file=sys.stderr)
            active -= active - modules.keys()
    return modules


def key(kind):
    parent = getattr(kind, "parent_kind", None)
    return kind.module.path, (parent.mojom_name + "_" if parent else "") + kind.mojom_name


def fields_of(kind):
    return [field.kind for field in kind.fields]


class Types:
    """Works out what each struct and union can derive, and which need a Box."""

    def __init__(self, modules):
        self.kinds = {}
        for module in modules.values():
            for kind in [*module.structs, *module.unions]:
                # Fields that exist in one variant per system: keep the first.
                names = [field.mojom_name for field in kind.fields]
                kind.fields = [f for i, f in enumerate(kind.fields) if f.mojom_name not in names[:i]]
                self.kinds[key(kind)] = kind
        self.traits = {name: ALL for name in self.kinds}
        changed = True
        while changed:
            changed = False
            for name, kind in self.kinds.items():
                new = self.traits[name]
                for field in kind.fields:
                    new &= self.of(field.kind)
                if isinstance(kind, m.Union):
                    new -= {"Default"}
                if new != self.traits[name]:
                    self.traits[name], changed = new, True
        edges = {name: {key(k) for k in fields_of(kind) if key_or_none(k) in self.kinds}
                 for name, kind in self.kinds.items()}
        self.recursive = {name for name in edges if name in reach(edges, name)}
        self.edges = edges

    def of(self, kind):
        if m.IsNullableKind(kind):
            return self.of(kind.MakeUnnullableKind()) | {"Default"}
        if isinstance(kind, (m.Array,)):
            fixed = {"Default"} if kind.length and kind.length > 32 else set()
            return (self.of(kind.kind) | {"Default"}) - fixed if not kind.length else \
                self.of(kind.kind) - fixed
        if isinstance(kind, (m.Map, m.HashMap)):
            return (self.of(kind.key_kind) & self.of(kind.value_kind)) | {"Default"}
        if m.IsFloatKind(kind) or m.IsDoubleKind(kind):
            return ALL - {"Eq", "Ord"}
        if m.IsAnyInterfaceKind(kind):
            return frozenset()
        if m.IsAnyHandleKind(kind):
            return frozenset(["PartialEq", "Eq"]) if kind.spec not in ("h:d:c", "h:d:p") else frozenset()
        if isinstance(kind, (m.Struct, m.Union)):
            mapped = MAPPED.get(" ".join(key(kind)))
            if mapped:
                return ALL - {"Eq", "Ord"} if mapped.split("::")[-1] in ONLY_EQ else ALL
            return self.traits[key(kind)]
        return ALL


def key_or_none(kind):
    return key(kind) if isinstance(kind, (m.Struct, m.Union)) else None


def reach(edges, start):
    seen, todo = set(), list(edges[start])
    while todo:
        name = todo.pop()
        if name not in seen:
            seen.add(name)
            todo += edges[name]
    return seen


class File:
    """Generates the code of one .mojom file."""

    def __init__(self, module, modules, types):
        self.module, self.all, self.types = module, modules, types

    def name(self, kind):
        path, name = key(kind)
        prefix = "" if path == self.module.path else module_path(path, self.all) + "::"
        return prefix + ident(name)

    def rust(self, kind, owner=None):
        if m.IsNullableKind(kind):
            return f"Option<{self.rust(kind.MakeUnnullableKind(), owner)}>"
        if type(kind) in ENDS:
            return f"bindings::{ENDS[type(kind)]}<dyn {self.name(kind.kind)}>"
        if isinstance(kind, m.Array):
            item = self.rust(kind.kind)
            return f"[{item}; {kind.length}]" if kind.length else f"Vec<{item}>"
        if isinstance(kind, (m.Map, m.HashMap)):
            return f"BTreeMap<{self.rust(kind.key_kind)}, {self.rust(kind.value_kind)}>"
        if isinstance(kind, (m.Struct, m.Union)):
            mapped = MAPPED.get(" ".join(key(kind)))
            if mapped:
                return mapped
            name = self.name(kind)
            if owner and key(kind) in self.types.recursive and owner in reach(self.types.edges, key(kind)):
                return f"Box<{name}>"
            return name
        if isinstance(kind, (m.Enum, m.Interface)):
            return self.name(kind)
        if kind.spec in SCALARS:
            return SCALARS[kind.spec]
        # A feature, which only tells whether something is enabled.
        return "bool"

    def value(self, value, kind):
        """A constant or default as a Rust expression."""
        if m.IsNullableKind(kind):
            return f"Some({self.value(value, kind.MakeUnnullableKind())})"
        if isinstance(value, m.EnumValue):
            text = f"{self.name(value.enum)}::{ident(value.mojom_name)}"
            return text if isinstance(kind, m.Enum) else f"{text} as {self.rust(kind)}"
        if isinstance(value, m.ConstantValue):
            return self.value(value.constant.value, kind)
        rust = self.rust(kind)
        if isinstance(value, m.BuiltinValue):
            word = value.value.split(".")[-1]
            return f"{rust}::" + {"INFINITY": "INFINITY", "NEGATIVE_INFINITY": "NEG_INFINITY",
                                  "NAN": "NAN"}[word]
        text = str(value)
        if text.startswith('"'):
            return text
        if text in ("true", "false"):
            return text
        if rust in ("f32", "f64"):
            text = text.rstrip("f").lstrip("+")
            return text if re.search(r"[.eE]", text) else text + ".0"
        if text == "default":
            return "Default::default()"
        return text.lstrip("+").replace("0X", "0x")

    def const(self, const, prefix=""):
        rust = self.rust(const.kind)
        rust = "&str" if rust == "String" else rust
        return f"pub const {ident(prefix + const.mojom_name)}: {rust} = {self.value(const.value, const.kind)};\n"

    def enum(self, enum):
        name = ident(key(enum)[1])
        seen, first = {}, None
        for field in enum.fields:
            if field.numeric_value in seen:
                continue
            seen[field.numeric_value] = ident(field.mojom_name)
        if not seen:
            return f"/// An enum of C++, whose values are not in the mojom file. The number is the C++ value.\n#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]\npub struct {name}(pub i32);\n\n"
        first = seen.get(0, next(iter(seen.values())))
        fallback = enum.default_field and seen[enum.default_field.numeric_value]
        out = ["#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]\n"
               f"#[repr(i32)]\npub enum {name} {{\n"]
        for number, item in seen.items():
            out.append(("    #[default]\n" if item == first else "") + f"    {item} = {number},\n")
        out.append(f"}}\nimpl {name} {{\n")
        for field in enum.fields:
            if ident(field.mojom_name) != seen[field.numeric_value]:
                out.append(f"    pub const {ident(field.mojom_name)}: Self = Self::{seen[field.numeric_value]};\n")
        if "kMaxValue" not in {f.mojom_name for f in enum.fields}:
            out.append(f"    pub const kMaxValue: Self = Self::{seen[max(seen)]};\n")
        out.append("    pub const ALL: &[Self] = &[" + ", ".join(f"Self::{v}" for v in seen.values()) + "];\n")
        other = f"Some(Self::{fallback})" if enum.extensible and fallback else "None"
        note = "Unlisted numbers give the default." if fallback and enum.extensible else \
            "`None` if the number is not listed."
        out.append(f"    /// {note}\n    pub fn from_i32(number: i32) -> Option<Self> {{\n        match number {{\n")
        out += [f"            {number} => Some(Self::{item}),\n" for number, item in seen.items()]
        out.append(f"            _ => {other},\n        }}\n    }}\n}}\n\n")
        return "".join(out)

    def derives(self, name, defaults=False):
        traits = self.types.traits[name]
        found = [t for t in ("Clone", "Debug", "PartialEq", "Eq") if t in traits or t == "Debug"]
        if "Ord" in traits:
            found += ["PartialOrd", "Ord"]
        if defaults:
            found.append("Default")
        return f"#[derive({', '.join(found)})]\n"

    def struct(self, struct):
        name = key(struct)
        rust = ident(name[1])
        has_default = "Default" in self.types.traits[name]
        custom = any(field.default is not None for field in struct.fields)
        out = "".join(self.const(c, name[1] + "_") for c in struct.constants)
        out += "".join(self.enum(e) for e in struct.enums)
        if struct.native_only:
            out += "/// A native C++ type, whose contents are not in the mojom file. `native` holds the\n/// value that C++ gets from the type mapping.\n"
        out += self.derives(name, has_default and not custom) + f"pub struct {rust} {{\n"
        for field in struct.fields:
            out += f"    pub {ident(field.mojom_name)}: {self.rust(field.kind, name)},\n"
        if struct.native_only:
            out += "    pub native: bindings::NativeValue,\n"
        out += "}\n"
        if has_default and custom:
            out += f"impl Default for {rust} {{\n    fn default() -> Self {{\n        Self {{\n"
            for field in struct.fields:
                value = "Default::default()"
                if field.default is not None:
                    value = self.value(field.default, field.kind)
                    if value.endswith(('"', '")')) and '"' in value:
                        value = f"{value[5:-1]}.to_owned()" if value.startswith("Some(") else f"{value}.to_owned()"
                        if m.IsNullableKind(field.kind):
                            value = f"Some({value})"
                out += f"            {ident(field.mojom_name)}: {value},\n"
            out += "        }\n    }\n}\n"
        return out + "\n"

    def union(self, union):
        name = key(union)
        out = self.derives(name) + f"pub enum {ident(name[1])} {{\n"
        for field in union.fields:
            case = camel(field.mojom_name)
            out += f"    {'Self_' if case == 'Self' else case}({self.rust(field.kind, name)}),\n"
        return out + "}\n\n"

    def interface(self, interface):
        name = key(interface)[1]
        out = "".join(self.const(c, name + "_") for c in interface.constants)
        out += "".join(self.enum(e) for e in interface.enums)
        full = ".".join(filter(None, (self.module.mojom_namespace, interface.mojom_name)))
        out += f'/// `{name}::Name_`.\npub const {ident(name + "_NAME")}: &str = "{full}";\n'
        out += f"pub trait {ident(name)} {{\n"
        for method in interface.methods:
            params = ["&self"] + [f"{ident(p.mojom_name)}: {self.rust(p.kind)}" for p in method.parameters]
            reply = None
            if method.result_response:
                result = method.result_response
                reply = [("result", f"Result<{self.rust(result.success_kind)}, {self.rust(result.failure_kind)}>")]
            elif method.response_parameters is not None:
                reply = [(p.mojom_name, self.rust(p.kind)) for p in method.response_parameters]
            if reply is not None:
                if reply:
                    out += "    /// Replies with: " + ", ".join(f"`{n}`" for n, _ in reply) + ".\n"
                params.append(f"callback: Box<dyn FnOnce({', '.join(t for _, t in reply)})>")
            out += f"    fn {ident(snake(method.mojom_name))}({', '.join(params)});\n"
        return out + "}\n\n"

    def code(self):
        mod = self.module
        body = "".join(self.const(c) for c in mod.constants)
        body += "".join(self.enum(e) for e in mod.enums)
        body += "".join(self.struct(s) for s in mod.structs)
        body += "".join(self.union(u) for u in mod.unions)
        body += "".join(self.interface(i) for i in mod.interfaces)
        uses = "use std::collections::BTreeMap;\n\n" if "BTreeMap<" in body else ""
        uses += "use crate::bindings;\n\n" if "bindings::" in body else ""
        return uses + body


def main():
    src, crate, names = sys.argv[1:4]
    modules = load(src, open(names).read().split())
    types = Types(modules)
    code = {path: File(module, modules, types).code() for path, module in sorted(modules.items())}
    declared = write_tree(os.path.join(crate, "src"), code, code)
    with open(os.path.join(crate, "src", "lib.rs"), "w") as out:
        out.write(HEADER + """//! Rust types for Chromium's Mojo interfaces.
//!
//! Everything except [`bindings`] is generated by `tools/idl` from the pinned
//! commit, and does not count as ported. The module of a type is the path of its
//! `.mojom` file. Nested types and constants are named `Outer_Inner`.
//! `CookieManager_NAME` is the full name of an interface.
//!
//! - An interface is a trait. A method that replies takes a callback, as in C++.
//! - Nullable is `Option`, and a union is an enum.
//! - Times, values, strings and buffers of `mojo_base` are the types of
//!   `chromium_base` and `std`. Other types are as in the mojom file, without the
//!   C++ type mappings and their checks.
//! - Definitions for Windows, Apple systems, Android and Fuchsia are left out.
//!   Those for Linux and ChromeOS are both here.

pub mod bindings;

""" + declared)
    count = sum(len(x.structs) + len(x.unions) + len(x.enums) + len(x.interfaces) for x in modules.values())
    print(f"{len(code)} files, {count} types, {sum(t.count(chr(10)) for t in code.values())} lines")


if __name__ == "__main__":
    main()
