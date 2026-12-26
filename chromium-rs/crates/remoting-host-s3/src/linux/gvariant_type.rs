// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `remoting/host/linux/gvariant_type.h`.
//!
//! The C++ class has a fixed-size and a dynamic form, and many functions that
//! run at compile time. Rust has one form, the owned `Type`, and the same
//! logic runs at run time. The `consteval` functions of the C++ return the
//! same values as the run-time functions here, so each of them maps to the
//! function of the same name without a type parameter.

/// A GVariant type string, such as `"(ii)"` or `"a{sv}"`.
///
/// The string may be invalid. `is_valid` says whether it is a single complete
/// type.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct Type {
    type_string: String,
}

impl Type {
    /// Creates a type from a string. The string is not checked.
    pub fn new(string: &str) -> Self {
        Self {
            type_string: string.to_owned(),
        }
    }

    /// Creates a type from an owned string. The string is not checked.
    pub fn from_string(string: String) -> Self {
        Self {
            type_string: string,
        }
    }

    /// Concatenates the pieces, in order, into one type string. This is the
    /// dynamic concatenating constructor of the C++ class.
    pub fn concat(pieces: &[&str]) -> Self {
        Self::from_string(pieces.concat())
    }

    /// The type string. `c_string()` in the C++ class.
    pub fn as_str(&self) -> &str {
        &self.type_string
    }

    fn as_bytes(&self) -> &[u8] {
        self.type_string.as_bytes()
    }

    fn from_bytes(bytes: &[u8]) -> Self {
        Self::from_string(String::from_utf8_lossy(bytes).into_owned())
    }

    /// Whether the type string is a single, complete type.
    pub fn is_valid(&self) -> bool {
        validate(self.as_bytes())
    }

    /// Whether the type has no indefinite parts (`*`, `?` and `r`).
    pub fn is_definite(&self) -> bool {
        if !self.is_valid() {
            return false;
        }
        // These characters indicate, respectively, any type, any basic type,
        // and any tuple. Any of them makes a type indefinite.
        !self
            .as_bytes()
            .iter()
            .any(|&c| c == b'*' || c == b'?' || c == b'r')
    }

    /// Whether the type is one basic type, such as `"i"`. `"?"` counts.
    pub fn is_basic(&self) -> bool {
        match self.as_bytes() {
            [c] => is_basic_type(*c),
            _ => false,
        }
    }

    /// Whether the type is `"s"`, `"o"` or `"g"`.
    pub fn is_string_type(&self) -> bool {
        matches!(self.as_bytes(), [b's' | b'o' | b'g'])
    }

    /// Whether the type is a valid container: `v`, `a`, `m`, `r`, a tuple or a
    /// dictionary entry.
    pub fn is_container(&self) -> bool {
        if !self.is_valid() {
            return false;
        }
        matches!(
            self.as_bytes().first(),
            Some(b'v' | b'a' | b'm' | b'r' | b'(' | b'{')
        )
    }

    /// Whether the type is a valid container with a fixed number of elements:
    /// `v`, a tuple or a dictionary entry.
    pub fn is_fixed_size_container(&self) -> bool {
        if !self.is_valid() {
            return false;
        }
        matches!(self.as_bytes().first(), Some(b'v' | b'(' | b'{'))
    }

    /// Whether this type is a subtype of `supertype`.
    pub fn is_subtype_of(&self, supertype: &Type) -> bool {
        if !self.is_valid() || !supertype.is_valid() {
            return false;
        }

        let mut sub_view = self.as_bytes();
        let mut super_view = supertype.as_bytes();

        while let (Some(&sub), Some(&sup)) = (sub_view.first(), super_view.first()) {
            if sup == sub || (sup == b'?' && is_basic_type(sub)) {
                sub_view = advance(sub_view, 1);
                super_view = advance(super_view, 1);
            } else if sub == b')' || sub == b'}' {
                return false;
            } else if sup == b'*' || (sup == b'r' && sub == b'(') {
                sub_view = advance(sub_view, type_length(sub_view));
                super_view = advance(super_view, 1);
            } else {
                return false;
            }
        }
        sub_view.is_empty() && super_view.is_empty()
    }

