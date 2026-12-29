// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Ports of `remoting/host/linux/gvariant_ref_unittest.cc`.
//!
//! The C++ tests build their expected values by parsing GVariant text with
//! `g_variant_parse()`. There is no such parser here, so the expected values
//! are built with the constructors and the `ToGVariant` conversions. The
//! static type checks (`static_assert`) of the C++ tests are not ported.

use std::collections::{BTreeMap, BTreeSet};

use super::*;

/// Converts `value`, which must succeed.
fn v<T: ToGVariant>(value: T) -> GVariantRef {
    match GVariantRef::from_value(&value) {
        Ok(variant) => variant,
        Err(error) => panic!("conversion failed: {error}"),
    }
}

/// Unwraps a result that must succeed.
fn ok<T>(result: Result<T, Loggable>) -> T {
    match result {
        Ok(value) => value,
        Err(error) => panic!("unexpected error: {error}"),
    }
}

fn type_of(variant: &GVariantRef) -> String {
    variant.get_type().as_str().to_owned()
}

fn dict<K: ToGVariant, T: ToGVariant>(key: K, value: T) -> DictEntry<K, T> {
    DictEntry { key, value }
}

#[test]
fn encodes_basic_types() {
    assert_eq!(type_of(&v(true)), "b");
    assert_eq!((v(true).into_value::<bool>()).ok(), Some(true));
    assert_eq!(type_of(&v(5u8)), "y");
    assert_eq!(type_of(&v(-17i16)), "n");
    assert_eq!(type_of(&v(103u16)), "q");
    assert_eq!(type_of(&v(603i32)), "i");
    assert_eq!(type_of(&v(57u32)), "u");
    assert_eq!(type_of(&v(-2037i64)), "x");
    assert_eq!(type_of(&v(169u64)), "t");
    assert_eq!(type_of(&v(17.5f64)), "d");
    assert_eq!(v(17.5f64), v(17.5f64));
    assert_ne!(v(5i32), v(5u32));
}

#[test]
fn decodes_basic_types() {
    assert_eq!((v(true).into_value::<bool>()).ok(), Some(true));
    assert_eq!((v(124u8).into_value::<u8>()).ok(), Some(124));
    assert_eq!((v(93i16).into_value::<i16>()).ok(), Some(93));
    assert_eq!((v(567u16).into_value::<u16>()).ok(), Some(567));
    assert_eq!((v(-91643i32).into_value::<i32>()).ok(), Some(-91643));
    assert_eq!((v(7832u32).into_value::<u32>()).ok(), Some(7832));
    assert_eq!((v(9582i64).into_value::<i64>()).ok(), Some(9582));
    assert_eq!((v(3245u64).into_value::<u64>()).ok(), Some(3245));
    assert_eq!((v(72.5f64).into_value::<f64>()).ok(), Some(72.5));
    assert!(v(-12i32).into_value::<f64>().is_err());
    assert!(v(5i32).into_value::<u32>().is_err());
}

#[test]
fn strings() {
    assert_eq!(type_of(&v("Hello sailor!")), "s");
    assert_eq!(
        v("Ahoy sailor!".to_owned()),
        ok(string_from_utf8(b"Ahoy sailor!"))
    );
    assert_eq!(
        (v("Welcome back!".to_owned()).into_value::<String>()).ok(),
        Some("Welcome back!".to_owned())
    );
    assert!(string_from_utf8(b"Invalid\x85string").is_err());
    assert!(v(-5i32).into_value::<String>().is_err());
    assert_eq!(v("abc").string_view(), Some("abc"));
    assert_eq!(v(5i32).string_view(), None);
}

