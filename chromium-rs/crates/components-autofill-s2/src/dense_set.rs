// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/autofill/core/common/dense_set.h`.
//!
//! `DenseSet` is a set of values with a small integral range, stored as a
//! bitset. The bounds of the range are given by a [`DenseSetBounds`] type, which
//! plays the role of the C++ `DenseSetTraits`.
//!
//! The word type of the storage is always `u64` here. The C++ picks `uint8_t`
//! to `uint64_t` by the range size; [`storage_size_in_bytes`] still reports the
//! size that the C++ `sizeof` would give.

use std::marker::PhantomData;
use std::ops::{BitAnd, BitAndAssign, BitOr, BitOrAssign, Not};

/// The number of bits in a word type.
pub trait BitWord:
    Copy
    + Eq
    + Ord
    + std::fmt::Debug
    + 'static
    + BitOr<Output = Self>
    + BitAnd<Output = Self>
    + BitOrAssign
    + BitAndAssign
    + Not<Output = Self>
{
    /// `kBitsPer<Word>`.
    const BITS: usize;
    /// The width of the word in bytes.
    const BYTES: usize;
    /// The word with no bits set.
    fn zero() -> Self;
    /// The word with bit `index` set. `index` must be below `BITS`.
    fn bit(index: usize) -> Self;
    /// The word with bits `0..index` set. `index` must be at most `BITS`.
    fn ones_below(index: usize) -> Self;
    /// The number of set bits.
    fn count_ones_of(self) -> u32;
    /// The number of leading zero bits.
    fn leading_zeros_of(self) -> u32;
    /// The number of trailing zero bits.
    fn trailing_zeros_of(self) -> u32;
}

macro_rules! bit_word {
    ($($t:ty),*) => {
        $(
            impl BitWord for $t {
                const BITS: usize = <$t>::BITS as usize;
                const BYTES: usize = std::mem::size_of::<$t>();
                fn zero() -> Self {
                    0
                }
                fn bit(index: usize) -> Self {
                    (1 as $t) << index
                }
                fn ones_below(index: usize) -> Self {
                    if index == 0 {
                        0
                    } else {
                        <$t>::MAX >> (<$t>::BITS as usize - index)
                    }
                }
                fn count_ones_of(self) -> u32 {
                    self.count_ones()
                }
                fn leading_zeros_of(self) -> u32 {
                    self.leading_zeros()
                }
                fn trailing_zeros_of(self) -> u32 {
                    self.trailing_zeros()
                }
            }
        )*
    };
}
bit_word!(u8, u16, u32, u64);

/// `PreviousBitIndex()`: the index of the highest set bit at or below `index`,
/// or -1 if there is none.
///
/// For example, `previous_bit_index(0b11010101u8, 5)` is 4.
pub fn previous_bit_index<W: BitWord>(word: W, index: usize) -> i64 {
    debug_assert!(index < W::BITS);
    // Bits 0 through `index` are kept.
    let mask = W::bit(index) | W::ones_below(index);
    W::BITS as i64 - 1 - i64::from((word & mask).leading_zeros_of())
}

/// `NextBitIndex()`: the index of the lowest set bit at or above `index`, or
/// `BITS` if there is none.
///
/// For example, `next_bit_index(0b10001011u8, 2)` is 3.
pub fn next_bit_index<W: BitWord>(word: W, index: usize) -> usize {
    debug_assert!(index < W::BITS);
    // Bits below `index` are cleared.
    let mask = !W::ones_below(index);
    (word & mask).trailing_zeros_of() as usize
}

/// Operations on a slice of words, shared by [`Bitset`] and [`DenseSet`].
mod words {
    use super::{next_bit_index, previous_bit_index, BitWord};

    /// `Bitset::get_bit()`. Out of range bits are not set.
    pub fn get_bit<W: BitWord>(words: &[W], index: usize) -> bool {
        match words.get(index / W::BITS) {
            Some(w) => (*w & W::bit(index % W::BITS)) != W::zero(),
            None => false,
        }
    }

