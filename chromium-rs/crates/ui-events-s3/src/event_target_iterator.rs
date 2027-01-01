// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `ui/events/event_target_iterator.h`: iterates over a list of event targets.

use std::ops::Deref;

/// `ui::EventTargetIterator`: an iterator that gives the next target, or `None`
/// at the end.
pub trait EventTargetIterator {
    /// The type of the targets.
    type Target: ?Sized;

    /// `GetNextTarget()`.
    fn get_next_target(&mut self) -> Option<&Self::Target>;
}

/// `internal::EventTargetIteratorPtrImpl`. Iterates over a list in reverse
/// order, since the targets are usually kept in increasing z-order.
pub struct EventTargetIteratorPtrImpl<'a, P: Deref> {
    iter: std::iter::Rev<std::slice::Iter<'a, P>>,
}

impl<'a, P: Deref> EventTargetIteratorPtrImpl<'a, P> {
    /// `EventTargetIteratorPtrImpl(const std::vector<T>& children)`.
    pub fn new(children: &'a [P]) -> Self {
        Self {
            iter: children.iter().rev(),
        }
    }
}

impl<P: Deref> EventTargetIterator for EventTargetIteratorPtrImpl<'_, P>
where
    P::Target: Sized,
{
    type Target = P::Target;

    fn get_next_target(&mut self) -> Option<&P::Target> {
        self.iter.next().map(|target| &**target)
    }
}

/// `ui::MakeEventTargetIterator()`: wraps `targets`, which may hold raw
/// pointers, `Rc`s, `Box`es and similar.
pub fn make_event_target_iterator<'a, P: Deref>(
    targets: &'a [P],
) -> Box<dyn EventTargetIterator<Target = P::Target> + 'a>
where
    P::Target: Sized,
{
    Box::new(EventTargetIteratorPtrImpl::new(targets))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::rc::Rc;

    #[test]
    fn iterates_in_reverse_order() {
        let targets = vec![Rc::new(1), Rc::new(2), Rc::new(3)];
        let mut iter = make_event_target_iterator(&targets);
        assert_eq!(iter.get_next_target(), Some(&3));
        assert_eq!(iter.get_next_target(), Some(&2));
        assert_eq!(iter.get_next_target(), Some(&1));
        assert_eq!(iter.get_next_target(), None);
        assert_eq!(iter.get_next_target(), None);
    }

    #[test]
    fn empty_list_gives_no_target() {
        let targets: Vec<Box<i32>> = Vec::new();
        let mut iter = make_event_target_iterator(&targets);
        assert_eq!(iter.get_next_target(), None);
    }
}
