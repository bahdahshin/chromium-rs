// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `net/disk_cache/blockfile/bitmap.{h,cc}`: a simple map of bits.
//!
//! The memory of the bitmap is either owned, as in [`Bitmap::new`], or
//! borrowed from the caller, as in [`Bitmap::from_span`]. The C++ `CHECK`s on
//! the bounds of the spans are the bounds checks of Rust indexing, which panic.

use std::borrow::Cow;

/// `kIntBits`: the number of bits in a word.
const INT_BITS: i32 = 32;
/// `kLogIntBits`: 2^5 == 32 bits per word.
const LOG_INT_BITS: i32 = 5;

/// `ToUint32Span(base::span<uint8_t> in)`.
///
/// C++ returns a view of the bytes as 32-bit words. Safe Rust cannot reinterpret
/// bytes in place, so this returns the words as a copy, read in native byte
/// order. `in` must have a length that is a multiple of 4, which is a `CHECK`.
///
/// # Panics
///
/// Panics if the length of `input` is not a multiple of 4.
pub fn to_uint32_span(input: &[u8]) -> Vec<u32> {
    assert!(
        input.len().is_multiple_of(4),
        "span of bytes must have a size divisible by 4"
    );
    input
        .chunks_exact(4)
        .map(|chunk| u32::from_ne_bytes([chunk[0], chunk[1], chunk[2], chunk[3]]))
        .collect()
}

/// Where the words of the bitmap are stored.
#[derive(Debug)]
enum Storage<'a> {
    /// `allocated_map_`: memory owned by the bitmap.
    Owned(Vec<u32>),
    /// `map_`, a span that the caller provides.
    Borrowed(&'a mut [u32]),
}

/// `Bitmap`: a simple map of bits.
#[derive(Debug)]
pub struct Bitmap<'a> {
    /// The upper bound of the bitmap.
    num_bits: i32,
    /// The words of the bitmap, `map_`.
    map: Storage<'a>,
}

impl Default for Bitmap<'_> {
    /// `Bitmap()`: a bitmap of no bits and no memory.
    fn default() -> Self {
        Self {
            num_bits: 0,
            map: Storage::Owned(Vec::new()),
        }
    }
}

/// `RequiredArraySize(num_bits)`: the number of words for a bitmap of
/// `num_bits` bits. At least one word is always allocated.
pub fn required_array_size(num_bits: usize) -> usize {
    if num_bits <= INT_BITS as usize {
        return 1;
    }
    (num_bits + INT_BITS as usize - 1) >> LOG_INT_BITS
}

/// `FindLSBNonEmpty(word, value)`: the index of the first bit set to `value`
/// in `word`. The caller guarantees that the bit exists.
fn find_lsb_non_empty(mut word: u32, value: bool) -> i32 {
    // If we are looking for 0, negate `word` and look for 1.
    if !value {
        word = !word;
    }
    word.trailing_zeros() as i32
}

impl<'a> Bitmap<'a> {
    /// `Bitmap(int num_bits, bool clear_bits)`: a bitmap with memory owned by
    /// the bitmap. If `clear_bits` is false, the bits are not cleared. Here the
    /// memory is always zeroed, since uninitialized memory is not used.
    ///
    /// # Panics
    ///
    /// Panics if `num_bits` is negative.
    pub fn new(num_bits: i32, clear_bits: bool) -> Self {
        assert!(num_bits >= 0, "negative number of bits");
        let words = required_array_size(num_bits as usize);
        let mut bitmap = Self {
            num_bits,
            map: Storage::Owned(vec![0; words]),
        };
        // Initialize all of the bits.
        if clear_bits {
            bitmap.clear();
        }
        bitmap
    }

    /// `Bitmap(base::span<uint32_t> map, size_t num_bits)`: a bitmap whose
    /// storage the caller provides. The span is trimmed to the words that
    /// `num_bits` needs, if it is longer.
    pub fn from_span(map: &'a mut [u32], num_bits: usize) -> Self {
        let words = required_array_size(num_bits).min(map.len());
        let trimmed = &mut map[..words];
        Self {
            num_bits: i32::try_from(num_bits).unwrap_or(i32::MAX),
            map: Storage::Borrowed(trimmed),
        }
    }

    /// The words of the bitmap, `map_`.
    fn words(&self) -> &[u32] {
        match &self.map {
            Storage::Owned(words) => words,
            Storage::Borrowed(words) => words,
        }
    }