    /// `Bitset::set_bit()`. Out of range indices are ignored.
    pub fn set_bit<W: BitWord>(words: &mut [W], index: usize) {
        if let Some(w) = words.get_mut(index / W::BITS) {
            *w |= W::bit(index % W::BITS);
        }
    }

    /// `Bitset::unset_bit()`. Out of range indices are ignored.
    pub fn unset_bit<W: BitWord>(words: &mut [W], index: usize) {
        if let Some(w) = words.get_mut(index / W::BITS) {
            *w &= !W::bit(index % W::BITS);
        }
    }

    /// `Bitset::num_set_bits()`.
    pub fn num_set_bits<W: BitWord>(words: &[W]) -> usize {
        words.iter().map(|w| w.count_ones_of() as usize).sum()
    }

    /// `Bitset::previous_set_bit()`: the largest set index that is `<= index`,
    /// or -1. `index` is clamped to the last bit.
    pub fn previous_set_bit<W: BitWord>(words: &[W], index: usize) -> i64 {
        let total = words.len() * W::BITS;
        if total == 0 {
            return -1;
        }
        let index = index.min(total - 1);
        let mut word = index / W::BITS;
        let mut bit = index % W::BITS;
        loop {
            let w = words.get(word).copied().unwrap_or_else(W::zero);
            let previous = previous_bit_index(w, bit);
            if previous >= 0 {
                return (word * W::BITS) as i64 + previous;
            }
            bit = W::BITS - 1;
            if word == 0 {
                return -1;
            }
            word -= 1;
        }
    }

    /// `Bitset::next_set_bit()`: the smallest set index that is `>= index`, or
    /// the total number of bits if there is none.
    pub fn next_set_bit<W: BitWord>(words: &[W], index: usize) -> usize {
        let total = words.len() * W::BITS;
        let mut word = index / W::BITS;
        let mut bit = index % W::BITS;
        while word < words.len() {
            let w = words.get(word).copied().unwrap_or_else(W::zero);
            let next = next_bit_index(w, bit);
            if next < W::BITS {
                return word * W::BITS + next;
            }
            word += 1;
            bit = 0;
        }
        total
    }
}

/// A bitset of `N` words of type `W`. `Bitset<W, N>` in C++.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Bitset<W: BitWord, const N: usize> {
    words: [W; N],
}

impl<W: BitWord, const N: usize> Default for Bitset<W, N> {
    fn default() -> Self {
        Self {
            words: [W::zero(); N],
        }
    }
}

impl<W: BitWord, const N: usize> Bitset<W, N> {
    /// `Bitset::num_set_bits()`.
    pub fn num_set_bits(&self) -> usize {
        words::num_set_bits(&self.words)
    }

    /// `Bitset::get_bit()`.
    pub fn get_bit(&self, index: usize) -> bool {
        debug_assert!(index < N * W::BITS);
        words::get_bit(&self.words, index)
    }

    /// `Bitset::set_bit()`.
    pub fn set_bit(&mut self, index: usize) {
        debug_assert!(index < N * W::BITS);
        words::set_bit(&mut self.words, index);
    }

    /// `Bitset::unset_bit()`.
    pub fn unset_bit(&mut self, index: usize) {
        debug_assert!(index < N * W::BITS);
        words::unset_bit(&mut self.words, index);
    }

    /// `Bitset::previous_set_bit()`.
    pub fn previous_set_bit(&self, index: usize) -> i64 {
        debug_assert!(index < N * W::BITS);
        words::previous_set_bit(&self.words, index)
    }

    /// `Bitset::next_set_bit()`.
    pub fn next_set_bit(&self, index: usize) -> usize {
        debug_assert!(index < N * W::BITS);
        words::next_set_bit(&self.words, index)
    }

