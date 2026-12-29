// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `media/base/status.h` and `status.cc`.
//!
//! `TypedStatus<T>` is an error or a success, with a code from an enum that the
//! traits `T` define. An error keeps a group name, a message, a stack of
//! locations, data, and an optional cause.
//!
//! The C++ template takes a traits struct. Here the traits are a Rust trait,
//! [`TypedStatusTraits`], and the code enum implements [`StatusCodes`]. Data
//! that is attached to an error is converted with `Into<Value>`, as
//! `media_serialize` does in `media-base-s2`. The `OnCreateFrom` hook of the
//! C++ traits is the trait [`OnCreateFrom`].
//!
//! The source location of the C++ `base::Location` is `std::panic::Location`.
//! The C++ default argument `FROM_HERE` is `#[track_caller]` here, so the
//! location is the caller's. The `_at` functions take an explicit location.

use chromium_base::value::{Dict, List, Value};
use media_base_s2::media_serializers_base::media_serialize;
use std::fmt;
use std::marker::PhantomData;
use std::panic::Location;

/// The numeric type of a code. The C++ `StatusCodeType`.
pub type StatusCodeType = u16;

/// The name of a group of codes. The C++ `StatusGroupType` is a
/// `std::string_view`.
pub type StatusGroupType = &'static str;

/// The keys of a serialized status. The C++ `StatusConstants`.
pub struct StatusConstants;

impl StatusConstants {
    pub const CODE_KEY: &'static str = "code";
    pub const GROUP_KEY: &'static str = "group";
    pub const MSG_KEY: &'static str = "message";
    pub const STACK_KEY: &'static str = "stack";
    pub const DATA_KEY: &'static str = "data";
    pub const CAUSE_KEY: &'static str = "cause";
    pub const FILE_KEY: &'static str = "file";
    pub const LINE_KEY: &'static str = "line";
}

/// An enum of codes for a [`TypedStatusTraits`]. Each code has a numeric value
/// of type [`StatusCodeType`], as the C++ enums `enum class Codes :
/// StatusCodeType` have.
pub trait StatusCodes: Copy + Eq + fmt::Debug {
    /// The numeric value of the code.
    fn to_status_code(self) -> StatusCodeType;

    /// The code with the numeric value `value`, or `None` if there is none.
    fn from_status_code(value: StatusCodeType) -> Option<Self>;
}

/// The traits of a status type. The C++ `TypedStatus<T>` takes a struct with a
/// `Codes` enum, a `Group()` and, optionally, an `OkEnumValue()` and a
/// `ReadableCodeName()`.
pub trait TypedStatusTraits: 'static {
    /// The codes of this status type.
    type Codes: StatusCodes;

    /// The name of the group. Errors print as `group::code`.
    fn group() -> StatusGroupType;

    /// The code that means success. The C++ `OkEnumValue()`, or `Codes::kOk` if
    /// that exists. `None` if the traits have no OK code.
    fn ok_enum_value() -> Option<Self::Codes> {
        None
    }

    /// The readable name of a code, used instead of its number in messages.
    /// The C++ `ReadableCodeName()`. `None` if the traits do not have one.
    fn readable_code_name(_code: Self::Codes) -> Option<&'static str> {
        None
    }
}

/// The hook that turns data into an error. The C++ `T::OnCreateFrom(TypedStatus<T>*,
/// const D&)`. It is what makes `TypedStatus<T>` constructible from `D`.
pub trait OnCreateFrom<D>: TypedStatusTraits + Sized {
    /// Adds the data of `data` to `status`, with `status.set_data` or similar.
    fn on_create_from(status: &mut TypedStatus<Self>, data: &D);
}

/// Returns true if `code` is the OK code of the traits `T`. The C++
/// `StatusTraitsHelper<T>::IsOk`.
pub fn is_ok_code<T: TypedStatusTraits>(code: T::Codes) -> bool {
    T::ok_enum_value() == Some(code)
}

/// Returns true if the traits `T` have an OK code. The C++
/// `StatusTraitsHelper<T>::HasOkEnumValue`.
pub fn has_ok_enum_value<T: TypedStatusTraits>() -> bool {
    T::ok_enum_value().is_some()
}