    /// The words of the bitmap, `map_`, to be changed.
    fn words_mut(&mut self) -> &mut [u32] {
        match &mut self.map {
            Storage::Owned(words) => words,
            Storage::Borrowed(words) => words,
        }
    }

    /// `Resize(int num_bits, bool clear_bits)`. If `num_bits` is smaller, the
    /// extra bits are discarded. If it is bigger, the extra bits are cleared if
    /// `clear_bits` is true.
    pub fn resize(&mut self, num_bits: i32, clear_bits: bool) {
        let old_maxsize = self.num_bits;
        let old_array_size = self.words().len();
        let new_array_size = required_array_size(num_bits.max(0) as usize);
        if new_array_size != old_array_size {
            let mut new_map = vec![0u32; new_array_size];
            // Always clear the unused bits in the last word.
            if let Some(last) = new_map.last_mut() {
                *last = 0;
            }
            let copied = new_array_size.min(old_array_size);
            let old_words = self.words();
            new_map[..copied].copy_from_slice(&old_words[..copied]);
            self.map = Storage::Owned(new_map);
        }
        self.num_bits = num_bits;
        if old_maxsize < self.num_bits && clear_bits {
            self.set_range(old_maxsize, self.num_bits, false);
        }
    }

    /// `Size()`: the number of bits in the bitmap.
    pub fn size(&self) -> i32 {
        self.num_bits
    }

    /// `ArraySize()`: the number of 32-bit words in the bitmap.
    pub fn array_size(&self) -> i32 {
        self.words().len() as i32
    }

    /// `SetAll(bool value)`: sets all the bits to true or false.
    pub fn set_all(&mut self, value: bool) {
        let fill = if value { u32::MAX } else { 0 };
        self.words_mut().fill(fill);
    }

    /// `Clear()`: clears all bits.
    pub fn clear(&mut self) {
        self.set_all(false);
    }

    /// `Set(int index, bool value)`.
    pub fn set(&mut self, index: i32, value: bool) {
        debug_assert!(index < self.num_bits);
        debug_assert!(index >= 0);
        let i = (index & (INT_BITS - 1)) as u32;
        let j = (index / INT_BITS) as usize;
        let word = &mut self.words_mut()[j];
        if value {
            *word |= 1u32 << i;
        } else {
            *word &= !(1u32 << i);
        }
    }

    /// `Get(int index)`.
    pub fn get(&self, index: i32) -> bool {
        debug_assert!(index < self.num_bits);
        debug_assert!(index >= 0);
        let i = (index & (INT_BITS - 1)) as u32;
        let j = (index / INT_BITS) as usize;
        (self.words()[j] & (1u32 << i)) != 0
    }

    /// `Toggle(int index)`.
    pub fn toggle(&mut self, index: i32) {
        debug_assert!(index < self.num_bits);
        debug_assert!(index >= 0);
        let i = (index & (INT_BITS - 1)) as u32;
        let j = (index / INT_BITS) as usize;
        self.words_mut()[j] ^= 1u32 << i;
    }

    /// `SetMapElement(int array_index, uint32_t value)`.
    pub fn set_map_element(&mut self, array_index: i32, value: u32) {
        debug_assert!(array_index >= 0);
        self.words_mut()[array_index as usize] = value;
    }

    /// `GetMapElement(int array_index)`.
    pub fn get_map_element(&self, array_index: i32) -> u32 {
        debug_assert!(array_index >= 0);
        self.words()[array_index as usize]
    }

    /// `SetMap(base::span<const uint32_t> map)`: copies the words of `map`. If
    /// `map` is longer than the bitmap, the end of `map` is ignored.
    pub fn set_map(&mut self, map: &[u32]) {
        let words = self.words_mut();
        let copied = map.len().min(words.len());
        words[..copied].copy_from_slice(&map[..copied]);
    }

    /// `GetSpan()`: the words of the bitmap.
    pub fn get_span(&self) -> &[u32] {
        self.words()
    }

    /// `SetRange(int begin, int end, bool value)`: sets the bits from `begin`
    /// (inclusive) to `end` (exclusive).
    pub fn set_range(&mut self, mut begin: i32, mut end: i32, value: bool) {
        debug_assert!(begin <= end);
        let start_offset = begin & (INT_BITS - 1);
        if start_offset != 0 {
            // Set the bits in the first word.
            let len = (end - begin).min(INT_BITS - start_offset);
            self.set_word_bits(begin, len, value);
            begin += len;
        }
        if begin == end {
            return;
        }
        // Now set the bits in the last word.
        let end_offset = end & (INT_BITS - 1);
        end -= end_offset;
        self.set_word_bits(end, end_offset, value);
        // Set all the words in the middle.
        let first = (begin / INT_BITS) as usize;
        let last = (end / INT_BITS) as usize;
        let fill = if value { u32::MAX } else { 0 };
        self.words_mut()[first..last].fill(fill);
    }

