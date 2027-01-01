// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `media/capture/video/chromeos/camera_metadata_utils.{h,cc}`.
//!
//! The C++ returns pointers into the metadata entries. Here the functions
//! return references, or copies of the values where the C++ returns a span.

use std::collections::HashSet;

use chromium_mojom::media::capture::video::chromeos::mojom::camera_metadata::{
    CameraMetadata, CameraMetadataEntry, EntryType,
};
use chromium_mojom::media::capture::video::chromeos::mojom::camera_metadata_tags::CameraMetadataTag;

/// `media::Rational`: a fraction in two signed 32-bit integers.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Rational {
    /// The numerator.
    pub numerator: i32,
    /// The denominator.
    pub denominator: i32,
}

/// The types that a metadata entry can hold: `entry_type_of<T>` and the
/// `memcpy` of the value.
pub trait MetadataValue: Copy {
    /// `entry_type_of<T>::value`.
    const ENTRY_TYPE: EntryType;
    /// `std::is_enum<T>::value`. Enums are stored as one byte, unless the tag
    /// is one of those that hold an int32.
    const IS_ENUM: bool = false;

    /// The int32 value of an enum. Only used when `IS_ENUM` is true.
    fn enum_value(self) -> i32 {
        0
    }

    /// The bytes of the value, as `memcpy` copies them.
    fn to_ne_bytes_vec(self) -> Vec<u8>;

    /// The value in `bytes`, which has exactly `size_of::<Self>()` bytes.
    /// None if the bytes are not a valid value.
    fn from_ne_bytes_slice(bytes: &[u8]) -> Option<Self>;
}

fn read_array<const N: usize>(bytes: &[u8]) -> Option<[u8; N]> {
    <[u8; N]>::try_from(bytes).ok()
}

impl MetadataValue for bool {
    const ENTRY_TYPE: EntryType = EntryType::TYPE_BYTE;

    fn to_ne_bytes_vec(self) -> Vec<u8> {
        vec![u8::from(self)]
    }

    fn from_ne_bytes_slice(bytes: &[u8]) -> Option<Self> {
        match bytes {
            [0] => Some(false),
            [1] => Some(true),
            _ => None,
        }
    }
}

impl MetadataValue for i8 {
    /// `char` is one byte.
    const ENTRY_TYPE: EntryType = EntryType::TYPE_BYTE;

    fn to_ne_bytes_vec(self) -> Vec<u8> {
        self.to_ne_bytes().to_vec()
    }

    fn from_ne_bytes_slice(bytes: &[u8]) -> Option<Self> {
        read_array::<1>(bytes).map(i8::from_ne_bytes)
    }
}

impl MetadataValue for u8 {
    const ENTRY_TYPE: EntryType = EntryType::TYPE_BYTE;

    fn to_ne_bytes_vec(self) -> Vec<u8> {
        self.to_ne_bytes().to_vec()
    }

    fn from_ne_bytes_slice(bytes: &[u8]) -> Option<Self> {
        read_array::<1>(bytes).map(u8::from_ne_bytes)
    }
}

impl MetadataValue for i32 {
    const ENTRY_TYPE: EntryType = EntryType::TYPE_INT32;

    fn to_ne_bytes_vec(self) -> Vec<u8> {
        self.to_ne_bytes().to_vec()
    }

    fn from_ne_bytes_slice(bytes: &[u8]) -> Option<Self> {
        read_array::<4>(bytes).map(i32::from_ne_bytes)
    }
}

impl MetadataValue for f32 {
    const ENTRY_TYPE: EntryType = EntryType::TYPE_FLOAT;

    fn to_ne_bytes_vec(self) -> Vec<u8> {
        self.to_ne_bytes().to_vec()
    }

    fn from_ne_bytes_slice(bytes: &[u8]) -> Option<Self> {
        read_array::<4>(bytes).map(f32::from_ne_bytes)
    }
}

impl MetadataValue for i64 {
    const ENTRY_TYPE: EntryType = EntryType::TYPE_INT64;

    fn to_ne_bytes_vec(self) -> Vec<u8> {
        self.to_ne_bytes().to_vec()
    }

