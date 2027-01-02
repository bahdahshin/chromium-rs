// Copyright 2025 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `net::PickleTraits`: serialization and deserialization of common types
//! with `base::Pickle`, and the extension point for more types.
//!
//! A type becomes serializable with an implementation of [`PickleTraits`]:
//! `serialize` writes it, `deserialize` reads it back and returns `None` if the
//! input is invalid, and `pickle_size` estimates the size of the output. Plain
//! integers implement the trait with [`impl_pickle_as_bytes`], which writes
//! their bytes. Vectors of such integers are written as one block of bytes.

use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet, LinkedList, VecDeque};
use std::hash::Hash;

use chromium_base::pickle::{Pickle, PickleIterator};

/// `internal::RoundUp`: rounds `size` up to a multiple of 4, since `base::Pickle`
/// pads every value to 32-bit boundaries.
pub const fn round_up(size: usize) -> usize {
    size.next_multiple_of(4)
}

/// `PickleTraits<T>`: how a type is written to and read from a pickle.
pub trait PickleTraits: Sized {
    /// The size of one value in bytes, for types that are written as their raw
    /// bytes (`kPickleAsBytes`). `None` for every other type.
    const AS_BYTES_SIZE: Option<usize> = None;

    /// Writes `self` to `pickle`.
    ///
    /// # Panics
    ///
    /// If a length does not fit in an `int`, for a sequence of more than
    /// `i32::MAX` values.
    fn serialize(&self, pickle: &mut Pickle);

    /// Reads a value from `iter`, or returns `None` if the input is invalid.
    fn deserialize(iter: &mut PickleIterator) -> Option<Self>;

    /// An estimate of the size that [`Self::serialize`] writes, for
    /// [`estimate_pickle_size`]. Types without one use the size of one padded
    /// value.
    fn pickle_size(&self) -> usize {
        round_up(1)
    }

    /// Writes a sequence of values, with no length. Plain integers override it to
    /// write one block of bytes.
    fn serialize_seq(items: &[Self], pickle: &mut Pickle) {
        for item in items {
            item.serialize(pickle);
        }
    }

    /// Reads `count` values with no length, as written by
    /// [`Self::serialize_seq`].
    fn deserialize_seq(iter: &mut PickleIterator, count: usize) -> Option<Vec<Self>> {
        let mut values = Vec::with_capacity(count);
        for _ in 0..count {
            values.push(Self::deserialize(iter)?);
        }
        Some(values)
    }
}

/// `EstimatePickleSize`: the estimated size of the output for `value`.
pub fn estimate_pickle_size<T: PickleTraits>(value: &T) -> usize {
    value.pickle_size()
}

/// `EstimatePickleSize` for several values: the sum of their estimates.
#[macro_export]
macro_rules! estimate_pickle_size {
    ($($value:expr),+ $(,)?) => {
        0usize $(+ $crate::pickle_traits::estimate_pickle_size(&$value))+
    };
}

/// `kPickleAsBytes`: implements [`PickleTraits`] for integer types, which are
/// written as their little-endian bytes and padded to 4 bytes. Each type
/// implements the trait with the same output as the C++ for integers.
#[macro_export]
macro_rules! impl_pickle_as_bytes {
    ($($t:ty),+ $(,)?) => {$(
        impl $crate::pickle_traits::PickleTraits for $t {
            fn serialize(&self, pickle: &mut chromium_base::pickle::Pickle) {
                pickle.write_bytes(&self.to_le_bytes());
            }

            fn deserialize(
                iter: &mut chromium_base::pickle::PickleIterator,
            ) -> Option<Self> {
                let bytes = iter.read_bytes(size_of::<$t>())?;
                let array = <[u8; size_of::<$t>()]>::try_from(bytes).ok()?;
                Some(<$t>::from_le_bytes(array))
            }

            fn pickle_size(&self) -> usize {
                $crate::pickle_traits::round_up(size_of::<$t>())
            }

            const AS_BYTES_SIZE: Option<usize> = Some(size_of::<$t>());

            fn serialize_seq(items: &[Self], pickle: &mut chromium_base::pickle::Pickle) {
                let mut bytes = Vec::with_capacity(items.len() * size_of::<$t>());
                for item in items {
                    bytes.extend_from_slice(&item.to_le_bytes());
                }
                pickle.write_bytes(&bytes);
            }

            fn deserialize_seq(
                iter: &mut chromium_base::pickle::PickleIterator,
                count: usize,
            ) -> Option<Vec<Self>> {
                let len = count.checked_mul(size_of::<$t>())?;
                let bytes = iter.read_bytes(len)?;
                let mut values = Vec::with_capacity(count);
                for chunk in bytes.chunks_exact(size_of::<$t>()) {
                    let array = <[u8; size_of::<$t>()]>::try_from(chunk).ok()?;
                    values.push(<$t>::from_le_bytes(array));
                }
                Some(values)
            }
        }
    )+};
}

