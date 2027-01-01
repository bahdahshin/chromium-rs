// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `cc/base/list_container_helper.h` and `.cc`: a list of fixed-size elements
//! stored in a few large blocks, with iterators that stay valid while elements
//! are added at the end.
//!
//! The C++ hands out raw pointers into the blocks. This port keeps each block as
//! a `Vec<u8>` and gives out byte slices of one element, so an element is
//! `&[u8]` of `max_size_for_derived_class` bytes. The alignment is kept and
//! reported, but the blocks are not aligned to it. The iterators hold an index
//! into the blocks, not a pointer, so they are passed to the functions that
//! need the container.

use std::ops::{Deref, DerefMut};

/// The number of element types to reserve when the caller gives zero.
const DEFAULT_NUM_ELEMENT_TYPES_TO_RESERVE: usize = 32;

/// One block of elements: `data.len() == capacity * step`.
/// One block of elements. Its methods are the `ListContainerHelper::CharAllocator::InnerList`
/// functions; the type is public so that the blocks can be named in the API.
#[derive(Debug)]
pub struct InnerList {
    data: Vec<u8>,
    /// The number of elements the block can hold.
    capacity: usize,
    /// The number of elements in use.
    size: usize,
    /// The size of one element in bytes.
    step: usize,
}

impl InnerList {
    pub fn new(capacity: usize, element_size: usize) -> Self {
        Self {
            data: vec![0; capacity.saturating_mul(element_size)],
            capacity,
            size: 0,
            step: element_size,
        }
    }

    /// Removes the element at `position_offset` and moves the later elements
    /// down. The caller destroys the element first, as in the C++.
    ///
    /// # Panics
    ///
    /// Panics if the list is empty, or if `position_offset` is past the last
    /// element.
    pub fn erase(&mut self, position_offset: usize) {
        assert!(self.size > 0);
        assert!(position_offset <= self.last_element_offset());
        debug_assert!(self.step == 0 || position_offset.is_multiple_of(self.step));
        let end = self.end();
        let start = position_offset + self.step;
        self.data.copy_within(start..end, position_offset);
        self.size -= 1;
        // Decrease the capacity, so that the block does not hold a spare last
        // element.
        self.capacity -= 1;
        self.data.truncate(self.capacity * self.step);
    }

    /// Makes room for `count` elements before `position_offset`, which is
    /// replaced by a new block with capacity equal to the new size.
    pub fn insert_before(&mut self, position_offset: usize, count: usize) {
        debug_assert!(position_offset <= self.size * self.step);
        debug_assert!(self.step == 0 || position_offset.is_multiple_of(self.step));
        let old_size = self.size;
        let new_size = old_size + count;
        let mut new_data = vec![0u8; new_size * self.step];
        if let (Some(head), Some(tail)) = (
            self.data.get(..position_offset),
            self.data.get(position_offset..old_size * self.step),
        ) {
            let after = position_offset + count * self.step;
            copy_into(new_data.get_mut(..position_offset), head);
            copy_into(new_data.get_mut(after..), tail);
        }
        self.data = new_data;
        self.size = new_size;
        self.capacity = new_size;
    }

    pub fn is_empty(&self) -> bool {
        self.size == 0
    }

    pub fn is_full(&self) -> bool {
        self.capacity == self.size
    }

    pub fn num_elements_available(&self) -> usize {
        self.capacity.saturating_sub(self.size)
    }

    /// Uses the next free element and returns it.
    pub fn add_element(&mut self) -> Option<&mut [u8]> {
        debug_assert!(self.size < self.capacity);
        if self.size >= self.capacity {
            return None;
        }
        self.size += 1;
        self.last_element_mut()
    }

    pub fn remove_last(&mut self) {
        debug_assert!(!self.is_empty());
        self.size = self.size.saturating_sub(1);
    }

    /// The byte offset where the elements begin, which is 0.
    pub fn begin(&self) -> usize {
        0
    }

    /// The byte offset just past the last element in use.
    pub fn end(&self) -> usize {
        self.size * self.step
    }

    pub fn last_element(&self) -> Option<&[u8]> {
        self.element_at_offset(self.last_element_offset())
    }

    pub fn last_element_mut(&mut self) -> Option<&mut [u8]> {
        let offset = self.last_element_offset();
        self.element_at_offset_mut(offset)
    }

    /// The byte offset of the last element in use.
    pub fn last_element_offset(&self) -> usize {
        debug_assert!(self.size > 0);
        self.size.saturating_sub(1) * self.step
    }

