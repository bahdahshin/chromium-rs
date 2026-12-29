// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `remoting/host/linux/gvariant_ref.h` and `gvariant_ref.cc`.
//!
//! `GVariantRef` is an immutable, reference-counted GVariant. The C++ class
//! takes its type as a template argument and checks it at compile time. Rust
//! has no such type-level strings, so the type is kept at run time and every
//! conversion checks it there. The conversions themselves (`ToGVariant`,
//! `FromGVariant`, `Destinations`) are the C++ `Mapping<T>` specializations.
//!
//! The values are held in Rust. They are not GLib objects: no `GVariant*` is
//! exposed, and nothing is serialized. See the crate documentation.

use std::cmp::Ordering;
use std::collections::{BTreeMap, BTreeSet};
use std::marker::PhantomData;
use std::ops::{Add, AddAssign, Sub, SubAssign};
use std::sync::Arc;

use remoting_base_s1::loggable::{Location, Loggable};
use remoting_host_s3::linux::gvariant_type::Type;

/// Returns a `Loggable` for the current line, as `FROM_HERE` does in C++.
fn error(message: impl Into<String>) -> Loggable {
    Loggable::new(Location::new(file!(), line!()), message.into())
}

/// The location of the current line, for `unexpected_with_context()`.
fn here() -> Location {
    Location::new(file!(), line!())
}

/// The value of a GVariant. Each variant is a container, a boxed value or a
/// basic value. The type string is kept next to it, as GLib keeps it.
#[derive(Debug, PartialEq)]
enum Value {
    Bool(bool),
    Byte(u8),
    Int16(i16),
    Uint16(u16),
    Int32(i32),
    Uint32(u32),
    Int64(i64),
    Uint64(u64),
    Double(f64),
    /// A string (`s`), object path (`o`) or type signature (`g`).
    Text(String),
    /// A maybe value. `None` is the empty maybe.
    Maybe(Option<GVariantRef>),
    /// An array. Its element type is in the type string.
    Array(Vec<GVariantRef>),
    /// A tuple. Its element types are in the type string.
    Tuple(Vec<GVariantRef>),
    /// A dictionary entry, `{kv}`.
    DictEntry(GVariantRef, GVariantRef),
    /// A value boxed in a variant, type `v`.
    Boxed(GVariantRef),
}

#[derive(Debug, PartialEq)]
struct Node {
    ty: Type,
    value: Value,
}

/// A reference to an immutable GVariant, `GVariantRef` in C++.
///
/// Copies are cheap: they share the value. The type of the value is known
/// at run time; `get_type()` returns it.
#[derive(Clone, Debug, PartialEq)]
pub struct GVariantRef {
    node: Arc<Node>,
}

impl GVariantRef {
    fn with_type(ty: Type, value: Value) -> Self {
        Self {
            node: Arc::new(Node { ty, value }),
        }
    }

    fn leaf(ty: &str, value: Value) -> Self {
        Self::with_type(Type::new(ty), value)
    }

    /// Creates an array of `element_type`. Every child must have that type,
    /// or a subtype of it. The element type must be definite.
    ///
    /// Returns an error if the element type is indefinite or a child does not
    /// match it. GLib asserts both.
    pub fn new_array(element_type: &Type, children: Vec<GVariantRef>) -> Result<Self, Loggable> {
        if !element_type.is_definite() {
            return Err(error(format!(
                "Array element type is not definite: {}",
                element_type.as_str()
            )));
        }
        if children
            .iter()
            .any(|child| !child.get_type().is_subtype_of(element_type))
        {
            return Err(error("Array child is not of the element type"));
        }
        let ty = Type::concat(&["a", element_type.as_str()]);
        Ok(Self::with_type(ty, Value::Array(children)))
    }

    /// Creates a tuple. Its type is made of the types of the children.
    pub fn new_tuple(children: Vec<GVariantRef>) -> Self {
        let mut ty = String::from("(");
        for child in &children {
            ty.push_str(child.get_type().as_str());
        }
        ty.push(')');
        Self::with_type(Type::from_string(ty), Value::Tuple(children))
    }

    /// Creates a dictionary entry. The key must be a basic type.
    pub fn new_dict_entry(key: GVariantRef, value: GVariantRef) -> Result<Self, Loggable> {
        if !key.get_type().is_basic() {
            return Err(error(format!(
                "Dictionary key is not a basic type: {}",
                key.get_type().as_str()
            )));
        }
        let ty = Type::concat(&["{", key.get_type().as_str(), value.get_type().as_str(), "}"]);
        Ok(Self::with_type(ty, Value::DictEntry(key, value)))
    }

    /// Creates a maybe value that holds `child`. Its type is `m` followed by
    /// the type of `child`.
    pub fn new_maybe(child: GVariantRef) -> Self {
        let ty = Type::concat(&["m", child.get_type().as_str()]);
        Self::with_type(ty, Value::Maybe(Some(child)))
    }