    /// `Bitset::data()`: the raw words.
    pub fn data(&self) -> &[W; N] {
        &self.words
    }
}

impl<W: BitWord, const N: usize> std::ops::BitOrAssign for Bitset<W, N> {
    fn bitor_assign(&mut self, rhs: Self) {
        for (a, b) in self.words.iter_mut().zip(rhs.words) {
            *a = *a | b;
        }
    }
}

impl<W: BitWord, const N: usize> std::ops::BitAndAssign for Bitset<W, N> {
    fn bitand_assign(&mut self, rhs: Self) {
        for (a, b) in self.words.iter_mut().zip(rhs.words) {
            *a = *a & b;
        }
    }
}

impl<W: BitWord, const N: usize> std::ops::BitAnd for Bitset<W, N> {
    type Output = Self;
    fn bitand(mut self, rhs: Self) -> Self {
        self &= rhs;
        self
    }
}

impl<W: BitWord, const N: usize> std::ops::Not for Bitset<W, N> {
    type Output = Self;
    fn not(mut self) -> Self {
        for w in self.words.iter_mut() {
            *w = !*w;
        }
        self
    }
}

/// The bounds and conversions of a [`DenseSet`]: the C++ `DenseSetTraits`.
///
/// Values are converted to and from `i128`, which covers every integral type
/// that the C++ supports.
pub trait DenseSetBounds<T>: Sized {
    /// `Traits::kMinValue`, as an integer.
    const MIN: i128;
    /// `Traits::kMaxValue`, as an integer.
    const MAX: i128;
    /// `Traits::kPacked`: whether the storage is as small as possible. Only
    /// the reported size depends on it.
    const PACKED: bool = false;
    /// `Traits::to_underlying()`.
    fn to_underlying(x: T) -> i128;
    /// `Traits::from_underlying()`.
    fn from_underlying(x: i128) -> T;
    /// `Traits::is_valid()`. Values that are not valid are never inserted by
    /// [`DenseSet::all`].
    fn is_valid(_x: T) -> bool {
        true
    }
}

/// An enum that can be stored in a [`DenseSet`] with the default bounds.
pub trait DenseEnum: Copy {
    /// The lower bound. Defaults to 0, as in C++ when `kMinValue` is not
    /// defined.
    const MIN: i128 = 0;
    /// The upper bound, `kMaxValue`.
    const MAX: i128;
    /// `std::to_underlying()`.
    fn to_i128(self) -> i128;
    /// The inverse of [`DenseEnum::to_i128`]: `static_cast<T>(x)`.
    fn from_i128(x: i128) -> Self;
}

/// The default bounds of an enum: `EnumDenseSetTraits<T, MIN, MAX>` with the
/// bounds of the enum itself.
pub struct DefaultBounds<T>(PhantomData<T>);

impl<T: DenseEnum> DenseSetBounds<T> for DefaultBounds<T> {
    const MIN: i128 = <T as DenseEnum>::MIN;
    const MAX: i128 = <T as DenseEnum>::MAX;
    fn to_underlying(x: T) -> i128 {
        x.to_i128()
    }
    fn from_underlying(x: i128) -> T {
        T::from_i128(x)
    }
}

/// `EnumDenseSetTraits<T, kMin, kMax>`: an enum with the bounds given here.
pub struct EnumBounds<T, const MIN: i128, const MAX: i128>(PhantomData<T>);

impl<T: DenseEnum, const MIN: i128, const MAX: i128> DenseSetBounds<T> for EnumBounds<T, MIN, MAX> {
    const MIN: i128 = MIN;
    const MAX: i128 = MAX;
    fn to_underlying(x: T) -> i128 {
        x.to_i128()
    }
    fn from_underlying(x: i128) -> T {
        T::from_i128(x)
    }
}

/// An integer type that can be stored in a [`DenseSet`].
pub trait DenseInteger: Copy {
    /// The value as `i128`.
    fn to_i128(self) -> i128;
    /// The inverse of [`DenseInteger::to_i128`].
    fn from_i128(x: i128) -> Self;
}