    pub fn element_at(&self, index: usize) -> Option<&[u8]> {
        self.element_at_offset(self.element_offset(index))
    }

    pub fn element_offset(&self, index: usize) -> usize {
        index * self.step
    }

    pub fn element_at_offset(&self, offset: usize) -> Option<&[u8]> {
        let end = offset.checked_add(self.step)?;
        self.data.get(offset..end)
    }

    pub fn element_at_offset_mut(&mut self, offset: usize) -> Option<&mut [u8]> {
        let end = offset.checked_add(self.step)?;
        self.data.get_mut(offset..end)
    }
}

/// Copies `src` into the front of `dst`. Does nothing if `dst` is missing.
fn copy_into(dst: Option<&mut [u8]>, src: &[u8]) {
    if let Some(dst) = dst {
        for (d, s) in dst.iter_mut().zip(src) {
            *d = *s;
        }
    }
}

/// `ListContainerHelper::CharAllocator`: the blocks of one container. It is
/// public so that the positions and iterators can name it; its fields are not.
#[derive(Debug)]
pub struct CharAllocator {
    storage: Vec<InnerList>,
    alignment: usize,
    element_size: usize,
    /// The number of elements in use.
    size: usize,
    /// The index of the last block that has had elements added to it, or the
    /// only block if the container has not had elements added since it was
    /// cleared.
    last_list_index: usize,
}

impl CharAllocator {
    fn new(alignment: usize, element_size: usize, element_count: usize) -> Self {
        // If this fails, the alignment of the elements after the first could be
        // wrong, and the sizes would need padding. The C++ checks the alignment
        // that the caller gave, before it is raised to the size of a pointer.
        debug_assert!(element_size.is_multiple_of(alignment));
        // AlignedAlloc does not accept an alignment below the size of a pointer.
        let alignment = alignment.max(std::mem::size_of::<*const ()>());
        let mut allocator = Self {
            storage: Vec::new(),
            alignment,
            element_size,
            size: 0,
            last_list_index: 0,
        };
        allocator.allocate_new_list(if element_count > 0 {
            element_count
        } else {
            DEFAULT_NUM_ELEMENT_TYPES_TO_RESERVE
        });
        allocator
    }

    fn allocate_new_list(&mut self, list_size: usize) {
        self.storage
            .push(InnerList::new(list_size, self.element_size));
    }

    fn last_list(&self) -> Option<&InnerList> {
        self.storage.get(self.last_list_index)
    }

    fn last_list_mut(&mut self) -> Option<&mut InnerList> {
        self.storage.get_mut(self.last_list_index)
    }

    /// Uses the next free element. Returns None only when the invariants of the
    /// blocks do not hold, which the C++ checks with a DCHECK.
    fn allocate_slot(&mut self) -> Option<()> {
        if self.last_list()?.is_full() {
            // Only allocate a new block if there is no spare one from before.
            if self.last_list_index + 1 >= self.storage.len() {
                let capacity = self.last_list()?.capacity.saturating_mul(2);
                self.allocate_new_list(capacity);
            }
            self.last_list_index += 1;
        }
        self.last_list_mut()?.add_element()?;
        self.size += 1;
        Some(())
    }

    /// Hands out the memory of the next element, at the end.
    pub fn allocate(&mut self) -> Option<&mut [u8]> {
        self.allocate_slot()?;
        self.last_list_mut()?.last_element_mut()
    }

    /// The alignment of the elements, after the minimum of the pointer size.
    pub fn alignment(&self) -> usize {
        self.alignment
    }

    /// The size of one element in bytes.
    pub fn element_size(&self) -> usize {
        self.element_size
    }

    /// The number of blocks.
    pub fn list_count(&self) -> usize {
        self.storage.len()
    }

    /// The number of elements in use.
    pub fn size(&self) -> usize {
        self.size
    }

    /// Returns true if no element is in use.
    pub fn is_empty(&self) -> bool {
        self.size == 0
    }

    /// The total capacity of all blocks, in elements.
    pub fn capacity(&self) -> usize {
        self.storage.iter().map(|list| list.capacity).sum()
    }

    /// Removes all elements except those of the first block. The caller
    /// destroys the elements first, as in the C++.
    pub fn clear(&mut self) {
        debug_assert!(!self.storage.is_empty());
        self.storage.truncate(1);
        self.last_list_index = 0;
        if let Some(list) = self.storage.get_mut(0) {
            list.size = 0;
        }
        self.size = 0;
    }

