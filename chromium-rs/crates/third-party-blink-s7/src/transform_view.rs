// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `third_party/blink/renderer/platform/bindings/transform_view.h` and
//! its unit test.
//!
//! `TransformedView` applies a transform to each element while the range is
//! walked, for the generated bindings that expect a sequence. The C++ transform
//! is a default-constructed functor, so here it is a type that implements
//! [`TransformFunc`] and `Default`.
//!
//! The view keeps one iterator over the range, where the C++ keeps a begin and
//! an end iterator. The C++ end is the end of the same range, so the view
//! reads the same elements. Limitations kept from the C++: the view offers only
//! a forward iterator, and `size` is available only for iterators that know
//! their length.

use std::marker::PhantomData;

/// The functor that a `TransformedView` applies. The C++ default-constructs it
/// for each element (`Transform()(*it_)`), so it must be `Default`.
pub trait TransformFunc<T>: Default {
    /// The value that the transform gives for one element.
    type Output;

    /// Applies the transform to one element.
    fn call(&self, value: T) -> Self::Output;
}

/// `TransformedView::TransformingIterator`: an iterator over `inner` that
/// applies `F` to each element.
#[derive(Debug)]
pub struct TransformingIterator<I, F> {
    inner: I,
    _func: PhantomData<F>,
}

// The C++ iterator is copyable whatever the transform is, so `Clone` does not
// require `F: Clone`.
impl<I: Clone, F> Clone for TransformingIterator<I, F> {
    fn clone(&self) -> Self {
        Self {
            inner: self.inner.clone(),
            _func: PhantomData,
        }
    }
}

impl<I, F> TransformingIterator<I, F> {
    /// `explicit TransformingIterator(inner_iterator it)`.
    pub fn new(inner: I) -> Self {
        Self {
            inner,
            _func: PhantomData,
        }
    }
}

impl<I, F> TransformingIterator<I, F>
where
    I: Iterator + Clone,
    F: TransformFunc<I::Item>,
{
    /// `operator*() const`: the transformed element at this position, without
    /// moving on. `None` at the end, where the C++ has no element.
    pub fn current(&self) -> Option<F::Output> {
        self.inner
            .clone()
            .next()
            .map(|value| F::default().call(value))
    }
}

impl<I: ExactSizeIterator, F> TransformingIterator<I, F> {
    /// `operator==`: whether both iterators are at the same element. Iterators
    /// over one range are at the same element when they have the same number of
    /// elements left. Std slice iterators have no `==`, so the count is compared.
    pub fn same_position(&self, other: &Self) -> bool {
        self.inner.len() == other.inner.len()
    }

    /// `operator-(const TransformingIterator&)`: the number of elements from
    /// `origin` to this iterator. Only for iterators that know their length, as
    /// the C++ offers it only for random access.
    pub fn offset_from(&self, origin: &Self) -> usize {
        origin.inner.len().saturating_sub(self.inner.len())
    }
}

impl<I, F> Iterator for TransformingIterator<I, F>
where
    I: Iterator,
    F: TransformFunc<I::Item>,
{
    type Item = F::Output;

    /// `operator++`, and the element it passes. The postfix `operator++(int)`
    /// is the same call.
    fn next(&mut self) -> Option<Self::Item> {
        self.inner.next().map(|value| F::default().call(value))
    }
}

/// `TransformedView<Range, Transform>`: a view of the elements that are left in
/// a forward iterator, with `F` applied to each.
#[derive(Debug)]
pub struct TransformedView<I, F> {
    inner: I,
    _func: PhantomData<F>,
}

impl<I: Clone, F> Clone for TransformedView<I, F> {
    fn clone(&self) -> Self {
        Self {
            inner: self.inner.clone(),
            _func: PhantomData,
        }
    }
}