    /// `TestRange(int begin, int end, bool value)`: true if any bit from
    /// `begin` (inclusive) to `end` (exclusive) is set to `value`.
    /// `0 <= begin <= end <= Size()` is required.
    pub fn test_range(&self, begin: i32, end: i32, value: bool) -> bool {
        debug_assert!(begin < self.num_bits);
        debug_assert!(end <= self.num_bits);
        debug_assert!(begin <= end);
        debug_assert!(begin >= 0);
        debug_assert!(end >= 0);
        // Return false immediately if the range is empty.
        if begin == end {
            return false;
        }
        // Calculate the indices of the words containing the first and last bits,
        // along with the positions of the bits within those words.
        let mut word = begin / INT_BITS;
        let mut offset = begin & (INT_BITS - 1);
        let last_word = (end - 1) / INT_BITS;
        let last_offset = (end - 1) & (INT_BITS - 1);
        let words = self.words();
        // If we are looking for zeros, negate the data from the map.
        let mut this_word = words[word as usize];
        if !value {
            this_word = !this_word;
        }
        // If the range spans multiple words, discard the extraneous bits of the
        // first word by shifting to the right, and then test the remaining bits.
        if word < last_word {
            if (this_word >> offset) != 0 {
                return true;
            }
            offset = 0;
            word += 1;
            // Test each of the "middle" words that lies completely within the range.
            while word < last_word {
                this_word = words[word as usize];
                word += 1;
                if !value {
                    this_word = !this_word;
                }
                if this_word != 0 {
                    return true;
                }
            }
        }
        // Test the portion of the last word that lies within the range. (This logic
        // also handles the case where the entire range lies within a single word.)
        let mask = 2u32
            .wrapping_shl((last_offset - offset) as u32)
            .wrapping_sub(1)
            .wrapping_shl(offset as u32);
        this_word = words[last_word as usize];
        if !value {
            this_word = !this_word;
        }
        (this_word & mask) != 0
    }

    /// `FindNextBit(int* index, int limit, bool value)`: scans from bit `*index`
    /// for a bit set to `value`, before `limit`. If one is found, sets `*index`
    /// to it and returns true.
    pub fn find_next_bit(&self, index: &mut i32, limit: i32, value: bool) -> bool {
        debug_assert!(*index < self.num_bits);
        debug_assert!(limit <= self.num_bits);
        debug_assert!(*index <= limit);
        debug_assert!(*index >= 0);
        debug_assert!(limit >= 0);
        let bit_index = *index;
        if bit_index >= limit || limit <= 0 {
            return false;
        }
        // From now on limit != 0, since if it was we would have returned false.
        let mut word_index = bit_index >> LOG_INT_BITS;
        let words = self.words();
        let mut one_word = words[word_index as usize];
        // Simple optimization where we can immediately return true if the first
        // bit is set. This helps for cases where many bits are set, and doesn't
        // hurt too much if not.
        if self.get(bit_index) == value {
            return true;
        }
        let first_bit_offset = bit_index & (INT_BITS - 1);
        // First word is special - we need to mask off leading bits.
        let mut mask = u32::MAX << first_bit_offset;
        if value {
            one_word &= mask;
        } else {
            one_word |= !mask;
        }
        let empty_value = if value { 0 } else { u32::MAX };
        // Loop through all but the last word. Note that 'limit' is one past the
        // last bit we want to check, and we don't want to read past the end of
        // the words. E.g. if num_bits_ == 32 only words[0] is valid, so we want
        // to avoid reading words[1] when limit == 32.
        let last_word_index = (limit - 1) >> LOG_INT_BITS;
        while word_index < last_word_index {
            if one_word != empty_value {
                *index = (word_index << LOG_INT_BITS) + find_lsb_non_empty(one_word, value);
                return true;
            }
            word_index += 1;
            one_word = words[word_index as usize];
        }
        // Last word is special - we may need to mask off trailing bits. Note that
        // 'limit' is one past the last bit we want to check, and if limit is a
        // multiple of 32 we want to check all bits in this word.
        let last_bit_offset = (limit - 1) & (INT_BITS - 1);
        mask = 0xFFFF_FFFE_u32 << last_bit_offset;
        if value {
            one_word &= !mask;
        } else {
            one_word |= mask;
        }
        if one_word != empty_value {
            *index = (word_index << LOG_INT_BITS) + find_lsb_non_empty(one_word, value);
            return true;
        }
        false
    }

