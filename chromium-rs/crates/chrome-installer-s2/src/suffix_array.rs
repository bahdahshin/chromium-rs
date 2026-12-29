// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `components/zucchini/suffix_array.h`.
//!
//! The C++ code is a template over the input range, the key type and the
//! output iterator. Here the input is a slice, the suffix array is returned as
//! a `Vec<usize>`, and the internal recursion works on `usize` keys. Keys are
//! converted to `usize` once, which keeps their order for the unsigned types
//! that `SuffixKey` covers.

/// An unsigned key type for `induced_suffix_sort`.
pub trait SuffixKey: Copy + Ord {
    /// The key as an index into the buckets.
    fn index(self) -> usize;
}

macro_rules! impl_suffix_key {
    ($($t:ty),* $(,)?) => {
        $(
            impl SuffixKey for $t {
                fn index(self) -> usize {
                    self as usize
                }
            }
        )*
    };
}

impl_suffix_key!(u8, u16, u32, u64, usize);

/// `NaiveSuffixSort`: sorts all suffixes by comparing them. Quadratic in the
/// worst case, and used as a reference.
///
/// Returns the suffix array of `str`: the start offsets of the suffixes, in
/// increasing order of the suffixes.
pub fn naive_suffix_sort<K: Ord>(str: &[K]) -> Vec<usize> {
    let mut suffix_array: Vec<usize> = (0..str.len()).collect();
    suffix_array.sort_by(|&i, &j| {
        let suffix_i = str.get(i..).unwrap_or_default();
        let suffix_j = str.get(j..).unwrap_or_default();
        suffix_i.cmp(suffix_j)
    });
    suffix_array
}

/// The type of a suffix: S-type or L-type.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum SlType {
    /// `kSType`.
    S,
    /// `kLType`.
    L,
}

/// `InducedSuffixSort`: the SA-IS algorithm.
///
/// Returns the suffix array of `str`. Every key must be below `key_bound`,
/// which is the number of distinct key values.
///
/// # Panics
///
/// Panics if `str` has at least two entries and a key is not below
/// `key_bound`. The C++ code does not check this either.
pub fn induced_suffix_sort<K: SuffixKey>(str: &[K], key_bound: usize) -> Vec<usize> {
    let keys: Vec<usize> = str.iter().map(|key| key.index()).collect();
    let mut suffix_array = vec![0usize; keys.len()];
    if keys.len() >= 2 {
        assert!(
            keys.iter().all(|&key| key < key_bound),
            "every key must be below key_bound"
        );
    }
    suffix_sort(&keys, key_bound, &mut suffix_array);
    suffix_array
}

/// `Implementation::BuildSLPartition`: the type of each position, and the
/// number of LMS positions.
fn build_sl_partition(str: &[usize], key_bound: usize) -> (Vec<SlType>, usize) {
    let length = str.len();
    let mut sl_partition = vec![SlType::L; length];
    let mut lms_count = 0;
    let mut previous_type = SlType::L;
    let mut previous_key = key_bound;
    for i in (0..length).rev() {
        let current_key = str.get(i).copied().unwrap_or_default();
        if current_key > previous_key || previous_key == key_bound {
            if previous_type == SlType::S {
                lms_count += 1;
            }
            previous_type = SlType::L; // For next round.
        } else if current_key < previous_key {
            previous_type = SlType::S; // For next round.
        }
        sl_partition[i] = previous_type;
        previous_key = current_key; // For next round.
    }
    (sl_partition, lms_count)
}

/// `Implementation::FindLmsSuffixes`: the positions of the LMS suffixes, in
/// text order.
fn find_lms_suffixes(sl_partition: &[SlType]) -> Vec<usize> {
    let mut lms_indices = Vec::new();
    let mut previous_type = SlType::S;
    for (i, &sl) in sl_partition.iter().enumerate() {
        if sl == SlType::S && previous_type == SlType::L {
            lms_indices.push(i);
        }
        previous_type = sl;
    }
    lms_indices
}

/// `Implementation::MakeBucketCount`: the number of keys of each value.
fn make_bucket_count(str: &[usize], key_bound: usize) -> Vec<usize> {
    let mut buckets = vec![0usize; key_bound];
    for &key in str {
        if let Some(count) = buckets.get_mut(key) {
            *count += 1;
        }
    }
    buckets
}

