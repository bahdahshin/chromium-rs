#!/usr/bin/env python3
"""Generates crates/chromium-proto from .proto files.

Usage: proto.py CHROMIUM_SRC CRATE_DIR LIST

LIST names one .proto file per line. The files they import are added. Needs the
grpcio-tools package, which contains protoc.
"""

import collections
import os
import re
import subprocess
import sys
import tempfile

from google.protobuf import descriptor_pb2 as pb

from common import HEADER, camel, ident, module_path, write_tree

F = pb.FieldDescriptorProto
SCALARS = {
    F.TYPE_DOUBLE: ("Double", "f64"), F.TYPE_FLOAT: ("Float", "f32"),
    F.TYPE_INT64: ("Int64", "i64"), F.TYPE_UINT64: ("Uint64", "u64"),
    F.TYPE_INT32: ("Int32", "i32"), F.TYPE_FIXED64: ("Fixed64", "u64"),
    F.TYPE_FIXED32: ("Fixed32", "u32"), F.TYPE_BOOL: ("Bool", "bool"),
    F.TYPE_STRING: ("Str", "String"), F.TYPE_BYTES: ("Bytes", "Vec<u8>"),
    F.TYPE_UINT32: ("Uint32", "u32"), F.TYPE_SFIXED32: ("Sfixed32", "i32"),
    F.TYPE_SFIXED64: ("Sfixed64", "i64"), F.TYPE_SINT32: ("Sint32", "i32"),
    F.TYPE_SINT64: ("Sint64", "i64"),
}
IMPORT = re.compile(r'^(\s*import\s+(?:public\s+|weak\s+|option\s+)?")([^"]+)(")', re.M)


def load(src, roots):
    """Parses the files and what they import. Returns {path: descriptor}."""
    everything = [os.path.relpath(os.path.join(folder, name), src)
                  for folder, _, names in os.walk(src) for name in names if name.endswith(".proto")]
    by_name = collections.defaultdict(list)
    for path in everything:
        by_name[os.path.basename(path)].append(path)
    known = set(everything)

    def resolve(name, importer):
        if name.startswith("google/protobuf/"):
            return name
        folder = os.path.dirname(importer)
        for path in (name, os.path.join(folder, name)):
            if path in known:
                return path
        # Many targets set their own import folder: take the closest match.
        found = [p for p in by_name[os.path.basename(name)] if p.endswith("/" + name)]
        if not found:
            sys.exit(f"{importer}: cannot find {name}")
        return max(sorted(found), key=lambda p: len(os.path.commonprefix([p, importer])))

    descriptors = {}
    with tempfile.TemporaryDirectory() as work:
        todo, seen = list(roots), set()
        while todo:
            path = todo.pop()
            if path in seen or path.startswith("google/protobuf/"):
                continue
            seen.add(path)
            text = open(os.path.join(src, path)).read()
            imports = {name: resolve(name, path) for _, name, _ in IMPORT.findall(text)}
            todo += imports.values()
            target = os.path.join(work, path)
            os.makedirs(os.path.dirname(target), exist_ok=True)
            with open(target, "w") as out:
                text = IMPORT.sub(lambda m: m[1] + imports[m[2]] + m[3], text)
                # Edition 2026 only differs from 2024 in rules that protoc checks,
                # not in the messages. Older versions of protoc do not know it.
                out.write(re.sub(r'^edition = "2026"', 'edition = "2024"', text, flags=re.M))
        # One run per file, since unrelated files can define the same names.
        for root in roots:
            output = os.path.join(work, "out.bin")
            run = subprocess.run([sys.executable, "-m", "grpc_tools.protoc", f"-I{work}",
                                  "--include_imports", f"--descriptor_set_out={output}", root],
                                 stderr=subprocess.PIPE, text=True)
            if run.returncode:
                print(f"skipped {root}: {run.stderr.strip()}", file=sys.stderr)
                continue
            for file in pb.FileDescriptorSet.FromString(open(output, "rb").read()).file:
                descriptors[file.name] = file
    return descriptors