    /// Removes the last element. Frees a block when two empty blocks would
    /// otherwise be left at the end.
    pub fn remove_last(&mut self) {
        debug_assert!(!self.is_empty());
        if let Some(list) = self.last_list_mut() {
            list.remove_last();
        }
        if self.last_list().is_some_and(InnerList::is_empty) && self.last_list_index > 0 {
            self.last_list_index -= 1;
            // If there are now two empty blocks, free one of them.
            if self.last_list_index + 2 < self.storage.len() {
                self.storage.pop();
            }
        }
        self.size = self.size.saturating_sub(1);
    }

    /// Removes the element at `position` and moves `position` to the element
    /// after it. The caller destroys the element first, as in the C++.
    ///
    /// # Panics
    ///
    /// Panics if there is no element in use, or if `position` does not point
    /// into a block that holds an element.
    pub fn erase(&mut self, position: &mut PositionInCharAllocator) {
        assert!(self.size > 0);
        let list_index = position.vector_index;
        let item_offset = position.item_offset;
        let list = self.storage.get(list_index);
        assert!(list.is_some_and(|list| list.size > 0));
        let is_last = list.is_some_and(|list| item_offset == list.last_element_offset());
        // Move `position` to the element after the erased one.
        if is_last {
            position.increment(self);
        }
        if let Some(list) = self.storage.get_mut(list_index) {
            list.erase(item_offset);
        }
        self.size -= 1;
    }

    /// Makes room for `count` elements before `position`. If `position` is the
    /// end, the elements are added at the end and `position` is set to the
    /// first of them.
    pub fn insert_before(&mut self, position: &mut ListIterator, count: usize) {
        if count == 0 {
            return;
        }
        // An end position appends the elements, which invalidates nothing.
        if position.item_offset == PositionInCharAllocator::INVALID_OFFSET {
            if self.allocate_slot().is_none() {
                return;
            }
            position.vector_index = self.storage.len().saturating_sub(1);
            position.item_offset = self
                .storage
                .last()
                .map_or(0, InnerList::last_element_offset);
            for _ in 1..count {
                if self.allocate_slot().is_none() {
                    break;
                }
            }
        } else {
            if let Some(list) = self.storage.get_mut(position.vector_index) {
                list.insert_before(position.item_offset, count);
            }
            self.size += count;
        }
    }

    /// The block with index `id`.
    fn inner_list_by_id(&self, id: usize) -> Option<&InnerList> {
        self.storage.get(id)
    }

    /// The index of the first block that is in use.
    fn first_inner_list_id(&self) -> usize {
        self.storage
            .iter()
            .position(|list| !list.is_empty())
            .unwrap_or(0)
    }

    /// The index of the last block that is in use.
    fn last_inner_list_id(&self) -> usize {
        self.storage
            .iter()
            .rposition(|list| !list.is_empty())
            .unwrap_or(self.storage.len().saturating_sub(1))
    }

    /// The number of free elements in the last block.
    fn num_available_elements_in_last_list(&self) -> usize {
        self.last_list()
            .map_or(0, InnerList::num_elements_available)
    }

    /// The block and the index inside it for the element `index`. The block
    /// index is the number of blocks if `index` is past the end.
    fn locate(&self, mut index: usize) -> (usize, usize) {
        for (list_index, list) in self.storage.iter().enumerate() {
            if index < list.size {
                return (list_index, index);
            }
            index -= list.size;
        }
        (self.storage.len(), index)
    }
}

/// A position in a `CharAllocator`: a block and a byte offset in it. The
/// offset is `INVALID_OFFSET` at the end.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PositionInCharAllocator {
    pub vector_index: usize,
    pub item_offset: usize,
}

impl Default for PositionInCharAllocator {
    fn default() -> Self {
        Self {
            vector_index: 0,
            item_offset: Self::INVALID_OFFSET,
        }
    }
}

impl PositionInCharAllocator {
    /// `kInvalidOffset`.
    pub const INVALID_OFFSET: usize = usize::MAX;

    /// A position in block `vector_index` at byte `item_offset`.
    pub fn new(vector_index: usize, item_offset: usize) -> Self {
        Self {
            vector_index,
            item_offset,
        }
    }