    /// Whether some type is a subtype of both this type and `other`.
    pub fn has_common_type_with(&self, other: &Type) -> bool {
        if !self.is_valid() || !other.is_valid() {
            return false;
        }

        // This is like is_subtype_of, but symmetrical.
        let mut view1 = self.as_bytes();
        let mut view2 = other.as_bytes();

        while let (Some(&c1), Some(&c2)) = (view1.first(), view2.first()) {
            if c1 == c2 || (c1 == b'?' && is_basic_type(c2)) || (c2 == b'?' && is_basic_type(c1)) {
                view1 = advance(view1, 1);
                view2 = advance(view2, 1);
            } else if c1 == b')' || c1 == b'}' || c2 == b')' || c2 == b'}' {
                return false;
            } else if c1 == b'*' || (c1 == b'r' && c2 == b'(') {
                view1 = advance(view1, 1);
                view2 = advance(view2, type_length(view2));
            } else if c2 == b'*' || (c2 == b'r' && c1 == b'(') {
                view1 = advance(view1, type_length(view1));
                view2 = advance(view2, 1);
            } else {
                return false;
            }
        }
        view1.is_empty() && view2.is_empty()
    }

    /// The element types of a fixed-size container, in order. `v` gives
    /// `"*"`. Returns `None` if this is not a fixed-size container.
    ///
    /// The C++ class also has a type-level `Unpack<C>()`, which returns the
    /// same elements as a tuple of fixed-size types. It maps to this function.
    pub fn unpack(&self) -> Option<Vec<Type>> {
        if !self.is_fixed_size_container() {
            return None;
        }

        let view = self.as_bytes();
        let mut result = Vec::new();

        if view == b"v" {
            result.push(Type::new("*"));
        } else {
            // Skip the opening '(' or '{'.
            let mut rest = advance(view, 1);
            while let Some(&c) = rest.first() {
                if c == b')' || c == b'}' {
                    break;
                }
                let length = type_length(rest);
                result.push(Type::from_bytes(&rest[..length.min(rest.len())]));
                rest = advance(rest, length);
            }
        }
        Some(result)
    }

    /// The narrowest type that is a supertype of this type and `other`.
    pub fn common_super_type_with(&self, other: &Type) -> Type {
        if !self.is_valid() || !other.is_valid() {
            return Type::new("*");
        }
        if self == other {
            return self.clone();
        }
        if self.is_basic() && other.is_basic() {
            return Type::new("?");
        }
        let first = self.as_bytes().first().copied();
        let other_first = other.as_bytes().first().copied();
        if (first == Some(b'r') && other_first == Some(b'('))
            || (first == Some(b'(') && other_first == Some(b'r'))
        {
            return Type::new("r");
        }
        if first == other_first {
            // Containers of the same kind. Only the first character can be
            // equal while the rest differ.
            let container_char = match first {
                Some(c) => c,
                None => return Type::new("*"),
            };
            if container_char == b'a' || container_char == b'm' {
                let contained = match (self.contained_type(), other.contained_type()) {
                    (Some(mine), Some(theirs)) => mine.common_super_type_with(&theirs),
                    _ => Type::new("*"),
                };
                return Type::concat(&[container_as_str(container_char), contained.as_str()]);
            }
            // A tuple or a dictionary entry.
            let (Some(my_types), Some(other_types)) = (self.unpack(), other.unpack()) else {
                return Type::new("*");
            };

            if my_types.len() != other_types.len() {
                // Dictionary entries always have two elements, so they are
                // tuples.
                return Type::new("r");
            }

            let mut super_types = String::new();
            super_types.push(char::from(container_char));
            for (mine, theirs) in my_types.iter().zip(other_types.iter()) {
                super_types.push_str(mine.common_super_type_with(theirs).as_str());
            }
            super_types.push(if container_char == b'(' { ')' } else { '}' });
            Type::from_string(super_types)
        } else {
            Type::new("*")
        }
    }