    fn from_ne_bytes_slice(bytes: &[u8]) -> Option<Self> {
        read_array::<8>(bytes).map(i64::from_ne_bytes)
    }
}

impl MetadataValue for f64 {
    const ENTRY_TYPE: EntryType = EntryType::TYPE_DOUBLE;

    fn to_ne_bytes_vec(self) -> Vec<u8> {
        self.to_ne_bytes().to_vec()
    }

    fn from_ne_bytes_slice(bytes: &[u8]) -> Option<Self> {
        read_array::<8>(bytes).map(f64::from_ne_bytes)
    }
}

impl MetadataValue for Rational {
    const ENTRY_TYPE: EntryType = EntryType::TYPE_RATIONAL;

    fn to_ne_bytes_vec(self) -> Vec<u8> {
        let mut bytes = self.numerator.to_ne_bytes().to_vec();
        bytes.extend_from_slice(&self.denominator.to_ne_bytes());
        bytes
    }

    fn from_ne_bytes_slice(bytes: &[u8]) -> Option<Self> {
        let numerator = read_array::<4>(bytes.get(..4)?).map(i32::from_ne_bytes)?;
        let denominator = read_array::<4>(bytes.get(4..)?).map(i32::from_ne_bytes)?;
        Some(Self {
            numerator,
            denominator,
        })
    }
}

/// The index in `entries` of the first entry with `tag`, or None. The index is
/// the one stored in that entry.
fn metadata_entry_index(entries: &[CameraMetadataEntry], tag: CameraMetadataTag) -> Option<usize> {
    let position = entries.iter().position(|entry| entry.tag == tag)?;
    let index = entries.get(position)?.index;
    usize::try_from(index).ok()
}

/// `GetMetadataEntry`: the entry for `tag`, or None if there is no such entry
/// or it has no data.
pub fn get_metadata_entry(
    camera_metadata: Option<&CameraMetadata>,
    tag: CameraMetadataTag,
) -> Option<&CameraMetadataEntry> {
    let entries = camera_metadata?.entries.as_ref()?;
    let index = metadata_entry_index(entries, tag)?;
    let entry = entries.get(index)?;
    if entry.data.is_empty() {
        return None;
    }
    Some(entry)
}

/// The mutable form of [`get_metadata_entry`].
pub fn get_metadata_entry_mut(
    camera_metadata: Option<&mut CameraMetadata>,
    tag: CameraMetadataTag,
) -> Option<&mut CameraMetadataEntry> {
    let entries = camera_metadata?.entries.as_mut()?;
    let index = metadata_entry_index(entries, tag)?;
    let entry = entries.get_mut(index)?;
    if entry.data.is_empty() {
        return None;
    }
    Some(entry)
}

/// `GetMetadataEntryAsSpan`: the values of `tag`, read as `T`. Returns no
/// values if there is no such entry, if its type is not `T::ENTRY_TYPE`, or if
/// its size does not match `count` values of `T`. The C++ returns a view of the
/// data, here the values are copied.
pub fn get_metadata_entry_as_span<T: MetadataValue>(
    camera_metadata: Option<&CameraMetadata>,
    tag: CameraMetadataTag,
) -> Vec<T> {
    let Some(entry) = get_metadata_entry(camera_metadata, tag) else {
        return Vec::new();
    };
    let width = std::mem::size_of::<T>();
    let Some(expected_bytes) = usize::try_from(entry.count)
        .ok()
        .and_then(|count| count.checked_mul(width))
    else {
        return Vec::new();
    };
    if entry.r#type != T::ENTRY_TYPE || width == 0 || expected_bytes != entry.data.len() {
        return Vec::new();
    }
    entry
        .data
        .chunks_exact(width)
        .map(T::from_ne_bytes_slice)
        .collect::<Option<Vec<T>>>()
        .unwrap_or_default()
}

/// `SerializeMetadataValueFromSpan`: the bytes of `value`, as the camera
/// metadata stores them. Enum values are stored as one byte each.
///
/// # Panics
///
/// Panics if an enum value does not fit in a byte (`checked_cast` in C++).
pub fn serialize_metadata_value_from_span<T: MetadataValue>(value: &[T]) -> Vec<u8> {
    if T::IS_ENUM {
        value
            .iter()
            .map(|&v| checked_cast_u8(v.enum_value()))
            .collect()
    } else {
        value.iter().flat_map(|v| v.to_ne_bytes_vec()).collect()
    }
}