impl_pickle_as_bytes!(u8, i8, u16, i16, u32, i32, u64, i64);

/// `PickleTraits<bool>`: a bool is one `int` in the pickle, 0 or 1.
impl PickleTraits for bool {
    fn serialize(&self, pickle: &mut Pickle) {
        pickle.write_bool(*self);
    }

    fn deserialize(iter: &mut PickleIterator) -> Option<Self> {
        iter.read_bool()
    }

    fn pickle_size(&self) -> usize {
        round_up(1)
    }
}

/// `PickleTraits<std::optional<T>>`: one byte that is 1 if a value follows, and
/// 0 if not. Any other byte is invalid.
impl<T: PickleTraits> PickleTraits for Option<T> {
    fn serialize(&self, pickle: &mut Pickle) {
        u8::from(self.is_some()).serialize(pickle);
        if let Some(value) = self {
            value.serialize(pickle);
        }
    }

    fn deserialize(iter: &mut PickleIterator) -> Option<Self> {
        match u8::deserialize(iter)? {
            0 => Some(None),
            1 => T::deserialize(iter).map(Some),
            _ => None,
        }
    }

    fn pickle_size(&self) -> usize {
        estimate_pickle_size(&self.is_some()) + self.as_ref().map_or(0, estimate_pickle_size)
    }
}

/// `PickleTraits` for a sequence, such as `std::vector<T>` or `std::string`: an
/// `int` with the number of values, then the values. A length that is negative,
/// or larger than the bytes that are left in the pickle, is invalid.
impl<T: PickleTraits> PickleTraits for Vec<T> {
    fn serialize(&self, pickle: &mut Pickle) {
        write_len(self.len(), pickle);
        T::serialize_seq(self, pickle);
    }

    fn deserialize(iter: &mut PickleIterator) -> Option<Self> {
        let size = read_len(iter)?;
        T::deserialize_seq(iter, size)
    }

    fn pickle_size(&self) -> usize {
        match T::AS_BYTES_SIZE {
            Some(size) => round_up(self.len() * size) + size_of::<i32>(),
            None => size_of::<i32>() + self.iter().map(estimate_pickle_size).sum::<usize>(),
        }
    }
}

/// Writes the number of values of a container, as an `int`.
///
/// # Panics
///
/// If `len` does not fit in an `int`.
fn write_len(len: usize, pickle: &mut Pickle) {
    let len = i32::try_from(len);
    assert!(
        len.is_ok(),
        "PickleTraits: the length does not fit in an int"
    );
    if let Ok(len) = len {
        pickle.write_int(len);
    }
}

/// Reads the number of values of a container. A length that is negative, or
/// larger than the bytes that are left, is invalid.
fn read_len(iter: &mut PickleIterator) -> Option<usize> {
    let size = usize::try_from(iter.read_int()?).ok()?;
    (size <= iter.remaining_bytes()).then_some(size)
}

/// `PickleTraits` for a set, such as `std::set`, `std::unordered_set` or
/// `base::flat_set`: an `int` with the number of values, then each value in
/// turn. Every value is read on its own, even for integers. A value that is
/// already in the set is read and dropped, as `std::set::insert` does.
impl<T: PickleTraits + Ord> PickleTraits for BTreeSet<T> {
    fn serialize(&self, pickle: &mut Pickle) {
        write_len(self.len(), pickle);
        for item in self {
            item.serialize(pickle);
        }
    }

    fn deserialize(iter: &mut PickleIterator) -> Option<Self> {
        let size = read_len(iter)?;
        let mut set = BTreeSet::new();
        for _ in 0..size {
            set.insert(T::deserialize(iter)?);
        }
        Some(set)
    }

    fn pickle_size(&self) -> usize {
        size_of::<i32>() + self.iter().map(estimate_pickle_size).sum::<usize>()
    }
}