impl<I, F> TransformedView<I, F>
where
    I: Iterator + Clone,
{
    /// `TransformedView(inner_iterator begin, inner_iterator end)`, for the
    /// elements from `inner` on.
    pub fn new(inner: I) -> Self {
        Self {
            inner,
            _func: PhantomData,
        }
    }

    /// `begin()`: an iterator that applies the transform. Each call starts
    /// again from the first element.
    pub fn begin(&self) -> TransformingIterator<I, F> {
        TransformingIterator::new(self.inner.clone())
    }

    /// `empty()`: whether there is no element.
    pub fn empty(&self) -> bool {
        self.inner.clone().next().is_none()
    }

    /// `end()`: an iterator at the end of the view. It has the same type as
    /// `begin()`, and it is exhausted, so it yields no element. The elements
    /// are passed over to get there, and the iterator has no length to jump
    /// by.
    pub fn end(&self) -> TransformingIterator<I, F> {
        let mut inner = self.inner.clone();
        for _ in inner.by_ref() {}
        TransformingIterator::new(inner)
    }
}

impl<I, F> TransformedView<I, F>
where
    I: ExactSizeIterator + Clone,
{
    /// `size()`: the number of elements. Only for iterators that know their
    /// length, as the C++ offers it only for random access.
    pub fn size(&self) -> usize {
        self.inner.len()
    }
}

/// `Transform<TransformFunc>(range)`: a view of the elements of `range`, with
/// `F` applied to each.
pub fn transform<'a, F, R>(range: &'a R) -> TransformedView<<&'a R as IntoIterator>::IntoIter, F>
where
    &'a R: IntoIterator,
    <&'a R as IntoIterator>::IntoIter: Clone,
{
    TransformedView::new(range.into_iter())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::BTreeSet;

    /// `to_string`: `String::Number(n)`.
    #[derive(Default)]
    struct NumberToString;

    impl TransformFunc<&i32> for NumberToString {
        type Output = String;
        fn call(&self, value: &i32) -> String {
            value.to_string()
        }
    }

    /// `std::identity`, on the integers of a range.
    #[derive(Default)]
    struct Identity;

    impl TransformFunc<&i32> for Identity {
        type Output = i32;
        fn call(&self, value: &i32) -> i32 {
            *value
        }
    }

    /// `std::negate<int>`.
    #[derive(Default)]
    struct Negate;

    impl TransformFunc<&i32> for Negate {
        type Output = i32;
        fn call(&self, value: &i32) -> i32 {
            -*value
        }
    }

    #[test]
    fn iterator_current_equality_and_offset() {
        let input = vec![1, 2, 3];
        let view = transform::<Negate, _>(&input);
        let first = view.begin();
        assert_eq!(first.current(), Some(-1));
        let mut second = view.begin();
        second.next();
        assert_eq!(second.current(), Some(-2));
        assert!(!first.same_position(&second));
        assert!(first.same_position(&view.begin()));
        assert_eq!(second.offset_from(&first), 1);
        assert_eq!(first.offset_from(&first), 0);
        let end = view.end();
        assert_eq!(end.current(), None);
        assert!(!end.same_position(&first));
        assert!(view
            .end()
            .same_position(&transform::<Negate, _>(&Vec::<i32>::new()).end()));
    }

    #[test]
    fn empty() {
        let input: Vec<i32> = Vec::new();
        let view = transform::<Identity, _>(&input);
        assert!(view.empty());
        assert_eq!(view.size(), 0);
        assert_eq!(view.begin().count(), 0);
        assert!(view.begin().same_position(&view.end()));
    }

    #[test]
    fn basic() {
        let input = vec![1, 2, 3];
        let view = transform::<Identity, _>(&input);
        assert_eq!(view.size(), 3);
        let values: Vec<i32> = view.begin().collect();
        assert_eq!(values, vec![1, 2, 3]);

        let negated: Vec<i32> = transform::<Negate, _>(&input).begin().collect();
        assert_eq!(negated, vec![-1, -2, -3]);

        let array = [5, 6, 7];
        let negated: Vec<i32> = transform::<Negate, _>(&array).begin().collect();
        assert_eq!(negated, vec![-5, -6, -7]);
    }

    #[test]
    fn different_type() {
        let input = vec![1, 2, 3];
        let strings: Vec<String> = transform::<NumberToString, _>(&input).begin().collect();
        assert_eq!(strings, vec!["1", "2", "3"]);
    }

    #[test]
    fn non_random_access_iterator() {
        let input: BTreeSet<i32> = [1, 2, 3].into_iter().collect();
        let mut negated: Vec<i32> = transform::<Negate, _>(&input).begin().collect();
        negated.sort_unstable();
        assert_eq!(negated, vec![-3, -2, -1]);
    }
}