    /// Creates an empty maybe value of `element_type`. The type must be
    /// definite, since there is no child to take the type from.
    pub fn new_maybe_empty(element_type: &Type) -> Result<Self, Loggable> {
        if !element_type.is_definite() {
            return Err(error("Can't convert indefinite optional with no value."));
        }
        let ty = Type::concat(&["m", element_type.as_str()]);
        Ok(Self::with_type(ty, Value::Maybe(None)))
    }

    /// Creates a value boxed in a variant, of type `v`.
    pub fn new_variant(child: GVariantRef) -> Self {
        Self::with_type(Type::new("v"), Value::Boxed(child))
    }

    /// The type of the value. Always definite. `GetType()` in C++.
    pub fn get_type(&self) -> Type {
        self.node.ty.clone()
    }

    /// Whether the value is a container: a boxed value, an array, a maybe
    /// value, a tuple or a dictionary entry.
    pub fn is_container(&self) -> bool {
        self.node.ty.is_container()
    }

    /// The number of children of a container. Zero for a basic value and an
    /// empty maybe value. `size()` in C++ and `g_variant_n_children()`.
    pub fn size(&self) -> usize {
        match &self.node.value {
            Value::Maybe(Some(_)) | Value::Boxed(_) => 1,
            Value::Array(children) | Value::Tuple(children) => children.len(),
            Value::DictEntry(_, _) => 2,
            _ => 0,
        }
    }

    /// The child at `index`, or `None` if there is none. `get<I>()` and
    /// `g_variant_get_child_value()` in C++.
    pub fn get(&self, index: usize) -> Option<GVariantRef> {
        match &self.node.value {
            Value::Maybe(Some(child)) | Value::Boxed(child) if index == 0 => Some(child.clone()),
            Value::Array(children) | Value::Tuple(children) => children.get(index).cloned(),
            Value::DictEntry(key, value) => match index {
                0 => Some(key.clone()),
                1 => Some(value.clone()),
                _ => None,
            },
            _ => None,
        }
    }

    /// All the children of a container, in order.
    pub fn children(&self) -> Vec<GVariantRef> {
        (0..self.size())
            .filter_map(|index| self.get(index))
            .collect()
    }

    /// The value of a maybe value, or `None` if it is empty. Also `None` for
    /// a value that is not a maybe value. `g_variant_get_maybe()` in C++.
    pub fn get_maybe(&self) -> Option<GVariantRef> {
        match &self.node.value {
            Value::Maybe(child) => child.clone(),
            _ => None,
        }
    }

    /// The text of a string, object path or type signature. `None` for any
    /// other value. `string_view()` in C++.
    pub fn string_view(&self) -> Option<&str> {
        match &self.node.value {
            Value::Text(text) => Some(text.as_str()),
            _ => None,
        }
    }

    /// The text of a string, object path or type signature. The C++ function
    /// returns a pointer to the same text, which ends in a NUL byte. Here the
    /// text is returned as a `&str`, which has no NUL byte.
    pub fn c_string(&self) -> Option<&str> {
        self.string_view()
    }

    /// Converts `value` to a GVariant. `From()` and `TryFrom()` in C++.
    ///
    /// C++ `From()` only compiles for a definite type, and `TryFrom()` returns
    /// an error for a value that can't be converted. Here both return the
    /// error, since the type is not known at compile time.
    pub fn from_value<T: ToGVariant>(value: &T) -> Result<Self, Loggable> {
        value.to_gvariant()
    }

    /// Converts the value to a `T`. The type of the value must be a subtype of
    /// `T`'s type. `Into()` and `TryInto()` in C++.
    ///
    /// C++ `Into()` only compiles if the conversion can't fail. Here it checks
    /// the type at run time, so both return an error for a mismatch.
    pub fn into_value<T: FromGVariant>(&self) -> Result<T, Loggable> {
        let expected = T::gvariant_type();
        if !self.get_type().is_subtype_of(&expected) {
            return Err(error(format!(
                "Expected type: {} Found: {}",
                expected.as_str(),
                self.get_type().as_str()
            )));
        }
        T::from_gvariant(self)
    }

    /// Unpacks a container into the destinations, one child each. Each
    /// destination is a `&mut T` or a tuple of destinations, which unpacks a
    /// nested container. Returns an error if the value is not a container or
    /// has the wrong number of children, or a child can't be converted.
    ///
    /// `Destructure()` in C++. Here the checks run at run time, as in
    /// `TryDestructure()`.
    pub fn try_destructure<D: Destinations>(&self, targets: D) -> Result<(), Loggable> {
        if !self.is_container() {
            return Err(error("Destructured GVariant is not a container."));
        }
        let children = self.children();
        if children.len() != D::COUNT {
            return Err(error(format!(
                "Incorrect number of elements. Expected: {} Found: {}",
                D::COUNT,
                children.len()
            )));
        }
        targets.assign_children(&children)
    }

    /// The same as `try_destructure()`. C++ `Destructure()` asserts instead of
    /// returning an error.
    pub fn destructure<D: Destinations>(&self, targets: D) -> Result<(), Loggable> {
        self.try_destructure(targets)
    }