LEGACY = pb.FeatureSet(
    field_presence="EXPLICIT", enum_type="CLOSED", repeated_field_encoding="EXPANDED")
MODERN = pb.FeatureSet(field_presence="EXPLICIT", enum_type="OPEN", repeated_field_encoding="PACKED")


def features(file, *scopes):
    """The features that apply to the innermost of the nested scopes."""
    out = pb.FeatureSet()
    out.CopyFrom(MODERN if file.syntax in ("proto3", "editions") else LEGACY)
    if file.syntax == "proto3":
        out.field_presence = pb.FeatureSet.IMPLICIT
    for item in (file, *scopes):
        out.MergeFrom(item.options.features)
    return out


def is_group(field, resolved):
    return field.type == F.TYPE_GROUP or (
        field.type == F.TYPE_MESSAGE and resolved.message_encoding == pb.FeatureSet.DELIMITED)


class File:
    """Generates the code of one .proto file."""

    def __init__(self, descriptor, all_files):
        self.d, self.all = descriptor, all_files
        self.types = {}

    def visible(self):
        """Files whose types this one can name, through public imports too."""
        out, todo = [], [self.d.name]
        while todo:
            name = todo.pop()
            if name not in out:
                out.append(name)
                file = self.all[name]
                todo += file.dependency if name == self.d.name else [
                    file.dependency[i] for i in file.public_dependency]
        return out

    def link(self, local):
        """Maps full type names to (rust path, descriptor, file name)."""
        for name in self.visible():
            for full, (rust, item, _) in local[name].items():
                prefix = "" if name == self.d.name else module_path(name, self.all) + "::"
                self.types.setdefault(full, (prefix + rust, item, name))

    def kind(self, field, owner, group=False):
        """Returns (wire kind, Rust type) of one value of the field."""
        if field.type in SCALARS:
            kind, rust = SCALARS[field.type]
            return "wire::" + kind, rust
        rust, _, file = self.types[field.type_name]
        if field.type == F.TYPE_ENUM:
            return f"wire::Enum<{rust}>", rust
        kind = f"wire::{'Group' if group else 'Msg'}<{rust}>"
        if field.label != F.LABEL_REPEATED and (file, field.type_name) in RECURSIVE \
                and RECURSIVE[(file, field.type_name)] == RECURSIVE.get(owner):
            return f"wire::Boxed<{kind}>", f"Box<{rust}>"
        return kind, rust

    def default(self, field, rust):
        """The value a getter returns when the field is not set."""
        value = field.default_value if field.HasField("default_value") else None
        if field.type == F.TYPE_STRING:
            return quote(value or "")
        if field.type == F.TYPE_BYTES:
            return bytes_literal(value or "")
        if field.type == F.TYPE_ENUM:
            return f"{rust}::{ident(value)}" if value else f"{rust}::default()"
        if value is None:
            return {"f64": "0.0", "f32": "0.0", "bool": "false"}.get(rust, "0")
        if rust in ("f32", "f64"):
            special = {"inf": "INFINITY", "-inf": "NEG_INFINITY", "nan": "NAN"}
            return f"{rust}::{special[value]}" if value in special else \
                value if re.search(r"[.e]", value) else value + ".0"
        return value

    def getter(self, field, kind, rust, stored, present):
        """A C++-style getter. `stored` is an expression for Option<&T>."""
        name = ident(field.name)
        if field.type in (F.TYPE_MESSAGE, F.TYPE_GROUP):
            plain = self.types[field.type_name][0]
            deref = ".map(|v| &**v)" if kind.startswith("wire::Boxed") else ""
            get = f"pub fn {name}(&self) -> &{plain} {{ {stored}{deref}.unwrap_or_else(" \
                  f"|| <{plain} as Message>::default_instance()) }}"
        elif rust in ("String", "Vec<u8>"):
            out = "&str" if rust == "String" else "&[u8]"
            get = f"pub fn {name}(&self) -> {out} {{ {stored}.map_or({self.default(field, rust)}," \
                  f" |v| v) }}"
        else:
            get = f"pub fn {name}(&self) -> {rust} {{ {stored}.copied()" \
                  f".unwrap_or({self.default(field, rust)}) }}"
        return f"    {get}\n    pub fn has_{field.name}(&self) -> bool {{ {present} }}\n"

    def message(self, d, rust, full, outer):
        self.owner = (self.d.name, full)
        fields, encode, merge, getters, ready, oneofs = [], [], [], [], [], {}
        entries = {f"{full}.{n.name}": n for n in d.nested_type if n.options.map_entry}
        for field in sorted(d.field, key=lambda f: f.number):
            name, n = ident(field.name), field.number
            scopes = [*outer, d]
            if field.HasField("oneof_index"):
                scopes.append(d.oneof_decl[field.oneof_index])
            resolved = features(self.d, *scopes, field)
            is_map = field.type_name in entries
            is_message = field.type in (F.TYPE_MESSAGE, F.TYPE_GROUP)
            kind, item = (None, None) if is_map else \
                self.kind(field, self.owner, is_group(field, resolved))
            nested = is_message and not is_map and \
                (self.types[field.type_name][2], field.type_name) in REQUIRED
            get = lambda how, kinds: f"{n} => wire::{how}::<{kinds}>(&mut self.{name}, {n}, wire, r, &mut self.unknown_fields),"
            if is_map:
                (key, key_type), (value, value_type) = (
                    self.kind(f, None) for f in entries[field.type_name].field)
                fields.append(f"pub {name}: BTreeMap<{key_type}, {value_type}>,")
                encode.append((n, f"wire::put_map::<{key}, {value}>(w, {n}, &self.{name});"))
                merge.append(get("get_map", f"{key}, {value}"))
            elif field.label == F.LABEL_REPEATED:
                fields.append(f"pub {name}: Vec<{item}>,")
                scalar = not is_message and field.type not in (F.TYPE_STRING, F.TYPE_BYTES)
                packed = scalar and (
                    field.options.packed if field.options.HasField("packed")
                    else resolved.repeated_field_encoding == pb.FeatureSet.PACKED)
                encode.append((n, f"wire::put_{'packed' if packed else 'rep'}::<{kind}>(w, {n}, &self.{name});"))
                merge.append(get("get_rep", kind))
                if nested:
                    ready.append(f"self.{name}.iter().all(Message::is_initialized)")
            elif field.HasField("oneof_index") and not field.proto3_optional:
                oneof = d.oneof_decl[field.oneof_index].name
                holder, case = f"{rust}_{camel(oneof)}Oneof", camel(field.name)
                if case == "Self":
                    case = "Self_"
                if oneof not in oneofs:
                    oneofs[oneof] = (holder, [])
                    fields.append(f"pub {ident(oneof)}: Option<{holder}>,")
                oneofs[oneof][1].append(f"{case}({item}),")
                place = f"self.{ident(oneof)}"
                encode.append((n, f"if let Some({holder}::{case}(v)) = &{place} {{ wire::put_one::<{kind}>(w, {n}, v); }}"))
                old = f"match {place}.take() {{ Some({holder}::{case}(v)) => Some(v), _ => None }}" \
                    if is_message else "None"
                merge.append(f"{n} if wire == <{kind} as Kind>::WIRE => {{ if let Some(v) = wire::get_one::<{kind}>({old}, {n}, r, &mut self.unknown_fields)? {{ {place} = Some({holder}::{case}(v)); }} Ok(true) }}")
                getters.append(self.getter(
                    field, kind, item, f"(match &{place} {{ Some({holder}::{case}(v)) => Some(v), _ => None }})",
                    f"matches!({place}, Some({holder}::{case}(_)))"))
                if nested:
                    ready.append(f"!matches!(&{place}, Some({holder}::{case}(v)) if !Message::is_initialized(v))")
            elif resolved.field_presence == pb.FeatureSet.IMPLICIT \
                    and not field.proto3_optional and not is_message:
                fields.append(f"pub {name}: {item},")
                encode.append((n, f"wire::put_plain::<{kind}>(w, {n}, &self.{name});"))
                merge.append(get("get_plain", kind))
            else:
                fields.append(f"pub {name}: Option<{item}>,")
                encode.append((n, f"wire::put_opt::<{kind}>(w, {n}, &self.{name});"))
                merge.append(get("get_opt", kind))
                getters.append(self.getter(field, kind, item, f"self.{name}.as_ref()", f"self.{name}.is_some()"))
                if is_required(field, resolved):
                    ready.append(f"self.{name}.is_some()")
                if nested:
                    ready.append(f"self.{name}.as_ref().is_none_or(Message::is_initialized)")
        out = [f"#[derive(Clone, Debug, Default, PartialEq)]\npub struct {rust} {{\n"]
        out += [f"    {line}\n" for line in fields]
        out.append("    /// Fields that this version does not know, as they were read.\n"
                   "    pub unknown_fields: Vec<u8>,\n}\n")
        for holder, cases in oneofs.values():
            out.append(f"#[derive(Clone, Debug, PartialEq)]\npub enum {holder} {{\n")
            out += [f"    {case}\n" for case in cases] + ["}\n"]
        if getters:
            out += [f"impl {rust} {{\n"] + getters + ["}\n"]
        out.append(f"impl Message for {rust} {{\n    fn merge_field(&mut self, number: u32, wire: u8,"
                   " r: &mut wire::Reader<'_>) -> Result<bool, wire::Error> {\n        match number {\n")
        out += [f"            {line}\n" for line in merge]
        out.append("            _ => Ok(false),\n        }\n    }\n"
                   "    fn unknown_mut(&mut self) -> &mut Vec<u8> { &mut self.unknown_fields }\n"
                   "    fn encode_to(&self, w: &mut Vec<u8>) {\n")
        out += [f"        {line}\n" for _, line in encode]
        out.append("        w.extend_from_slice(&self.unknown_fields);\n    }\n")
        if ready:
            out.append(f"    fn is_initialized(&self) -> bool {{\n        {' && '.join(ready)}\n    }}\n")
        out.append("    fn default_instance() -> &'static Self {\n"
                   f"        static DEFAULT: LazyLock<{rust}> = LazyLock::new(<{rust} as Default>::default);\n"
                   "        &DEFAULT\n    }\n}\n\n")
        return "".join(out)

    def enum(self, d, rust, outer):
        closed = features(self.d, *outer, d).enum_type == pb.FeatureSet.CLOSED
        values = {}
        out = [f"#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]\n"
               f"pub struct {rust}(pub i32);\nimpl {rust} {{\n"]
        for value in d.value:
            out.append(f"    pub const {ident(value.name)}: Self = Self({value.number});\n")
            values.setdefault(value.number, value.name)
        cases = "".join(f'            {n} => "{name}",\n' for n, name in values.items())
        out.append(f"    /// The name of the value, or an empty string.\n"
                   f"    pub fn name(self) -> &'static str {{\n        match self.0 {{\n{cases}"
                   f'            _ => "",\n        }}\n    }}\n}}\n')
        out.append(f"impl Default for {rust} {{\n    fn default() -> Self {{ Self({d.value[0].number}) }}\n}}\n")
        out.append(f"impl EnumType for {rust} {{\n    const CLOSED: bool = {str(closed).lower()};\n"
                   "    fn number(self) -> i32 { self.0 }\n"
                   "    fn from_number(number: i32) -> Self { Self(number) }\n"
                   f"    fn is_valid(self) -> bool {{ matches!(self.0, {' | '.join(map(str, values))}) }}\n}}\n\n")
        return "".join(out)

    def code(self, local):
        self.link(local)
        body = []
        for full, (rust, item, outer) in local[self.d.name].items():
            if isinstance(item, pb.EnumDescriptorProto):
                body.append(self.enum(item, rust, outer))
            else:
                body.append(self.message(item, rust, full, outer))
        text = "".join(body)
        uses = []
        if "BTreeMap<" in text:
            uses.append("use std::collections::BTreeMap;\n")
        if "LazyLock<" in text:
            uses.append("use std::sync::LazyLock;\n")
        names = [name for name, mark in (("self", "wire::"), ("EnumType", "impl EnumType"),
                                         ("Kind", " as Kind>"), ("Message", "impl Message")) if mark in text]
        if names:
            uses.append(f"\nuse crate::wire::{{{', '.join(names)}}};\n")
        return "".join(uses) + "\n" + text