    /// The element at this position, or None at the end.
    pub fn item<'a>(&self, data: &'a CharAllocator) -> Option<&'a [u8]> {
        if self.item_offset == Self::INVALID_OFFSET || self.vector_index >= data.list_count() {
            return None;
        }
        data.inner_list_by_id(self.vector_index)?
            .element_at_offset(self.item_offset)
    }

    /// The element at this position, for writing, or None at the end.
    pub fn item_mut<'a>(&self, data: &'a mut CharAllocator) -> Option<&'a mut [u8]> {
        if self.item_offset == Self::INVALID_OFFSET || self.vector_index >= data.list_count() {
            return None;
        }
        data.storage
            .get_mut(self.vector_index)?
            .element_at_offset_mut(self.item_offset)
    }

    /// Moves to the next element, skipping empty blocks.
    pub fn increment(&mut self, data: &CharAllocator) {
        let Some(list) = data.inner_list_by_id(self.vector_index) else {
            debug_assert!(false, "increment of a position outside the blocks");
            return;
        };
        if self.item_offset == list.last_element_offset() {
            self.vector_index += 1;
            while self.vector_index < data.list_count()
                && data
                    .inner_list_by_id(self.vector_index)
                    .is_some_and(InnerList::is_empty)
            {
                self.vector_index += 1;
            }
            self.item_offset = if self.vector_index < data.list_count() {
                0
            } else {
                Self::INVALID_OFFSET
            };
        } else {
            self.item_offset += list.step;
        }
    }

    /// Moves to the previous element, skipping empty blocks. From the first
    /// element this moves to a block index past the end, as the C++ does by
    /// wrapping around.
    pub fn reverse_increment(&mut self, data: &CharAllocator) {
        let Some(list) = data.inner_list_by_id(self.vector_index) else {
            debug_assert!(false, "reverse increment of a position outside the blocks");
            return;
        };
        if self.item_offset == 0 {
            self.vector_index = self.vector_index.wrapping_sub(1);
            // The index wraps around below zero, so the check is against the
            // number of blocks, as in the C++.
            while self.vector_index < data.list_count()
                && data
                    .inner_list_by_id(self.vector_index)
                    .is_some_and(InnerList::is_empty)
            {
                self.vector_index = self.vector_index.wrapping_sub(1);
            }
            self.item_offset = if self.vector_index < data.list_count() {
                data.inner_list_by_id(self.vector_index)
                    .map_or(Self::INVALID_OFFSET, InnerList::last_element_offset)
            } else {
                Self::INVALID_OFFSET
            };
        } else {
            self.item_offset -= list.step;
        }
    }
}

/// `ListContainerHelper::Iterator`: a forward position with its index.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct ListIterator {
    position: PositionInCharAllocator,
    index: usize,
}

impl ListIterator {
    /// An iterator at a position, with its index. The index is 0 at begin and
    /// the size at end.
    pub fn new(vector_index: usize, item_offset: usize, index: usize) -> Self {
        Self {
            position: PositionInCharAllocator::new(vector_index, item_offset),
            index,
        }
    }

    /// The index of the element, `index()`.
    pub fn index(&self) -> usize {
        self.index
    }
}

impl Deref for ListIterator {
    type Target = PositionInCharAllocator;
    fn deref(&self) -> &PositionInCharAllocator {
        &self.position
    }
}

impl DerefMut for ListIterator {
    fn deref_mut(&mut self) -> &mut PositionInCharAllocator {
        &mut self.position
    }
}

/// `ListContainerHelper::ConstIterator`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct ConstIterator {
    position: PositionInCharAllocator,
    index: usize,
}

impl ConstIterator {
    /// A const iterator at a position, with its index.
    pub fn new(vector_index: usize, item_offset: usize, index: usize) -> Self {
        Self {
            position: PositionInCharAllocator::new(vector_index, item_offset),
            index,
        }
    }

    /// The index of the element, `index()`.
    pub fn index(&self) -> usize {
        self.index
    }
}

impl From<ListIterator> for ConstIterator {
    fn from(other: ListIterator) -> Self {
        Self {
            position: other.position,
            index: other.index,
        }
    }
}

impl Deref for ConstIterator {
    type Target = PositionInCharAllocator;
    fn deref(&self) -> &PositionInCharAllocator {
        &self.position
    }
}

impl DerefMut for ConstIterator {
    fn deref_mut(&mut self) -> &mut PositionInCharAllocator {
        &mut self.position
    }
}

/// `ListContainerHelper::ReverseIterator`: a backward position with its index.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct ReverseIterator {
    position: PositionInCharAllocator,
    index: usize,
}