#[test]
fn optional() {
    assert_eq!(v(Some(16i32)), GVariantRef::new_maybe(v(16i32)));
    assert_eq!(type_of(&v(None::<f64>)), "md");
    assert_eq!(type_of(&v(Some("banana"))), "ms");
    assert_eq!(v(Some("banana")), GVariantRef::new_maybe(v("banana")));
    assert_eq!(type_of(&v(None::<&str>)), "ms");
    // An indefinite type is fine when the option holds a concrete value.
    assert_eq!(
        (GVariantRef::from_value(&Some(v(539i16)))).ok(),
        Some(GVariantRef::new_maybe(v(539i16)))
    );
    assert_eq!(
        (v(Some("apple")).into_value::<Option<String>>()).ok(),
        Some(Some("apple".to_owned()))
    );
    assert_eq!(
        (v(None::<u32>).into_value::<Option<u32>>()).ok(),
        Some(None)
    );
    // An empty option of an indefinite type can't be created.
    assert!(GVariantRef::from_value(&None::<GVariantRef>).is_err());
    assert!(v(15i32).into_value::<Option<i32>>().is_err());
    assert!(v(Some(27i32)).into_value::<Option<u8>>().is_err());
}

#[test]
fn vector() {
    assert_eq!(type_of(&v(Vec::<&str>::new())), "as");
    assert_eq!(type_of(&v(vec![5i16, -2, 45, -367, 97, -8])), "an");
    assert_eq!(
        (v(vec![5i16, -2, 45, -367, 97, -8]).into_value::<Vec<i16>>()).ok(),
        Some(vec![5, -2, 45, -367, 97, -8])
    );
    assert_eq!(
        (v(Vec::<f64>::new()).into_value::<Vec<f64>>()).ok(),
        Some(Vec::new())
    );
    assert_eq!(
        (v(vec!["cabbage", "broccoli", "kale", "cauliflower"]).into_value::<Vec<String>>()).ok(),
        Some(vec![
            "cabbage".to_owned(),
            "broccoli".to_owned(),
            "kale".to_owned(),
            "cauliflower".to_owned()
        ])
    );
    assert!(v(7i32).into_value::<Vec<i32>>().is_err());
    assert!(v(Vec::<i32>::new()).into_value::<Vec<u8>>().is_err());
    // An indefinite array can't be created when it is empty.
    assert!(GVariantRef::from_value(&Vec::<GVariantRef>::new()).is_err());
    // A non-empty array of indefinite values takes its type from the values.
    assert_eq!(
        type_of(
            &GVariantRef::from_value(&vec![v(1i32), v(2i32)])
                .ok()
                .unwrap_or_else(|| v(0u8))
        ),
        "ai"
    );
    // Values of different types can't share an array.
    assert!(GVariantRef::from_value(&vec![v(1i32), v(true)]).is_err());
}

#[test]
fn map() {
    assert_eq!(type_of(&v(BTreeMap::<u32, &str>::new())), "a{us}");
    let strings: BTreeMap<&str, bool> = [("a", true), ("b", false), ("c", false)]
        .into_iter()
        .collect();
    assert_eq!(type_of(&v(strings.clone())), "a{sb}");
    assert_eq!(
        (v(strings).into_value::<BTreeMap<String, bool>>()).ok(),
        Some(BTreeMap::from([
            ("a".to_owned(), true),
            ("b".to_owned(), false),
            ("c".to_owned(), false)
        ]))
    );
    let doubles: BTreeMap<i32, f64> = [(1, 1.0), (2, 0.5), (4, 0.25), (8, 0.125)]
        .into_iter()
        .collect();
    assert_eq!(
        (v(doubles.clone()).into_value::<BTreeMap<i32, f64>>()).ok(),
        Some(doubles)
    );
    assert!(v(-3i32).into_value::<BTreeMap<u32, u8>>().is_err());
    assert!(v(BTreeMap::<i32, bool>::new())
        .into_value::<BTreeMap<u32, u8>>()
        .is_err());
}

#[test]
fn pair() {
    assert_eq!(
        v(dict(31u32, "xyzzy")),
        ok(GVariantRef::new_dict_entry(v(31u32), v("xyzzy")))
    );
    assert_eq!(type_of(&v(dict(-64i64, 64u64))), "{xt}");
    assert_eq!(
        (v(dict(true, 9u8)).into_value::<DictEntry<bool, u8>>()).ok(),
        Some(dict(true, 9u8))
    );
    assert_eq!(
        (v(dict(6.5f64, "poof".to_owned())).into_value::<DictEntry<f64, String>>()).ok(),
        Some(dict(6.5f64, "poof".to_owned()))
    );
    assert!(v(dict(5u32, 7u32))
        .into_value::<DictEntry<u32, u8>>()
        .is_err());
    // A dictionary key must be a basic type.
    assert!(GVariantRef::new_dict_entry(v(vec![1u8]), v(1u8)).is_err());
}