    /// Finds the value of the first entry of a dictionary whose key equals
    /// `needle`. `None` if there is no such entry, if `needle` can't be
    /// converted, or if the value is not an array of dictionary entries.
    ///
    /// The C++ function is available only for the type `a{?*}` and its
    /// subtypes. The check is done at run time here.
    pub fn look_up<K: ToGVariant>(&self, needle: &K) -> Option<GVariantRef> {
        if !self.get_type().is_subtype_of(&Type::new("a{?*}")) {
            return None;
        }
        let needle = needle.to_gvariant().ok()?;
        for entry in self.children() {
            if let (Some(key), Some(value)) = (entry.get(0), entry.get(1)) {
                if key == needle {
                    return Some(value);
                }
            }
        }
        None
    }

    /// An iterator at the first child. `begin()` in C++.
    pub fn begin(&self) -> ChildIterator {
        ChildIterator {
            variant: self.clone(),
            index: 0,
        }
    }

    /// An iterator past the last child. `end()` in C++.
    pub fn end(&self) -> ChildIterator {
        ChildIterator {
            index: self.size(),
            variant: self.clone(),
        }
    }
}

/// An iterator over the children of a GVariant, `Iterator<C>` in C++.
///
/// Two iterators are equal if they refer to the same value and the same index.
/// Iterators over different values are not ordered with each other.
#[derive(Clone, Debug)]
pub struct ChildIterator {
    variant: GVariantRef,
    index: usize,
}

impl ChildIterator {
    /// The child at the current position. `operator*()` in C++. `None` past
    /// the last child.
    pub fn get(&self) -> Option<GVariantRef> {
        self.variant.get(self.index)
    }

    /// The child at `offset` from the current position. `operator[]` in C++.
    pub fn at(&self, offset: isize) -> Option<GVariantRef> {
        self.variant.get(self.index.wrapping_add_signed(offset))
    }
}

impl Iterator for ChildIterator {
    type Item = GVariantRef;

    /// Returns the current child and moves to the next. `operator++()` in C++.
    fn next(&mut self) -> Option<GVariantRef> {
        let child = self.variant.get(self.index)?;
        self.index = self.index.wrapping_add(1);
        Some(child)
    }
}

impl PartialEq for ChildIterator {
    fn eq(&self, other: &Self) -> bool {
        Arc::ptr_eq(&self.variant.node, &other.variant.node) && self.index == other.index
    }
}

impl PartialOrd for ChildIterator {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        if Arc::ptr_eq(&self.variant.node, &other.variant.node) {
            self.index.partial_cmp(&other.index)
        } else {
            None
        }
    }
}

impl Add<isize> for ChildIterator {
    type Output = ChildIterator;

    /// `operator+(difference_type)` in C++. The index wraps as it does in C++.
    fn add(self, offset: isize) -> ChildIterator {
        ChildIterator {
            index: self.index.wrapping_add_signed(offset),
            variant: self.variant,
        }
    }
}

impl Add<ChildIterator> for isize {
    type Output = ChildIterator;

    /// `operator+(difference_type, Iterator)` in C++.
    fn add(self, iter: ChildIterator) -> ChildIterator {
        iter + self
    }
}

impl Sub<isize> for ChildIterator {
    type Output = ChildIterator;

    /// `operator-(difference_type)` in C++. The index wraps as it does in C++.
    fn sub(self, offset: isize) -> ChildIterator {
        ChildIterator {
            index: self.index.wrapping_add_signed(offset.wrapping_neg()),
            variant: self.variant,
        }
    }
}

impl Sub<ChildIterator> for ChildIterator {
    type Output = isize;

    /// `operator-(const Iterator&)` in C++: the distance between the indexes.
    fn sub(self, other: ChildIterator) -> isize {
        (self.index as isize).wrapping_sub(other.index as isize)
    }
}

impl AddAssign<isize> for ChildIterator {
    /// `operator+=(difference_type)` in C++.
    fn add_assign(&mut self, offset: isize) {
        self.index = self.index.wrapping_add_signed(offset);
    }
}

impl SubAssign<isize> for ChildIterator {
    /// `operator-=(difference_type)` in C++. `operator--()` moves back one,
    /// which is `-= 1`.
    fn sub_assign(&mut self, offset: isize) {
        self.index = self.index.wrapping_add_signed(offset.wrapping_neg());
    }
}

/// The C++ `Mapping<T>::kType`: the type string of the values of `T`.
///
/// It may be indefinite (for example `GVariantRef`, which has type `*`).
pub trait GVariantType {
    /// The type of the values that `Self` maps to.
    fn gvariant_type() -> Type;
}

/// A type that converts to a GVariant. The C++ `From()` and `TryFrom()`.
pub trait ToGVariant: GVariantType {
    /// Converts the value. Returns an error if it can't be represented.
    fn to_gvariant(&self) -> Result<GVariantRef, Loggable>;
}