macro_rules! dense_integer {
    ($($t:ty),*) => {
        $(
            impl DenseInteger for $t {
                fn to_i128(self) -> i128 {
                    i128::try_from(self).unwrap_or(0)
                }
                fn from_i128(x: i128) -> Self {
                    <$t>::try_from(x).unwrap_or_default()
                }
            }
        )*
    };
}
dense_integer!(u8, u16, u32, u64, i8, i16, i32, i64, usize, isize);

/// `IntegralDenseSetTraits<T, kMin, kMax>`.
pub struct IntegralBounds<T, const MIN: i128, const MAX: i128>(PhantomData<T>);

impl<T: DenseInteger, const MIN: i128, const MAX: i128> DenseSetBounds<T>
    for IntegralBounds<T, MIN, MAX>
{
    const MIN: i128 = MIN;
    const MAX: i128 = MAX;
    fn to_underlying(x: T) -> i128 {
        x.to_i128()
    }
    fn from_underlying(x: i128) -> T {
        T::from_i128(x)
    }
}

/// A set of `T` values with a small integral range. `DenseSet` in C++.
///
/// The order of the elements is the order of their integral values.
///
/// Iterators are represented by [`Cursor`]s, which do not borrow the set, so
/// that a cursor can be kept while the set is changed. Use [`DenseSet::iter`] for
/// a Rust iterator.
pub struct DenseSet<T, B = DefaultBounds<T>> {
    words: Vec<u64>,
    _marker: PhantomData<fn() -> (T, B)>,
}

impl<T, B> Clone for DenseSet<T, B> {
    fn clone(&self) -> Self {
        Self {
            words: self.words.clone(),
            _marker: PhantomData,
        }
    }
}

impl<T, B> PartialEq for DenseSet<T, B> {
    fn eq(&self, other: &Self) -> bool {
        self.words == other.words
    }
}

impl<T, B> Eq for DenseSet<T, B> {}

impl<T, B> PartialOrd for DenseSet<T, B> {
    fn partial_cmp(&self, other: &Self) -> Option<std::cmp::Ordering> {
        Some(self.cmp(other))
    }
}

impl<T, B> Ord for DenseSet<T, B> {
    fn cmp(&self, other: &Self) -> std::cmp::Ordering {
        self.words.cmp(&other.words)
    }
}

impl<T, B> std::fmt::Debug for DenseSet<T, B> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("DenseSet")
            .field("words", &self.words)
            .finish()
    }
}

/// A position in a [`DenseSet`]: `DenseSet::iterator` in C++.
///
/// A cursor at [`DenseSet::end`] has the index `max_size()`. The value of a
/// cursor is read with [`Cursor::value`].
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Cursor {
    index: usize,
}

impl Cursor {
    /// `*it`: the value under the cursor, or `None` at the end.
    pub fn value<T: Copy, B: DenseSetBounds<T>>(self, _set: &DenseSet<T, B>) -> Option<T> {
        if self.index >= DenseSet::<T, B>::max_size() {
            return None;
        }
        Some(B::from_underlying(
            i128::try_from(self.index).unwrap_or(0) + B::MIN,
        ))
    }

    /// `++it`: moves to the next element.
    pub fn advance<T: Copy, B: DenseSetBounds<T>>(&mut self, set: &DenseSet<T, B>) {
        self.index += 1;
        self.skip_forward(set);
    }

    /// `--it`: moves to the previous element.
    pub fn retreat<T: Copy, B: DenseSetBounds<T>>(&mut self, set: &DenseSet<T, B>) {
        self.index = self.index.wrapping_sub(1);
        if self.index < DenseSet::<T, B>::max_size() {
            self.index =
                usize::try_from(set.bitset_previous_set_bit(self.index).max(0)).unwrap_or(0);
        }
    }