    /// `FindNextSetBitBeforeLimit(int* index, int limit)`.
    pub fn find_next_set_bit_before_limit(&self, index: &mut i32, limit: i32) -> bool {
        self.find_next_bit(index, limit, true)
    }

    /// `FindNextSetBit(int* index)`.
    pub fn find_next_set_bit(&self, index: &mut i32) -> bool {
        self.find_next_set_bit_before_limit(index, self.num_bits)
    }

    /// `FindBits(int* index, int limit, bool value)`: finds the first bit set to
    /// `value` from `*index`, and counts the consecutive bits set to `value`
    /// before `limit`. Returns 0 if no bit is found.
    pub fn find_bits(&self, index: &mut i32, limit: i32, value: bool) -> i32 {
        debug_assert!(*index < self.num_bits);
        debug_assert!(limit <= self.num_bits);
        debug_assert!(*index <= limit);
        debug_assert!(*index >= 0);
        debug_assert!(limit >= 0);
        if !self.find_next_bit(index, limit, value) {
            return 0;
        }
        // Now see how many bits have the same value.
        let mut end = *index;
        if !self.find_next_bit(&mut end, limit, !value) {
            return limit - *index;
        }
        end - *index
    }

    /// `GetMapForTesting()`: the bytes of the words, in native byte order.
    pub fn get_map_for_testing(&self) -> Cow<'_, [u8]> {
        let bytes: Vec<u8> = self
            .words()
            .iter()
            .flat_map(|word| word.to_ne_bytes())
            .collect();
        Cow::Owned(bytes)
    }

    /// `HasAllocatedMapForTesting()`: true if the bitmap owns its memory.
    pub fn has_allocated_map_for_testing(&self) -> bool {
        matches!(&self.map, Storage::Owned(words) if !words.is_empty())
    }

    /// `SetWordBits(int start, int len, bool value)`: sets `len` bits from
    /// `start` to `value`. The bits must be in the same word, and `len < 32`.
    fn set_word_bits(&mut self, start: i32, len: i32, value: bool) {
        debug_assert!(len < INT_BITS);
        debug_assert!(len >= 0);
        if len == 0 {
            return;
        }
        let word = (start / INT_BITS) as usize;
        let offset = (start % INT_BITS) as u32;
        let mut to_add = u32::MAX << len;
        to_add = (!to_add) << offset;
        let slot = &mut self.words_mut()[word];
        if value {
            *slot |= to_add;
        } else {
            *slot &= !to_add;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn over_allocate() {
        // Test that we don't over allocate on boundaries.
        let map32 = Bitmap::new(32, false);
        assert_eq!(1, map32.array_size());
        let map64 = Bitmap::new(64, false);
        assert_eq!(2, map64.array_size());
    }

    #[test]
    fn default_constructor() {
        // The default constructor does not allocate a bitmap.
        let map = Bitmap::default();
        assert_eq!(0, map.size());
        assert_eq!(0, map.array_size());
        assert!(!map.has_allocated_map_for_testing());
    }

    #[test]
    fn basics() {
        let mut bitmap = Bitmap::new(80, true);
        let value = 0x74f1_0060;
        // Test proper allocation size.
        assert_eq!(80, bitmap.size());
        assert_eq!(3, bitmap.array_size());
        // Test set_map_element and get_map_element.
        assert_eq!(0, bitmap.get_map_element(1));
        bitmap.set_map_element(1, value);
        assert_eq!(value, bitmap.get_map_element(1));
        // Test set and get.
        assert!(bitmap.get(48));
        assert!(!bitmap.get(49));
        assert!(!bitmap.get(50));
        bitmap.set(49, true);
        assert!(bitmap.get(48));
        assert!(bitmap.get(49));
        assert!(!bitmap.get(50));
        bitmap.set(49, false);
        assert!(bitmap.get(48));
        assert!(!bitmap.get(49));
        assert!(!bitmap.get(50));
        for i in 0..80 {
            bitmap.set(i, i % 7 == 0);
        }
        for i in 0..80 {
            assert_eq!(bitmap.get(i), i % 7 == 0);
        }
    }

    #[test]
    fn toggle() {
        const SIZE: i32 = 100;
        let mut map = Bitmap::new(SIZE, true);
        for i in (0..100).step_by(3) {
            map.toggle(i);
        }
        for i in (0..100).step_by(9) {
            map.toggle(i);
        }
        for i in 0..100 {
            assert_eq!((i % 3 == 0) && (i % 9 != 0), map.get(i));
        }
    }

    #[test]
    fn resize() {
        let size1 = 50;
        let size2 = 100;
        let size3 = 30;
        let mut map = Bitmap::new(size1, true);
        map.resize(size1, true);
        assert_eq!(size1, map.size());
        assert!(!map.get(0));
        assert!(!map.get(size1 - 1));
        map.resize(size2, true);
        assert!(!map.get(size1 - 1));
        assert!(!map.get(size1));
        assert!(!map.get(size2 - 1));
        assert_eq!(size2, map.size());
        map.resize(size3, true);
        assert!(!map.get(size3 - 1));
        assert_eq!(size3, map.size());
    }

    #[test]
    fn map() {
        // Tests set_map and get_map_for_testing, and the constructor that takes
        // a span.
        let map_size = 80usize;
        let local_map: Vec<u8> = (0..map_size).map(|i| i as u8).collect();
        let mut bitmap = Bitmap::new((map_size * 8) as i32, false);
        bitmap.set_map(&to_uint32_span(&local_map));
        for i in 0..map_size {
            assert_eq!(i % 2 == 1, bitmap.get((i * 8) as i32));
        }
        assert_eq!(local_map, bitmap.get_map_for_testing().into_owned());

        // A bitmap that shares the storage of the words. Safe Rust cannot also
        // change the bytes that the words alias, so the C++ byte write is a write
        // through the bitmap: byte 40 becomes 'a', which is in word 10.
        let mut words = to_uint32_span(&local_map);
        let changed_word = u32::from_ne_bytes([b'a', 41, 42, 43]);
        let mut expected = local_map.clone();
        expected[40] = b'a';
        {
            let mut bitmap2 = Bitmap::from_span(&mut words, map_size * 8);
            assert_eq!(local_map, bitmap2.get_map_for_testing().into_owned());
            bitmap2.set_map_element(10, changed_word);
            assert_eq!(expected, bitmap2.get_map_for_testing().into_owned());
        }
        // The change is in the caller's words, and the copy does not see it.
        assert_eq!(changed_word, words[10]);
        assert_eq!(local_map, bitmap.get_map_for_testing().into_owned());
        assert_ne!(expected, bitmap.get_map_for_testing().into_owned());
    }

    #[test]
    fn set_all() {
        // Tests set_all and clear.
        let map_size = 80usize;
        let ones = vec![0xffu8; map_size];
        let zeros = vec![0u8; map_size];
        let mut map = Bitmap::new((map_size * 8) as i32, true);
        assert_eq!(zeros, map.get_map_for_testing().into_owned());
        map.set_all(true);
        assert_eq!(ones, map.get_map_for_testing().into_owned());
        map.set_all(false);
        assert_eq!(zeros, map.get_map_for_testing().into_owned());
        map.set_all(true);
        map.clear();
        assert_eq!(zeros, map.get_map_for_testing().into_owned());
    }

    #[test]
    fn range() {
        // Tests set_range() and test_range().
        let mut map = Bitmap::new(100, true);
        assert!(!map.test_range(0, 100, true));
        map.set(50, true);
        assert!(map.test_range(0, 100, true));
        map.set_all(false);
        assert!(!map.test_range(0, 1, true));
        assert!(!map.test_range(30, 31, true));
        assert!(!map.test_range(98, 99, true));
        assert!(!map.test_range(99, 100, true));
        assert!(!map.test_range(0, 100, true));
        assert!(map.test_range(0, 1, false));
        assert!(map.test_range(31, 32, false));
        assert!(map.test_range(32, 33, false));
        assert!(map.test_range(99, 100, false));
        assert!(map.test_range(0, 32, false));
        map.set_range(11, 21, true);
        for i in 0..100 {
            assert_eq!(map.get(i), (11..21).contains(&i));
        }
        assert!(map.test_range(0, 32, true));
        assert!(map.test_range(0, 100, true));
        assert!(map.test_range(11, 21, true));
        assert!(map.test_range(15, 16, true));
        assert!(map.test_range(5, 12, true));
        assert!(map.test_range(5, 11, false));
        assert!(map.test_range(20, 60, true));
        assert!(map.test_range(21, 60, false));
        map.set_all(true);
        assert!(!map.test_range(0, 100, false));
        map.set_range(70, 99, false);
        assert!(map.test_range(69, 99, false));
        assert!(map.test_range(70, 100, false));
        assert!(!map.test_range(70, 99, true));
    }

    #[test]
    fn find_next_set_bit_before_limit() {
        // Only bits from 111 to 277 are checked (limit bit == 278). All the
        // multiples of 27 in that range are found.
        let mut map = Bitmap::new(500, true);
        for i in 0..500 {
            map.set(i, i % 27 == 0);
        }
        let mut find_me = 135; // First one expected.
        let mut index = 111;
        while map.find_next_set_bit_before_limit(&mut index, 278) {
            assert_eq!(index, find_me);
            find_me += 27;
            index += 1;
        }
        assert_eq!(find_me, 297); // The next find_me after 278.
    }

    #[test]
    fn find_next_set_bit_before_limit_aligned() {
        // Aligned scans.
        let mut map = Bitmap::new(256, true);
        for i in 0..256 {
            map.set(i, i % 32 == 0);
        }
        for i in (0..256).step_by(32) {
            let mut index = i + 1;
            assert!(!map.find_next_set_bit_before_limit(&mut index, i + 32));
        }
    }

    #[test]
    fn find_next_set_bit() {
        // Every bit of the map is checked. The multiples of 7 from 0 to 98 are
        // found.
        let mut map = Bitmap::new(100, true);
        for i in 0..100 {
            map.set(i, i % 7 == 0);
        }
        let mut find_me = 0; // First one expected.
        let mut index = 0;
        while map.find_next_set_bit(&mut index) {
            assert_eq!(index, find_me);
            find_me += 7;
            index += 1;
        }
        assert_eq!(find_me, 105); // The next find_me after 98.
    }

    #[test]
    fn find_next_bit() {
        // Almost the same test as find_next_set_bit, but zeros are found.
        let mut map = Bitmap::new(100, false);
        map.set_all(true);
        for i in 0..100 {
            map.set(i, i % 7 != 0);
        }
        let mut find_me = 0; // First one expected.
        let mut index = 0;
        while map.find_next_bit(&mut index, 100, false) {
            assert_eq!(index, find_me);
            find_me += 7;
            index += 1;
        }
        assert_eq!(find_me, 105); // The next find_me after 98.
    }

    #[test]
    fn simple_find_bits() {
        let mut bitmap = Bitmap::new(64, true);
        bitmap.set_map_element(0, 0x7ff1_0060);
        // Bit at index off.
        let mut index = 0;
        assert_eq!(5, bitmap.find_bits(&mut index, 63, false));
        assert_eq!(0, index);
        assert_eq!(2, bitmap.find_bits(&mut index, 63, true));
        assert_eq!(5, index);
        index = 0;
        assert_eq!(2, bitmap.find_bits(&mut index, 63, true));
        assert_eq!(5, index);
        index = 6;
        assert_eq!(9, bitmap.find_bits(&mut index, 63, false));
        assert_eq!(7, index);
        // Bit at index on.
        index = 16;
        assert_eq!(1, bitmap.find_bits(&mut index, 63, true));
        assert_eq!(16, index);
        index = 17;
        assert_eq!(11, bitmap.find_bits(&mut index, 63, true));
        assert_eq!(20, index);
        index = 31;
        assert_eq!(0, bitmap.find_bits(&mut index, 63, true));
        assert_eq!(31, index);
        // With a limit.
        index = 8;
        assert_eq!(0, bitmap.find_bits(&mut index, 16, true));
    }

    #[test]
    fn multi_word_find_bits() {
        let mut bitmap = Bitmap::new(500, true);
        bitmap.set_map_element(10, 0xff00);
        let mut index = 0;
        assert_eq!(0, bitmap.find_bits(&mut index, 300, true));
        assert_eq!(8, bitmap.find_bits(&mut index, 500, true));
        assert_eq!(328, index);
        bitmap.set_map_element(10, 0xff00_0000);
        bitmap.set_map_element(11, 0xff);
        index = 0;
        assert_eq!(16, bitmap.find_bits(&mut index, 500, true));
        assert_eq!(344, index);
        index = 0;
        assert_eq!(4, bitmap.find_bits(&mut index, 348, true));
        assert_eq!(344, index);
    }
}
