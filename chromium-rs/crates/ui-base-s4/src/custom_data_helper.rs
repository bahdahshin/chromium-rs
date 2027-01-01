// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `ui/base/clipboard/custom_data_helper.{h,cc}`.
//!
//! The custom clipboard data is a pickle: a count, then pairs of UTF-16
//! strings. Strings are `Vec<u16>`, as `std::u16string` is, so that unpaired
//! surrogates survive.

use std::collections::HashMap;

use chromium_base::pickle::{Pickle, PickleIterator};

/// Reads the count of entries, then skips one UTF-16 string.
fn skip_string16(iter: &mut PickleIterator<'_>) -> bool {
    let Some(len) = iter.read_length() else {
        return false;
    };
    // Each unit is two bytes. `read_length` is not negative, so this fits.
    iter.read_bytes(len * 2).is_some()
}

/// Returns the custom data types, in the order of the pickle. On malformed
/// data, `types` is left as it was.
pub fn read_custom_data_types(data: &[u8], types: &mut Vec<Vec<u16>>) {
    let mut iter = PickleIterator::with_data(data);
    let Some(size) = iter.read_u32() else {
        return;
    };
    // Collect into a new vector, so that on failure `types` keeps its original
    // entries, as the C++ truncates it to the original size.
    let mut found = Vec::new();
    for _ in 0..size {
        let Some(name) = iter.read_string16() else {
            return;
        };
        if !skip_string16(&mut iter) {
            return;
        }
        found.push(name);
    }
    types.extend(found);
}

/// Returns the data of the first entry with `type_name`, or `None` if there is
/// no such entry or the data is malformed.
pub fn read_custom_data_for_type(data: &[u8], type_name: &[u16]) -> Option<Vec<u16>> {
    let mut iter = PickleIterator::with_data(data);
    let size = iter.read_u32()?;
    for _ in 0..size {
        let deserialized_type = iter.read_string16()?;
        if deserialized_type == type_name {
            return iter.read_string16();
        }
        if !skip_string16(&mut iter) {
            return None;
        }
    }
    None
}

/// Returns all entries, or `None` if the data is malformed. If a type occurs
/// twice, the first entry is kept.
pub fn read_custom_data_into_map(data: &[u8]) -> Option<HashMap<Vec<u16>, Vec<u16>>> {
    let mut iter = PickleIterator::with_data(data);
    let size = iter.read_u32()?;
    let mut result = HashMap::new();
    for _ in 0..size {
        let custom_type = iter.read_string16()?;
        let custom_data = iter.read_string16()?;
        // As `unordered_map::insert`, an existing key is not replaced.
        result.entry(custom_type).or_insert(custom_data);
    }
    Some(result)
}

