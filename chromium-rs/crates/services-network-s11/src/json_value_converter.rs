// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `base/json/json_value_converter.{h,cc}`.
//!
//! `JSONValueConverter` converts a JSON value into a struct. A struct registers
//! its fields once, with [`RegisterJsonConverter::register_json_converter`]
//! (the C++ `RegisterJSONConverter`). Each field has a non-capturing accessor
//! `fn(&mut S) -> &mut F`, which takes the place of the C++ member pointer.
//!
//! Differences from the C++:
//! - The C++ `RegisterStringField` is overloaded for `std::string` and
//!   `std::u16string`. Here the two are `register_string_field` and
//!   `register_u16string_field`. `std::u16string` is [`U16String`], a `Vec<u16>`
//!   of UTF-16 code units.
//! - The C++ `RegisterRepeated*` functions take `std::vector<std::unique_ptr<T>>`.
//!   Here the element is a `Box<T>`, so the vector is `Vec<Box<T>>`.
//! - The C++ `Convert` overloads for `base::Value` and `base::DictValue` are
//!   `convert` and `convert_dict`.
//! - The C++ `DVLOG` messages are not written.
//! - The C++ null checks for `field` in `BasicValueConverter` have no Rust
//!   counterpart: a Rust field is always a reference.
//! - `FieldConverter` stores the field path itself, which the C++ base class
//!   `FieldConverterBase` does.
//! - Value strings are `String`s, so the `std::string_view` arguments are
//!   `&str`. JSON strings read by `chromium_base::value` are always valid UTF-8.

use std::marker::PhantomData;

use chromium_base::value::{Dict, Value};

/// C++ `std::u16string`: UTF-16 code units.
pub type U16String = Vec<u16>;

/// A struct that has a JSON converter, the C++ requirement of the template
/// argument of `JSONValueConverter`: a static `RegisterJSONConverter` method.
pub trait RegisterJsonConverter: Sized + 'static {
    /// C++ `StructType::RegisterJSONConverter`. Registers the fields of the
    /// struct with `converter`.
    fn register_json_converter(converter: &mut JsonValueConverter<Self>);
}

/// C++ `internal::ValueConverter<FieldType>`: converts one value into a field.
pub trait ValueConverter<F> {
    /// Returns false if `value` is not the expected structure. `field` may be
    /// modified even then.
    fn convert(&self, value: &Value, field: &mut F) -> bool;
}

/// The types that `BasicValueConverter` converts: `int`, `std::string`,
/// `std::u16string`, `double` and `bool`. Each implementation is the C++
/// `BasicValueConverter<T>::Convert` of one specialization.
pub trait BasicValue: Default + Sized {
    /// C++ `BasicValueConverter<T>::Convert`.
    fn convert_basic(value: &Value, field: &mut Self) -> bool;
}

impl BasicValue for i32 {
    /// C++ `BasicValueConverter<int>::Convert`: only an integer is accepted.
    fn convert_basic(value: &Value, field: &mut i32) -> bool {
        match value.as_int() {
            Some(number) => {
                *field = number;
                true
            }
            None => false,
        }
    }
}

impl BasicValue for String {
    /// C++ `BasicValueConverter<std::string>::Convert`: only a string is
    /// accepted.
    fn convert_basic(value: &Value, field: &mut String) -> bool {
        match value.as_str() {
            Some(text) => {
                *field = text.to_owned();
                true
            }
            None => false,
        }
    }
}

impl BasicValue for U16String {
    /// C++ `BasicValueConverter<std::u16string>::Convert`: only a string is
    /// accepted. It is converted from UTF-8 to UTF-16.
    fn convert_basic(value: &Value, field: &mut U16String) -> bool {
        match value.as_str() {
            Some(text) => {
                *field = text.encode_utf16().collect();
                true
            }
            None => false,
        }
    }
}

impl BasicValue for f64 {
    /// C++ `BasicValueConverter<double>::Convert`: a double or an integer is
    /// accepted. An integer is converted to a double.
    fn convert_basic(value: &Value, field: &mut f64) -> bool {
        match value.as_double() {
            Some(number) => {
                *field = number;
                true
            }
            None => false,
        }
    }
}

