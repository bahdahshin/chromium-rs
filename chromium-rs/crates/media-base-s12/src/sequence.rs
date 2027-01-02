// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `media/base/sequence.h`: views over several sequences, one after
//! another.
//!
//! The C++ code builds a concatenation of containers of different types, and
//! uses `std::variant` to keep one iterator per container. Here each part is a
//! boxed [`Source`], which gives the length of the part and the item at a
//! position. A `Concat` iterator is the pair (part, index), so it can be copied
//! and compared, as the C++ iterators are. Items are borrowed, never copied.
//!
//! `Reference(c)` of C++ is a borrow of `c` (`&C` implements [`Source`]).
//! `Singlet(t)` with an rvalue owns `t` ([`Singlet`]); with an lvalue it borrows
//! it ([`SingletRef`]). `EmptySinglet` is a [`Singlet`] without a value.

use std::collections::LinkedList;

/// A sequence of items that can be read by position. This is the Rust form of
/// the C++ `Sequence` concept: a forward range whose values have type `T`.
pub trait Source<T> {
    /// The number of items.
    fn len(&self) -> usize;

    /// The item at `index`, or `None` past the end.
    fn get(&self, index: usize) -> Option<&T>;

    /// True if there are no items.
    fn is_empty(&self) -> bool {
        self.len() == 0
    }

    /// The items, in order.
    fn items(&self) -> Box<dyn Iterator<Item = &T> + '_> {
        Box::new((0..self.len()).filter_map(move |index| self.get(index)))
    }
}

/// Every [`Source`] is a sequence. The C++ `sequence::Sequence` concept is
/// checked by the compiler here, so this trait only names the bound.
pub trait Sequence<T>: Source<T> {}

impl<T, S: Source<T> + ?Sized> Sequence<T> for S {}

impl<T> Source<T> for Vec<T> {
    fn len(&self) -> usize {
        <[T]>::len(self)
    }

    fn get(&self, index: usize) -> Option<&T> {
        <[T]>::get(self, index)
    }
}

impl<T> Source<T> for LinkedList<T> {
    fn len(&self) -> usize {
        LinkedList::len(self)
    }

    fn get(&self, index: usize) -> Option<&T> {
        self.iter().nth(index)
    }
}

/// A borrowed sequence: the C++ `Reference(c)` of an lvalue.
impl<T, C: Source<T> + ?Sized> Source<T> for &C {
    fn len(&self) -> usize {
        (**self).len()
    }

    fn get(&self, index: usize) -> Option<&T> {
        (**self).get(index)
    }
}

/// A part of a concatenation: any sequence, owned or borrowed.
pub type Part<'a, T> = Box<dyn Source<T> + 'a>;

/// Boxes `sequence` as a part of a [`Concat`].
pub fn part<'a, T, S: Source<T> + 'a>(sequence: S) -> Part<'a, T> {
    Box::new(sequence)
}

/// `sequence::Singlet(t)` for an rvalue: the sequence owns its one value.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Singlet<T>(Option<T>);

/// `sequence::Singlet(t)` for an lvalue: the sequence borrows its one value.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SingletRef<'a, T>(Option<&'a T>);

/// `sequence::Singlet(t)`: a sequence of one owned value.
pub fn singlet<T>(value: T) -> Singlet<T> {
    Singlet(Some(value))
}

/// `sequence::Singlet(t)` for an lvalue `t`: a sequence that borrows it.
pub fn singlet_ref<T>(value: &T) -> SingletRef<'_, T> {
    SingletRef(Some(value))
}

/// `sequence::EmptySinglet<T>()`: a sequence without values.
pub fn empty_singlet<T>() -> Singlet<T> {
    Singlet(None)
}

impl<T> Source<T> for Singlet<T> {
    fn len(&self) -> usize {
        usize::from(self.0.is_some())
    }

    fn get(&self, index: usize) -> Option<&T> {
        if index == 0 {
            self.0.as_ref()
        } else {
            None
        }
    }
}

impl<T> Source<T> for SingletRef<'_, T> {
    fn len(&self) -> usize {
        usize::from(self.0.is_some())
    }

    fn get(&self, index: usize) -> Option<&T> {
        if index == 0 {
            self.0
        } else {
            None
        }
    }
}