/// A type that converts from a GVariant. The C++ `Into()` and `TryInto()`.
pub trait FromGVariant: GVariantType + Sized {
    /// Converts from a GVariant whose type is a subtype of `gvariant_type()`.
    /// Returns an error if the value does not have the shape `Self` needs.
    /// `GVariantRef::into_value()` checks the type first.
    fn from_gvariant(variant: &GVariantRef) -> Result<Self, Loggable>;
}

/// Converts `value` to a GVariant. `GVariantFrom()` in C++.
pub fn gvariant_from<T: ToGVariant>(value: &T) -> Result<GVariantRef, Loggable> {
    value.to_gvariant()
}

/// A value that is boxed in a variant. `gvariant::Boxed<T>` in C++.
#[derive(Clone, Debug, PartialEq)]
pub struct Boxed<T> {
    pub value: T,
}

/// A boxed reference to `value`. `BoxedRef()` in C++.
pub fn boxed_ref<T>(value: &T) -> Boxed<&T> {
    Boxed { value }
}

/// A value that is in a maybe value, and is always present. `FilledMaybe<T>` in
/// C++. Its type can be indefinite, since its type is known at run time.
#[derive(Clone, Debug, PartialEq)]
pub struct FilledMaybe<T> {
    pub value: T,
}

/// A filled maybe value that refers to `value`. `FilledMaybeRef()` in C++.
pub fn filled_maybe_ref<T>(value: &T) -> FilledMaybe<&T> {
    FilledMaybe { value }
}

/// An empty array of the element type `T`. `EmptyArrayOf<C>` in C++.
#[derive(Debug, Default, PartialEq, Eq, Clone, Copy)]
pub struct EmptyArrayOf<T>(PhantomData<T>);

/// A value that is discarded when converting from a GVariant. `Ignored` in
/// C++. It accepts any type.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Ignored;

/// A dictionary entry, `std::pair<K, T>` in C++, of type `{kt}`.
#[derive(Clone, Debug, PartialEq)]
pub struct DictEntry<K, V> {
    pub key: K,
    pub value: V,
}

/// A D-Bus object path, `ObjectPath` in C++. It owns the path.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct ObjectPath {
    path: String,
}

impl Default for ObjectPath {
    /// The root path, `/`.
    fn default() -> Self {
        Self {
            path: String::from("/"),
        }
    }
}

impl ObjectPath {
    /// Creates an object path from a string that is checked. `TryFrom()` in
    /// C++.
    pub fn try_from_string(path: String) -> Result<Self, Loggable> {
        ObjectPathCStr::try_from(path.as_str())?;
        Ok(Self { path })
    }

    /// The path. `value()` in C++.
    pub fn value(&self) -> &str {
        self.path.as_str()
    }

    /// The path. `c_str()` in C++. The text has no NUL byte.
    pub fn c_str(&self) -> &str {
        self.value()
    }
}

/// A borrowed D-Bus object path, `ObjectPathCStr` in C++.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ObjectPathCStr<'a> {
    path: &'a str,
}

impl<'a> ObjectPathCStr<'a> {
    /// Checks `path` and borrows it. `TryFrom()` in C++, and the `consteval`
    /// constructor in C++, which is checked at compile time there.
    pub fn try_from(path: &'a str) -> Result<Self, Loggable> {
        if is_object_path(path) {
            Ok(Self { path })
        } else {
            Err(error(format!("String is not a valid object path: {path}")))
        }
    }

    /// The path. `c_str()` in C++.
    pub fn as_str(&self) -> &'a str {
        self.path
    }
}

impl<'a> From<&'a ObjectPath> for ObjectPathCStr<'a> {
    /// The path of an owned `ObjectPath`. `ObjectPathCStr(const ObjectPath&)`
    /// in C++.
    fn from(path: &'a ObjectPath) -> Self {
        Self { path: path.value() }
    }
}

impl From<ObjectPathCStr<'_>> for ObjectPath {
    /// An owned copy of a borrowed path. `ObjectPath(ObjectPathCStr)` in C++.
    fn from(path: ObjectPathCStr<'_>) -> Self {
        Self {
            path: path.as_str().to_owned(),
        }
    }
}

/// A D-Bus type signature, `TypeSignature` in C++. It owns the signature.
#[derive(Clone, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct TypeSignature {
    signature: String,
}

impl TypeSignature {
    /// Creates a signature from a string that is checked. `TryFrom()` in C++.
    pub fn try_from_string(signature: String) -> Result<Self, Loggable> {
        TypeSignatureCStr::try_from(signature.as_str())?;
        Ok(Self { signature })
    }

    /// The signature. `value()` in C++.
    pub fn value(&self) -> &str {
        self.signature.as_str()
    }

    /// The signature. `c_str()` in C++.
    pub fn c_str(&self) -> &str {
        self.value()
    }
}

/// A borrowed D-Bus type signature, `TypeSignatureCStr` in C++.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TypeSignatureCStr<'a> {
    signature: &'a str,
}

impl<'a> TypeSignatureCStr<'a> {
    /// Checks `signature` and borrows it. `TryFrom()` in C++, and the
    /// `consteval` constructor in C++.
    pub fn try_from(signature: &'a str) -> Result<Self, Loggable> {
        if is_signature(signature) {
            Ok(Self { signature })
        } else {
            Err(error(format!(
                "String is not a valid type signature: {signature}"
            )))
        }
    }