    /// The narrowest type that is a supertype of all of `types`. Gives `"*"`
    /// for an empty range.
    pub fn common_super_type_of<'a>(types: impl IntoIterator<Item = &'a Type>) -> Type {
        let mut iter = types.into_iter();
        let Some(first) = iter.next() else {
            return Type::new("*");
        };
        iter.fold(first.clone(), |acc, t| acc.common_super_type_with(t))
    }

    /// The type of the elements of a container. For a tuple or dictionary
    /// entry this is the common supertype of its elements. For `v` and `r` it
    /// is `"*"`. Returns `None` if this is not a container.
    ///
    /// The C++ class also has a type-level `ContainedType<C>()`, which maps to
    /// this function.
    pub fn contained_type(&self) -> Option<Type> {
        if !self.is_container() {
            return None;
        }
        if *self == Type::new("v") || *self == Type::new("r") {
            return Some(Type::new("*"));
        }
        match self.as_bytes().first() {
            Some(b'a' | b'm') => Some(Type::from_bytes(advance(self.as_bytes(), 1))),
            _ => {
                // A tuple or a dictionary entry.
                let inner_types = self.unpack()?;
                Some(Type::common_super_type_of(&inner_types))
            }
        }
    }
}

/// The GLib calls that the conversions to and from `GVariantType` make. GLib is
/// not a dependency of this crate, so the caller supplies them. In GLib a
/// `GVariantType` is a pointer to a type string, which is not copied.
pub trait GVariantTypeConverter {
    /// The handle that GLib calls `const GVariantType*`.
    type Handle;

    /// The handle for `type_string`, as `G_VARIANT_TYPE()` gives it. The handle
    /// refers to the same string.
    fn to_handle(&self, type_string: &str) -> Self::Handle;

    /// The bytes of the type string of `handle`, as `g_variant_type_peek_string()`
    /// gives them, with the length from `g_variant_type_get_string_length()`.
    fn peek_string<'a>(&self, handle: &'a Self::Handle) -> &'a [u8];
}

impl Type {
    /// `TypeBase::gvariant_type()`: the handle of this type string. It refers to
    /// the same string, so no copy is made.
    pub fn gvariant_type<C: GVariantTypeConverter>(&self, converter: &C) -> C::Handle {
        converter.to_handle(self.as_str())
    }

    /// `Type<>::Type(const GVariantType*)`: a type with a copy of the string of
    /// `handle`. GVariant type strings are ASCII. Any other byte is replaced
    /// with U+FFFD, since a `Type` holds a `String`.
    pub fn from_gvariant_type<C: GVariantTypeConverter>(converter: &C, handle: &C::Handle) -> Self {
        Self::from_bytes(converter.peek_string(handle))
    }
}

/// Whether `c` is the code of a basic type, or `?`, which stands for any
/// basic type.
fn is_basic_type(c: u8) -> bool {
    matches!(
        c,
        b'b' | b'y'
            | b'n'
            | b'q'
            | b'i'
            | b'u'
            | b'x'
            | b't'
            | b'd'
            | b's'
            | b'o'
            | b'g'
            | b'h'
            | b'?'
    )
}

/// Verifies that `string` is a valid type string for a single, complete type.
fn validate(string: &[u8]) -> bool {
    let Some(&first) = string.first() else {
        return false;
    };

    match first {
        b'b' | b'y' | b'n' | b'q' | b'i' | b'u' | b'x' | b't' | b'd' | b's' | b'o' | b'g'
        | b'h' | b'v' | b'r' | b'?' | b'*' => string.len() == 1,
        b'a' | b'm' => validate(advance(string, 1)),
        b'{' => {
            string.last() == Some(&b'}')
                && string.get(1).is_some_and(|&c| is_basic_type(c))
                && string
                    .get(2..string.len().saturating_sub(1))
                    .is_some_and(validate)
        }
        b'(' => {
            if string.last() != Some(&b')') {
                return false;
            }
            let mut remaining = string
                .get(1..string.len().saturating_sub(1))
                .unwrap_or_default();
            while !remaining.is_empty() {
                let type_length = type_length(remaining);
                let Some(single) = remaining.get(..type_length) else {
                    return false;
                };
                if !validate(single) {
                    return false;
                }
                remaining = advance(remaining, type_length);
            }
            true
        }
        _ => false,
    }
}