    fn skip_forward<T: Copy, B: DenseSetBounds<T>>(&mut self, set: &DenseSet<T, B>) {
        if self.index < DenseSet::<T, B>::max_size() {
            self.index = set
                .bitset_next_set_bit(self.index)
                .min(DenseSet::<T, B>::max_size());
        }
    }
}

/// `std::reverse_iterator<DenseSet::iterator>`: dereferencing reads the element
/// before `base`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ReverseCursor {
    base: Cursor,
}

impl ReverseCursor {
    /// `*rit`: the element before the base cursor.
    pub fn value<T: Copy, B: DenseSetBounds<T>>(self, set: &DenseSet<T, B>) -> Option<T> {
        let mut it = self.base;
        it.retreat(set);
        it.value(set)
    }

    /// `++rit`.
    pub fn advance<T: Copy, B: DenseSetBounds<T>>(&mut self, set: &DenseSet<T, B>) {
        self.base.retreat(set);
    }
}

impl<T: Copy, B: DenseSetBounds<T>> Default for DenseSet<T, B> {
    fn default() -> Self {
        Self::with_words(Self::num_words())
    }
}

impl<T: Copy, B: DenseSetBounds<T>> DenseSet<T, B> {
    fn with_words(num_words: usize) -> Self {
        Self {
            words: vec![0; num_words],
            _marker: PhantomData,
        }
    }

    /// `kMaxBitIndex`: the largest bit index. Panics if the bounds are reversed,
    /// as the C++ `static_assert` does.
    fn max_bit_index() -> usize {
        assert!(B::MIN <= B::MAX, "DenseSet bounds are reversed");
        usize::try_from(B::MAX - B::MIN).unwrap_or(usize::MAX)
    }

    fn num_words() -> usize {
        Self::max_bit_index() / u64::BITS as usize + 1
    }

    /// `max_size()`: the number of bit indices, which is `kMaxBitIndex + 1`.
    pub fn max_size() -> usize {
        Self::max_bit_index() + 1
    }

    /// `DenseSet::all()`: the set of all valid values in the range.
    pub fn all() -> Self {
        let mut set = Self::default();
        let mut x = B::MIN;
        while x <= B::MAX {
            let value = B::from_underlying(x);
            if B::is_valid(value) {
                set.insert(value);
            }
            x += 1;
        }
        set
    }

    /// `DenseSet(init)`: a set of the values in `values`.
    pub fn from_values(values: impl IntoIterator<Item = T>) -> Self {
        let mut set = Self::default();
        for x in values {
            set.insert(x);
        }
        set
    }

    /// `DenseSet(first, last, proj)`: a set of the projected values of the items.
    pub fn from_projected<I, F>(items: I, mut proj: F) -> Self
    where
        I: IntoIterator,
        F: FnMut(I::Item) -> T,
    {
        let mut set = Self::default();
        for item in items {
            set.insert(proj(item));
        }
        set
    }

    /// `data()`: the raw words, least significant first.
    pub fn data(&self) -> &[u64] {
        &self.words
    }

    fn bitset_previous_set_bit(&self, index: usize) -> i64 {
        words::previous_set_bit(&self.words, index)
    }

    fn bitset_next_set_bit(&self, index: usize) -> usize {
        words::next_set_bit(&self.words, index)
    }

    /// `value_to_index()`. `None` for a value outside the bounds.
    fn index_of(x: T) -> Option<usize> {
        let offset = B::to_underlying(x) - B::MIN;
        if offset < 0 || offset > (Self::max_bit_index() as i128) {
            return None;
        }
        usize::try_from(offset).ok()
    }

    /// `begin()`.
    pub fn begin(&self) -> Cursor {
        let mut c = Cursor { index: 0 };
        c.skip_forward(self);
        c
    }

    /// `end()`.
    pub fn end(&self) -> Cursor {
        Cursor {
            index: Self::max_size(),
        }
    }