impl BasicValue for bool {
    /// C++ `BasicValueConverter<bool>::Convert`: only a boolean is accepted.
    fn convert_basic(value: &Value, field: &mut bool) -> bool {
        match value.as_bool() {
            Some(flag) => {
                *field = flag;
                true
            }
            None => false,
        }
    }
}

/// C++ `internal::FieldConverterBase<StructType>`: the converter of one field,
/// as the struct type sees it.
pub trait FieldConverterBase<S> {
    /// C++ `ConvertField`: converts `value` into the field of `obj`.
    fn convert_field(&self, value: &Value, obj: &mut S) -> bool;

    /// C++ `field_path`: the dotted path of the field in the JSON object.
    fn field_path(&self) -> &str;
}

/// C++ `internal::BasicValueConverter<T>`: converts with [`BasicValue`].
#[derive(Debug)]
pub struct BasicValueConverter<F>(PhantomData<fn(&mut F)>);

impl<F> BasicValueConverter<F> {
    /// C++ `BasicValueConverter()`.
    pub fn new() -> Self {
        Self(PhantomData)
    }
}

impl<F> Default for BasicValueConverter<F> {
    fn default() -> Self {
        Self::new()
    }
}

impl<F: BasicValue> ValueConverter<F> for BasicValueConverter<F> {
    fn convert(&self, value: &Value, field: &mut F) -> bool {
        F::convert_basic(value, field)
    }
}

/// C++ `internal::ValueFieldConverter<FieldType>`: converts with a function
/// that reads the whole value.
pub struct ValueFieldConverter<F> {
    convert_func: fn(&Value, &mut F) -> bool,
}

impl<F> ValueFieldConverter<F> {
    /// C++ `ValueFieldConverter(ConvertFunc)`.
    pub fn new(convert_func: fn(&Value, &mut F) -> bool) -> Self {
        Self { convert_func }
    }
}

impl<F> ValueConverter<F> for ValueFieldConverter<F> {
    fn convert(&self, value: &Value, field: &mut F) -> bool {
        (self.convert_func)(value, field)
    }
}

/// C++ `internal::CustomFieldConverter<FieldType>`: converts a JSON string
/// with a function. Other values are rejected.
pub struct CustomFieldConverter<F> {
    convert_func: fn(&str, &mut F) -> bool,
}

impl<F> CustomFieldConverter<F> {
    /// C++ `CustomFieldConverter(ConvertFunc)`.
    pub fn new(convert_func: fn(&str, &mut F) -> bool) -> Self {
        Self { convert_func }
    }
}

impl<F> ValueConverter<F> for CustomFieldConverter<F> {
    fn convert(&self, value: &Value, field: &mut F) -> bool {
        match value.as_str() {
            Some(text) => (self.convert_func)(text, field),
            None => false,
        }
    }
}

/// C++ `internal::NestedValueConverter<NestedType>`: converts a nested object
/// with its own registered fields.
pub struct NestedValueConverter<N: RegisterJsonConverter> {
    converter: JsonValueConverter<N>,
}

impl<N: RegisterJsonConverter> NestedValueConverter<N> {
    /// C++ `NestedValueConverter()`: registers the fields of `N`.
    pub fn new() -> Self {
        Self {
            converter: JsonValueConverter::new(),
        }
    }
}

impl<N: RegisterJsonConverter> Default for NestedValueConverter<N> {
    fn default() -> Self {
        Self::new()
    }
}

impl<N: RegisterJsonConverter> ValueConverter<N> for NestedValueConverter<N> {
    fn convert(&self, value: &Value, field: &mut N) -> bool {
        self.converter.convert(value, field)
    }
}

/// C++ `internal::RepeatedValueConverter<Element>`: converts a JSON list of
/// basic values. The list is appended to `field`.
pub struct RepeatedValueConverter<E: BasicValue> {
    basic_converter: BasicValueConverter<E>,
}

impl<E: BasicValue> RepeatedValueConverter<E> {
    /// C++ `RepeatedValueConverter()`.
    pub fn new() -> Self {
        Self {
            basic_converter: BasicValueConverter::new(),
        }
    }
}

impl<E: BasicValue> Default for RepeatedValueConverter<E> {
    fn default() -> Self {
        Self::new()
    }
}