/// `PickleTraits` for `std::unordered_set`: see [`BTreeSet`]. The values are
/// written in the order of the hash table, which is not fixed.
impl<T: PickleTraits + Eq + Hash> PickleTraits for HashSet<T> {
    fn serialize(&self, pickle: &mut Pickle) {
        write_len(self.len(), pickle);
        for item in self {
            item.serialize(pickle);
        }
    }

    fn deserialize(iter: &mut PickleIterator) -> Option<Self> {
        let size = read_len(iter)?;
        let mut set = HashSet::with_capacity(size);
        for _ in 0..size {
            set.insert(T::deserialize(iter)?);
        }
        Some(set)
    }

    fn pickle_size(&self) -> usize {
        size_of::<i32>() + self.iter().map(estimate_pickle_size).sum::<usize>()
    }
}

/// `PickleTraits` for a sequence that is filled at its end, such as `std::deque`:
/// see [`BTreeSet`] for the format.
impl<T: PickleTraits> PickleTraits for VecDeque<T> {
    fn serialize(&self, pickle: &mut Pickle) {
        write_len(self.len(), pickle);
        for item in self {
            item.serialize(pickle);
        }
    }

    fn deserialize(iter: &mut PickleIterator) -> Option<Self> {
        let size = read_len(iter)?;
        let mut list = VecDeque::with_capacity(size);
        for _ in 0..size {
            list.push_back(T::deserialize(iter)?);
        }
        Some(list)
    }

    fn pickle_size(&self) -> usize {
        size_of::<i32>() + self.iter().map(estimate_pickle_size).sum::<usize>()
    }
}

/// `PickleTraits` for `std::list`: see [`VecDeque`].
impl<T: PickleTraits> PickleTraits for LinkedList<T> {
    fn serialize(&self, pickle: &mut Pickle) {
        write_len(self.len(), pickle);
        for item in self {
            item.serialize(pickle);
        }
    }

    fn deserialize(iter: &mut PickleIterator) -> Option<Self> {
        let size = read_len(iter)?;
        let mut list = LinkedList::new();
        for _ in 0..size {
            list.push_back(T::deserialize(iter)?);
        }
        Some(list)
    }

    fn pickle_size(&self) -> usize {
        size_of::<i32>() + self.iter().map(estimate_pickle_size).sum::<usize>()
    }
}

/// `PickleTraits` for a map, such as `std::map`: an `int` with the number of
/// entries, then each key and its value. The value of a key that is already in
/// the map is read and dropped, as `std::map::insert` does, so the first entry
/// of a key is kept.
impl<K: PickleTraits + Ord, V: PickleTraits> PickleTraits for BTreeMap<K, V> {
    fn serialize(&self, pickle: &mut Pickle) {
        write_len(self.len(), pickle);
        for (key, value) in self {
            key.serialize(pickle);
            value.serialize(pickle);
        }
    }

    fn deserialize(iter: &mut PickleIterator) -> Option<Self> {
        let size = read_len(iter)?;
        let mut map = BTreeMap::new();
        for _ in 0..size {
            let key = K::deserialize(iter)?;
            let value = V::deserialize(iter)?;
            map.entry(key).or_insert(value);
        }
        Some(map)
    }

    fn pickle_size(&self) -> usize {
        size_of::<i32>()
            + self
                .iter()
                .map(|(key, value)| estimate_pickle_size(key) + estimate_pickle_size(value))
                .sum::<usize>()
    }
}

/// `PickleTraits` for `std::unordered_map`: see [`BTreeMap`]. The entries are
/// written in the order of the hash table, which is not fixed.
impl<K: PickleTraits + Eq + Hash, V: PickleTraits> PickleTraits for HashMap<K, V> {
    fn serialize(&self, pickle: &mut Pickle) {
        write_len(self.len(), pickle);
        for (key, value) in self {
            key.serialize(pickle);
            value.serialize(pickle);
        }
    }

    fn deserialize(iter: &mut PickleIterator) -> Option<Self> {
        let size = read_len(iter)?;
        let mut map = HashMap::with_capacity(size);
        for _ in 0..size {
            let key = K::deserialize(iter)?;
            let value = V::deserialize(iter)?;
            map.entry(key).or_insert(value);
        }
        Some(map)
    }

    fn pickle_size(&self) -> usize {
        size_of::<i32>()
            + self
                .iter()
                .map(|(key, value)| estimate_pickle_size(key) + estimate_pickle_size(value))
                .sum::<usize>()
    }
}