/// `base::checked_cast<uint8_t>`.
///
/// # Panics
///
/// Panics if `value` is outside the range of a byte.
fn checked_cast_u8(value: i32) -> u8 {
    match u8::try_from(value) {
        Ok(byte) => byte,
        Err(_) => panic!("checked_cast<uint8_t> failed for {value}"),
    }
}

/// `AddOrUpdateMetadataEntry`: replaces the entry with the same tag if it has
/// data, or adds `entry` and keeps the entries sorted by tag. Does nothing if
/// `to` is None.
pub fn add_or_update_metadata_entry(
    to: Option<&mut CameraMetadata>,
    mut entry: CameraMetadataEntry,
) {
    let Some(to) = to else {
        return;
    };
    let existing_len = get_metadata_entry(Some(&*to), entry.tag).map(|e| e.data.len());
    match existing_len {
        Some(existing_len) => {
            to.data_count = to
                .data_count
                .wrapping_add((entry.data.len() as u32).wrapping_sub(existing_len as u32));
            to.data_capacity = to.data_capacity.max(to.data_count);
            if let Some(existing) = get_metadata_entry_mut(Some(&mut *to), entry.tag) {
                existing.count = entry.count;
                existing.data = std::mem::take(&mut entry.data);
            }
        }
        None => {
            to.entry_count = to.entry_count.wrapping_add(1);
            to.entry_capacity = to.entry_capacity.max(to.entry_count);
            to.data_count = to.data_count.wrapping_add(entry.data.len() as u32);
            to.data_capacity = to.data_capacity.max(to.data_count);
            let entries = to.entries.get_or_insert_with(Vec::new);
            entry.index = entries.len() as u32;
            entries.push(entry);
            sort_camera_metadata(Some(to));
        }
    }
}

/// `SortCameraMetadata`: sorts the entries by tag and renumbers their indices.
/// Does nothing if there are no entries.
pub fn sort_camera_metadata(camera_metadata: Option<&mut CameraMetadata>) {
    let Some(camera_metadata) = camera_metadata else {
        return;
    };
    let Some(entries) = camera_metadata.entries.as_mut() else {
        return;
    };
    entries.sort_by_key(|entry| entry.tag);
    for (index, entry) in entries.iter_mut().enumerate() {
        entry.index = index as u32;
    }
}

/// `MergeMetadata`: adds the counts and the entries of `from` to `to`. An entry
/// of `from` whose tag is already in `to` is dropped. Does nothing if either
/// side is None.
pub fn merge_metadata(to: Option<&mut CameraMetadata>, from: Option<&CameraMetadata>) {
    let (Some(to), Some(from)) = (to, from) else {
        return;
    };
    to.entry_count = to.entry_count.wrapping_add(from.entry_count);
    to.entry_capacity = to.entry_capacity.wrapping_add(from.entry_count);
    to.data_count = to.data_count.wrapping_add(from.data_count);
    to.data_capacity = to.data_capacity.wrapping_add(from.data_count);

    let Some(from_entries) = from.entries.as_ref() else {
        return;
    };
    if to.entries.is_none() {
        to.entries = Some(Vec::new());
    }
    let mut tags = HashSet::new();
    for entry in to.entries.iter().flatten() {
        tags.insert(entry.tag);
    }
    for entry in from_entries {
        if tags.contains(&entry.tag) {
            to.entry_count = to.entry_count.wrapping_sub(1);
            continue;
        }
        tags.insert(entry.tag);
        if let Some(entries) = to.entries.as_mut() {
            entries.push(entry.clone());
        }
    }
    sort_camera_metadata(Some(to));
}