def is_required(field, resolved):
    return field.label == F.LABEL_REQUIRED or (
        field.label == F.LABEL_OPTIONAL and not field.HasField("oneof_index")
        and resolved.field_presence == pb.FeatureSet.LEGACY_REQUIRED)


def quote(text):
    return '"' + text.replace("\\", "\\\\").replace('"', '\\"').replace("\n", "\\n") + '"'


def bytes_literal(value):
    data = value.encode().decode("unicode_escape").encode("latin-1")
    return 'b"' + "".join(chr(b) if 32 <= b < 127 and b not in (34, 92) else f"\\x{b:02x}"
                          for b in data) + '"'


def declare(file):
    """Names every type of a file, nested ones as Outer_Inner, like C++.

    Returns {full name: (Rust name, descriptor, enclosing messages)}.
    """
    out = {}

    def walk(items, enums, prefix, scope, outer):
        for item in enums:
            out[f"{scope}.{item.name}"] = (ident(prefix + item.name), item, outer)
        for item in items:
            if not item.options.map_entry:
                out[f"{scope}.{item.name}"] = (ident(prefix + item.name), item, outer)
                walk(item.nested_type, item.enum_type, f"{prefix}{item.name}_",
                     f"{scope}.{item.name}", [*outer, item])

    walk(file.message_type, file.enum_type, "", "." + file.package if file.package else "", [])
    return out