/// `PickleTraits` for a fixed-size array, such as `std::array<T, N>`: each
/// element in turn, with no length. The elements are not written as one block,
/// even for integers.
impl<T: PickleTraits, const N: usize> PickleTraits for [T; N] {
    fn serialize(&self, pickle: &mut Pickle) {
        for item in self {
            item.serialize(pickle);
        }
    }

    fn deserialize(iter: &mut PickleIterator) -> Option<Self> {
        // Each element is read on its own, even for bytes, so that the padding
        // of every element is read too.
        let mut values = Vec::with_capacity(N);
        for _ in 0..N {
            values.push(T::deserialize(iter)?);
        }
        <[T; N]>::try_from(values).ok()
    }

    fn pickle_size(&self) -> usize {
        self.iter().map(estimate_pickle_size).sum()
    }
}

/// `PickleTraits` for `std::tuple` and `std::pair`: each element in order, with
/// no length. Tuples of up to twelve elements are implemented.
macro_rules! impl_pickle_tuple {
    ($($name:ident $index:tt),+) => {
        impl<$($name: PickleTraits),+> PickleTraits for ($($name,)+) {
            fn serialize(&self, pickle: &mut Pickle) {
                $(self.$index.serialize(pickle);)+
            }

            fn deserialize(iter: &mut PickleIterator) -> Option<Self> {
                // Every element is read, even after one is invalid, as the
                // C++ reads all of them before it checks the result.
                let values = ($($name::deserialize(iter),)+);
                Some(($(values.$index?,)+))
            }

            fn pickle_size(&self) -> usize {
                0usize $(+ estimate_pickle_size(&self.$index))+
            }
        }
    };
}

/// `std::tuple<>`: nothing is written.
impl PickleTraits for () {
    fn serialize(&self, _pickle: &mut Pickle) {}

    fn deserialize(_iter: &mut PickleIterator) -> Option<Self> {
        Some(())
    }

    fn pickle_size(&self) -> usize {
        0
    }
}

impl_pickle_tuple!(A 0, B 1);
impl_pickle_tuple!(A 0, B 1, C 2);
impl_pickle_tuple!(A 0, B 1, C 2, D 3);
impl_pickle_tuple!(A 0, B 1, C 2, D 3, E 4);
impl_pickle_tuple!(A 0, B 1, C 2, D 3, E 4, F 5);
impl_pickle_tuple!(A 0, B 1, C 2, D 3, E 4, F 5, G 6);
impl_pickle_tuple!(A 0, B 1, C 2, D 3, E 4, F 5, G 6, H 7);
impl_pickle_tuple!(A 0, B 1, C 2, D 3, E 4, F 5, G 6, H 7, I 8);
impl_pickle_tuple!(A 0, B 1, C 2, D 3, E 4, F 5, G 6, H 7, I 8, J 9);
impl_pickle_tuple!(A 0, B 1, C 2, D 3, E 4, F 5, G 6, H 7, I 8, J 9, K 10);
impl_pickle_tuple!(A 0, B 1, C 2, D 3, E 4, F 5, G 6, H 7, I 8, J 9, K 10, L 11);

#[cfg(test)]
mod tests {
    use super::*;

    /// A whole pickle whose payload is `payload`, as a reader sees it.
    fn pickle_of(payload: &[u8]) -> Vec<u8> {
        let mut pickle = Pickle::new();
        pickle.write_bytes(payload);
        pickle.as_bytes()
    }

    fn written<T: PickleTraits>(value: &T) -> Vec<u8> {
        let mut pickle = Pickle::new();
        value.serialize(&mut pickle);
        pickle.payload_bytes().to_vec()
    }

    fn read_back<T: PickleTraits>(payload: &[u8]) -> Option<T> {
        let data = pickle_of(payload);
        T::deserialize(&mut PickleIterator::with_data(&data))
    }

    #[test]
    fn integers_are_padded_little_endian() {
        assert_eq!(vec![0x02, 0x01, 0, 0], written(&0x0102u16));
        assert_eq!(vec![0xFF, 0xFF, 0xFF, 0xFF], written(&-1i32));
        assert_eq!(vec![7, 0, 0, 0], written(&7u8));
        assert_eq!(Some(0x0102u16), read_back(&[0x02, 0x01, 0, 0]));
        assert_eq!(Some(-1i32), read_back(&[0xFF, 0xFF, 0xFF, 0xFF]));
        // A pickle whose payload is 2 bytes, where a u32 needs 4.
        let short = [2, 0, 0, 0, 1, 2];
        assert_eq!(
            None,
            u32::deserialize(&mut PickleIterator::with_data(&short))
        );
    }