/// The tags whose enum values are stored as int32 and not as a byte.
const INT32_ENUM_TAGS: [CameraMetadataTag; 5] = [
    CameraMetadataTag::ANDROID_DEPTH_AVAILABLE_DEPTH_STREAM_CONFIGURATIONS,
    CameraMetadataTag::ANDROID_SCALER_AVAILABLE_FORMATS,
    CameraMetadataTag::ANDROID_SCALER_AVAILABLE_STREAM_CONFIGURATIONS,
    CameraMetadataTag::ANDROID_SENSOR_TEST_PATTERN_MODE,
    CameraMetadataTag::ANDROID_SYNC_MAX_LATENCY,
];

/// `BuildMetadataEntry`: a new entry with one `value` for `tag`. Enum values
/// are stored as one byte, except for the tags in `INT32_ENUM_TAGS`.
///
/// # Panics
///
/// Panics if an enum value for a one-byte tag does not fit in a byte.
pub fn build_metadata_entry<T: MetadataValue>(
    tag: CameraMetadataTag,
    value: T,
) -> CameraMetadataEntry {
    let data = if T::IS_ENUM && !INT32_ENUM_TAGS.contains(&tag) {
        vec![checked_cast_u8(value.enum_value())]
    } else {
        value.to_ne_bytes_vec()
    };
    CameraMetadataEntry {
        index: 0,
        tag,
        r#type: T::ENTRY_TYPE,
        count: 1,
        data,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use chromium_mojom::media::capture::video::chromeos::mojom::camera_metadata_tags::CameraMetadataTag as Tag;

    /// An enum value, as the mojom enums of the metadata are.
    #[derive(Clone, Copy, Debug, PartialEq)]
    enum TestEnum {
        Zero,
        Five,
        Wide,
    }

    impl MetadataValue for TestEnum {
        const ENTRY_TYPE: EntryType = EntryType::TYPE_BYTE;
        const IS_ENUM: bool = true;

        fn enum_value(self) -> i32 {
            match self {
                TestEnum::Zero => 0,
                TestEnum::Five => 5,
                TestEnum::Wide => 300,
            }
        }

        fn to_ne_bytes_vec(self) -> Vec<u8> {
            self.enum_value().to_ne_bytes().to_vec()
        }

        fn from_ne_bytes_slice(_bytes: &[u8]) -> Option<Self> {
            None
        }
    }

    fn metadata_with(entries: Vec<CameraMetadataEntry>) -> CameraMetadata {
        CameraMetadata {
            entries: Some(entries),
            ..Default::default()
        }
    }

    fn entry(tag: Tag, index: u32, data: Vec<u8>) -> CameraMetadataEntry {
        CameraMetadataEntry {
            index,
            tag,
            r#type: EntryType::TYPE_BYTE,
            count: data.len() as u32,
            data,
        }
    }

    #[test]
    fn get_metadata_entry_finds_tag_by_index() {
        let metadata = metadata_with(vec![
            entry(Tag::ANDROID_SYNC_FRAME_NUMBER, 0, vec![1]),
            entry(Tag::ANDROID_SYNC_MAX_LATENCY, 1, vec![2, 3]),
        ]);
        let found = get_metadata_entry(Some(&metadata), Tag::ANDROID_SYNC_MAX_LATENCY);
        assert_eq!(found.map(|e| e.data.clone()), Some(vec![2, 3]));
        // A tag with no entry, and a missing metadata, give nothing.
        assert!(get_metadata_entry(Some(&metadata), Tag::ANDROID_SENSOR_ORIENTATION).is_none());
        assert!(get_metadata_entry(None, Tag::ANDROID_SYNC_MAX_LATENCY).is_none());
    }

    #[test]
    fn get_metadata_entry_ignores_entry_without_data() {
        let metadata = metadata_with(vec![entry(Tag::ANDROID_SYNC_MAX_LATENCY, 0, vec![])]);
        assert!(get_metadata_entry(Some(&metadata), Tag::ANDROID_SYNC_MAX_LATENCY).is_none());
    }

    #[test]
    fn get_metadata_entry_mut_changes_entry() {
        let mut metadata = metadata_with(vec![entry(Tag::ANDROID_SYNC_MAX_LATENCY, 0, vec![9])]);
        if let Some(e) = get_metadata_entry_mut(Some(&mut metadata), Tag::ANDROID_SYNC_MAX_LATENCY)
        {
            e.data = vec![7, 8];
        }
        assert_eq!(
            get_metadata_entry(Some(&metadata), Tag::ANDROID_SYNC_MAX_LATENCY)
                .map(|e| e.data.clone()),
            Some(vec![7, 8])
        );
    }

    #[test]
    fn get_metadata_entry_as_span_checks_type_and_size() {
        let ints = build_metadata_entry(Tag::ANDROID_SYNC_MAX_LATENCY, 258_i32);
        let metadata = metadata_with(vec![ints.clone()]);
        assert_eq!(
            get_metadata_entry_as_span::<i32>(Some(&metadata), Tag::ANDROID_SYNC_MAX_LATENCY),
            vec![258]
        );
        // The type must match: TYPE_INT32 is not TYPE_BYTE.
        assert!(
            get_metadata_entry_as_span::<u8>(Some(&metadata), Tag::ANDROID_SYNC_MAX_LATENCY)
                .is_empty()
        );
        let bytes_entry = entry(Tag::ANDROID_SYNC_FRAME_NUMBER, 0, vec![4, 5]);
        let metadata = metadata_with(vec![bytes_entry.clone()]);
        assert_eq!(
            get_metadata_entry_as_span::<u8>(Some(&metadata), Tag::ANDROID_SYNC_FRAME_NUMBER),
            vec![4, 5]
        );
        let mut bad_count = bytes_entry;
        bad_count.count = 3;
        let metadata = metadata_with(vec![bad_count]);
        assert!(
            get_metadata_entry_as_span::<u8>(Some(&metadata), Tag::ANDROID_SYNC_FRAME_NUMBER)
                .is_empty()
        );
    }

    #[test]
    fn build_and_read_int32_entry() {
        let e = build_metadata_entry(Tag::ANDROID_SYNC_MAX_LATENCY, 258_i32);
        assert_eq!(e.tag, Tag::ANDROID_SYNC_MAX_LATENCY);
        assert_eq!(e.r#type, EntryType::TYPE_INT32);
        assert_eq!(e.count, 1);
        assert_eq!(e.data, 258_i32.to_ne_bytes().to_vec());
        let metadata = metadata_with(vec![e]);
        assert_eq!(
            get_metadata_entry_as_span::<i32>(Some(&metadata), Tag::ANDROID_SYNC_MAX_LATENCY),
            vec![258]
        );
    }

    #[test]
    fn enum_entries_use_one_byte_unless_int32_tag() {
        let one_byte = build_metadata_entry(Tag::ANDROID_SENSOR_ORIENTATION, TestEnum::Five);
        assert_eq!(one_byte.r#type, EntryType::TYPE_BYTE);
        assert_eq!(one_byte.data, vec![5]);
        let int32 = build_metadata_entry(Tag::ANDROID_SYNC_MAX_LATENCY, TestEnum::Wide);
        assert_eq!(int32.data, 300_i32.to_ne_bytes().to_vec());
        assert_eq!(
            serialize_metadata_value_from_span(&[TestEnum::Five]),
            vec![5]
        );
        assert_eq!(
            serialize_metadata_value_from_span(&[TestEnum::Zero]),
            vec![0]
        );
    }

    #[test]
    #[should_panic(expected = "checked_cast")]
    fn enum_value_outside_a_byte_is_rejected() {
        let _ = build_metadata_entry(Tag::ANDROID_SENSOR_ORIENTATION, TestEnum::Wide);
    }

    #[test]
    fn serialize_plain_values() {
        assert_eq!(
            serialize_metadata_value_from_span(&[1_i32, 2]),
            vec![1, 0, 0, 0, 2, 0, 0, 0]
        );
        assert_eq!(
            serialize_metadata_value_from_span(&[true, false]),
            vec![1, 0]
        );
        assert!(serialize_metadata_value_from_span::<u8>(&[]).is_empty());
        let rational = Rational {
            numerator: 1,
            denominator: 2,
        };
        assert_eq!(
            serialize_metadata_value_from_span(&[rational]),
            vec![1, 0, 0, 0, 2, 0, 0, 0]
        );
    }

    #[test]
    fn add_or_update_adds_then_replaces() {
        let mut metadata = CameraMetadata::default();
        add_or_update_metadata_entry(
            Some(&mut metadata),
            build_metadata_entry(Tag::ANDROID_SYNC_MAX_LATENCY, 1_i32),
        );
        add_or_update_metadata_entry(
            Some(&mut metadata),
            build_metadata_entry(Tag::ANDROID_SENSOR_ORIENTATION, 90_i32),
        );
        assert_eq!(metadata.entry_count, 2);
        assert_eq!(metadata.data_count, 8);
        assert_eq!(metadata.data_capacity, 8);
        // The entries are sorted by tag, and renumbered.
        let entries = metadata.entries.clone().unwrap_or_default();
        assert_eq!(entries.len(), 2);
        assert_eq!(entries[0].tag, Tag::ANDROID_SENSOR_ORIENTATION);
        assert_eq!(entries[0].index, 0);
        assert_eq!(entries[1].tag, Tag::ANDROID_SYNC_MAX_LATENCY);
        assert_eq!(entries[1].index, 1);

        // Replacing with a bigger value adds the difference to the data count.
        add_or_update_metadata_entry(
            Some(&mut metadata),
            build_metadata_entry(Tag::ANDROID_SYNC_MAX_LATENCY, 2_i64),
        );
        assert_eq!(metadata.entry_count, 2);
        assert_eq!(metadata.data_count, 12);
        assert_eq!(
            get_metadata_entry_as_span::<i64>(Some(&metadata), Tag::ANDROID_SYNC_MAX_LATENCY),
            Vec::<i64>::new()
        );
    }

    #[test]
    fn sort_renumbers_entries() {
        let mut metadata = metadata_with(vec![
            entry(Tag::ANDROID_SYNC_MAX_LATENCY, 7, vec![1]),
            entry(Tag::ANDROID_SENSOR_ORIENTATION, 9, vec![2]),
        ]);
        sort_camera_metadata(Some(&mut metadata));
        let entries = metadata.entries.unwrap_or_default();
        assert_eq!(entries[0].tag, Tag::ANDROID_SENSOR_ORIENTATION);
        assert_eq!(entries[0].index, 0);
        assert_eq!(entries[1].index, 1);
    }

    #[test]
    fn merge_drops_duplicate_tags() {
        let mut to = CameraMetadata {
            entry_count: 1,
            entry_capacity: 1,
            data_count: 1,
            data_capacity: 1,
            entries: Some(vec![entry(Tag::ANDROID_SYNC_MAX_LATENCY, 0, vec![1])]),
            ..Default::default()
        };
        let from = CameraMetadata {
            entry_count: 2,
            data_count: 3,
            entries: Some(vec![
                entry(Tag::ANDROID_SYNC_MAX_LATENCY, 0, vec![5]),
                entry(Tag::ANDROID_SENSOR_ORIENTATION, 1, vec![6, 7]),
            ]),
            ..Default::default()
        };
        merge_metadata(Some(&mut to), Some(&from));
        // The counts of `from` are added, then one duplicate entry is dropped.
        assert_eq!(to.entry_count, 2);
        assert_eq!(to.entry_capacity, 3);
        assert_eq!(to.data_count, 4);
        assert_eq!(to.data_capacity, 4);
        let entries = to.entries.unwrap_or_default();
        assert_eq!(entries.len(), 2);
        assert_eq!(entries[0].tag, Tag::ANDROID_SENSOR_ORIENTATION);
        assert_eq!(entries[0].data, vec![6, 7]);
        assert_eq!(entries[1].tag, Tag::ANDROID_SYNC_MAX_LATENCY);
        assert_eq!(entries[1].data, vec![1]);
    }

    #[test]
    fn merge_into_metadata_without_entries_creates_them() {
        let mut to = CameraMetadata::default();
        let from = metadata_with(vec![entry(Tag::ANDROID_SENSOR_ORIENTATION, 0, vec![3])]);
        merge_metadata(Some(&mut to), Some(&from));
        assert_eq!(to.entries.map(|e| e.len()), Some(1));
        assert_eq!(to.entry_count, 0);
    }
}