    /// The signature. `c_str()` in C++.
    pub fn as_str(&self) -> &'a str {
        self.signature
    }
}

impl<'a> From<&'a TypeSignature> for TypeSignatureCStr<'a> {
    /// The signature of an owned `TypeSignature`. In C++, the constructor
    /// from `const TypeSignature&`.
    fn from(signature: &'a TypeSignature) -> Self {
        Self {
            signature: signature.value(),
        }
    }
}

impl From<TypeSignatureCStr<'_>> for TypeSignature {
    /// An owned copy of a borrowed signature. `TypeSignature(TypeSignatureCStr)`
    /// in C++.
    fn from(signature: TypeSignatureCStr<'_>) -> Self {
        Self {
            signature: signature.as_str().to_owned(),
        }
    }
}

/// Whether `path` is a valid D-Bus object path. `g_variant_is_object_path()`.
fn is_object_path(path: &str) -> bool {
    if path == "/" {
        return true;
    }
    let Some(rest) = path.strip_prefix('/') else {
        return false;
    };
    rest.split('/').all(|segment| {
        !segment.is_empty()
            && segment
                .bytes()
                .all(|byte| byte.is_ascii_alphanumeric() || byte == b'_')
    })
}

/// Whether `signature` is a valid D-Bus type signature: at most 255 bytes, a
/// string of definite complete types, with no maybe type. The check is the
/// one for `(signature)`, which is a complete definite type.
fn is_signature(signature: &str) -> bool {
    if signature.len() > 255 || signature.contains('m') {
        return false;
    }
    let ty = Type::new(&format!("({signature})"));
    ty.is_valid() && ty.is_definite()
}

/// The text of `bytes`, if they are valid UTF-8, as a GVariant string. The
/// `TryFrom()` of `std::string_view` in C++.
pub fn string_from_utf8(bytes: &[u8]) -> Result<GVariantRef, Loggable> {
    let text = std::str::from_utf8(bytes).map_err(|_| error("String is not valid UTF-8"))?;
    Ok(GVariantRef::leaf("s", Value::Text(text.to_owned())))
}

macro_rules! basic_mapping {
    ($ty:ty, $code:literal, $variant:ident) => {
        impl GVariantType for $ty {
            fn gvariant_type() -> Type {
                Type::new($code)
            }
        }

        impl ToGVariant for $ty {
            fn to_gvariant(&self) -> Result<GVariantRef, Loggable> {
                Ok(GVariantRef::leaf($code, Value::$variant(*self)))
            }
        }

        impl FromGVariant for $ty {
            fn from_gvariant(variant: &GVariantRef) -> Result<Self, Loggable> {
                match &variant.node.value {
                    Value::$variant(value) => Ok(*value),
                    _ => Err(error(concat!("GVariant does not hold a ", $code, " value"))),
                }
            }
        }
    };
}

basic_mapping!(bool, "b", Bool);
basic_mapping!(u8, "y", Byte);
basic_mapping!(i16, "n", Int16);
basic_mapping!(u16, "q", Uint16);
basic_mapping!(i32, "i", Int32);
basic_mapping!(u32, "u", Uint32);
basic_mapping!(i64, "x", Int64);
basic_mapping!(u64, "t", Uint64);
basic_mapping!(f64, "d", Double);

impl GVariantType for String {
    fn gvariant_type() -> Type {
        Type::new("s")
    }
}

impl ToGVariant for String {
    fn to_gvariant(&self) -> Result<GVariantRef, Loggable> {
        Ok(GVariantRef::leaf("s", Value::Text(self.clone())))
    }
}

impl FromGVariant for String {
    fn from_gvariant(variant: &GVariantRef) -> Result<Self, Loggable> {
        match &variant.node.value {
            Value::Text(text) => Ok(text.clone()),
            _ => Err(error("GVariant does not hold a string")),
        }
    }
}

impl GVariantType for &str {
    fn gvariant_type() -> Type {
        Type::new("s")
    }
}

impl ToGVariant for &str {
    fn to_gvariant(&self) -> Result<GVariantRef, Loggable> {
        Ok(GVariantRef::leaf("s", Value::Text((*self).to_owned())))
    }
}

impl<T: GVariantType> GVariantType for &T {
    fn gvariant_type() -> Type {
        T::gvariant_type()
    }
}

impl<T: ToGVariant> ToGVariant for &T {
    fn to_gvariant(&self) -> Result<GVariantRef, Loggable> {
        (*self).to_gvariant()
    }
}

impl GVariantType for ObjectPath {
    fn gvariant_type() -> Type {
        Type::new("o")
    }
}

impl ToGVariant for ObjectPath {
    fn to_gvariant(&self) -> Result<GVariantRef, Loggable> {
        Ok(GVariantRef::leaf("o", Value::Text(self.path.clone())))
    }
}