    #[test]
    fn integer_sizes() {
        assert_eq!(4, 1u8.pickle_size());
        assert_eq!(4, 1u16.pickle_size());
        assert_eq!(8, 1u64.pickle_size());
        assert_eq!(8, estimate_pickle_size!(1u8, true));
    }

    #[test]
    fn bool_is_one_int() {
        assert_eq!(vec![1, 0, 0, 0], written(&true));
        assert_eq!(vec![0, 0, 0, 0], written(&false));
        assert_eq!(4, false.pickle_size());
    }

    #[test]
    fn option_has_a_flag_byte() {
        assert_eq!(vec![0, 0, 0, 0], written(&None::<u8>));
        assert_eq!(vec![1, 0, 0, 0, 5, 0, 0, 0], written(&Some(5u8)));
        assert_eq!(Some(None), read_back::<Option<u8>>(&[0, 0, 0, 0]));
        assert_eq!(Some(Some(5u8)), read_back(&[1, 0, 0, 0, 5, 0, 0, 0]));
        // Any other flag is invalid.
        assert_eq!(None, read_back::<Option<u8>>(&[2, 0, 0, 0, 5, 0, 0, 0]));
        // The value after a set flag is missing.
        assert_eq!(None, read_back::<Option<u8>>(&[1, 0, 0, 0]));
    }

    #[test]
    fn bytes_vector_is_one_block() {
        let value = vec![1u8, 2, 3];
        assert_eq!(vec![3, 0, 0, 0, 1, 2, 3, 0], written(&value));
        assert_eq!(8, value.pickle_size());
        assert_eq!(Some(value), read_back(&[3, 0, 0, 0, 1, 2, 3, 0]));
        let empty: Vec<u8> = Vec::new();
        assert_eq!(vec![0, 0, 0, 0], written(&empty));
        assert_eq!(Some(empty), read_back(&[0, 0, 0, 0]));
    }

    #[test]
    fn wide_integer_vector_is_one_block() {
        let value = vec![1u16, 2];
        assert_eq!(vec![2, 0, 0, 0, 1, 0, 2, 0], written(&value));
        assert_eq!(Some(value), read_back(&[2, 0, 0, 0, 1, 0, 2, 0]));
    }

    #[test]
    fn vector_of_other_values_has_one_padded_value_each() {
        let value = vec![true, false];
        assert_eq!(vec![2, 0, 0, 0, 1, 0, 0, 0, 0, 0, 0, 0], written(&value));
        assert_eq!(12, value.pickle_size());
        assert_eq!(
            Some(value),
            read_back(&[2, 0, 0, 0, 1, 0, 0, 0, 0, 0, 0, 0])
        );
    }

    #[test]
    fn damaged_lengths_are_rejected() {
        // A length larger than the bytes that are left.
        assert_eq!(None, read_back::<Vec<u8>>(&[0xE8, 0x03, 0, 0]));
        // A negative length.
        assert_eq!(None, read_back::<Vec<u8>>(&[0xFF, 0xFF, 0xFF, 0xFF]));
        // A length that is fine, with the data cut short.
        assert_eq!(None, read_back::<Vec<u8>>(&[3, 0, 0, 0]));
        // Many values, with only one left.
        assert_eq!(None, read_back::<Vec<bool>>(&[5, 0, 0, 0, 1, 0, 0, 0]));
        // The length of a vector whose values are no bytes is checked the same way.
        assert_eq!(None, read_back::<Vec<Vec<u8>>>(&[2, 0, 0, 0, 0, 0, 0, 0]));
    }

    #[test]
    fn array_has_one_padded_value_each() {
        let value = [1u8, 2, 3];
        assert_eq!(vec![1, 0, 0, 0, 2, 0, 0, 0, 3, 0, 0, 0], written(&value));
        assert_eq!(12, value.pickle_size());
        assert_eq!(
            Some(value),
            read_back(&[1, 0, 0, 0, 2, 0, 0, 0, 3, 0, 0, 0])
        );
        assert_eq!(None, read_back::<[u8; 3]>(&[1, 0, 0, 0, 2, 0, 0, 0]));
    }

    #[test]
    fn tuple_is_its_elements_in_order() {
        let value = (7u8, true);
        assert_eq!(vec![7, 0, 0, 0, 1, 0, 0, 0], written(&value));
        assert_eq!(8, value.pickle_size());
        assert_eq!(Some(value), read_back(&[7, 0, 0, 0, 1, 0, 0, 0]));
        // The second element is missing.
        assert_eq!(None, read_back::<(u8, bool)>(&[7, 0, 0, 0]));
    }

