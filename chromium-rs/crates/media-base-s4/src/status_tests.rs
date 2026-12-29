// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Tests of `status.rs`, from `media/base/status_unittest.cc`.
//!
//! The C++ test checks that the file of a location contains
//! `status_unittest.cc`. This file is `status_tests.rs`, so the test checks
//! for that name.

use super::*;

/// The C++ `UselessThingToBeSerialized`: serialized as its name.
struct UselessThingToBeSerialized {
    name: &'static str,
}

impl From<UselessThingToBeSerialized> for Value {
    fn from(thing: UselessThingToBeSerialized) -> Self {
        Value::String(thing.name.to_owned())
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum ZeroValueCodes {
    Ok = 0,
    Foo = 1,
    Bar = 2,
    Baz = 3,
}

impl StatusCodes for ZeroValueCodes {
    fn to_status_code(self) -> StatusCodeType {
        self as StatusCodeType
    }

    fn from_status_code(value: StatusCodeType) -> Option<Self> {
        match value {
            0 => Some(Self::Ok),
            1 => Some(Self::Foo),
            2 => Some(Self::Bar),
            3 => Some(Self::Baz),
            _ => None,
        }
    }
}

struct NoOkStatusTypeTraits;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum NoOkCodes {
    Foo = 0,
    Bar = 1,
    Baz = 2,
}

impl StatusCodes for NoOkCodes {
    fn to_status_code(self) -> StatusCodeType {
        self as StatusCodeType
    }

    fn from_status_code(value: StatusCodeType) -> Option<Self> {
        match value {
            0 => Some(Self::Foo),
            1 => Some(Self::Bar),
            2 => Some(Self::Baz),
            _ => None,
        }
    }
}

impl TypedStatusTraits for NoOkStatusTypeTraits {
    type Codes = NoOkCodes;

    fn group() -> StatusGroupType {
        "NoDefaultNoOkType"
    }
}

struct CustomDefaultValue;

impl TypedStatusTraits for CustomDefaultValue {
    type Codes = NoOkCodes;

    fn group() -> StatusGroupType {
        "CustomOkCode"
    }

    fn ok_enum_value() -> Option<NoOkCodes> {
        Some(NoOkCodes::Foo)
    }
}

struct ZeroValueOkTypeTraits;

impl TypedStatusTraits for ZeroValueOkTypeTraits {
    type Codes = ZeroValueCodes;

    fn group() -> StatusGroupType {
        "ZeroValueOkTypeTraits"
    }

    fn ok_enum_value() -> Option<ZeroValueCodes> {
        Some(ZeroValueCodes::Ok)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum NonZeroOkCodes {
    Ok = 100,
    Foo = 0,
}

impl StatusCodes for NonZeroOkCodes {
    fn to_status_code(self) -> StatusCodeType {
        self as StatusCodeType
    }

    fn from_status_code(value: StatusCodeType) -> Option<Self> {
        match value {
            100 => Some(Self::Ok),
            0 => Some(Self::Foo),
            _ => None,
        }
    }
}

struct NonZeroOkTypeTraits;

impl TypedStatusTraits for NonZeroOkTypeTraits {
    type Codes = NonZeroOkCodes;

    fn group() -> StatusGroupType {
        "GroupWithNonZeroOkType"
    }

    fn ok_enum_value() -> Option<NonZeroOkCodes> {
        Some(NonZeroOkCodes::Ok)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum UkmCodes {
    Foo = 0,
    Bar = 1,
}

impl StatusCodes for UkmCodes {
    fn to_status_code(self) -> StatusCodeType {
        self as StatusCodeType
    }

    fn from_status_code(value: StatusCodeType) -> Option<Self> {
        match value {
            0 => Some(Self::Foo),
            1 => Some(Self::Bar),
            _ => None,
        }
    }
}

struct TraitsWithCustomUkmSerializer;

impl TypedStatusTraits for TraitsWithCustomUkmSerializer {
    type Codes = UkmCodes;

    fn group() -> StatusGroupType {
        "UKMSerializerCode"
    }
}

/// The C++ `TraitsWithCustomUKMSerializer::PackExtraData`, for the tests.
fn pack_extra_data_for_test(info: &StatusData) -> u32 {
    match info.data.get("might_exist_key").and_then(Value::as_int) {
        Some(key) => (key as u32).wrapping_mul(77),
        None => 0,
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum PackingCodes {
    Ok = 0,
    Fail = 1,
}

impl StatusCodes for PackingCodes {
    fn to_status_code(self) -> StatusCodeType {
        self as StatusCodeType
    }

    fn from_status_code(value: StatusCodeType) -> Option<Self> {
        match value {
            0 => Some(Self::Ok),
            1 => Some(Self::Fail),
            _ => None,
        }
    }
}

struct PackThis {
    a: i32,
    b: i32,
    c: String,
}

struct TraitsWithDataPacking;

impl TypedStatusTraits for TraitsWithDataPacking {
    type Codes = PackingCodes;

    fn group() -> StatusGroupType {
        "GroupWithDataPacking"
    }

    fn ok_enum_value() -> Option<PackingCodes> {
        Some(PackingCodes::Ok)
    }
}

impl OnCreateFrom<PackThis> for TraitsWithDataPacking {
    fn on_create_from(status: &mut TypedStatus<Self>, data: &PackThis) {
        status.set_data("DataA", data.a);
        status.set_data("DataB", data.b);
        status.set_data("DataC", data.c.clone());
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum NamedCodes {
    Fail1 = 0,
    Fail2 = 1,
    Fail3 = 2,
}

impl StatusCodes for NamedCodes {
    fn to_status_code(self) -> StatusCodeType {
        self as StatusCodeType
    }

    fn from_status_code(value: StatusCodeType) -> Option<Self> {
        match value {
            0 => Some(Self::Fail1),
            1 => Some(Self::Fail2),
            2 => Some(Self::Fail3),
            _ => None,
        }
    }
}

struct TraitsWithDefaultNamedMessage;

impl TypedStatusTraits for TraitsWithDefaultNamedMessage {
    type Codes = NamedCodes;

    fn group() -> StatusGroupType {
        "GroupWithDefaultNames"
    }

    fn readable_code_name(code: NamedCodes) -> Option<&'static str> {
        Some(match code {
            NamedCodes::Fail1 => "Failure1",
            NamedCodes::Fail2 => "Failure2",
            NamedCodes::Fail3 => "Failure3",
        })
    }
}

type NormalStatus = TypedStatus<ZeroValueOkTypeTraits>;
type PackingStatus = TypedStatus<TraitsWithDataPacking>;

/// The serialized form of a status, as `MediaSerializeForTesting` writes it.
fn serialize_for_testing<T: TypedStatusTraits>(status: &TypedStatus<T>) -> Value {
    if status.is_ok() {
        return Value::String("Ok".to_owned());
    }
    match status.data.as_deref() {
        Some(data) => status_data_to_value(data),
        None => Value::Null,
    }
}

fn as_dict(value: &Value) -> &Dict {
    value.as_dict().expect("a dictionary")
}

// Return a failure, with a line number. Record the lower and upper line number
// limits so that we can make sure that the error's line is bounded.
const LOWER_LINE_LIMIT: i32 = line!() as i32;
fn fail_easily() -> NormalStatus {
    NormalStatus::from_code_with_message(ZeroValueCodes::Foo, "Message")
}
const UPPER_LINE_LIMIT: i32 = line!() as i32;

fn fail_recursively(count: u32) -> NormalStatus {
    if count == 0 {
        return fail_easily();
    }
    fail_recursively(count - 1).add_here()
}

fn fail_with_data<T: Into<Value>>(key: &str, t: T) -> NormalStatus {
    NormalStatus::from_code_with_message(ZeroValueCodes::Foo, "Message").with_data(key, t)
}

fn fail_with_cause() -> NormalStatus {
    let err = fail_easily();
    fail_easily().add_cause(err)
}

fn do_something_give_it_back(mut me: NormalStatus) -> NormalStatus {
    me.set_data("data", "Hey you! psst! Help me outta here! I'm trapped!");
    me
}

#[test]
fn different_modes_of_construction() {
    // Can construct any type with OkStatus.
    let ok = NormalStatus::from(ok_status());
    assert!(ok.is_ok());

    // Can construct from a code.
    let ok2 = NormalStatus::from_code(ZeroValueCodes::Ok);
    assert!(ok2.is_ok());

    // Can construct from a {code, message}.
    let foo = NormalStatus::from_code_with_message(ZeroValueCodes::Foo, "msg");
    assert_eq!(foo.code(), Some(ZeroValueCodes::Foo));
    assert_eq!(foo.message(), "msg");

    // Can construct explicitly from a code and message.
    let foo2 = NormalStatus::from_code_with_message(ZeroValueCodes::Foo, "msg2");
    assert_eq!(foo2.code(), Some(ZeroValueCodes::Foo));
    assert_eq!(foo2.message(), "msg2");

    let data = PackThis {
        a: 7,
        b: 3,
        c: "apple pie".to_owned(),
    };

    // Can construct from a {code, data} for a type with OnCreateFrom in its
    // traits.
    let packed = PackingStatus::from_code_with_data(PackingCodes::Fail, &data);
    assert_eq!(packed.code(), Some(PackingCodes::Fail));
    assert_eq!(packed.message(), "");
    let serialized = serialize_for_testing(&packed);
    let unpacked = as_dict(&serialized)
        .get("data")
        .and_then(Value::as_dict)
        .expect("data");
    assert_eq!(unpacked.len(), 3);
    assert_eq!(unpacked.get("DataA").and_then(Value::as_int), Some(7));
    assert_eq!(unpacked.get("DataB").and_then(Value::as_int), Some(3));
    assert_eq!(
        unpacked.get("DataC").and_then(Value::as_str),
        Some("apple pie")
    );

    // Can construct from a {code, "message", data} for a type with OnCreateFrom
    // in its traits.
    let packed2 =
        PackingStatus::from_code_with_message_and_data(PackingCodes::Fail, "*explosion*", &data);
    assert_eq!(packed2.code(), Some(PackingCodes::Fail));
    assert_eq!(packed2.message(), "*explosion*");
    // The C++ test serializes `packed` again here, not `packed2`. The port
    // does the same.
    let serialized = serialize_for_testing(&packed);
    let unpacked = as_dict(&serialized)
        .get("data")
        .and_then(Value::as_dict)
        .expect("data");
    assert_eq!(unpacked.len(), 3);
    assert_eq!(unpacked.get("DataA").and_then(Value::as_int), Some(7));
    assert_eq!(unpacked.get("DataB").and_then(Value::as_int), Some(3));
    assert_eq!(
        unpacked.get("DataC").and_then(Value::as_str),
        Some("apple pie")
    );

    let root = NormalStatus::from_code(ZeroValueCodes::Foo);
    let derived = PackingStatus::from_code_with_cause(PackingCodes::Fail, root);
    let serialized = serialize_for_testing(&derived);
    let unpacked = as_dict(&serialized).get("cause").and_then(Value::as_dict);
    let unpacked = unpacked.expect("cause");
    assert_eq!(unpacked.len(), 5);
    assert_eq!(
        unpacked.get("code").and_then(Value::as_int),
        Some(i32::from(ZeroValueCodes::Foo.to_status_code()))
    );

    let root = NormalStatus::from_code(ZeroValueCodes::Foo);
    let derived = PackingStatus::from_code_with_message_and_cause(PackingCodes::Fail, "blah", root);
    let serialized = serialize_for_testing(&derived);
    assert_eq!(
        as_dict(&serialized).get("message").and_then(Value::as_str),
        Some("blah")
    );
    let unpacked = as_dict(&serialized).get("cause").and_then(Value::as_dict);
    let unpacked = unpacked.expect("cause");
    assert_eq!(unpacked.len(), 5);
    assert_eq!(
        unpacked.get("code").and_then(Value::as_int),
        Some(i32::from(ZeroValueCodes::Foo.to_status_code()))
    );
}

#[test]
fn static_ok_method_gives_correct_serialization() {
    let ok = NormalStatus::from(ok_status());
    let actual = serialize_for_testing(&ok);
    assert_eq!(actual.as_str(), Some("Ok"));
}

#[test]
fn single_layer_error() {
    let failed = fail_easily();
    let actual = serialize_for_testing(&failed);
    let actual_dict = as_dict(&actual);
    assert_eq!(actual_dict.len(), 5);
    assert_eq!(
        actual_dict.get("message").and_then(Value::as_str),
        Some("Message")
    );
    let stack = actual_dict
        .get("stack")
        .and_then(Value::as_list)
        .expect("stack");
    assert_eq!(stack.len(), 1);
    assert!(actual_dict.get("cause").is_none());
    assert_eq!(
        actual_dict
            .get("data")
            .and_then(Value::as_dict)
            .expect("data")
            .len(),
        0
    );

    let frame = as_dict(&stack[0]);
    assert_eq!(frame.len(), 2); // line and file

    // This is a bit fragile, since it depends on the file layout. Just check
    // that it is somewhere in the `fail_easily` function.
    let line = frame.get("line").and_then(Value::as_int).unwrap_or(-1);
    assert!(line > LOWER_LINE_LIMIT);
    assert!(line < UPPER_LINE_LIMIT);
    let file = frame.get("file").and_then(Value::as_str).expect("file");
    assert!(file.contains("status_tests.rs"), "file is {file}");
}

#[test]
fn multiple_error_layer() {
    let failed = fail_recursively(3);
    let actual = serialize_for_testing(&failed);
    let actual_dict = as_dict(&actual);
    assert_eq!(actual_dict.len(), 5);
    assert_eq!(
        actual_dict.get("message").and_then(Value::as_str),
        Some("Message")
    );
    let stack = actual_dict
        .get("stack")
        .and_then(Value::as_list)
        .expect("stack");
    assert_eq!(stack.len(), 4);
    assert!(actual_dict.get("cause").is_none());
    assert_eq!(
        actual_dict
            .get("data")
            .and_then(Value::as_dict)
            .expect("data")
            .len(),
        0
    );
    assert_eq!(as_dict(&stack[0]).len(), 2); // line and file
}

#[test]
fn can_have_data() {
    let failed = fail_with_data("example", "data");
    let actual = serialize_for_testing(&failed);
    let actual_dict = as_dict(&actual);
    assert_eq!(actual_dict.len(), 5);
    assert_eq!(
        actual_dict.get("message").and_then(Value::as_str),
        Some("Message")
    );
    let stack = actual_dict
        .get("stack")
        .and_then(Value::as_list)
        .expect("stack");
    assert_eq!(stack.len(), 1);
    assert!(actual_dict.get("cause").is_none());
    let data = actual_dict
        .get("data")
        .and_then(Value::as_dict)
        .expect("data");
    assert_eq!(data.len(), 1);
    assert_eq!(as_dict(&stack[0]).len(), 2); // line and file

    assert_eq!(data.get("example").and_then(Value::as_str), Some("data"));
}

#[test]
fn can_use_custom_serializer() {
    let failed = fail_with_data("example", UselessThingToBeSerialized { name: "F" });
    let actual = serialize_for_testing(&failed);
    let actual_dict = as_dict(&actual);
    assert_eq!(actual_dict.len(), 5);
    assert_eq!(
        actual_dict.get("message").and_then(Value::as_str),
        Some("Message")
    );
    let stack = actual_dict
        .get("stack")
        .and_then(Value::as_list)
        .expect("stack");
    assert_eq!(stack.len(), 1);
    assert!(actual_dict.get("cause").is_none());
    let data = actual_dict
        .get("data")
        .and_then(Value::as_dict)
        .expect("data");
    assert_eq!(data.len(), 1);
    assert_eq!(as_dict(&stack[0]).len(), 2); // line and file

    assert_eq!(data.get("example").and_then(Value::as_str), Some("F"));
}

#[test]
fn caused_by_has_vector() {
    let causal = fail_with_cause();
    let actual = serialize_for_testing(&causal);
    let actual_dict = as_dict(&actual);
    assert_eq!(actual_dict.len(), 6);
    assert_eq!(
        actual_dict.get("message").and_then(Value::as_str),
        Some("Message")
    );
    assert_eq!(
        actual_dict
            .get("stack")
            .and_then(Value::as_list)
            .expect("stack")
            .len(),
        1
    );
    assert_eq!(
        actual_dict
            .get("data")
            .and_then(Value::as_dict)
            .expect("data")
            .len(),
        0
    );
    assert!(actual_dict.get("cause").is_some());

    let nested = actual_dict.get("cause").and_then(Value::as_dict);
    let nested = nested.expect("cause");
    assert_eq!(nested.len(), 5);
    assert_eq!(
        nested.get("message").and_then(Value::as_str),
        Some("Message")
    );
    assert_eq!(
        nested
            .get("stack")
            .and_then(Value::as_list)
            .expect("stack")
            .len(),
        1
    );
    assert!(nested.get("cause").is_none());
    assert_eq!(
        nested
            .get("data")
            .and_then(Value::as_dict)
            .expect("data")
            .len(),
        0
    );
}

#[test]
fn caused_by_can_assign_copy() {
    let causal = fail_with_cause();
    let copy_causal = causal.clone();
    let causal_serialized = serialize_for_testing(&causal);
    let copy_causal_serialized = serialize_for_testing(&copy_causal);

    let original = as_dict(&causal_serialized)
        .get("cause")
        .and_then(Value::as_dict)
        .expect("cause");
    assert_eq!(original.len(), 5);
    assert_eq!(
        original.get("message").and_then(Value::as_str),
        Some("Message")
    );
    assert_eq!(
        original
            .get("stack")
            .and_then(Value::as_list)
            .expect("stack")
            .len(),
        1
    );
    assert!(original.get("cause").is_none());
    assert_eq!(
        original
            .get("data")
            .and_then(Value::as_dict)
            .expect("data")
            .len(),
        0
    );

    let copied = as_dict(&copy_causal_serialized)
        .get("cause")
        .and_then(Value::as_dict)
        .expect("cause");
    assert_eq!(copied.len(), 5);
    assert_eq!(
        copied.get("message").and_then(Value::as_str),
        Some("Message")
    );
    assert_eq!(
        copied
            .get("stack")
            .and_then(Value::as_list)
            .expect("stack")
            .len(),
        1
    );
    assert!(copied.get("cause").is_none());
    assert_eq!(
        copied
            .get("data")
            .and_then(Value::as_dict)
            .expect("data")
            .len(),
        0
    );
}

#[test]
fn can_copy_easily() {
    let failed = fail_easily();
    let with_data = do_something_give_it_back(failed.clone());

    let actual = serialize_for_testing(&failed);
    let actual_dict = as_dict(&actual);
    assert_eq!(actual_dict.len(), 5);
    assert_eq!(
        actual_dict.get("message").and_then(Value::as_str),
        Some("Message")
    );
    assert_eq!(
        actual_dict
            .get("stack")
            .and_then(Value::as_list)
            .expect("stack")
            .len(),
        1
    );
    assert!(actual_dict.get("cause").is_none());
    assert_eq!(
        actual_dict
            .get("data")
            .and_then(Value::as_dict)
            .expect("data")
            .len(),
        0
    );

    // The C++ test checks `actual_dict` again after it assigns `actual`. The
    // reference sees the new value, so this checks the new serialization.
    let actual = serialize_for_testing(&with_data);
    let actual_dict = as_dict(&actual);
    assert_eq!(actual_dict.len(), 5);
    assert_eq!(
        actual_dict.get("message").and_then(Value::as_str),
        Some("Message")
    );
    assert_eq!(
        actual_dict
            .get("stack")
            .and_then(Value::as_list)
            .expect("stack")
            .len(),
        1
    );
    assert!(actual_dict.get("cause").is_none());
    assert_eq!(
        actual_dict
            .get("data")
            .and_then(Value::as_dict)
            .expect("data")
            .len(),
        1
    );
}

#[test]
fn okayness() {
    assert!(!TypedStatus::<ZeroValueOkTypeTraits>::from_code(ZeroValueCodes::Foo).is_ok());
    assert!(TypedStatus::<ZeroValueOkTypeTraits>::from_code(ZeroValueCodes::Ok).is_ok());

    assert!(!TypedStatus::<NonZeroOkTypeTraits>::from_code(NonZeroOkCodes::Foo).is_ok());
    assert!(TypedStatus::<NonZeroOkTypeTraits>::from_code(NonZeroOkCodes::Ok).is_ok());
}

#[test]
fn must_have_ok_or_helper_method() {
    assert_eq!(NoOkStatusTypeTraits::ok_enum_value(), None);
    assert!(!has_ok_enum_value::<NoOkStatusTypeTraits>());

    assert_eq!(
        ZeroValueOkTypeTraits::ok_enum_value(),
        Some(ZeroValueCodes::Ok)
    );
    assert!(has_ok_enum_value::<ZeroValueOkTypeTraits>());

    assert_eq!(CustomDefaultValue::ok_enum_value(), Some(NoOkCodes::Foo));
}

#[test]
fn ok_status_initializes_to_ok() {
    // Construction from the value of OkStatus() gives `Ok`, for any status
    // traits that have an OK code.
    assert_eq!(
        NormalStatus::from(ok_status()).code(),
        Some(ZeroValueCodes::Ok)
    );
    assert_eq!(
        TypedStatus::<NonZeroOkTypeTraits>::from(ok_status()).code(),
        Some(NonZeroOkCodes::Ok)
    );
}

#[test]
fn pack_extra_data_is_scaled() {
    let mut info = StatusData::new("UKMSerializerCode", 0, "");
    assert_eq!(pack_extra_data_for_test(&info), 0);
    info.data
        .insert("might_exist_key".to_owned(), Value::Int(2));
    assert_eq!(pack_extra_data_for_test(&info), 154);
    let _ = TraitsWithCustomUkmSerializer::group();
}

#[test]
fn readable_code_name_is_used_in_group_and_code() {
    assert_eq!(
        render_group_and_code::<TraitsWithDefaultNamedMessage>(NamedCodes::Fail2),
        "GroupWithDefaultNames::Failure2"
    );
    assert_eq!(
        render_group_and_code::<ZeroValueOkTypeTraits>(ZeroValueCodes::Foo),
        "ZeroValueOkTypeTraits::1"
    );
}

#[test]
fn equals_code_compares_codes_only() {
    let failed = fail_with_data("example", "data");
    assert!(failed.equals_code(ZeroValueCodes::Foo));
    assert!(!failed.equals_code(ZeroValueCodes::Bar));
    assert!(code_equals_status(ZeroValueCodes::Foo, &failed));
    assert_eq!(failed, fail_easily());
    assert_ne!(failed, NormalStatus::from_code(ZeroValueCodes::Bar));
}