// `Vec<Box<T>>` is the Rust form of `std::vector<std::unique_ptr<T>>`.
#[allow(clippy::vec_box)]
impl<E: BasicValue> ValueConverter<Vec<Box<E>>> for RepeatedValueConverter<E> {
    fn convert(&self, value: &Value, field: &mut Vec<Box<E>>) -> bool {
        let Some(list) = value.as_list() else {
            // The field is not a list.
            return false;
        };
        field.reserve(list.len());
        for element in list {
            let mut item = Box::<E>::default();
            if self.basic_converter.convert(element, &mut item) {
                field.push(item);
            } else {
                // The elements before this one stay in `field`, as in C++.
                return false;
            }
        }
        true
    }
}

/// C++ `internal::RepeatedMessageConverter<NestedType>`: converts a JSON list
/// of objects. The list is appended to `field`.
pub struct RepeatedMessageConverter<N: RegisterJsonConverter> {
    converter: JsonValueConverter<N>,
}

impl<N: RegisterJsonConverter> RepeatedMessageConverter<N> {
    /// C++ `RepeatedMessageConverter()`: registers the fields of `N`.
    pub fn new() -> Self {
        Self {
            converter: JsonValueConverter::new(),
        }
    }
}

impl<N: RegisterJsonConverter> Default for RepeatedMessageConverter<N> {
    fn default() -> Self {
        Self::new()
    }
}

#[allow(clippy::vec_box)]
impl<N: RegisterJsonConverter + Default> ValueConverter<Vec<Box<N>>>
    for RepeatedMessageConverter<N>
{
    fn convert(&self, value: &Value, field: &mut Vec<Box<N>>) -> bool {
        let Some(list) = value.as_list() else {
            return false;
        };
        field.reserve(list.len());
        for element in list {
            let mut nested = Box::<N>::default();
            if self.converter.convert(element, &mut nested) {
                field.push(nested);
            } else {
                return false;
            }
        }
        true
    }
}

/// C++ `internal::RepeatedCustomValueConverter<NestedType>`: converts a JSON
/// list with a function that reads each element. The list is appended to
/// `field`.
pub struct RepeatedCustomValueConverter<N> {
    convert_func: fn(&Value, &mut N) -> bool,
}

impl<N> RepeatedCustomValueConverter<N> {
    /// C++ `RepeatedCustomValueConverter(ConvertFunc)`.
    pub fn new(convert_func: fn(&Value, &mut N) -> bool) -> Self {
        Self { convert_func }
    }
}

#[allow(clippy::vec_box)]
impl<N: Default> ValueConverter<Vec<Box<N>>> for RepeatedCustomValueConverter<N> {
    fn convert(&self, value: &Value, field: &mut Vec<Box<N>>) -> bool {
        let Some(list) = value.as_list() else {
            return false;
        };
        field.reserve(list.len());
        for element in list {
            let mut nested = Box::<N>::default();
            if (self.convert_func)(element, &mut nested) {
                field.push(nested);
            } else {
                return false;
            }
        }
        true
    }
}

/// C++ `internal::FieldConverter<StructType, FieldType>`: the converter of one
/// field of `S`. The path is stored here, as `FieldConverterBase` stores it.
pub struct FieldConverter<S, F> {
    field_path: String,
    field_pointer: fn(&mut S) -> &mut F,
    value_converter: Box<dyn ValueConverter<F>>,
}

impl<S, F> FieldConverter<S, F> {
    /// C++ `FieldConverter(path, field, converter)`. `FieldConverterBase`
    /// takes the path in C++.
    pub fn new(
        path: &str,
        field: fn(&mut S) -> &mut F,
        converter: Box<dyn ValueConverter<F>>,
    ) -> Self {
        Self {
            field_path: path.to_owned(),
            field_pointer: field,
            value_converter: converter,
        }
    }
}

impl<S, F> FieldConverterBase<S> for FieldConverter<S, F> {
    fn convert_field(&self, value: &Value, dst: &mut S) -> bool {
        self.value_converter
            .convert(value, (self.field_pointer)(dst))
    }

    fn field_path(&self) -> &str {
        &self.field_path
    }
}

/// C++ `base::JSONValueConverter<StructType>`.
pub struct JsonValueConverter<S> {
    fields: Vec<Box<dyn FieldConverterBase<S>>>,
}