#[test]
fn range() {
    assert_eq!(type_of(&v([false; 0])), "ab");
    assert_eq!(
        v(["1", "2", "3", "4", "5"]
            .into_iter()
            .collect::<BTreeSet<&str>>()),
        ok(GVariantRef::from_value(&vec!["1", "2", "3", "4", "5"]))
    );
    assert_eq!(type_of(&v(BTreeSet::from(["5", "4", "3", "2", "1"]))), "as");
}

#[test]
fn tuple() {
    assert_eq!(type_of(&v(())), "()");
    assert_eq!(type_of(&v((63u8, true, Some(3.0f64), "Hello!"))), "(ybmds)");
    assert!(v(()).into_value::<()>().is_ok());
    assert_eq!(
        (v(("fancy", false, -6.75f64, 512i64)).into_value::<(String, bool, f64, i64)>()).ok(),
        Some(("fancy".to_owned(), false, -6.75, 512))
    );
    assert!(v(4i32).into_value::<(i32,)>().is_err());
    assert!(v(("a", 1i32, "b", 2i32))
        .into_value::<(String, i32, String)>()
        .is_err());
    assert!(v(("a", 1i32, "b", 2i32))
        .into_value::<(String, bool, String, i32)>()
        .is_err());
}

#[test]
fn nested_gvariant_ref() {
    let from_parts = GVariantRef::from_value(&(v("X-387"), v(true)));
    assert_eq!(type_of(&ok(from_parts.clone())), "(sb)");
    assert_eq!(ok(from_parts), v(("X-387", true)));
    assert_eq!(v(6i32), v(v(6i32)));
    let tuple = v(("Spiff", 8521i32)).into_value::<(GVariantRef, GVariantRef)>();
    let (first, second) = ok(tuple);
    assert_eq!(
        (first.into_value::<String>()).ok(),
        Some("Spiff".to_owned())
    );
    assert_eq!((second.into_value::<i32>()).ok(), Some(8521));
    assert_eq!(
        (v(true)
            .into_value::<GVariantRef>()
            .and_then(|any| any.into_value::<bool>()))
        .ok(),
        Some(true)
    );
    assert!(v(29.5f64).into_value::<u32>().is_err());
}

#[test]
fn ignored() {
    let dict_value = v(vec![
        dict("one", GVariantRef::new_variant(v(1u32))),
        dict("two", GVariantRef::new_variant(v(2.0f64))),
    ]);
    assert!(dict_value.into_value::<Ignored>().is_ok());
}

#[test]
fn boxed() {
    assert_eq!(type_of(&v(Boxed { value: "beep" })), "v");
    assert_eq!(
        v(Boxed { value: "beep" }),
        GVariantRef::new_variant(v("beep"))
    );
    let words = vec!["chirp", "whistle"];
    assert_eq!(
        v(boxed_ref(&words)),
        GVariantRef::new_variant(v(words.clone()))
    );
    assert_eq!(
        (v(Boxed { value: "boop" }).into_value::<Boxed<String>>()).ok(),
        Some(Boxed {
            value: "boop".to_owned()
        })
    );
    assert_eq!(
        GVariantRef::new_variant(v(-204i64))
            .into_value::<Boxed<GVariantRef>>()
            .ok()
            .and_then(|boxed| boxed.value.into_value::<i64>().ok()),
        Some(-204)
    );
    assert!(v(-27i32).into_value::<Boxed<i32>>().is_err());
    assert!(v(Boxed { value: "buzz" })
        .into_value::<Boxed<i32>>()
        .is_err());
}