/// Returns the group and the code of `code`, such as `Group::Name` or
/// `Group::5`. The C++ `StatusTraitsHelper<T>::RenderGroupAndCode`.
pub fn render_group_and_code<T: TypedStatusTraits>(code: T::Codes) -> String {
    match T::readable_code_name(code) {
        Some(name) => format!("{}::{}", T::group(), name),
        None => format!("{}::{}", T::group(), code.to_status_code()),
    }
}

/// The data of an error. The C++ `internal::StatusData`.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct StatusData {
    /// The enum group, as `StatusGroupType`.
    pub group: String,
    /// The entry in the enum, as `StatusCodeType`.
    pub code: StatusCodeType,
    /// The current error message.
    pub message: String,
    /// The stack frames: one dictionary with the file and line of each
    /// location, the innermost first.
    pub frames: List,
    /// The error that caused this one. It helps debugging, and it can be a
    /// chain of causes.
    pub cause: Option<Box<StatusData>>,
    /// The data attached to the error.
    pub data: Dict,
}

impl StatusData {
    /// The C++ three-argument constructor: the data is an empty dictionary.
    pub fn new(group: impl Into<String>, code: StatusCodeType, message: impl Into<String>) -> Self {
        Self {
            group: group.into(),
            code,
            message: message.into(),
            frames: List::new(),
            cause: None,
            data: Dict::new(),
        }
    }

    /// Adds `location` to the stack frames, as the innermost-last entry.
    pub fn add_location(&mut self, location: &Location<'_>) {
        self.frames.push(location_to_value(location));
    }
}

/// The serialized form of a `base::Location`: its file and line. The same as
/// `MediaSerializer<base::Location>` in `media/base/media_serializers.h`, which
/// is in another slice. The file is never missing for `std::panic::Location`.
fn location_to_value(location: &Location<'_>) -> Value {
    let mut result = Dict::new();
    result.insert(
        StatusConstants::FILE_KEY.to_owned(),
        Value::String(location.file().to_owned()),
    );
    result.insert(
        StatusConstants::LINE_KEY.to_owned(),
        Value::Int(i32::try_from(location.line()).unwrap_or(i32::MAX)),
    );
    Value::Dict(result)
}

/// The serialized form of a `StatusData`, the same as the
/// `MediaSerializer<StatusData>` in `media/base/media_serializers.h`.
pub fn status_data_to_value(status: &StatusData) -> Value {
    let mut result = Dict::new();
    result.insert(
        StatusConstants::CODE_KEY.to_owned(),
        Value::Int(i32::from(status.code)),
    );
    result.insert(
        StatusConstants::GROUP_KEY.to_owned(),
        Value::String(status.group.clone()),
    );
    result.insert(
        StatusConstants::MSG_KEY.to_owned(),
        Value::String(status.message.clone()),
    );
    result.insert(
        StatusConstants::STACK_KEY.to_owned(),
        Value::List(status.frames.clone()),
    );
    result.insert(
        StatusConstants::DATA_KEY.to_owned(),
        Value::Dict(status.data.clone()),
    );
    if let Some(cause) = &status.cause {
        result.insert(
            StatusConstants::CAUSE_KEY.to_owned(),
            status_data_to_value(cause),
        );
    }
    Value::Dict(result)
}

/// The helper that converts to an OK status. The C++
/// `internal::OkStatusImplicitConstructionHelper`. Make it with [`ok_status`].
#[derive(Clone, Copy, Default, PartialEq, Eq)]
pub struct OkStatusImplicitConstructionHelper;

impl fmt::Debug for OkStatusImplicitConstructionHelper {
    /// The C++ `operator<<` writes "kOk".
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("kOk")
    }
}

/// `OkStatus()`: a value that converts to an OK status of any type.
pub fn ok_status() -> OkStatusImplicitConstructionHelper {
    OkStatusImplicitConstructionHelper
}

/// `TypedStatus<T>`: a status with the codes of `T`. An OK status has no data.
/// Any other status has a [`StatusData`].
pub struct TypedStatus<T> {
    data: Option<Box<StatusData>>,
    traits: PhantomData<fn() -> T>,
}