impl<S: RegisterJsonConverter> JsonValueConverter<S> {
    /// C++ `JSONValueConverter()`: calls `S::RegisterJSONConverter(this)`.
    pub fn new() -> Self {
        let mut converter = Self { fields: Vec::new() };
        S::register_json_converter(&mut converter);
        converter
    }
}

impl<S: RegisterJsonConverter> Default for JsonValueConverter<S> {
    fn default() -> Self {
        Self::new()
    }
}

impl<S: 'static> JsonValueConverter<S> {
    /// C++ `RegisterIntField`.
    pub fn register_int_field(&mut self, field_name: &str, field: fn(&mut S) -> &mut i32) {
        self.fields.push(Box::new(FieldConverter::new(
            field_name,
            field,
            Box::new(BasicValueConverter::<i32>::new()),
        )));
    }

    /// C++ `RegisterStringField` for `std::string`.
    pub fn register_string_field(&mut self, field_name: &str, field: fn(&mut S) -> &mut String) {
        self.fields.push(Box::new(FieldConverter::new(
            field_name,
            field,
            Box::new(BasicValueConverter::<String>::new()),
        )));
    }

    /// C++ `RegisterStringField` for `std::u16string`.
    pub fn register_u16string_field(
        &mut self,
        field_name: &str,
        field: fn(&mut S) -> &mut U16String,
    ) {
        self.fields.push(Box::new(FieldConverter::new(
            field_name,
            field,
            Box::new(BasicValueConverter::<U16String>::new()),
        )));
    }

    /// C++ `RegisterBoolField`.
    pub fn register_bool_field(&mut self, field_name: &str, field: fn(&mut S) -> &mut bool) {
        self.fields.push(Box::new(FieldConverter::new(
            field_name,
            field,
            Box::new(BasicValueConverter::<bool>::new()),
        )));
    }

    /// C++ `RegisterDoubleField`.
    pub fn register_double_field(&mut self, field_name: &str, field: fn(&mut S) -> &mut f64) {
        self.fields.push(Box::new(FieldConverter::new(
            field_name,
            field,
            Box::new(BasicValueConverter::<f64>::new()),
        )));
    }

    /// C++ `RegisterNestedField`.
    pub fn register_nested_field<N: RegisterJsonConverter>(
        &mut self,
        field_name: &str,
        field: fn(&mut S) -> &mut N,
    ) {
        self.fields.push(Box::new(FieldConverter::new(
            field_name,
            field,
            Box::new(NestedValueConverter::<N>::new()),
        )));
    }

    /// C++ `RegisterCustomField`: a string is converted with `convert_func`.
    pub fn register_custom_field<F: 'static>(
        &mut self,
        field_name: &str,
        field: fn(&mut S) -> &mut F,
        convert_func: fn(&str, &mut F) -> bool,
    ) {
        self.fields.push(Box::new(FieldConverter::new(
            field_name,
            field,
            Box::new(CustomFieldConverter::new(convert_func)),
        )));
    }

    /// C++ `RegisterCustomValueField`: the whole value is converted with
    /// `convert_func`.
    pub fn register_custom_value_field<F: 'static>(
        &mut self,
        field_name: &str,
        field: fn(&mut S) -> &mut F,
        convert_func: fn(&Value, &mut F) -> bool,
    ) {
        self.fields.push(Box::new(FieldConverter::new(
            field_name,
            field,
            Box::new(ValueFieldConverter::new(convert_func)),
        )));
    }

    /// C++ `RegisterRepeatedInt`.
    #[allow(clippy::vec_box)]
    pub fn register_repeated_int(
        &mut self,
        field_name: &str,
        field: fn(&mut S) -> &mut Vec<Box<i32>>,
    ) {
        self.fields.push(Box::new(FieldConverter::new(
            field_name,
            field,
            Box::new(RepeatedValueConverter::<i32>::new()),
        )));
    }

    /// C++ `RegisterRepeatedString` for `std::string`.
    #[allow(clippy::vec_box)]
    pub fn register_repeated_string(
        &mut self,
        field_name: &str,
        field: fn(&mut S) -> &mut Vec<Box<String>>,
    ) {
        self.fields.push(Box::new(FieldConverter::new(
            field_name,
            field,
            Box::new(RepeatedValueConverter::<String>::new()),
        )));
    }

    /// C++ `RegisterRepeatedString` for `std::u16string`.
    #[allow(clippy::vec_box)]
    pub fn register_repeated_u16string(
        &mut self,
        field_name: &str,
        field: fn(&mut S) -> &mut Vec<Box<U16String>>,
    ) {
        self.fields.push(Box::new(FieldConverter::new(
            field_name,
            field,
            Box::new(RepeatedValueConverter::<U16String>::new()),
        )));
    }

    /// C++ `RegisterRepeatedDouble`.
    #[allow(clippy::vec_box)]
    pub fn register_repeated_double(
        &mut self,
        field_name: &str,
        field: fn(&mut S) -> &mut Vec<Box<f64>>,
    ) {
        self.fields.push(Box::new(FieldConverter::new(
            field_name,
            field,
            Box::new(RepeatedValueConverter::<f64>::new()),
        )));
    }

    /// C++ `RegisterRepeatedBool`.
    #[allow(clippy::vec_box)]
    pub fn register_repeated_bool(
        &mut self,
        field_name: &str,
        field: fn(&mut S) -> &mut Vec<Box<bool>>,
    ) {
        self.fields.push(Box::new(FieldConverter::new(
            field_name,
            field,
            Box::new(RepeatedValueConverter::<bool>::new()),
        )));
    }

    /// C++ `RegisterRepeatedCustomValue`: each element is converted with
    /// `convert_func`.
    #[allow(clippy::vec_box)]
    pub fn register_repeated_custom_value<N: Default + 'static>(
        &mut self,
        field_name: &str,
        field: fn(&mut S) -> &mut Vec<Box<N>>,
        convert_func: fn(&Value, &mut N) -> bool,
    ) {
        self.fields.push(Box::new(FieldConverter::new(
            field_name,
            field,
            Box::new(RepeatedCustomValueConverter::new(convert_func)),
        )));
    }

    /// C++ `RegisterRepeatedMessage`: each element is an object with its own
    /// registered fields.
    #[allow(clippy::vec_box)]
    pub fn register_repeated_message<N: RegisterJsonConverter + Default>(
        &mut self,
        field_name: &str,
        field: fn(&mut S) -> &mut Vec<Box<N>>,
    ) {
        self.fields.push(Box::new(FieldConverter::new(
            field_name,
            field,
            Box::new(RepeatedMessageConverter::<N>::new()),
        )));
    }

    /// C++ `Convert(const base::Value&, StructType*)`. Returns false if
    /// `value` is not a dictionary, or if a field has the wrong type. Missing
    /// fields are not an error.
    pub fn convert(&self, value: &Value, output: &mut S) -> bool {
        match value.as_dict() {
            Some(dict) => self.convert_dict(dict, output),
            None => false,
        }
    }

    /// C++ `Convert(const base::DictValue&, StructType*)`. The fields are
    /// converted in the order they were registered. Stops at the first field
    /// that fails.
    pub fn convert_dict(&self, dict: &Dict, output: &mut S) -> bool {
        for field_converter in &self.fields {
            if let Some(field) = find_by_dotted_path(dict, field_converter.field_path()) {
                if !field_converter.convert_field(field, output) {
                    return false;
                }
            }
        }
        true
    }
}

/// C++ `base::DictValue::FindByDottedPath`: follows the keys of `path`, split at
/// each `.`. Each key but the last must name a dictionary. Returns `None` if a
/// key is missing or is not a dictionary.
fn find_by_dotted_path<'a>(dict: &'a Dict, path: &str) -> Option<&'a Value> {
    // The C++ `PathSplitter` ends the path after its last `.`, so a trailing
    // `.` adds no key: `a.` names `a`, and `a..` names `a` and an empty key.
    let path = path.strip_suffix('.').unwrap_or(path);
    let mut keys = path.split('.');
    let mut current_dict = dict;
    loop {
        let key = keys.next()?;
        let current_value = current_dict.get(key);
        if keys.clone().next().is_none() {
            return current_value;
        }
        current_dict = current_value?.as_dict()?;
    }
}

#[cfg(test)]
mod tests;