/// Writes the entries to `pickle`: the count, then each type and its data.
pub fn write_custom_data_to_pickle<'a, I>(data: I, pickle: &mut Pickle)
where
    I: IntoIterator<Item = (&'a Vec<u16>, &'a Vec<u16>)>,
    I::IntoIter: ExactSizeIterator,
{
    let data = data.into_iter();
    pickle.write_u32(data.len() as u32);
    for (key, value) in data {
        pickle.write_string16(key);
        pickle.write_string16(value);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::BTreeMap;

    fn u16s(text: &str) -> Vec<u16> {
        text.encode_utf16().collect()
    }

    fn prepare_empty_test_data(pickle: &mut Pickle) {
        let data: HashMap<Vec<u16>, Vec<u16>> = HashMap::new();
        write_custom_data_to_pickle(&data, pickle);
    }

    fn prepare_test_data(pickle: &mut Pickle) {
        let mut data: HashMap<Vec<u16>, Vec<u16>> = HashMap::new();
        data.insert(u16s("abc"), Vec::new());
        data.insert(u16s("de"), u16s("1"));
        data.insert(u16s("f"), u16s("23"));
        write_custom_data_to_pickle(&data, pickle);
    }

    fn test_map() -> HashMap<Vec<u16>, Vec<u16>> {
        HashMap::from([
            (u16s("abc"), Vec::new()),
            (u16s("de"), u16s("1")),
            (u16s("f"), u16s("23")),
        ])
    }

    #[test]
    fn empty_read_types() {
        let mut pickle = Pickle::new();
        prepare_empty_test_data(&mut pickle);
        let mut types = Vec::new();
        read_custom_data_types(&pickle.as_bytes(), &mut types);
        assert_eq!(types.len(), 0);
    }

    #[test]
    fn empty_read_single_type() {
        let mut pickle = Pickle::new();
        prepare_empty_test_data(&mut pickle);
        assert_eq!(
            read_custom_data_for_type(&pickle.as_bytes(), &u16s("f")),
            None
        );
    }

    #[test]
    fn empty_read_map() {
        let mut pickle = Pickle::new();
        prepare_empty_test_data(&mut pickle);
        assert_eq!(
            read_custom_data_into_map(&pickle.as_bytes()),
            Some(HashMap::new())
        );
    }

    #[test]
    fn read_types() {
        let mut pickle = Pickle::new();
        prepare_test_data(&mut pickle);
        let mut types = Vec::new();
        read_custom_data_types(&pickle.as_bytes(), &mut types);
        let mut expected = vec![u16s("abc"), u16s("de"), u16s("f")];
        // We need to sort to compare equality, as the underlying custom data is
        // unordered.
        types.sort();
        expected.sort();
        assert_eq!(expected, types);
    }

    #[test]
    fn read_single_type() {
        let mut pickle = Pickle::new();
        prepare_test_data(&mut pickle);
        let data = pickle.as_bytes();
        assert_eq!(
            read_custom_data_for_type(&data, &u16s("abc")),
            Some(Vec::new())
        );
        assert_eq!(
            read_custom_data_for_type(&data, &u16s("de")),
            Some(u16s("1"))
        );
        assert_eq!(
            read_custom_data_for_type(&data, &u16s("f")),
            Some(u16s("23"))
        );
        assert_eq!(read_custom_data_for_type(&data, &u16s("missing")), None);
    }

    #[test]
    fn read_map() {
        let mut pickle = Pickle::new();
        prepare_test_data(&mut pickle);
        assert_eq!(
            read_custom_data_into_map(&pickle.as_bytes()),
            Some(test_map())
        );
    }

    #[test]
    fn bad_read_types() {
        // read_custom_data_types makes the additional guarantee that the contents
        // of the result vector will not change if the input is malformed.
        let expected = vec![u16s("abc"), u16s("de"), u16s("f")];
        {
            let mut malformed = Pickle::new();
            malformed.write_u32(1000);
            malformed.write_string16(&u16s("hello"));
            malformed.write_string16(&u16s("world"));
            let mut actual = expected.clone();
            read_custom_data_types(&malformed.as_bytes(), &mut actual);
            assert_eq!(expected, actual);
        }
        {
            let mut malformed = Pickle::new();
            malformed.write_u32(1);
            malformed.write_string16(&u16s("hello"));
            let mut actual = expected.clone();
            read_custom_data_types(&malformed.as_bytes(), &mut actual);
            assert_eq!(expected, actual);
        }
    }

    #[test]
    fn bad_pickle() {
        {
            let mut malformed = Pickle::new();
            malformed.write_u32(1000);
            malformed.write_string16(&u16s("hello"));
            malformed.write_string16(&u16s("world"));
            let data = malformed.as_bytes();
            assert_eq!(read_custom_data_for_type(&data, &u16s("f")), None);
            assert_eq!(read_custom_data_into_map(&data), None);
        }
        {
            let mut malformed = Pickle::new();
            malformed.write_u32(1);
            malformed.write_string16(&u16s("hello"));
            let data = malformed.as_bytes();
            assert_eq!(read_custom_data_for_type(&data, &u16s("f")), None);
            assert_eq!(read_custom_data_into_map(&data), None);
        }
    }

    #[test]
    fn written_data_is_read_back_in_sorted_order() {
        let sorted: BTreeMap<Vec<u16>, Vec<u16>> = test_map().into_iter().collect();
        let mut pickle = Pickle::new();
        write_custom_data_to_pickle(&sorted, &mut pickle);
        assert_eq!(
            read_custom_data_into_map(&pickle.as_bytes()),
            Some(test_map())
        );
    }

    #[test]
    fn duplicate_type_keeps_the_first_entry() {
        let mut pickle = Pickle::new();
        pickle.write_u32(2);
        pickle.write_string16(&u16s("dup"));
        pickle.write_string16(&u16s("first"));
        pickle.write_string16(&u16s("dup"));
        pickle.write_string16(&u16s("second"));
        let data = pickle.as_bytes();
        let map = read_custom_data_into_map(&data);
        assert_eq!(map, Some(HashMap::from([(u16s("dup"), u16s("first"))])));
        assert_eq!(
            read_custom_data_for_type(&data, &u16s("dup")),
            Some(u16s("first"))
        );
    }

    #[test]
    fn unpaired_surrogates_are_kept() {
        let lone = vec![0xD800_u16, 0x0041];
        let mut pickle = Pickle::new();
        pickle.write_u32(1);
        pickle.write_string16(&lone);
        pickle.write_string16(&[0xDC00]);
        let data = pickle.as_bytes();
        assert_eq!(read_custom_data_for_type(&data, &lone), Some(vec![0xDC00]));
    }
}