impl ReverseIterator {
    /// A reverse iterator at a position, with its index.
    pub fn new(vector_index: usize, item_offset: usize, index: usize) -> Self {
        Self {
            position: PositionInCharAllocator::new(vector_index, item_offset),
            index,
        }
    }

    /// The index of the element, `index()`.
    pub fn index(&self) -> usize {
        self.index
    }
}

impl Deref for ReverseIterator {
    type Target = PositionInCharAllocator;
    fn deref(&self) -> &PositionInCharAllocator {
        &self.position
    }
}

impl DerefMut for ReverseIterator {
    fn deref_mut(&mut self) -> &mut PositionInCharAllocator {
        &mut self.position
    }
}

/// `ListContainerHelper::ConstReverseIterator`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct ConstReverseIterator {
    position: PositionInCharAllocator,
    index: usize,
}

impl ConstReverseIterator {
    /// A const reverse iterator at a position, with its index.
    pub fn new(vector_index: usize, item_offset: usize, index: usize) -> Self {
        Self {
            position: PositionInCharAllocator::new(vector_index, item_offset),
            index,
        }
    }

    /// The index of the element, `index()`.
    pub fn index(&self) -> usize {
        self.index
    }
}

impl From<ReverseIterator> for ConstReverseIterator {
    fn from(other: ReverseIterator) -> Self {
        Self {
            position: other.position,
            index: other.index,
        }
    }
}

impl Deref for ConstReverseIterator {
    type Target = PositionInCharAllocator;
    fn deref(&self) -> &PositionInCharAllocator {
        &self.position
    }
}

impl DerefMut for ConstReverseIterator {
    fn deref_mut(&mut self) -> &mut PositionInCharAllocator {
        &mut self.position
    }
}

/// `cc::ListContainerHelper`: the storage of a list of fixed-size elements.
///
/// Its methods do not destroy elements, as the C++ ones do not. The owner of
/// the elements does that.
#[derive(Debug)]
pub struct ListContainerHelper {
    data: CharAllocator,
}

impl ListContainerHelper {
    /// Makes an empty container for elements of `max_size_for_derived_class`
    /// bytes, aligned to `alignment`, with room for
    /// `num_of_elements_to_reserve_for` elements in the first block. The C++
    /// constructor is private, and only `ListContainer` calls it.
    pub fn new(
        alignment: usize,
        max_size_for_derived_class: usize,
        num_of_elements_to_reserve_for: usize,
    ) -> Self {
        Self {
            data: CharAllocator::new(
                alignment,
                max_size_for_derived_class,
                num_of_elements_to_reserve_for,
            ),
        }
    }

    /// The blocks of the container.
    pub fn data(&self) -> &CharAllocator {
        &self.data
    }

    /// The blocks of the container, for writing.
    pub fn data_mut(&mut self) -> &mut CharAllocator {
        &mut self.data
    }

    /// Removes the last element.
    pub fn remove_last(&mut self) {
        self.data.remove_last();
    }

    /// Removes the element at `position` and moves `position` to the next one.
    /// Every pointer into the container is invalid afterwards.
    pub fn erase_and_invalidate_all_pointers(&mut self, position: &mut ListIterator) {
        self.data.erase(position);
    }

    /// Makes room for `number_of_elements` before `position`. Every pointer
    /// into the container is invalid afterwards.
    pub fn insert_before_and_invalidate_all_pointers(
        &mut self,
        position: &mut ListIterator,
        number_of_elements: usize,
    ) {
        self.data.insert_before(position, number_of_elements);
    }

    /// The reverse iterator at the last element.
    pub fn crbegin(&self) -> ConstReverseIterator {
        if self.data.is_empty() {
            return self.crend();
        }
        let id = self.data.last_inner_list_id();
        let offset = self.data.inner_list_by_id(id).map_or(
            PositionInCharAllocator::INVALID_OFFSET,
            InnerList::last_element_offset,
        );
        ConstReverseIterator::new(id, offset, 0)
    }

    /// The reverse end, before the first element.
    pub fn crend(&self) -> ConstReverseIterator {
        ConstReverseIterator::new(
            usize::MAX,
            PositionInCharAllocator::INVALID_OFFSET,
            self.size(),
        )
    }

    /// The reverse iterator at the last element.
    pub fn rbegin(&self) -> ReverseIterator {
        if self.data.is_empty() {
            return self.rend();
        }
        let id = self.data.last_inner_list_id();
        let offset = self.data.inner_list_by_id(id).map_or(
            PositionInCharAllocator::INVALID_OFFSET,
            InnerList::last_element_offset,
        );
        ReverseIterator::new(id, offset, 0)
    }

