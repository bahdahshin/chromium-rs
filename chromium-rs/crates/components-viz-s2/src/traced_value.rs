// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/viz/common/traced_value.{h,cc}`.
//!
//! `base::trace_event::TracedValue` is not in any crate. The functions write
//! into a `chromium_base::value` list or dictionary instead: a dictionary
//! where the C++ calls `BeginDictionary`, and a list where it appends.

use chromium_base::value::{Dict, List, Value};

/// `viz::TracedValue::Id`: an object address, used as a trace id. The address
/// is not dereferenced.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TracedValueId {
    value: usize,
}

impl TracedValueId {
    /// `Id(const void* ptr)`. Pass the address of the object, for example
    /// `ptr as *const () as usize`.
    pub fn new(address: usize) -> Self {
        Self { value: address }
    }
}

/// `viz::TracedValue`: helpers that write object references into trace
/// arguments.
pub struct TracedValue;

/// The `id_ref` dictionary of an object: `{"id_ref": "0x..."}`.
fn id_ref(id: TracedValueId) -> Dict {
    Dict::from([(
        "id_ref".to_string(),
        Value::String(format!("0x{:x}", id.value)),
    )])
}

impl TracedValue {
    /// `AppendIDRef`: appends `{"id_ref": "0x..."}` to the list.
    pub fn append_id_ref(id: TracedValueId, state: &mut List) {
        state.push(Value::Dict(id_ref(id)));
    }

    /// `SetIDRef`: sets `name` to `{"id_ref": "0x..."}` in the dictionary.
    pub fn set_id_ref(id: TracedValueId, state: &mut Dict, name: &str) {
        state.insert(name.to_string(), Value::Dict(id_ref(id)));
    }

    /// `MakeDictIntoImplicitSnapshot`: sets `id` to `"object_name/0x..."`.
    pub fn make_dict_into_implicit_snapshot(dict: &mut Dict, object_name: &str, id: TracedValueId) {
        dict.insert(
            "id".to_string(),
            Value::String(format!("{object_name}/0x{:x}", id.value)),
        );
    }

    /// `MakeDictIntoImplicitSnapshotWithCategory`: sets `cat`, then makes an
    /// implicit snapshot.
    pub fn make_dict_into_implicit_snapshot_with_category(
        category: &str,
        dict: &mut Dict,
        object_name: &str,
        id: TracedValueId,
    ) {
        dict.insert("cat".to_string(), Value::String(category.to_string()));
        Self::make_dict_into_implicit_snapshot(dict, object_name, id);
    }

    /// The overload of `MakeDictIntoImplicitSnapshotWithCategory` with a base
    /// type: sets `cat` and `base_type`, then makes an implicit snapshot.
    pub fn make_dict_into_implicit_snapshot_with_category_and_base_type(
        category: &str,
        dict: &mut Dict,
        object_base_type_name: &str,
        object_name: &str,
        id: TracedValueId,
    ) {
        dict.insert("cat".to_string(), Value::String(category.to_string()));
        dict.insert(
            "base_type".to_string(),
            Value::String(object_base_type_name.to_string()),
        );
        Self::make_dict_into_implicit_snapshot(dict, object_name, id);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn append_id_ref_adds_a_dictionary() {
        let mut list = List::new();
        TracedValue::append_id_ref(TracedValueId::new(0x1f), &mut list);
        assert_eq!(
            list,
            vec![Value::Dict(Dict::from([(
                "id_ref".to_string(),
                Value::from("0x1f")
            )]))]
        );
    }

    #[test]
    fn set_id_ref_sets_a_named_dictionary() {
        let mut dict = Dict::new();
        TracedValue::set_id_ref(TracedValueId::new(255), &mut dict, "surface");
        assert_eq!(
            dict.get("surface"),
            Some(&Value::Dict(Dict::from([(
                "id_ref".to_string(),
                Value::from("0xff")
            )])))
        );
    }

    #[test]
    fn implicit_snapshots() {
        let id = TracedValueId::new(0x10);

        let mut dict = Dict::new();
        TracedValue::make_dict_into_implicit_snapshot(&mut dict, "Surface", id);
        assert_eq!(dict.get("id"), Some(&Value::from("Surface/0x10")));
        assert!(!dict.contains_key("cat"));

        let mut dict = Dict::new();
        TracedValue::make_dict_into_implicit_snapshot_with_category(
            "viz", &mut dict, "Surface", id,
        );
        assert_eq!(dict.get("cat"), Some(&Value::from("viz")));
        assert_eq!(dict.get("id"), Some(&Value::from("Surface/0x10")));
        assert!(!dict.contains_key("base_type"));

        let mut dict = Dict::new();
        TracedValue::make_dict_into_implicit_snapshot_with_category_and_base_type(
            "viz", &mut dict, "Base", "Surface", id,
        );
        assert_eq!(dict.get("cat"), Some(&Value::from("viz")));
        assert_eq!(dict.get("base_type"), Some(&Value::from("Base")));
        assert_eq!(dict.get("id"), Some(&Value::from("Surface/0x10")));
    }
}