impl<T> Default for TypedStatus<T> {
    /// The C++ default constructor, which has no data. It is an OK status.
    fn default() -> Self {
        Self {
            data: None,
            traits: PhantomData,
        }
    }
}

impl<T> Clone for TypedStatus<T> {
    /// A deep copy of the data and the causes.
    fn clone(&self) -> Self {
        Self {
            data: self.data.clone(),
            traits: PhantomData,
        }
    }
}

impl<T> fmt::Debug for TypedStatus<T> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("TypedStatus")
            .field("data", &self.data)
            .finish()
    }
}

impl<T> From<OkStatusImplicitConstructionHelper> for TypedStatus<T> {
    /// The C++ `TypedStatus(OkStatusImplicitConstructionHelper)`.
    fn from(_: OkStatusImplicitConstructionHelper) -> Self {
        Self::default()
    }
}

impl<T: TypedStatusTraits> TypedStatus<T> {
    /// Makes a status with the code `code`, at the caller's location. The
    /// OK code makes a status without data. Any other code makes a status with
    /// the group, the code and the location, and no message.
    #[track_caller]
    pub fn from_code(code: T::Codes) -> Self {
        Self::from_code_at(code, Location::caller())
    }

    /// Makes a status with the code `code`, and the location `location`. See
    /// [`TypedStatus::from_code`].
    pub fn from_code_at(code: T::Codes, location: &Location<'_>) -> Self {
        if T::ok_enum_value() == Some(code) {
            return Self::default();
        }
        let mut data = StatusData::new(render_group_and_code::<T>(code), code.to_status_code(), "");
        data.add_location(location);
        Self {
            data: Some(Box::new(data)),
            traits: PhantomData,
        }
    }

    /// Makes an error with the code `code`, a message and the location of the
    /// caller. `code` must not be the OK code. The C++ `NonOkCode` checks this
    /// at compile time. Here it is checked in debug builds only.
    #[track_caller]
    pub fn from_code_with_message(code: T::Codes, message: impl Into<String>) -> Self {
        Self::from_code_with_message_at(code, message, Location::caller())
    }

    /// Makes an error with the code `code`, a message and the location
    /// `location`. See [`TypedStatus::from_code_with_message`].
    pub fn from_code_with_message_at(
        code: T::Codes,
        message: impl Into<String>,
        location: &Location<'_>,
    ) -> Self {
        debug_assert!(
            !is_ok_code::<T>(code),
            "An OK status may not have a message"
        );
        let mut data = StatusData::new(
            render_group_and_code::<T>(code),
            code.to_status_code(),
            message,
        );
        data.add_location(location);
        Self {
            data: Some(Box::new(data)),
            traits: PhantomData,
        }
    }

    /// Makes an error with the code `code` and the data `data`, which the
    /// `OnCreateFrom` hook of `T` adds. The message is empty.
    #[track_caller]
    pub fn from_code_with_data<D>(code: T::Codes, data: &D) -> Self
    where
        T: OnCreateFrom<D>,
    {
        Self::from_code_with_message_and_data(code, "", data)
    }

    /// Makes an error with the code `code`, a message and the data `data`, which
    /// the `OnCreateFrom` hook of `T` adds.
    #[track_caller]
    pub fn from_code_with_message_and_data<D>(
        code: T::Codes,
        message: impl Into<String>,
        data: &D,
    ) -> Self
    where
        T: OnCreateFrom<D>,
    {
        let mut status = Self::from_code_with_message_at(code, message, Location::caller());
        T::on_create_from(&mut status, data);
        status
    }

    /// Makes an error with the code `code`, whose cause is `cause`. The cause
    /// can have other traits.
    #[track_caller]
    pub fn from_code_with_cause<O: TypedStatusTraits>(
        code: T::Codes,
        cause: TypedStatus<O>,
    ) -> Self {
        Self::from_code_with_message_and_cause(code, "", cause)
    }

    /// Makes an error with the code `code`, a message and the cause `cause`.
    #[track_caller]
    pub fn from_code_with_message_and_cause<O: TypedStatusTraits>(
        code: T::Codes,
        message: impl Into<String>,
        cause: TypedStatus<O>,
    ) -> Self {
        let mut status = Self::from_code_with_message_at(code, message, Location::caller());
        status.set_cause(cause);
        status
    }