#[test]
fn filled_maybe() {
    assert_eq!(
        v(FilledMaybe { value: "alpaca" }),
        GVariantRef::new_maybe(v("alpaca"))
    );
    assert_eq!(
        v(FilledMaybe { value: v(-362i64) }),
        GVariantRef::new_maybe(v(-362i64))
    );
    let values = vec![1u16, 2, 3];
    assert_eq!(type_of(&v(filled_maybe_ref(&values))), "maq");
    assert_eq!(
        (v(FilledMaybe { value: true }).into_value::<FilledMaybe<bool>>()).ok(),
        Some(FilledMaybe { value: true })
    );
    assert!(GVariantRef::new_maybe_empty(&Type::new("u"))
        .and_then(|empty| empty.into_value::<FilledMaybe<u32>>())
        .is_err());
    assert!(v(45u32).into_value::<FilledMaybe<u32>>().is_err());
    assert!(v(Some(45i32)).into_value::<FilledMaybe<u32>>().is_err());
}

#[test]
fn empty_array_of() {
    assert_eq!(
        v(EmptyArrayOf::<i32>::default()),
        ok(GVariantRef::new_array(&Type::new("i"), Vec::new()))
    );
    assert!(v(EmptyArrayOf::<i32>::default())
        .into_value::<EmptyArrayOf<i32>>()
        .is_ok());
    assert!(ok(GVariantRef::new_array(&Type::new("u"), Vec::new()))
        .into_value::<EmptyArrayOf<i32>>()
        .is_err());
    assert!(v(vec![7i32]).into_value::<EmptyArrayOf<i32>>().is_err());
}

#[test]
fn object_path() {
    assert!(ObjectPath::try_from_string("invalid path".to_owned()).is_err());
    let path = ok(ObjectPath::try_from_string("/valid/path".to_owned()));
    assert_eq!(v(path.clone()), v(ObjectPathCStr::from(&path)));
    assert_eq!(type_of(&v(path.clone())), "o");
    assert_eq!(
        (v(path.clone()).into_value::<ObjectPath>()).ok(),
        Some(path.clone())
    );
    assert_eq!(
        v(ok(ObjectPathCStr::try_from("/path/constant"))),
        v(ObjectPath::try_from_string("/path/constant".to_owned())
            .ok()
            .unwrap_or_default())
    );
    assert!(v("/valid/path").into_value::<ObjectPath>().is_err());
    assert_eq!(ObjectPath::default().value(), "/");
    // The C++ check stops at a NUL byte. Here the whole string is checked, so
    // an embedded NUL byte makes the path invalid.
    assert!(ObjectPath::try_from_string("/valid\0/path".to_owned()).is_err());
}

#[test]
fn type_signature() {
    assert!(TypeSignature::try_from_string("invalid signature".to_owned()).is_err());
    let signature = ok(TypeSignature::try_from_string("goodsig".to_owned()));
    assert_eq!(v(signature.clone()), v(TypeSignatureCStr::from(&signature)));
    assert_eq!(
        (v(signature.clone()).into_value::<TypeSignature>()).ok(),
        Some(signature.clone())
    );
    assert_eq!(
        v(ok(TypeSignatureCStr::try_from("gonstsig"))),
        GVariantRef::leaf("g", Value::Text("gonstsig".to_owned()))
    );
    assert!(v("goodsig").into_value::<TypeSignature>().is_err());
    assert_eq!(
        TypeSignature::from(ok(TypeSignatureCStr::try_from("gonstsig"))),
        ok(TypeSignature::try_from_string("gonstsig".to_owned()))
    );
}

#[test]
fn from_references() {
    let data = vec![1u8, 2, 3, 4, 5];
    let tuple = (57i32, "check", boxed_ref(&data));
    assert_eq!(type_of(&v(tuple)), "(isv)");
    assert_eq!(
        v((57i32, "check", boxed_ref(&data))),
        GVariantRef::new_tuple(vec![
            v(57i32),
            v("check"),
            GVariantRef::new_variant(v(data.clone()))
        ])
    );
}