/// `Implementation::InducedSort`.
fn induced_sort(
    str: &[usize],
    sl_partition: &[SlType],
    lms_indices: &[usize],
    buckets: &[usize],
    suffix_array: &mut [usize],
) {
    let length = str.len();
    suffix_array[..length].fill(length);
    let mut bucket_bounds = prefix_sums(buckets);
    for &lms_index in lms_indices.iter().rev() {
        let key = str[lms_index];
        bucket_bounds[key] -= 1;
        suffix_array[bucket_bounds[key]] = lms_index;
    }

    // Bounds of the start of each bucket.
    bucket_bounds[0] = 0;
    let mut sum = 0;
    for (bound, bucket) in bucket_bounds[1..].iter_mut().zip(buckets) {
        sum += bucket;
        *bound = sum;
    }
    // `bucket_bounds[i]` is now the sum of `buckets[0..i]`.
    if sl_partition[length - 1] == SlType::L {
        let key = str[length - 1];
        suffix_array[bucket_bounds[key]] = length - 1;
        bucket_bounds[key] += 1;
    }
    for i in 0..length {
        let suffix_index = suffix_array[i];
        if suffix_index != length && suffix_index > 0 && sl_partition[suffix_index - 1] == SlType::L
        {
            let suffix_index = suffix_index - 1;
            let key = str[suffix_index];
            suffix_array[bucket_bounds[key]] = suffix_index;
            bucket_bounds[key] += 1;
        }
    }

    bucket_bounds = prefix_sums(buckets);
    for i in (0..length).rev() {
        let suffix_index = suffix_array[i];
        if suffix_index != length && suffix_index > 0 && sl_partition[suffix_index - 1] == SlType::S
        {
            let suffix_index = suffix_index - 1;
            let key = str[suffix_index];
            bucket_bounds[key] -= 1;
            suffix_array[bucket_bounds[key]] = suffix_index;
        }
    }

    if sl_partition[length - 1] == SlType::S {
        let key = str[length - 1];
        bucket_bounds[key] -= 1;
        suffix_array[bucket_bounds[key]] = length - 1;
    }
}

/// The inclusive prefix sums of `values`: element `i` is the sum of
/// `values[0..=i]`.
fn prefix_sums(values: &[usize]) -> Vec<usize> {
    let mut sum = 0;
    values
        .iter()
        .map(|value| {
            sum += value;
            sum
        })
        .collect()
}

/// `Implementation::LabelLmsSubstrings`. Returns the label count, the LMS
/// positions in suffix array order, and their labels.
fn label_lms_substrings(
    str: &[usize],
    sl_partition: &[SlType],
    suffix_array: &[usize],
) -> (usize, Vec<usize>, Vec<usize>) {
    let length = str.len();
    let mut lms_indices = Vec::new();
    let mut lms_str = Vec::new();
    let mut label = 0;
    let mut previous_lms = 0;
    for &entry in suffix_array.iter().take(length) {
        if entry > 0 && sl_partition[entry] == SlType::S && sl_partition[entry - 1] == SlType::L {
            let current_lms = entry;
            if previous_lms != 0 {
                let mut current_lms_type = SlType::S;
                let mut previous_lms_type = SlType::S;
                for k in 0.. {
                    let current_lms_end = current_lms + k >= length
                        || (current_lms_type == SlType::L
                            && sl_partition[current_lms + k] == SlType::S);
                    let previous_lms_end = previous_lms + k >= length
                        || (previous_lms_type == SlType::L
                            && sl_partition[previous_lms + k] == SlType::S);
                    if current_lms_end && previous_lms_end {
                        break; // Previous and current substrings are identical.
                    } else if current_lms_end != previous_lms_end
                        || str[current_lms + k] != str[previous_lms + k]
                    {
                        label += 1;
                        break;
                    }
                    current_lms_type = sl_partition[current_lms + k];
                    previous_lms_type = sl_partition[previous_lms + k];
                }
            }
            lms_indices.push(entry);
            lms_str.push(label);
            previous_lms = current_lms;
        }
    }
    (label + 1, lms_indices, lms_str)
}