    /// The reverse end, before the first element.
    pub fn rend(&self) -> ReverseIterator {
        ReverseIterator::new(
            usize::MAX,
            PositionInCharAllocator::INVALID_OFFSET,
            self.size(),
        )
    }

    /// The iterator at the first element.
    pub fn cbegin(&self) -> ConstIterator {
        if self.data.is_empty() {
            return self.cend();
        }
        let id = self.data.first_inner_list_id();
        ConstIterator::new(id, 0, 0)
    }

    /// The end iterator.
    pub fn cend(&self) -> ConstIterator {
        if self.data.is_empty() {
            return ConstIterator::new(0, PositionInCharAllocator::INVALID_OFFSET, self.size());
        }
        ConstIterator::new(
            self.data.list_count(),
            PositionInCharAllocator::INVALID_OFFSET,
            self.size(),
        )
    }

    /// The iterator at the first element.
    pub fn begin(&self) -> ListIterator {
        if self.data.is_empty() {
            return self.end();
        }
        let id = self.data.first_inner_list_id();
        ListIterator::new(id, 0, 0)
    }

    /// The end iterator.
    pub fn end(&self) -> ListIterator {
        if self.data.is_empty() {
            return ListIterator::new(0, PositionInCharAllocator::INVALID_OFFSET, self.size());
        }
        ListIterator::new(
            self.data.list_count(),
            PositionInCharAllocator::INVALID_OFFSET,
            self.size(),
        )
    }

    /// The iterator at element `index`, which must be less than the size.
    pub fn iterator_at(&self, index: usize) -> ListIterator {
        debug_assert!(index < self.size());
        let (list_index, in_list) = self.data.locate(index);
        let offset = self
            .data
            .inner_list_by_id(list_index)
            .map_or(PositionInCharAllocator::INVALID_OFFSET, |list| {
                list.element_offset(in_list)
            });
        ListIterator::new(list_index, offset, index)
    }

    /// The const iterator at element `index`, which must be less than the size.
    pub fn const_iterator_at(&self, index: usize) -> ConstIterator {
        ConstIterator::from(self.iterator_at(index))
    }

    /// The number of elements in use.
    pub fn size(&self) -> usize {
        self.data.size()
    }

    /// Returns true if no element is in use.
    pub fn empty(&self) -> bool {
        self.data.is_empty()
    }

    /// The size of one element in bytes, `MaxSizeForDerivedClass()`.
    pub fn max_size_for_derived_class(&self) -> usize {
        self.data.element_size()
    }

    /// The capacity of all blocks in bytes.
    pub fn get_capacity_in_bytes(&self) -> usize {
        self.data.capacity() * self.data.element_size()
    }

    /// Removes all elements except those of the first block. The owner of the
    /// elements destroys them first.
    pub fn clear(&mut self) {
        self.data.clear();
    }

    /// The number of elements that can be added without another allocation.
    pub fn available_size_without_another_allocation_for_testing(&self) -> usize {
        self.data.num_available_elements_in_last_list()
    }

    /// Hands out the memory of an element at the end. The alignment must not
    /// exceed the container's, and `size_of_actual_element_in_bytes` must not
    /// exceed the element size. Returns None only if the blocks are inconsistent.
    pub fn allocate(
        &mut self,
        alignment: usize,
        size_of_actual_element_in_bytes: usize,
    ) -> Option<&mut [u8]> {
        debug_assert!(alignment <= self.data.alignment());
        debug_assert!(size_of_actual_element_in_bytes <= self.data.element_size());
        self.data.allocate()
    }
}

#[cfg(test)]
#[allow(clippy::indexing_slicing, clippy::unwrap_used)]
mod tests {
    use super::*;

    const ELEMENT: usize = 16;

    /// Adds an element whose first byte is `value`.
    fn push(list: &mut ListContainerHelper, value: u8) {
        let slot = list.allocate(8, ELEMENT).unwrap();
        slot[0] = value;
    }

    /// The first byte of each element, in order, found by walking the positions.
    fn values(list: &ListContainerHelper) -> Vec<u8> {
        let mut out = Vec::new();
        let mut it = list.begin();
        let end = list.end();
        while *it != *end {
            out.push(it.item(list.data()).unwrap()[0]);
            it.increment(list.data());
        }
        out
    }