    #[test]
    fn nested_values_round_trip() {
        let value: Option<Vec<(u16, Vec<u8>)>> = Some(vec![(1, vec![9, 8]), (2, Vec::new())]);
        let payload = written(&value);
        assert_eq!(Some(value.clone()), read_back(&payload));
        assert_eq!(estimate_pickle_size(&value), payload.len());
    }

    #[test]
    fn set_is_its_count_then_each_value() {
        let value: BTreeSet<u8> = [3u8, 1].into_iter().collect();
        assert_eq!(vec![2, 0, 0, 0, 1, 0, 0, 0, 3, 0, 0, 0], written(&value));
        assert_eq!(12, value.pickle_size());
        assert_eq!(
            Some(value),
            read_back(&[2, 0, 0, 0, 1, 0, 0, 0, 3, 0, 0, 0])
        );
        // A value that is already in the set is read and dropped.
        assert_eq!(
            Some(BTreeSet::from([1u8])),
            read_back(&[2, 0, 0, 0, 1, 0, 0, 0, 1, 0, 0, 0])
        );
        // The second value is missing.
        assert_eq!(None, read_back::<BTreeSet<u8>>(&[2, 0, 0, 0, 1, 0, 0, 0]));
    }

    #[test]
    fn hash_set_round_trips() {
        let value: HashSet<u16> = HashSet::from([7u16]);
        assert_eq!(vec![1, 0, 0, 0, 7, 0, 0, 0], written(&value));
        assert_eq!(Some(value), read_back(&[1, 0, 0, 0, 7, 0, 0, 0]));
    }

    #[test]
    fn deque_and_list_keep_their_order() {
        let deque = VecDeque::from([true, false]);
        assert_eq!(vec![2, 0, 0, 0, 1, 0, 0, 0, 0, 0, 0, 0], written(&deque));
        assert_eq!(
            Some(deque),
            read_back(&[2, 0, 0, 0, 1, 0, 0, 0, 0, 0, 0, 0])
        );
        let list: LinkedList<u8> = LinkedList::from([4u8, 5]);
        assert_eq!(Some(list.clone()), read_back(&written(&list)));
        assert_eq!(vec![2, 0, 0, 0, 4, 0, 0, 0, 5, 0, 0, 0], written(&list));
    }

    #[test]
    fn damaged_container_lengths_are_rejected() {
        // A count that is negative, or larger than the bytes that are left.
        assert_eq!(None, read_back::<BTreeSet<u8>>(&[0xFF, 0xFF, 0xFF, 0xFF]));
        assert_eq!(None, read_back::<VecDeque<u8>>(&[9, 0, 0, 0, 1, 0, 0, 0]));
        assert_eq!(None, read_back::<LinkedList<bool>>(&[5, 0, 0, 0]));
        assert_eq!(None, read_back::<BTreeMap<u8, u8>>(&[0xE8, 0x03, 0, 0]));
    }

    #[test]
    fn map_is_its_count_then_key_and_value_pairs() {
        let value = BTreeMap::from([(1u8, 10u8), (2, 20)]);
        assert_eq!(
            vec![2, 0, 0, 0, 1, 0, 0, 0, 10, 0, 0, 0, 2, 0, 0, 0, 20, 0, 0, 0],
            written(&value)
        );
        assert_eq!(20, value.pickle_size());
        assert_eq!(
            Some(value),
            read_back(&[2, 0, 0, 0, 1, 0, 0, 0, 10, 0, 0, 0, 2, 0, 0, 0, 20, 0, 0, 0])
        );
        // A key that is already in the map keeps its first value.
        assert_eq!(
            Some(BTreeMap::from([(1u8, 10u8)])),
            read_back(&[2, 0, 0, 0, 1, 0, 0, 0, 10, 0, 0, 0, 1, 0, 0, 0, 30, 0, 0, 0])
        );
    }

    #[test]
    fn empty_and_wide_tuples() {
        assert_eq!(Vec::<u8>::new(), written(&()));
        assert_eq!(Some(()), read_back::<()>(&[]));
        assert_eq!(0, ().pickle_size());
        let value = (1u8, 2u8, 3u8, 4u8, 5u8, 6u8, 7u8);
        assert_eq!(28, value.pickle_size());
        assert_eq!(Some(value), read_back(&written(&value)));
    }
}