    /// Makes an error with the code `code`, a message, and the data `data`
    /// stored under the key `data_name`. The data is serialized with
    /// `media_serialize`.
    #[track_caller]
    pub fn from_code_with_named_data(
        code: T::Codes,
        message: impl Into<String>,
        data_name: impl Into<String>,
        data: impl Into<Value>,
    ) -> Self {
        let mut status = Self::from_code_with_message_at(code, message, Location::caller());
        status.set_data(data_name, data);
        status
    }

    /// Returns true if this is an OK status, which has no data.
    pub fn is_ok(&self) -> bool {
        self.data.is_none()
    }

    /// Returns the code. An OK status returns the OK code of the traits, and
    /// `None` if the traits have none. A stored number that is not a code of
    /// `T` also gives `None`.
    pub fn code(&self) -> Option<T::Codes> {
        match &self.data {
            None => T::ok_enum_value(),
            Some(data) => T::Codes::from_status_code(data.code),
        }
    }

    /// Returns the message. An OK status has no message, and `""` is returned.
    /// The C++ code reads the message of a null status here, which is a bug
    /// there. In debug builds this asserts.
    pub fn message(&self) -> &str {
        debug_assert!(self.data.is_some(), "message() of an OK status");
        self.data.as_ref().map_or("", |data| data.message.as_str())
    }

    /// Adds the caller's location to the stack. This is not needed at every
    /// place the status passes, but it helps where the path is unclear. It
    /// fails on an OK status, which in debug builds asserts.
    #[track_caller]
    pub fn add_here(self) -> Self {
        self.add_here_at(Location::caller())
    }

    /// Adds `location` to the stack. See [`TypedStatus::add_here`].
    pub fn add_here_at(mut self, location: &Location<'_>) -> Self {
        debug_assert!(self.data.is_some(), "add_here() of an OK status");
        if let Some(data) = self.data.as_mut() {
            data.add_location(location);
        }
        self
    }

    /// Adds the data `value` under `key`. Any data with the same key is
    /// replaced. It fails on an OK status, which in debug builds asserts.
    pub fn with_data(mut self, key: impl Into<String>, value: impl Into<Value>) -> Self {
        self.set_data(key, value);
        self
    }

    /// Adds the data `value` under `key`, as [`TypedStatus::with_data`] does,
    /// on a status that is not consumed.
    pub fn set_data(&mut self, key: impl Into<String>, value: impl Into<Value>) {
        debug_assert!(self.data.is_some(), "with_data() of an OK status");
        if let Some(data) = self.data.as_mut() {
            data.data.insert(key.into(), media_serialize(value));
        }
    }

    /// Adds `cause` as the error that triggered this one. It fails on an OK
    /// status, which in debug builds asserts.
    pub fn add_cause<O: TypedStatusTraits>(mut self, cause: TypedStatus<O>) -> Self {
        self.set_cause(cause);
        self
    }

    /// Sets `cause` as the error that triggered this one, on a status that is
    /// not consumed.
    pub fn set_cause<O: TypedStatusTraits>(&mut self, cause: TypedStatus<O>) {
        debug_assert!(self.data.is_some() && cause.data.is_some());
        if let Some(data) = self.data.as_mut() {
            data.cause = cause.data;
        }
    }
}

impl<T: TypedStatusTraits> PartialEq for TypedStatus<T> {
    /// Two statuses are equal if their codes are equal. The data is not
    /// compared, as in the C++ `operator==`.
    fn eq(&self, other: &Self) -> bool {
        other.code() == self.code()
    }
}

impl<T: TypedStatusTraits> TypedStatus<T> {
    /// True if the code of this status is `code`. The C++ `operator==(Codes)`.
    pub fn equals_code(&self, code: T::Codes) -> bool {
        self.code() == Some(code)
    }
}

/// The C++ `operator==(Codes, const TypedStatus<T>&)`. It is the same as
/// [`TypedStatus::equals_code`], with the arguments in the other order.
pub fn code_equals_status<T: TypedStatusTraits>(code: T::Codes, status: &TypedStatus<T>) -> bool {
    status.equals_code(code)
}

// The tests are in `status_tests.rs`.
#[cfg(test)]
#[path = "status_tests.rs"]
mod tests;