/// `Implementation::SuffixSort`. Writes the suffix array of `str` into the
/// first `str.len()` entries of `suffix_array`.
fn suffix_sort(str: &[usize], key_bound: usize, suffix_array: &mut [usize]) {
    let length = str.len();
    if length == 1 {
        suffix_array[0] = 0;
    }
    if length < 2 {
        return;
    }

    let (sl_partition, lms_count) = build_sl_partition(str, key_bound);
    let mut lms_indices = find_lms_suffixes(&sl_partition);
    debug_assert_eq!(lms_indices.len(), lms_count);
    let buckets = make_bucket_count(str, key_bound);

    if lms_indices.len() > 1 {
        induced_sort(str, &sl_partition, &lms_indices, &buckets, suffix_array);
        let (label_count, sorted_lms_indices, mut lms_str) =
            label_lms_substrings(str, &sl_partition, suffix_array);
        lms_indices = sorted_lms_indices;
        if label_count < lms_str.len() {
            // Store the labels at the LMS positions, then reduce the string.
            for (&lms_index, &label) in lms_indices.iter().zip(&lms_str) {
                suffix_array[lms_index] = label;
            }
            let mut previous_type = SlType::S;
            let mut reduced_str = Vec::with_capacity(lms_str.len());
            let mut reduced_indices = Vec::with_capacity(lms_str.len());
            for (i, &sl) in sl_partition.iter().enumerate() {
                if sl == SlType::S && previous_type == SlType::L {
                    reduced_str.push(suffix_array[i]);
                    reduced_indices.push(i);
                }
                previous_type = sl;
            }
            lms_str = reduced_str;
            lms_indices = reduced_indices;

            suffix_sort(&lms_str, label_count, suffix_array);
            for slot in suffix_array.iter_mut().take(lms_indices.len()) {
                *slot = lms_indices[*slot];
            }
            for (i, slot) in lms_indices.iter_mut().enumerate() {
                *slot = suffix_array[i];
            }
        }
    }

    induced_sort(str, &sl_partition, &lms_indices, &buckets, suffix_array);
}