impl FromGVariant for ObjectPath {
    /// The text is taken without a check: GLib has validated it already.
    fn from_gvariant(variant: &GVariantRef) -> Result<Self, Loggable> {
        match &variant.node.value {
            Value::Text(path) => Ok(Self { path: path.clone() }),
            _ => Err(error("GVariant does not hold an object path")),
        }
    }
}

impl GVariantType for ObjectPathCStr<'_> {
    fn gvariant_type() -> Type {
        Type::new("o")
    }
}

impl ToGVariant for ObjectPathCStr<'_> {
    fn to_gvariant(&self) -> Result<GVariantRef, Loggable> {
        Ok(GVariantRef::leaf("o", Value::Text(self.path.to_owned())))
    }
}

impl GVariantType for TypeSignature {
    fn gvariant_type() -> Type {
        Type::new("g")
    }
}

impl ToGVariant for TypeSignature {
    fn to_gvariant(&self) -> Result<GVariantRef, Loggable> {
        Ok(GVariantRef::leaf("g", Value::Text(self.signature.clone())))
    }
}

impl FromGVariant for TypeSignature {
    /// The text is taken without a check: GLib has validated it already.
    fn from_gvariant(variant: &GVariantRef) -> Result<Self, Loggable> {
        match &variant.node.value {
            Value::Text(signature) => Ok(Self {
                signature: signature.clone(),
            }),
            _ => Err(error("GVariant does not hold a type signature")),
        }
    }
}

impl GVariantType for TypeSignatureCStr<'_> {
    fn gvariant_type() -> Type {
        Type::new("g")
    }
}

impl ToGVariant for TypeSignatureCStr<'_> {
    fn to_gvariant(&self) -> Result<GVariantRef, Loggable> {
        Ok(GVariantRef::leaf(
            "g",
            Value::Text(self.signature.to_owned()),
        ))
    }
}

impl GVariantType for GVariantRef {
    fn gvariant_type() -> Type {
        Type::new("*")
    }
}

impl ToGVariant for GVariantRef {
    fn to_gvariant(&self) -> Result<GVariantRef, Loggable> {
        Ok(self.clone())
    }
}

impl FromGVariant for GVariantRef {
    fn from_gvariant(variant: &GVariantRef) -> Result<Self, Loggable> {
        Ok(variant.clone())
    }
}

impl GVariantType for Ignored {
    fn gvariant_type() -> Type {
        Type::new("*")
    }
}

impl FromGVariant for Ignored {
    fn from_gvariant(_variant: &GVariantRef) -> Result<Self, Loggable> {
        Ok(Ignored)
    }
}

impl<T: GVariantType> GVariantType for Boxed<T> {
    fn gvariant_type() -> Type {
        Type::new("v")
    }
}

impl<T: ToGVariant> ToGVariant for Boxed<T> {
    fn to_gvariant(&self) -> Result<GVariantRef, Loggable> {
        Ok(GVariantRef::new_variant(self.value.to_gvariant()?))
    }
}

impl<T: FromGVariant> FromGVariant for Boxed<T> {
    fn from_gvariant(variant: &GVariantRef) -> Result<Self, Loggable> {
        let inner = variant
            .get(0)
            .ok_or_else(|| error("Boxed value has no contents"))?;
        Ok(Self {
            value: inner.into_value::<T>()?,
        })
    }
}

impl<T: GVariantType> GVariantType for FilledMaybe<T> {
    fn gvariant_type() -> Type {
        Type::concat(&["m", T::gvariant_type().as_str()])
    }
}

impl<T: ToGVariant> ToGVariant for FilledMaybe<T> {
    fn to_gvariant(&self) -> Result<GVariantRef, Loggable> {
        Ok(GVariantRef::new_maybe(self.value.to_gvariant()?))
    }
}

impl<T: FromGVariant> FromGVariant for FilledMaybe<T> {
    fn from_gvariant(variant: &GVariantRef) -> Result<Self, Loggable> {
        let contents = variant
            .get_maybe()
            .ok_or_else(|| error("Maybe value unexpectedly empty"))?;
        Ok(Self {
            value: contents.into_value::<T>()?,
        })
    }
}

impl<T: GVariantType> GVariantType for Option<T> {
    fn gvariant_type() -> Type {
        Type::concat(&["m", T::gvariant_type().as_str()])
    }
}

impl<T: ToGVariant> ToGVariant for Option<T> {
    fn to_gvariant(&self) -> Result<GVariantRef, Loggable> {
        match self {
            Some(value) => Ok(GVariantRef::new_maybe(value.to_gvariant()?)),
            None => GVariantRef::new_maybe_empty(&T::gvariant_type()),
        }
    }
}

impl<T: FromGVariant> FromGVariant for Option<T> {
    fn from_gvariant(variant: &GVariantRef) -> Result<Self, Loggable> {
        match variant.get_maybe() {
            Some(contents) => Ok(Some(contents.into_value::<T>()?)),
            None => Ok(None),
        }
    }
}

impl<T: GVariantType> GVariantType for EmptyArrayOf<T> {
    fn gvariant_type() -> Type {
        Type::concat(&["a", T::gvariant_type().as_str()])
    }
}