    /// The first byte of each element, from the last to the first.
    fn reverse_values(list: &ListContainerHelper) -> Vec<u8> {
        let mut out = Vec::new();
        let mut it = list.rbegin();
        let rend = list.rend();
        while *it != *rend {
            out.push(it.item(list.data()).unwrap()[0]);
            it.reverse_increment(list.data());
        }
        out
    }

    /// A container of 16-byte elements whose first block holds 2 elements.
    fn three_elements() -> ListContainerHelper {
        let mut list = ListContainerHelper::new(8, ELEMENT, 2);
        push(&mut list, 10);
        push(&mut list, 11);
        push(&mut list, 12);
        list
    }

    #[test]
    fn new_container_is_empty_with_its_first_block() {
        let list = ListContainerHelper::new(8, ELEMENT, 2);
        assert!(list.empty());
        assert_eq!(0, list.size());
        assert_eq!(ELEMENT, list.max_size_for_derived_class());
        assert_eq!(2 * ELEMENT, list.get_capacity_in_bytes());
        assert_eq!(
            2,
            list.available_size_without_another_allocation_for_testing()
        );
        assert_eq!(1, list.data().list_count());
        assert_eq!(list.begin(), list.end());
        assert_eq!(list.crbegin(), list.crend());
    }

    #[test]
    fn zero_reservation_uses_32_elements() {
        let list = ListContainerHelper::new(8, ELEMENT, 0);
        assert_eq!(32 * ELEMENT, list.get_capacity_in_bytes());
        assert_eq!(
            32,
            list.available_size_without_another_allocation_for_testing()
        );
    }

    #[test]
    fn alignment_is_at_least_the_pointer_size() {
        assert_eq!(
            8,
            ListContainerHelper::new(4, ELEMENT, 1).data().alignment()
        );
        assert_eq!(
            16,
            ListContainerHelper::new(16, ELEMENT, 1).data().alignment()
        );
    }

    #[test]
    fn allocation_adds_a_block_twice_as_large_when_full() {
        let list = three_elements();
        assert_eq!(3, list.size());
        assert_eq!(2, list.data().list_count());
        // The first block holds 2 and the second 4.
        assert_eq!(6 * ELEMENT, list.get_capacity_in_bytes());
        assert_eq!(
            3,
            list.available_size_without_another_allocation_for_testing()
        );
        assert_eq!(vec![10, 11, 12], values(&list));
    }

    #[test]
    fn allocate_returns_a_slot_of_one_element() {
        let mut list = ListContainerHelper::new(8, ELEMENT, 4);
        let slot = list.allocate(8, 8).unwrap();
        assert_eq!(ELEMENT, slot.len());
        assert_eq!(1, list.size());
    }

    #[test]
    fn iterator_at_finds_the_block_and_offset() {
        let list = three_elements();
        assert_eq!(*list.begin(), *list.iterator_at(0));
        let at_one = list.iterator_at(1);
        assert_eq!(PositionInCharAllocator::new(0, ELEMENT), *at_one);
        assert_eq!(1, at_one.index());
        let at_two = list.iterator_at(2);
        assert_eq!(PositionInCharAllocator::new(1, 0), *at_two);
        assert_eq!(2, at_two.index());
        assert_eq!(
            Some(&12u8),
            at_two.item(list.data()).and_then(|b| b.first())
        );
        let as_const = list.const_iterator_at(1);
        assert_eq!(*at_one, *as_const);
    }

    #[test]
    fn end_has_an_invalid_offset_and_the_size_as_index() {
        let list = three_elements();
        let end = list.end();
        assert_eq!(
            PositionInCharAllocator::new(2, PositionInCharAllocator::INVALID_OFFSET),
            *end
        );
        assert_eq!(3, end.index());
        assert!(end.item(list.data()).is_none());
    }

    #[test]
    fn reverse_iteration_visits_the_elements_backwards() {
        let list = three_elements();
        assert_eq!(vec![12, 11, 10], reverse_values(&list));
        let rend = list.rend();
        assert_eq!(
            PositionInCharAllocator::new(usize::MAX, PositionInCharAllocator::INVALID_OFFSET),
            *rend
        );
        assert_eq!(3, rend.index());
    }

    #[test]
    fn erase_of_the_last_element_of_a_block_moves_to_the_next_block() {
        let mut list = three_elements();
        let mut at_one = list.iterator_at(1);
        list.erase_and_invalidate_all_pointers(&mut at_one);
        assert_eq!(2, list.size());
        assert_eq!(vec![10, 12], values(&list));
        // The iterator now points at the element after the erased one.
        assert_eq!(
            Some(&12u8),
            at_one.item(list.data()).and_then(|b| b.first())
        );
        assert_eq!(PositionInCharAllocator::new(1, 0), *at_one);
    }