/// `sequence::Concat(...)`: the items of each part, one part after another.
pub struct Concat<'a, T> {
    parts: Vec<Part<'a, T>>,
}

impl<'a, T> Concat<'a, T> {
    /// `sequence::Concat(rs...)`. Build the parts with [`part`].
    pub fn new(parts: Vec<Part<'a, T>>) -> Self {
        Self { parts }
    }

    /// `ConcatSequence::begin()`.
    pub fn begin(&self) -> ConcatIter<'_, 'a, T> {
        ConcatIter::new(self, 0, 0)
    }

    /// `ConcatSequence::end()`.
    pub fn end(&self) -> ConcatIter<'_, 'a, T> {
        ConcatIter {
            sequence: self,
            part: self.parts.len(),
            index: 0,
        }
    }

    /// The items of all parts, in order.
    pub fn iter(&self) -> ConcatIter<'_, 'a, T> {
        self.begin()
    }
}

impl<'a, T> Source<T> for Concat<'a, T> {
    fn len(&self) -> usize {
        self.parts.iter().map(|part| part.len()).sum()
    }

    fn get(&self, index: usize) -> Option<&T> {
        let mut remaining = index;
        for part in &self.parts {
            let len = part.len();
            if remaining < len {
                return part.get(remaining);
            }
            remaining -= len;
        }
        None
    }
}

impl<'s, 'a, T> IntoIterator for &'s Concat<'a, T> {
    type Item = &'s T;
    type IntoIter = ConcatIter<'s, 'a, T>;

    fn into_iter(self) -> Self::IntoIter {
        self.begin()
    }
}

/// `ConcatSequenceIterator`: a position in a [`Concat`]. Positions past the
/// end of a part move on to the next part, and empty parts are skipped, so
/// two iterators at the same item compare equal.
pub struct ConcatIter<'s, 'a, T> {
    sequence: &'s Concat<'a, T>,
    part: usize,
    index: usize,
}

impl<T> std::fmt::Debug for ConcatIter<'_, '_, T> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("ConcatIter")
            .field("part", &self.part)
            .field("index", &self.index)
            .finish()
    }
}

impl<T> Clone for ConcatIter<'_, '_, T> {
    fn clone(&self) -> Self {
        Self {
            sequence: self.sequence,
            part: self.part,
            index: self.index,
        }
    }
}

impl<T> PartialEq for ConcatIter<'_, '_, T> {
    fn eq(&self, other: &Self) -> bool {
        self.part == other.part && self.index == other.index
    }
}

impl<T> Eq for ConcatIter<'_, '_, T> {}

impl<'s, 'a, T> ConcatIter<'s, 'a, T> {
    /// Starts at `index` of `part`, then skips the parts that have no item
    /// there.
    fn new(sequence: &'s Concat<'a, T>, part: usize, index: usize) -> Self {
        let mut iter = Self {
            sequence,
            part,
            index,
        };
        iter.skip_empty();
        iter
    }

    fn skip_empty(&mut self) {
        while let Some(current) = self.sequence.parts.get(self.part) {
            if self.index < current.len() {
                return;
            }
            self.part += 1;
            self.index = 0;
        }
    }
}

impl<'s, 'a, T> Iterator for ConcatIter<'s, 'a, T> {
    type Item = &'s T;

    fn next(&mut self) -> Option<&'s T> {
        let sequence = self.sequence;
        let item = sequence.parts.get(self.part)?.get(self.index);
        if item.is_some() {
            self.index += 1;
            self.skip_empty();
        }
        item
    }
}

/// `sequence::Concat` of the parts, as a function. Use [`part`] for each
/// element of `parts`.
pub fn concat<'a, T>(parts: Vec<Part<'a, T>>) -> Concat<'a, T> {
    Concat::new(parts)
}

/// `sequence::Reference(c)`: a borrowed sequence over `c`.
pub fn reference<T, C: Source<T>>(container: &C) -> &C {
    container
}

#[cfg(test)]
#[path = "sequence_tests.rs"]
mod tests;