impl<T: GVariantType> ToGVariant for EmptyArrayOf<T> {
    fn to_gvariant(&self) -> Result<GVariantRef, Loggable> {
        GVariantRef::new_array(&T::gvariant_type(), Vec::new())
    }
}

impl<T: GVariantType> FromGVariant for EmptyArrayOf<T> {
    fn from_gvariant(variant: &GVariantRef) -> Result<Self, Loggable> {
        if variant.size() != 0 {
            return Err(error("Array unexpectedly not empty."));
        }
        Ok(Self(PhantomData))
    }
}

/// Builds the array of `inner` from `children`, as the C++ `FromRange()` and
/// `TryFromRange()` do.
///
/// An indefinite `inner` takes its type from the first child, and each child
/// must be of that type. An empty array of an indefinite type is an error.
fn array_from_children(inner: Type, children: Vec<GVariantRef>) -> Result<GVariantRef, Loggable> {
    if children.is_empty() {
        if !inner.is_definite() {
            return Err(error("Can't convert empty indefinite array"));
        }
        return GVariantRef::new_array(&inner, children);
    }
    let element = if inner.is_definite() {
        inner
    } else {
        children
            .first()
            .map(|child| child.get_type())
            .unwrap_or_else(|| Type::new("*"))
    };
    if children
        .iter()
        .any(|child| !child.get_type().is_subtype_of(&element))
    {
        return Err(error("Mismatched types in array"));
    }
    GVariantRef::new_array(&element, children)
}

impl<T: GVariantType> GVariantType for Vec<T> {
    fn gvariant_type() -> Type {
        Type::concat(&["a", T::gvariant_type().as_str()])
    }
}

impl<T: ToGVariant> ToGVariant for Vec<T> {
    fn to_gvariant(&self) -> Result<GVariantRef, Loggable> {
        let children = self
            .iter()
            .map(|item| item.to_gvariant())
            .collect::<Result<Vec<_>, _>>()?;
        array_from_children(T::gvariant_type(), children)
    }
}

impl<T: FromGVariant> FromGVariant for Vec<T> {
    fn from_gvariant(variant: &GVariantRef) -> Result<Self, Loggable> {
        variant
            .children()
            .iter()
            .map(|child| child.into_value::<T>())
            .collect()
    }
}

impl<T: GVariantType, const N: usize> GVariantType for [T; N] {
    fn gvariant_type() -> Type {
        Type::concat(&["a", T::gvariant_type().as_str()])
    }
}

impl<T: ToGVariant, const N: usize> ToGVariant for [T; N] {
    fn to_gvariant(&self) -> Result<GVariantRef, Loggable> {
        let children = self
            .iter()
            .map(|item| item.to_gvariant())
            .collect::<Result<Vec<_>, _>>()?;
        array_from_children(T::gvariant_type(), children)
    }
}

impl<T: GVariantType + Ord> GVariantType for BTreeSet<T> {
    fn gvariant_type() -> Type {
        Type::concat(&["a", T::gvariant_type().as_str()])
    }
}

impl<T: ToGVariant + Ord> ToGVariant for BTreeSet<T> {
    fn to_gvariant(&self) -> Result<GVariantRef, Loggable> {
        let children = self
            .iter()
            .map(|item| item.to_gvariant())
            .collect::<Result<Vec<_>, _>>()?;
        array_from_children(T::gvariant_type(), children)
    }
}

impl<K: GVariantType, V: GVariantType> GVariantType for DictEntry<K, V> {
    fn gvariant_type() -> Type {
        Type::concat(&[
            "{",
            K::gvariant_type().as_str(),
            V::gvariant_type().as_str(),
            "}",
        ])
    }
}

impl<K: ToGVariant, V: ToGVariant> ToGVariant for DictEntry<K, V> {
    fn to_gvariant(&self) -> Result<GVariantRef, Loggable> {
        GVariantRef::new_dict_entry(self.key.to_gvariant()?, self.value.to_gvariant()?)
    }
}

impl<K: FromGVariant, V: FromGVariant> FromGVariant for DictEntry<K, V> {
    fn from_gvariant(variant: &GVariantRef) -> Result<Self, Loggable> {
        let key = variant
            .get(0)
            .ok_or_else(|| error("Dictionary entry has no key"))?;
        let value = variant
            .get(1)
            .ok_or_else(|| error("Dictionary entry has no value"))?;
        Ok(Self {
            key: key.into_value::<K>()?,
            value: value.into_value::<V>()?,
        })
    }
}

impl<K: GVariantType + Ord, V: GVariantType> GVariantType for BTreeMap<K, V> {
    fn gvariant_type() -> Type {
        Type::concat(&["a", DictEntry::<K, V>::gvariant_type().as_str()])
    }
}