    #[test]
    fn erase_of_the_first_element_moves_the_others_down() {
        let mut list = three_elements();
        let mut first = list.begin();
        list.erase_and_invalidate_all_pointers(&mut first);
        assert_eq!(2, list.size());
        assert_eq!(vec![11, 12], values(&list));
        assert_eq!(Some(&11u8), first.item(list.data()).and_then(|b| b.first()));
    }

    #[test]
    fn insert_before_end_appends_the_elements() {
        let mut list = ListContainerHelper::new(8, ELEMENT, 2);
        let mut end = list.end();
        list.insert_before_and_invalidate_all_pointers(&mut end, 2);
        assert_eq!(2, list.size());
        assert_eq!(PositionInCharAllocator::new(0, 0), *end);
        assert_eq!(2, list.data().size());
        assert_eq!(vec![0, 0], values(&list));
    }

    #[test]
    fn insert_before_a_position_makes_room_in_its_block() {
        let mut list = three_elements();
        let mut at_one = list.iterator_at(1);
        list.insert_before_and_invalidate_all_pointers(&mut at_one, 2);
        assert_eq!(5, list.size());
        // The two new elements are zero, and the old ones keep their order.
        assert_eq!(vec![10, 0, 0, 11, 12], values(&list));
        assert_eq!(PositionInCharAllocator::new(0, ELEMENT), *at_one);
    }

    #[test]
    fn insert_of_zero_elements_does_nothing() {
        let mut list = three_elements();
        let mut at_one = list.iterator_at(1);
        list.insert_before_and_invalidate_all_pointers(&mut at_one, 0);
        assert_eq!(vec![10, 11, 12], values(&list));
    }

    #[test]
    fn remove_last_frees_a_block_when_two_are_empty() {
        let mut list = ListContainerHelper::new(8, ELEMENT, 2);
        for value in 1..=7 {
            push(&mut list, value);
        }
        assert_eq!(3, list.data().list_count());
        // The first removal empties the third block. The index moves back to
        // the second block, and nothing is freed yet.
        list.remove_last();
        assert_eq!(3, list.data().list_count());
        for _ in 0..3 {
            list.remove_last();
        }
        assert_eq!(3, list.data().list_count());
        // This removal empties the second block, which frees the third.
        list.remove_last();
        assert_eq!(2, list.data().list_count());
        assert_eq!(2, list.size());
        assert_eq!(vec![1, 2], values(&list));
    }

    #[test]
    fn remove_last_then_allocate_reuses_the_spare_block() {
        let mut list = three_elements();
        list.remove_last();
        assert_eq!(2, list.size());
        assert_eq!(2, list.data().list_count());
        push(&mut list, 13);
        assert_eq!(2, list.data().list_count());
        assert_eq!(vec![10, 11, 13], values(&list));
    }

    #[test]
    fn clear_keeps_only_the_first_block() {
        let mut list = three_elements();
        list.clear();
        assert!(list.empty());
        assert_eq!(1, list.data().list_count());
        assert_eq!(2 * ELEMENT, list.get_capacity_in_bytes());
        assert_eq!(
            2,
            list.available_size_without_another_allocation_for_testing()
        );
        assert_eq!(list.begin(), list.end());
        push(&mut list, 20);
        assert_eq!(vec![20], values(&list));
    }

    #[test]
    fn erase_from_an_empty_container_panics() {
        let result = std::panic::catch_unwind(|| {
            let mut list = ListContainerHelper::new(8, ELEMENT, 2);
            let mut position = list.begin();
            list.erase_and_invalidate_all_pointers(&mut position);
        });
        assert!(result.is_err());
    }

    #[test]
    fn positions_outside_the_blocks_have_no_item() {
        let list = three_elements();
        let past = PositionInCharAllocator::new(5, 0);
        assert!(past.item(list.data()).is_none());
        let invalid = PositionInCharAllocator::default();
        assert!(invalid.item(list.data()).is_none());
    }

    #[test]
    fn writes_through_item_mut_are_seen_by_item() {
        let mut list = three_elements();
        let position = list.iterator_at(2);
        if let Some(bytes) = position.item_mut(list.data_mut()) {
            bytes[0] = 99;
        }
        assert_eq!(vec![10, 11, 99], values(&list));
    }
}