#[test]
fn destructure() {
    let (mut a, mut b, mut c, mut d, mut e, mut f, mut g, mut h, mut i) = (
        0i32,
        0i32,
        String::new(),
        0i64,
        0u64,
        0i64,
        0u64,
        0u32,
        v(0u8),
    );
    let variant = GVariantRef::new_tuple(vec![
        v(1i32),
        v(2i32),
        ok(GVariantRef::new_dict_entry(
            v("3"),
            GVariantRef::new_tuple(vec![
                GVariantRef::new_tuple(vec![v(4i64), v(5u64)]),
                GVariantRef::new_tuple(vec![v(6i64), v(7u64)]),
            ]),
        )),
        v(8u32),
        GVariantRef::new_variant(v(Some(9u8))),
    ]);
    ok(variant.destructure((
        &mut a,
        &mut b,
        (&mut c, ((&mut d, &mut e), (&mut f, &mut g))),
        &mut h,
        (&mut i,),
    )));
    assert_eq!((a, b), (1, 2));
    assert_eq!(c, "3");
    assert_eq!((d, e), (4, 5));
    assert_eq!((f, g), (6, 7));
    assert_eq!(h, 8);
    assert_eq!(i, v(Some(9u8)));
}

#[test]
fn try_destructure() {
    let (mut a, mut b, mut c, mut d, mut e, mut f, mut g, mut h, mut i) =
        (0i32, 0i32, String::new(), 0i64, 0u64, 0i64, 0u64, 0u32, 0u8);
    let variant = GVariantRef::new_tuple(vec![
        v(1i32),
        v(2i32),
        ok(GVariantRef::new_dict_entry(
            v("3"),
            ok(GVariantRef::new_array(
                &Type::new("(xt)"),
                vec![
                    GVariantRef::new_tuple(vec![v(4i64), v(5u64)]),
                    GVariantRef::new_tuple(vec![v(6i64), v(7u64)]),
                ],
            )),
        )),
        v(8u32),
        v(Some(9u8)),
    ]);
    assert!(variant
        .try_destructure((
            &mut a,
            &mut b,
            (&mut c, ((&mut d, &mut e), (&mut f, &mut g))),
            &mut h,
            (&mut i,),
        ))
        .is_ok());
    assert_eq!((a, b), (1, 2));
    assert_eq!(c, "3");
    assert_eq!((d, e), (4, 5));
    assert_eq!((f, g), (6, 7));
    assert_eq!(h, 8);
    assert_eq!(i, 9);

    let mut x = 0i16;
    assert!(v(Option::<i16>::None).try_destructure((&mut x,)).is_err());
    let mut y = 0u16;
    let mut z = 0u16;
    assert!(v(vec![1u16, 2, 3])
        .try_destructure((&mut y, &mut z))
        .is_err());
}

#[test]
fn iteration() {
    let variant = v(vec!["a", "b", "c", "d", "e"]);
    let result: Vec<String> = variant
        .begin()
        .map(|elem| elem.into_value::<String>().unwrap_or_default())
        .collect();
    assert_eq!(result, ["a", "b", "c", "d", "e"]);
    let reversed: Vec<String> = (0..variant.size())
        .rev()
        .filter_map(|index| variant.get(index))
        .map(|elem| elem.into_value::<String>().unwrap_or_default())
        .collect();
    assert_eq!(reversed, ["e", "d", "c", "b", "a"]);
    assert_eq!(
        PartialOrd::partial_cmp(&variant.begin(), &variant.end()),
        Some(Ordering::Less)
    );
    assert_eq!(
        PartialOrd::partial_cmp(&variant.begin(), &variant.begin()),
        Some(Ordering::Equal)
    );
    assert_eq!(variant.end() - variant.begin(), 5);
    assert_eq!(
        (variant.begin() + 2)
            .get()
            .and_then(|elem| elem.string_view().map(str::to_owned)),
        Some("c".to_owned())
    );
    assert_eq!(
        (2 + variant.begin())
            .get()
            .and_then(|elem| elem.string_view().map(str::to_owned)),
        Some("c".to_owned())
    );
    assert_eq!(
        (variant.end() - 2)
            .get()
            .and_then(|elem| elem.string_view().map(str::to_owned)),
        Some("d".to_owned())
    );
    let mut inc = variant.begin();
    inc += 1;
    inc += 2;
    assert_eq!(
        inc.get()
            .and_then(|elem| elem.string_view().map(str::to_owned)),
        Some("d".to_owned())
    );
    let mut dec = variant.end();
    dec -= 1;
    dec -= 2;
    assert_eq!(
        dec.get()
            .and_then(|elem| elem.string_view().map(str::to_owned)),
        Some("c".to_owned())
    );
    assert_eq!(
        variant
            .begin()
            .at(4)
            .and_then(|elem| elem.string_view().map(str::to_owned)),
        Some("e".to_owned())
    );
    // Iterators over different values are not ordered.
    assert_eq!(
        PartialOrd::partial_cmp(&variant.begin(), &v(vec!["x"]).begin()),
        None
    );
}