impl<K: ToGVariant + Ord, V: ToGVariant> ToGVariant for BTreeMap<K, V> {
    fn to_gvariant(&self) -> Result<GVariantRef, Loggable> {
        let children = self
            .iter()
            .map(|(key, value)| DictEntry { key, value }.to_gvariant())
            .collect::<Result<Vec<_>, _>>()?;
        array_from_children(DictEntry::<K, V>::gvariant_type(), children)
    }
}

impl<K: FromGVariant + Ord, V: FromGVariant> FromGVariant for BTreeMap<K, V> {
    /// An entry whose key is already present is skipped, as `std::map::insert()`
    /// skips it.
    fn from_gvariant(variant: &GVariantRef) -> Result<Self, Loggable> {
        let mut result = BTreeMap::new();
        for child in variant.children() {
            let entry = child.into_value::<DictEntry<K, V>>()?;
            result.entry(entry.key).or_insert(entry.value);
        }
        Ok(result)
    }
}

macro_rules! tuple_mapping {
    ($($name:ident $index:tt),*) => {
        impl<$($name: GVariantType),*> GVariantType for ($($name,)*) {
            fn gvariant_type() -> Type {
                let mut ty = String::from("(");
                $(ty.push_str($name::gvariant_type().as_str());)*
                ty.push(')');
                Type::from_string(ty)
            }
        }

        impl<$($name: ToGVariant),*> ToGVariant for ($($name,)*) {
            fn to_gvariant(&self) -> Result<GVariantRef, Loggable> {
                let children: Vec<GVariantRef> = vec![$(self.$index.to_gvariant()?),*];
                Ok(GVariantRef::new_tuple(children))
            }
        }

        impl<$($name: FromGVariant),*> FromGVariant for ($($name,)*) {
            fn from_gvariant(variant: &GVariantRef) -> Result<Self, Loggable> {
                Ok(($(
                    $name::from_gvariant(
                        &variant
                            .get($index)
                            .ok_or_else(|| error("Tuple has too few elements"))?,
                    )?,
                )*))
            }
        }
    };
}

impl GVariantType for () {
    fn gvariant_type() -> Type {
        Type::new("()")
    }
}

impl ToGVariant for () {
    fn to_gvariant(&self) -> Result<GVariantRef, Loggable> {
        Ok(GVariantRef::new_tuple(Vec::new()))
    }
}

impl FromGVariant for () {
    fn from_gvariant(variant: &GVariantRef) -> Result<Self, Loggable> {
        if variant.size() == 0 {
            Ok(())
        } else {
            Err(error("Tuple has elements but none were expected"))
        }
    }
}

tuple_mapping!(A 0);
tuple_mapping!(A 0, B 1);
tuple_mapping!(A 0, B 1, C 2);
tuple_mapping!(A 0, B 1, C 2, D 3);
tuple_mapping!(A 0, B 1, C 2, D 3, E 4);
tuple_mapping!(A 0, B 1, C 2, D 3, E 4, F 5);

/// The destination of one child in `try_destructure()`. C++ `Destructure()`
/// takes an lvalue reference, or a tuple of them.
pub trait Destination {
    /// Stores the child, or unpacks it if this is a tuple.
    fn assign(self, child: &GVariantRef) -> Result<(), Loggable>;
}

impl<T: FromGVariant> Destination for &mut T {
    fn assign(self, child: &GVariantRef) -> Result<(), Loggable> {
        let value = child.into_value::<T>().map_err(|failure| {
            failure.unexpected_with_context(here(), "While destructuring container".to_owned())
        })?;
        *self = value;
        Ok(())
    }
}

impl Destination for Ignored {
    /// Discards the child. `std::ignore` in C++.
    fn assign(self, _child: &GVariantRef) -> Result<(), Loggable> {
        Ok(())
    }
}

/// A tuple of destinations, one for each child of a container.
pub trait Destinations {
    /// The number of destinations, which is the number of children.
    const COUNT: usize;

    /// Stores each child in its destination. `children` has `COUNT` elements.
    fn assign_children(self, children: &[GVariantRef]) -> Result<(), Loggable>;
}

macro_rules! destination_tuple {
    ($($name:ident $index:tt),+) => {
        impl<$($name: Destination),+> Destinations for ($($name,)+) {
            const COUNT: usize = [$(stringify!($name)),+].len();

            fn assign_children(self, children: &[GVariantRef]) -> Result<(), Loggable> {
                $(
                    let child = children
                        .get($index)
                        .ok_or_else(|| error("Too few children to destructure"))?;
                    self.$index.assign(child)?;
                )+
                Ok(())
            }
        }

        /// A nested tuple destructures a child that is itself a container.
        impl<$($name: Destination),+> Destination for ($($name,)+) {
            fn assign(self, child: &GVariantRef) -> Result<(), Loggable> {
                child.try_destructure(self)
            }
        }
    };
}

destination_tuple!(A 0);
destination_tuple!(A 0, B 1);
destination_tuple!(A 0, B 1, C 2);
destination_tuple!(A 0, B 1, C 2, D 3);
destination_tuple!(A 0, B 1, C 2, D 3, E 4);
destination_tuple!(A 0, B 1, C 2, D 3, E 4, F 5);

#[cfg(test)]
mod tests;