    /// `rbegin()`.
    pub fn rbegin(&self) -> ReverseCursor {
        ReverseCursor { base: self.end() }
    }

    /// `rend()`.
    pub fn rend(&self) -> ReverseCursor {
        ReverseCursor { base: self.begin() }
    }

    /// The elements in order, as a Rust iterator. It runs from `begin()` to
    /// `end()`.
    pub fn iter(&self) -> impl Iterator<Item = T> + '_ {
        let mut cursor = self.begin();
        let end = self.end();
        std::iter::from_fn(move || {
            if cursor == end {
                return None;
            }
            let value = cursor.value(self);
            cursor.advance(self);
            value
        })
    }

    /// The elements in reverse order, from `rbegin()` to `rend()`.
    pub fn rev_iter(&self) -> impl Iterator<Item = T> + '_ {
        let mut cursor = self.rbegin();
        let end = self.rend();
        std::iter::from_fn(move || {
            if cursor == end {
                return None;
            }
            let value = cursor.value(self);
            cursor.advance(self);
            value
        })
    }

    /// `empty()`.
    pub fn empty(&self) -> bool {
        self.words.iter().all(|w| *w == 0)
    }

    /// `size()`.
    pub fn size(&self) -> usize {
        words::num_set_bits(&self.words)
    }

    /// `clear()`.
    pub fn clear(&mut self) {
        self.words.iter_mut().for_each(|w| *w = 0);
    }

    /// `insert()`: returns the cursor of the element and whether it was added.
    pub fn insert(&mut self, x: T) -> (Cursor, bool) {
        let Some(index) = Self::index_of(x) else {
            debug_assert!(false, "value outside the bounds of the DenseSet");
            return (self.end(), false);
        };
        let contained = self.contains(x);
        words::set_bit(&mut self.words, index);
        (self.find(x), !contained)
    }

    /// `insert_all()`.
    pub fn insert_all(&mut self, xs: &Self) {
        for (a, b) in self.words.iter_mut().zip(&xs.words) {
            *a |= *b;
        }
    }

    /// `intersect()`.
    pub fn intersect(&mut self, xs: &Self) {
        for (a, b) in self.words.iter_mut().zip(&xs.words) {
            *a &= *b;
        }
    }

    /// `erase(x)`: returns 1 if the element was present, else 0.
    pub fn erase(&mut self, x: T) -> usize {
        let Some(index) = Self::index_of(x) else {
            debug_assert!(false, "value outside the bounds of the DenseSet");
            return 0;
        };
        let contained = self.contains(x);
        words::unset_bit(&mut self.words, index);
        usize::from(contained)
    }

    /// `erase(it)`: erases the element under `it` and returns the cursor of its
    /// successor.
    pub fn erase_at(&mut self, it: Cursor) -> Cursor {
        debug_assert!(it.index < Self::max_size());
        words::unset_bit(&mut self.words, it.index);
        let mut next = it;
        next.skip_forward(self);
        next
    }

    /// `erase(first, last)`: erases the elements from `first` to `last`, and
    /// returns `last`.
    pub fn erase_range(&mut self, first: Cursor, last: Cursor) -> Cursor {
        let mut it = first;
        while it != last {
            words::unset_bit(&mut self.words, it.index);
            it.advance(self);
        }
        last
    }

    /// `erase_all()`: removes every element of `xs`.
    pub fn erase_all(&mut self, xs: &Self) {
        for (a, b) in self.words.iter_mut().zip(&xs.words) {
            *a &= !*b;
        }
    }

    /// `count(x)`: 1 if `x` is an element, else 0.
    pub fn count(&self, x: T) -> usize {
        usize::from(self.contains(x))
    }

    /// `find(x)`: the cursor of `x`, or `end()`.
    pub fn find(&self, x: T) -> Cursor {
        if self.contains(x) {
            match Self::index_of(x) {
                Some(index) => Cursor { index },
                None => self.end(),
            }
        } else {
            self.end()
        }
    }

    /// `contains(x)`.
    pub fn contains(&self, x: T) -> bool {
        match Self::index_of(x) {
            Some(index) => words::get_bit(&self.words, index),
            None => false,
        }
    }

    /// `contains_none(xs)`: no element of `xs` is an element of `self`.
    pub fn contains_none(&self, xs: &Self) -> bool {
        self.words.iter().zip(&xs.words).all(|(a, b)| a & b == 0)
    }

    /// `contains_any(xs)`.
    pub fn contains_any(&self, xs: &Self) -> bool {
        !self.contains_none(xs)
    }

    /// `contains_all(xs)`: every element of `xs` is an element of `self`.
    pub fn contains_all(&self, xs: &Self) -> bool {
        self.words.iter().zip(&xs.words).all(|(a, b)| a & b == *b)
    }

    /// The bit index of `x`, clamped to `0..=max_size()`. A value below the
    /// range gives 0, and a value above it gives `max_size()`, which is `end()`.
    fn clamped_index(x: T) -> usize {
        let offset = B::to_underlying(x) - B::MIN;
        if offset < 0 {
            0
        } else if offset > Self::max_bit_index() as i128 {
            Self::max_size()
        } else {
            usize::try_from(offset).unwrap_or(0)
        }
    }

    /// `lower_bound(x)`: the cursor of the first element that is not less than
    /// `x`, or `end()`.
    pub fn lower_bound(&self, x: T) -> Cursor {
        let mut it = Cursor {
            index: Self::clamped_index(x),
        };
        it.skip_forward(self);
        it
    }

    /// `upper_bound(x)`: the cursor of the first element greater than `x`, or
    /// `end()`.
    pub fn upper_bound(&self, x: T) -> Cursor {
        let index = if B::to_underlying(x) < B::MIN {
            0
        } else {
            (Self::clamped_index(x) + 1).min(Self::max_size())
        };
        let mut it = Cursor { index };
        it.skip_forward(self);
        it
    }

    /// `std::distance()` of two cursors, for the tests. Not part of the C++ API.
    #[cfg(test)]
    pub fn distance(&self, first: Cursor, last: Cursor) -> usize {
        let mut count = 0;
        let mut it = first;
        while it != last {
            it.advance(self);
            count += 1;
        }
        count
    }
}