RECURSIVE = {}  # (file, type) -> number of its cycle
REQUIRED = set()  # (file, type) with required fields, directly or nested


def analyse(files, local):
    """Fills RECURSIVE and REQUIRED."""
    edges = {}
    for name, file in files.items():
        view = File(file, files)
        view.link(local)
        for full, (_, item, outer) in local[name].items():
            if isinstance(item, pb.DescriptorProto):
                if any(is_required(f, features(file, *outer, item, f)) for f in item.field):
                    REQUIRED.add((name, full))
                edges[(name, full)] = [(view.types[f.type_name][2], f.type_name) for f in item.field
                                       if f.type_name in view.types and f.type != F.TYPE_ENUM]
    changed = True
    while changed:
        more = {node for node, to in edges.items() if node not in REQUIRED and REQUIRED & set(to)}
        REQUIRED.update(more)
        changed = bool(more)

    def reach(node):
        seen, todo = set(), list(edges[node])
        while todo:
            nxt = todo.pop()
            if nxt not in seen:
                seen.add(nxt)
                todo += edges[nxt]
        return seen

    reached = {node: reach(node) for node in edges}
    for node in edges:
        if node in reached[node]:
            RECURSIVE[node] = min(n for n in reached[node] if node in reached[n])


def main():
    src, crate, names = sys.argv[1:4]
    files = load(src, open(names).read().split())
    local = {name: declare(file) for name, file in files.items()}
    analyse(files, local)
    code = {name: File(file, files).code(local) for name, file in sorted(files.items())}
    modules = write_tree(os.path.join(crate, "src"), code, code)
    with open(os.path.join(crate, "src", "lib.rs"), "w") as out:
        out.write(HEADER + """//! Rust types for Chromium's protocol buffers.
//!
//! Everything except [`wire`] is generated by `tools/idl` from the pinned
//! commit, and does not count as ported. The module of a message is the path of
//! its `.proto` file. Nested types are named `Outer_Inner`, as in C++.
//!
//! - A field with presence is an `Option`. The getter of the same name returns
//!   the default if it is not set, like in C++.
//! - An enum is a number with named constants, so that unlisted values are kept.
//! - Unknown fields and extensions are kept in `unknown_fields`.
//!
//! Difference from the C++: a proto2 string that is not UTF-8 is an error here,
//! while C++ accepts it.

pub mod wire;

""" + modules)
    print(f"{len(code)} files, {sum(len(v) for v in local.values())} types, "
          f"{sum(text.count(chr(10)) for text in code.values())} lines")


if __name__ == "__main__":
    main()