/// `SuffixLowerBound`: the index of the first suffix that is not less than the
/// key `key`, in the suffix array `suffix_array` of `str`. Returns
/// `suffix_array.len()` if every suffix is less than `key`.
///
/// Returns `None` if `str` is shorter than `suffix_array`, or if an entry of
/// `suffix_array` is not an offset into `str`. The C++ code does not check.
pub fn suffix_lower_bound<K: Ord>(suffix_array: &[usize], str: &[K], key: &[K]) -> Option<usize> {
    let n = suffix_array.len();
    let m = key.len();
    if n == 0 {
        return Some(0);
    }

    // Compares the suffix at `suffix_offset` with `key`, given that the first
    // `lcp` bytes are known to be equal. Returns the sign and the new `lcp`.
    let compare_suffix = |suffix_offset: usize, lcp: usize| -> Option<(i32, usize)> {
        if suffix_offset > n || str.len() < n {
            return None;
        }
        let suffix_len = n - suffix_offset;
        let lcp_lim = m.min(suffix_len);
        let mut lcp = lcp;
        while lcp < lcp_lim {
            let suffix_key = str.get(suffix_offset + lcp)?;
            let key_key = key.get(lcp)?;
            if suffix_key != key_key {
                let sign = if suffix_key < key_key { -1 } else { 1 };
                return Some((sign, lcp));
            }
            lcp += 1;
        }
        if lcp == m {
            return Some((if m < suffix_len { 1 } else { 0 }, lcp));
        }
        Some((-1, lcp))
    };

    let first_offset = *suffix_array.first()?;
    let (cmp_first_sign, cmp_first_lcp) = compare_suffix(first_offset, 0)?;
    if cmp_first_sign >= 0 {
        return Some(0);
    }
    let last_offset = *suffix_array.get(n - 1)?;
    let (cmp_last_sign, cmp_last_lcp) = compare_suffix(last_offset, 0)?;
    if cmp_last_sign < 0 {
        return Some(n);
    }

    // The suffix at `lo` is less than the key, and the suffix at `hi` is not.
    let mut lo = 0usize;
    let mut hi = n - 1;
    let mut lcp_lo = cmp_first_lcp;
    let mut lcp_hi = cmp_last_lcp;
    while hi - lo > 1 {
        let mid = lo + (hi - lo) / 2;
        let offset = *suffix_array.get(mid)?;
        let (sign, lcp) = compare_suffix(offset, lcp_lo.min(lcp_hi))?;
        if sign < 0 {
            lo = mid;
            lcp_lo = lcp;
        } else {
            hi = mid;
            lcp_hi = lcp;
        }
    }
    Some(hi)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// `kNumChar`: the number of byte values.
    const NUM_CHAR: usize = 256;

    /// The bytes of `text`, as keys.
    fn keys(text: &[u8]) -> Vec<usize> {
        text.iter().map(|&byte| usize::from(byte)).collect()
    }

    #[test]
    fn build_sl_partition() {
        use SlType::{L, S};
        // Checks the types, and the LMS positions, of the string `text`.
        let check = |expected_sl: &[SlType], expected_lms: &[usize], text: &[u8]| {
            let (sl_partition, lms_count) = super::build_sl_partition(&keys(text), NUM_CHAR);
            assert_eq!(expected_lms.len(), lms_count);
            assert_eq!(expected_sl, sl_partition.as_slice());
            assert_eq!(expected_lms, find_lms_suffixes(expected_sl).as_slice());
        };
        check(&[], &[], b"");
        check(&[L], &[], b"a");
        check(&[L, L], &[], b"ba");
        check(&[S, L], &[], b"ab");
        check(&[S, S, L], &[], b"aab");
        check(&[L, L, L], &[], b"bba");
        check(&[L, S, L], &[1], b"bab");
        check(&[L, S, S, L], &[1], b"baab");
        // zucchini
        check(&[L, L, S, S, S, S, L, L], &[2], b"zucchini");
    }

    #[test]
    fn bucket_count() {
        let count = |text: &[u8], key_bound: usize| make_bucket_count(&keys(text), key_bound);
        assert_eq!(vec![0, 0, 0, 0], count(&[], 4));
        assert_eq!(vec![1, 0, 0, 0], count(&[0], 4));
        assert_eq!(vec![0, 2, 0, 1], count(&[1, 1, 3], 4));
    }

    /// Runs `InducedSort` on `text`, with the types and buckets of byte keys.
    fn induced_sort_substring(text: &[u8]) -> Vec<usize> {
        let str_keys = keys(text);
        let (sl_partition, lms_count) = super::build_sl_partition(&str_keys, NUM_CHAR);
        let lms_indices = find_lms_suffixes(&sl_partition);
        assert_eq!(lms_count, lms_indices.len());
        let buckets = make_bucket_count(&str_keys, NUM_CHAR);
        let mut suffix_array = vec![0usize; str_keys.len()];
        induced_sort(
            &str_keys,
            &sl_partition,
            &lms_indices,
            &buckets,
            &mut suffix_array,
        );
        suffix_array
    }

    #[test]
    fn induced_sort_substring_cases() {
        // L; a$
        assert_eq!(vec![0], induced_sort_substring(b"a"));
        // SL; ab$, b$
        assert_eq!(vec![0, 1], induced_sort_substring(b"ab"));
        // LL; a$, ba$
        assert_eq!(vec![1, 0], induced_sort_substring(b"ba"));
        // SLL; a$, aba$, ba$
        assert_eq!(vec![2, 0, 1], induced_sort_substring(b"aba"));
        // LSL; ab$, b$, ba
        assert_eq!(vec![1, 2, 0], induced_sort_substring(b"bab"));
        // SSL; aab$, ab$, b$
        assert_eq!(vec![0, 1, 2], induced_sort_substring(b"aab"));
        // LSSL; aab$, ab$, b$, ba
        assert_eq!(vec![1, 2, 3, 0], induced_sort_substring(b"baab"));
    }

    fn test_strs() -> Vec<&'static [u8]> {
        vec![
            b"",
            b"a",
            b"aa",
            b"za",
            b"CACAO",
            b"aaaaa",
            b"banana",
            b"tobeornottobe",
            b"The quick brown fox jumps over the lazy dog.",
            b"elephantelephantelephantelephantelephant",
            b"walawalawashington",
            b"-------------------------",
            b"011010011001011010010110011010010",
            b"3141592653589793238462643383279502884197169399375105",
            b"\xFF\xFE\xFF\xFE\xFD\x80\x30\x31\x32\x80\x30\xFF\x01\xAB\xCD",
            b"abccbaabccbaabccbaabccbaabccbaabccbaabccbaabccba",
            b"0123456789876543210",
            b"9876543210123456789",
            b"aababcabcdabcdeabcdefabcdefg",
            b"asdhklgalksdjghalksdjghalksdjgh",
        ]
    }

    /// Checks that `suffix_array` is a permutation of the offsets of `text`,
    /// and that its suffixes are strictly ordered.
    fn check_suffix_array(text: &[u8], suffix_array: &[usize]) {
        assert_eq!(text.len(), suffix_array.len());
        let mut sorted = suffix_array.to_vec();
        sorted.sort_unstable();
        for (i, offset) in sorted.iter().enumerate() {
            assert_eq!(i, *offset);
        }
        for pair in suffix_array.windows(2) {
            let suffix1 = text.get(pair[0]..).unwrap_or_default();
            let suffix2 = text.get(pair[1]..).unwrap_or_default();
            assert!(suffix1 < suffix2);
        }
    }

    #[test]
    fn naive_suffix_sort_cases() {
        for text in test_strs() {
            check_suffix_array(text, &naive_suffix_sort(text));
        }
    }

    #[test]
    fn induced_suffix_sort_sort_cases() {
        for text in test_strs() {
            check_suffix_array(text, &induced_suffix_sort(text, NUM_CHAR));
        }
    }

    /// A sequence that has every character.
    #[test]
    fn all_char() {
        let all_char: Vec<u8> = (0..=255).collect();
        let suffix_array = induced_suffix_sort(&all_char, NUM_CHAR);
        for (i, offset) in suffix_array.iter().enumerate() {
            assert_eq!(i, *offset);
        }

        let all_char_reverse: Vec<u8> = all_char.iter().rev().copied().collect();
        let suffix_array = induced_suffix_sort(&all_char_reverse, NUM_CHAR);
        for (i, offset) in suffix_array.iter().enumerate() {
            assert_eq!(NUM_CHAR - i - 1, *offset);
        }
    }

    /// Checks that the lower bound of `search` in the suffixes of `base` is
    /// where the C++ test expects it.
    fn test_suffix_lower_bound(base: &[u8], search: &[u8]) {
        let suffix_array = naive_suffix_sort(base);
        let pos =
            suffix_lower_bound(&suffix_array, base, search).expect("the suffix array is valid");
        if pos > 0 {
            // Previous suffix is less than `search`.
            let suffix = base.get(suffix_array[pos - 1]..).unwrap_or_default();
            assert!(suffix < search);
        }
        if let Some(&offset) = suffix_array.get(pos) {
            // Current suffix is greater or equal to `search`.
            let suffix = base.get(offset..).unwrap_or_default();
            assert!(suffix >= search);
        }
    }

    #[test]
    fn lower_bound() {
        test_suffix_lower_bound(b"", b"");
        test_suffix_lower_bound(b"", b"a");
        test_suffix_lower_bound(b"b", b"");
        test_suffix_lower_bound(b"b", b"a");
        test_suffix_lower_bound(b"b", b"c");
        test_suffix_lower_bound(b"b", b"bc");
        test_suffix_lower_bound(b"aa", b"a");
        test_suffix_lower_bound(b"aa", b"aa");
        let sentence: &[u8] = b"the quick brown fox jumps over the lazy dog.";
        // Entire string: exact and unique.
        test_suffix_lower_bound(sentence, sentence);
        // Empty string: exact and non-unique.
        test_suffix_lower_bound(sentence, b"");
        // Exact and unique suffix matches.
        test_suffix_lower_bound(sentence, b".");
        test_suffix_lower_bound(sentence, b"the lazy dog.");
        // Exact and unique non-suffix matches.
        test_suffix_lower_bound(sentence, b"quick");
        test_suffix_lower_bound(sentence, b"the quick");
        // Partial and unique matches.
        test_suffix_lower_bound(sentence, b"fox jumps with the hosps");
        test_suffix_lower_bound(sentence, b"xyz");
        // Exact and non-unique match: take lexicographical first.
        test_suffix_lower_bound(sentence, b"the");
        test_suffix_lower_bound(sentence, b" ");
        // Partial and non-unique match.
        test_suffix_lower_bound(sentence, b"the apple");
        test_suffix_lower_bound(sentence, b"the opera");
        test_suffix_lower_bound(sentence, b"the zebra");
        // Prefix match dominates suffix match (unique).
        test_suffix_lower_bound(sentence, b"over quick brown fox");
        // Empty matches.
        test_suffix_lower_bound(sentence, b",");
        test_suffix_lower_bound(sentence, b"1234");
        test_suffix_lower_bound(sentence, b"THE QUICK BROWN FOX");
        test_suffix_lower_bound(sentence, b"(the");
    }

    #[test]
    fn lower_bound_exact() {
        for text in test_strs() {
            let suffix_array = induced_suffix_sort(text, NUM_CHAR);
            for lo in 0..text.len() {
                for hi in lo + 1..=text.len() {
                    let query = text.get(lo..hi).unwrap_or_default();
                    let pos = suffix_lower_bound(&suffix_array, text, query)
                        .expect("the suffix array is valid");
                    let offset = suffix_array.get(pos).copied().unwrap_or_default();
                    let suffix = text.get(offset..).unwrap_or_default();
                    assert!(suffix.starts_with(query));
                }
            }
        }
    }

    #[test]
    fn suffix_lower_bound_rejects_bad_offsets() {
        // An offset past the end is not a suffix of `text`.
        assert_eq!(None, suffix_lower_bound(&[5], b"ab", b"a"));
    }
}