/// Given a view within a type string, returns the length of the first single
/// complete type. For example, given `"a{sv}i)"`, returns 5, the length of
/// `"a{sv}"`. If the view does not begin with a valid complete type, the
/// result is unspecified, but it is never greater than the view's length.
fn type_length(view: &[u8]) -> usize {
    let initial_length = view.len();
    let mut view = view;
    while let Some((&c, rest)) = view.split_first() {
        if c != b'a' && c != b'm' {
            break;
        }
        view = rest;
    }
    // A signed depth gives the same zero tests as the C++ size_t depth, which
    // wraps around on an unmatched closing character.
    let mut depth: i64 = 0;
    while let Some((&c, rest)) = view.split_first() {
        if c == b'(' || c == b'{' {
            depth += 1;
        } else if c == b')' || c == b'}' {
            depth -= 1;
        }
        view = rest;
        if depth == 0 {
            break;
        }
    }
    initial_length - view.len()
}

/// The bytes after the first `count` bytes. Returns an empty slice when
/// `count` is past the end.
fn advance(view: &[u8], count: usize) -> &[u8] {
    view.get(count..).unwrap_or_default()
}

/// The string for the container character `c`, which is `a` or `m`.
fn container_as_str(c: u8) -> &'static str {
    if c == b'm' {
        "m"
    } else {
        "a"
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn is_valid() {
        assert!(!Type::new("").is_valid());
        assert!(Type::new("i").is_valid());
        assert!(Type::new("r").is_valid());
        assert!(!Type::new("c").is_valid());
        assert!(!Type::new("ii").is_valid());
        assert!(Type::new("(ii)").is_valid());
        assert!(!Type::new("(ii").is_valid());
        assert!(!Type::new("(ii)i").is_valid());
        assert!(!Type::new("(ii}").is_valid());
        assert!(!Type::new("a").is_valid());
        assert!(Type::new("ai").is_valid());
        assert!(!Type::new("aii").is_valid());
        assert!(Type::new("aammmas").is_valid());
        assert!(!Type::new("aammmass").is_valid());
        assert!(Type::new("aammma(ss)").is_valid());
        assert!(Type::new("{sv}").is_valid());
        assert!(Type::new("{?*}").is_valid());
        assert!(!Type::new("{vs}").is_valid());
        assert!(!Type::new("{**}").is_valid());
        assert!(!Type::new("{s}").is_valid());
        assert!(!Type::new("{sss}").is_valid());
        assert!(Type::new("{sam(i)}").is_valid());
        assert!(!Type::new("{sv)").is_valid());
        assert!(Type::new("(iidua(aa{smav})b)").is_valid());
        assert!(Type::new("(????a(aa{?ma?})b)").is_valid());
        assert!(!Type::new("(????a(aa{*ma?})b)").is_valid());
        assert!(Type::new("(iidua(aar)b)").is_valid());
    }

    #[test]
    fn is_subtype_of() {
        assert!(Type::new("(iidua(aa{smav})b)").is_subtype_of(&Type::new("(iidua(aa{smav})b)")));
        assert!(Type::new("(iidua(aa{smav})b)").is_subtype_of(&Type::new("(????a(aa{?mav})b)")));
        assert!(!Type::new("(iidua(aa{smav})b)").is_subtype_of(&Type::new("(iidua(aa{sma?})b)")));
        assert!(!Type::new("(iidua(aa{smav})b)").is_subtype_of(&Type::new("(iidua?b)")));
        assert!(Type::new("(iidua(aa{smav})b)").is_subtype_of(&Type::new("(iidua(aa{sma*})b)")));
        assert!(Type::new("(iidua(aa{smav})b)").is_subtype_of(&Type::new("(iidua(aa*)b)")));
        assert!(Type::new("(iidua(aa{smav})b)").is_subtype_of(&Type::new("(iidua(*)b)")));
        assert!(!Type::new("(iidua(aa{smav})b)").is_subtype_of(&Type::new("(iidu*)")));
        assert!(!Type::new("(iidua(aa{smav}))").is_subtype_of(&Type::new("(iidu*b)")));
        assert!(Type::new("(iidua(aa{smav})b)").is_subtype_of(&Type::new("(iiduarb)")));
        assert!(!Type::new("(iidua(aa{smav})b)").is_subtype_of(&Type::new("(iidua(aar)b)")));
        assert!(!Type::new("(iidua(aa{smav})b)").is_subtype_of(&Type::new("(iidurb)")));
    }

    #[test]
    fn has_common_type_with() {
        assert!(!Type::new("i").has_common_type_with(&Type::new("u")));
        assert!(Type::new("(?ou)").has_common_type_with(&Type::new("(io?)")));
        assert!(Type::new("((*)i(*))").has_common_type_with(&Type::new("(ri(a{sv}))")));
        assert!(!Type::new("((*)i(*))").has_common_type_with(&Type::new("(ri(a{sv}i))")));
        assert!(!Type::new("((*)i(*))").has_common_type_with(&Type::new("(ri(a{sv})i)")));
        assert!(!Type::new("((*)i(*))").has_common_type_with(&Type::new("(ru(a{sv}))")));
    }

    #[test]
    fn common_super_type_of() {
        let of = |types: &[&str]| {
            let types: Vec<Type> = types.iter().map(|t| Type::new(t)).collect();
            Type::common_super_type_of(&types)
        };
        assert_eq!(Type::new("s"), of(&["s", "s", "s"]));
        assert_eq!(Type::new("(uu?)"), of(&["(uuu)", "(uuu)", "(uui)"]));
        assert_eq!(Type::new("r"), of(&["(uuu)", "(uu)", "(uuu)"]));
        assert_eq!(Type::new("r"), of(&["(uuu)", "r", "(uuu)"]));
        assert_eq!(Type::new("a{?*}"), of(&["a{sb}", "a{sv}", "a{iv}"]));
        assert_eq!(
            Type::new("m(r?*)"),
            of(&["m(()ba{sv})", "m((ssii)su)", "m((aiay)x{ob})"])
        );
    }

    #[test]
    fn contained_type() {
        let contained = |t: &str| Type::new(t).contained_type();
        assert_eq!(Some(Type::new("s")), contained("(sss)"));
        assert_eq!(Some(Type::new("{sv}")), contained("a{sv}"));
        assert_eq!(Some(Type::new("{s*}")), contained("({sar}{sv}{si})"));
        assert_eq!(Some(Type::new("r")), contained("((sar)(sv)())"));
        assert_eq!(Some(Type::new("?")), contained("{si}"));
        assert_eq!(Some(Type::new("(ssii)")), contained("m(ssii)"));
        assert_eq!(Some(Type::new("*")), contained("v"));
        assert_eq!(Some(Type::new("v")), contained("(vvv)"));
    }

    /// A converter whose handle is an owned copy of the string. GLib's handle
    /// is a pointer, so this only checks the calls.
    struct FakeConverter;

    impl GVariantTypeConverter for FakeConverter {
        type Handle = String;

        fn to_handle(&self, type_string: &str) -> String {
            type_string.to_owned()
        }

        fn peek_string<'a>(&self, handle: &'a String) -> &'a [u8] {
            handle.as_bytes()
        }
    }

    #[test]
    fn gvariant_type_round_trip() {
        let converter = FakeConverter;
        let original = Type::new("a{sv}");
        let handle = original.gvariant_type(&converter);
        assert_eq!("a{sv}", handle);
        assert_eq!(original, Type::from_gvariant_type(&converter, &handle));
    }

    /// A converter whose handle holds the bytes, so that they can be any bytes.
    struct BytesConverter;

    impl GVariantTypeConverter for BytesConverter {
        type Handle = Vec<u8>;

        fn to_handle(&self, type_string: &str) -> Vec<u8> {
            type_string.as_bytes().to_vec()
        }

        fn peek_string<'a>(&self, handle: &'a Vec<u8>) -> &'a [u8] {
            handle
        }
    }

    #[test]
    fn from_gvariant_type_replaces_non_utf8_bytes() {
        let converter = BytesConverter;
        let handle = vec![b'i', 0xff];
        let lossy = Type::from_gvariant_type(&converter, &handle);
        assert_eq!("i\u{fffd}", lossy.as_str());
    }
}