#[test]
fn tuple_like() {
    let variant = v((1i32, 2u32, 3i64, 4u64));
    let a = variant.get(0).and_then(|x| x.into_value::<i32>().ok());
    let b = variant.get(1).and_then(|x| x.into_value::<u32>().ok());
    let c = variant.get(2).and_then(|x| x.into_value::<i64>().ok());
    let d = variant.get(3).and_then(|x| x.into_value::<u64>().ok());
    assert_eq!(a, Some(1));
    assert_eq!(b, Some(2));
    assert_eq!(c, Some(3));
    assert_eq!(d, Some(4));
}

#[test]
fn lookup() {
    let vardict = ok(GVariantRef::from_value(&vec![
        dict("a", GVariantRef::new_variant(v(true))),
        dict("b", GVariantRef::new_variant(v(5i32))),
    ]));
    let dict2 = v(vec![dict(1i32, false), dict(3i32, true), dict(5i32, true)]);
    assert_eq!(
        vardict.look_up(&"a"),
        Some(GVariantRef::new_variant(v(true)))
    );
    assert_eq!(
        vardict.look_up(&"b"),
        Some(GVariantRef::new_variant(v(5i32)))
    );
    assert_eq!(vardict.look_up(&"c"), None);
    // Only an array of dictionary entries has entries to look up. A maybe value
    // that holds an entry is not searched.
    assert_eq!(
        GVariantRef::new_maybe(v(dict("a", true))).look_up(&"a"),
        None
    );
    assert_eq!(dict2.look_up(&1i32), Some(v(false)));
    assert_eq!(dict2.look_up(&2i32), None);
    assert_eq!(dict2.look_up(&3i32), Some(v(true)));
    assert_eq!(dict2.look_up(&4i32), None);
    assert_eq!(dict2.look_up(&5i32), Some(v(true)));
}

/// The alternatives `const char*`, `std::string` and `std::string_view` of the
/// C++ `std::variant`. The C++ mapping of `std::variant` is generic and is not
/// ported, so each enum below writes its own conversions. The conversions try
/// the alternatives in order, as the C++ `TryInto()` does.
#[derive(Debug, PartialEq)]
enum Strings {
    CStr(String),
    Owned(String),
    View(String),
}

impl GVariantType for Strings {
    fn gvariant_type() -> Type {
        Type::new("s")
    }
}

impl ToGVariant for Strings {
    fn to_gvariant(&self) -> Result<GVariantRef, Loggable> {
        match self {
            Strings::CStr(text) | Strings::Owned(text) | Strings::View(text) => text.to_gvariant(),
        }
    }
}

impl FromGVariant for Strings {
    /// `const char*` has no `TryInto()` in C++, so `std::string` is the first
    /// alternative that can decode a string.
    fn from_gvariant(variant: &GVariantRef) -> Result<Self, Loggable> {
        Ok(Strings::Owned(String::from_gvariant(variant)?))
    }
}

/// The alternatives `std::vector<double>`, `std::vector<std::int32_t>` and
/// `std::vector<bool>`, of type `a?`.
#[derive(Debug, PartialEq)]
enum BasicArrays {
    Doubles(Vec<f64>),
    Ints(Vec<i32>),
    Bools(Vec<bool>),
}

impl GVariantType for BasicArrays {
    fn gvariant_type() -> Type {
        Type::new("a?")
    }
}

impl ToGVariant for BasicArrays {
    fn to_gvariant(&self) -> Result<GVariantRef, Loggable> {
        match self {
            BasicArrays::Doubles(values) => values.to_gvariant(),
            BasicArrays::Ints(values) => values.to_gvariant(),
            BasicArrays::Bools(values) => values.to_gvariant(),
        }
    }
}