/// `DenseSet::ceil_div()`: `x / y` rounded up.
fn ceil_div(x: usize, y: usize) -> usize {
    x.div_ceil(y)
}

/// `sizeof(DenseSet<T, Traits>)` in C++, for the word size that C++ chooses.
pub fn storage_size_in_bytes<T: Copy, B: DenseSetBounds<T>>() -> usize {
    let max_bit_index = usize::try_from(B::MAX - B::MIN).unwrap_or(usize::MAX);
    if B::PACKED {
        return ceil_div(max_bit_index + 1, 8);
    }
    let word_bytes = if max_bit_index < 8 {
        1
    } else if max_bit_index < 16 {
        2
    } else if max_bit_index < 32 {
        4
    } else {
        8
    };
    word_bytes * ceil_div(max_bit_index + 1, 8 * word_bytes)
}

/// `Intersection(s, ts...)`: the elements that are in every set.
pub fn intersection<T: Copy, B: DenseSetBounds<T>>(
    first: DenseSet<T, B>,
    others: &[&DenseSet<T, B>],
) -> DenseSet<T, B> {
    let mut s = first;
    for t in others {
        s.intersect(t);
    }
    s
}

/// `Union(s, ts...)`: the elements that are in any set.
pub fn union<T: Copy, B: DenseSetBounds<T>>(
    first: DenseSet<T, B>,
    others: &[&DenseSet<T, B>],
) -> DenseSet<T, B> {
    let mut s = first;
    for t in others {
        s.insert_all(t);
    }
    s
}

#[cfg(test)]
mod tests;