impl FromGVariant for BasicArrays {
    fn from_gvariant(variant: &GVariantRef) -> Result<Self, Loggable> {
        if let Ok(values) = variant.into_value::<Vec<f64>>() {
            return Ok(BasicArrays::Doubles(values));
        }
        if let Ok(values) = variant.into_value::<Vec<i32>>() {
            return Ok(BasicArrays::Ints(values));
        }
        if let Ok(values) = variant.into_value::<Vec<bool>>() {
            return Ok(BasicArrays::Bools(values));
        }
        Err(error("No variant alternative could decode value"))
    }
}

/// The alternatives `std::uint8_t`, `double`, `std::optional<std::string_view>`
/// and `GVariantRef<"?">`, of type `*`.
#[derive(Debug, PartialEq)]
enum Mixed {
    Byte(u8),
    Double(f64),
    Text(Option<String>),
    Any(GVariantRef),
}

impl GVariantType for Mixed {
    fn gvariant_type() -> Type {
        Type::new("*")
    }
}

impl ToGVariant for Mixed {
    fn to_gvariant(&self) -> Result<GVariantRef, Loggable> {
        match self {
            Mixed::Byte(value) => value.to_gvariant(),
            Mixed::Double(value) => value.to_gvariant(),
            Mixed::Text(value) => value.to_gvariant(),
            Mixed::Any(value) => value.to_gvariant(),
        }
    }
}

impl FromGVariant for Mixed {
    /// Tries the alternatives in order. `Text` has no `TryInto()` in C++, so it
    /// is never chosen here. `Any` takes any basic value.
    fn from_gvariant(variant: &GVariantRef) -> Result<Self, Loggable> {
        if let Ok(value) = variant.into_value::<u8>() {
            return Ok(Mixed::Byte(value));
        }
        if let Ok(value) = variant.into_value::<f64>() {
            return Ok(Mixed::Double(value));
        }
        if variant.get_type().is_basic() {
            return Ok(Mixed::Any(variant.clone()));
        }
        Err(error("No variant alternative could decode value"))
    }
}

#[test]
fn variant() {
    assert_eq!(v(Strings::CStr("asparagus".to_owned())), v("asparagus"));
    assert_eq!(v(Strings::Owned("broccoli".to_owned())), v("broccoli"));
    assert_eq!(v(Strings::View("carrot".to_owned())), v("carrot"));

    assert_eq!(
        v(BasicArrays::Doubles(vec![2.0, 3.5])),
        v(vec![2.0f64, 3.5])
    );
    assert_eq!(v(BasicArrays::Ints(vec![28, 16])), v(vec![28i32, 16]));
    assert_eq!(
        v(BasicArrays::Bools(vec![true, false])),
        v(vec![true, false])
    );

    assert_eq!(v(Mixed::Byte(6)), v(6u8));
    assert_eq!(v(Mixed::Double(8.25)), v(8.25f64));
    assert_eq!(
        v(Mixed::Text(Some("delicata squash".to_owned()))),
        v(Some("delicata squash"))
    );

    assert_eq!(
        v("eggplant").into_value::<Strings>().ok(),
        Some(Strings::Owned("eggplant".to_owned()))
    );
    assert_eq!(
        v(vec![true, false, true]).into_value::<BasicArrays>().ok(),
        Some(BasicArrays::Bools(vec![true, false, true]))
    );
    assert_eq!(v(12u8).into_value::<Mixed>().ok(), Some(Mixed::Byte(12)));
    assert_eq!(
        v(9.75f64).into_value::<Mixed>().ok(),
        Some(Mixed::Double(9.75))
    );
    assert_eq!(
        v(93i32).into_value::<Mixed>().ok(),
        Some(Mixed::Any(v(93i32)))
    );

    // Doesn't match the type string.
    assert!(v(16i32).into_value::<Strings>().is_err());
    // Matches the indefinite type, but none of the alternatives.
    assert!(GVariantRef::new_array(&Type::new("{sv}"), Vec::new())
        .and_then(|empty| empty.into_value::<Mixed>())
        .is_err());
    // A maybe value, which no alternative decodes.
    assert!(v(Some("fennel")).into_value::<Mixed>().is_err());
}
