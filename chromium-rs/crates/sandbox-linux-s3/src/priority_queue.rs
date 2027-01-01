// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `net::PriorityQueue`: a simple priority queue. The order of values is by
//! priority and then FIFO. Unlike `std::collections::BinaryHeap`, values can be
//! erased, and every operation is O(p) for p priority levels.
//!
//! The values of all priorities live in one slab. Each priority level is a
//! doubly linked list through the slab, so a [`Pointer`] is a small handle that
//! stays valid until its value is erased or the queue is cleared.

/// The number of a priority level. Lower numbers are higher priorities only if
/// the caller makes them so: the queue is agnostic to the ordering.
pub type Priority = u32;

/// One value of the queue, with its links to the neighbours of its priority.
#[derive(Debug)]
struct Node<T> {
    value: T,
    /// Unique per insertion, so that a handle to an erased value never matches
    /// a value inserted later into the same slot.
    id: u64,
    priority: Priority,
    prev: Option<usize>,
    next: Option<usize>,
}

/// A pointer to a value stored in a [`PriorityQueue`]. It becomes invalid when
/// the value is erased or the queue is cleared. Use [`PriorityQueue::value`] to
/// read the value.
#[derive(Clone, Copy, Debug)]
pub struct Pointer {
    priority: Priority,
    index: usize,
    id: u64,
}

impl Default for Pointer {
    /// A null pointer.
    fn default() -> Self {
        Self::null()
    }
}

impl Pointer {
    fn null() -> Self {
        Self {
            priority: Priority::MAX,
            index: 0,
            id: 0,
        }
    }

    /// `is_null`: whether the pointer refers to no value.
    pub fn is_null(&self) -> bool {
        self.priority == Priority::MAX
    }

    /// `priority`: the priority of the value.
    pub fn priority(&self) -> Priority {
        self.priority
    }

    /// `Equals`: whether two pointers refer to the same value. Pointers from
    /// different queues must not be compared.
    pub fn equals(&self, other: &Pointer) -> bool {
        self.priority == other.priority && self.id == other.id
    }

    /// `Reset`: makes the pointer null.
    pub fn reset(&mut self) {
        *self = Self::null();
    }
}

/// `net::PriorityQueue<T>`.
#[derive(Debug)]
pub struct PriorityQueue<T> {
    /// Slots of the slab. An empty slot is `None` and is in `free`.
    nodes: Vec<Option<Node<T>>>,
    free: Vec<usize>,
    /// First and last slot of each priority level, in priority order.
    heads: Vec<Option<usize>>,
    tails: Vec<Option<usize>>,
    next_id: u64,
    size: usize,
}

impl<T> PriorityQueue<T> {
    /// Creates a new queue for `num_priorities` priorities.
    pub fn new(num_priorities: Priority) -> Self {
        let lists = num_priorities as usize;
        Self {
            nodes: Vec::new(),
            free: Vec::new(),
            heads: vec![None; lists],
            tails: vec![None; lists],
            next_id: 1,
            size: 0,
        }
    }

    /// `Insert`: adds `value` with `priority` at the back of its priority level.
    /// Returns a pointer to the new element.
    ///
    /// # Panics
    ///
    /// If `priority` is not less than [`Self::num_priorities`].
    pub fn insert(&mut self, value: T, priority: Priority) -> Pointer {
        self.insert_node(value, priority, false)
    }

    /// `InsertAtFront`: adds `value` with `priority` at the front of its
    /// priority level. Returns a pointer to the new element.
    ///
    /// # Panics
    ///
    /// If `priority` is not less than [`Self::num_priorities`].
    pub fn insert_at_front(&mut self, value: T, priority: Priority) -> Pointer {
        self.insert_node(value, priority, true)
    }

    fn insert_node(&mut self, value: T, priority: Priority, front: bool) -> Pointer {
        let level = self.level(priority);
        let id = self.next_id;
        self.next_id = self.next_id.saturating_add(1);
        let (prev, next) = if front {
            (None, self.heads.get(level).copied().flatten())
        } else {
            (self.tails.get(level).copied().flatten(), None)
        };
        let index = self.allocate(Node {
            value,
            id,
            priority,
            prev,
            next,
        });
        if front {
            if let Some(old_head) = next {
                if let Some(node) = self.slot_mut(old_head) {
                    node.prev = Some(index);
                }
            } else if let Some(tail) = self.tails.get_mut(level) {
                *tail = Some(index);
            }
            if let Some(head) = self.heads.get_mut(level) {
                *head = Some(index);
            }
        } else {
            if let Some(old_tail) = prev {
                if let Some(node) = self.slot_mut(old_tail) {
                    node.next = Some(index);
                }
            } else if let Some(head) = self.heads.get_mut(level) {
                *head = Some(index);
            }
            if let Some(tail) = self.tails.get_mut(level) {
                *tail = Some(index);
            }
        }
        self.size += 1;
        Pointer {
            priority,
            index,
            id,
        }
    }

    /// `Erase`: removes the value that `pointer` refers to, and returns it. All
    /// pointers to this value become invalid.
    ///
    /// # Panics
    ///
    /// If `pointer` does not refer to a value of this queue.
    pub fn erase(&mut self, pointer: &Pointer) -> T {
        match self.remove_node(pointer) {
            Some(node) => node.value,
            None => panic!("PriorityQueue::erase: the pointer is not valid for this queue"),
        }
    }

    /// `FirstMin`: a pointer to the first value of minimum priority, or a null
    /// pointer if the queue is empty.
    pub fn first_min(&self) -> Pointer {
        self.ptr_from(self.heads.iter().find_map(|head| *head))
    }

    /// `LastMin`: a pointer to the last value of minimum priority, or a null
    /// pointer if the queue is empty.
    pub fn last_min(&self) -> Pointer {
        self.ptr_from(self.tails.iter().find_map(|tail| *tail))
    }

    /// `FirstMax`: a pointer to the first value of maximum priority, or a null
    /// pointer if the queue is empty.
    pub fn first_max(&self) -> Pointer {
        self.ptr_from(self.heads.iter().rev().find_map(|head| *head))
    }

    /// `LastMax`: a pointer to the last value of maximum priority, or a null
    /// pointer if the queue is empty.
    pub fn last_max(&self) -> Pointer {
        self.ptr_from(self.tails.iter().rev().find_map(|tail| *tail))
    }

    /// `GetNextTowardsLastMin`: given an ordering of the values by decreasing
    /// priority and then FIFO, the value after the one that `pointer` refers to.
    /// Returns a null pointer if `pointer` refers to the last value.
    ///
    /// # Panics
    ///
    /// If `pointer` is null or does not refer to a value of this queue.
    pub fn get_next_towards_last_min(&self, pointer: &Pointer) -> Pointer {
        let index = self.valid_index(pointer);
        let mut priority = pointer.priority as usize;
        let mut next = self.slot(index).and_then(|node| node.next);
        while next.is_none() {
            if priority == 0 {
                return Pointer::null();
            }
            priority -= 1;
            next = self.heads.get(priority).copied().flatten();
        }
        self.ptr_from(next)
    }

    /// `GetPreviousTowardsFirstMax`: the value before the one that `pointer`
    /// refers to, in the order of increasing priority and then reverse FIFO.
    /// Returns a null pointer if `pointer` refers to the first such value.
    ///
    /// # Panics
    ///
    /// If `pointer` is null or does not refer to a value of this queue.
    pub fn get_previous_towards_first_max(&self, pointer: &Pointer) -> Pointer {
        let index = self.valid_index(pointer);
        let mut priority = pointer.priority as usize;
        let mut prev = self.slot(index).and_then(|node| node.prev);
        while prev.is_none() {
            if priority + 1 == self.num_priorities() {
                return Pointer::null();
            }
            priority += 1;
            prev = self.tails.get(priority).copied().flatten();
        }
        self.ptr_from(prev)
    }

    /// `IsCloserToFirstMaxThan`: whether `lhs` is closer in the queue to the
    /// first max element than `rhs`. Both pointers refer to values of this queue.
    /// A pointer that is not valid for this queue is never closer.
    pub fn is_closer_to_first_max_than(&self, lhs: &Pointer, rhs: &Pointer) -> bool {
        if lhs.equals(rhs) {
            return false;
        }
        if lhs.priority == rhs.priority {
            // Walk from `lhs` towards the last value of its priority, and see
            // whether `rhs` comes on the way.
            let (Some(start), Some(target)) =
                (self.valid_index_opt(lhs), self.valid_index_opt(rhs))
            else {
                return false;
            };
            let mut current = Some(start);
            while let Some(index) = current {
                if index == target {
                    return true;
                }
                current = self.slot(index).and_then(|node| node.next);
            }
            return false;
        }
        lhs.priority > rhs.priority
    }

    /// `IsCloserToLastMinThan`: whether `lhs` is closer in the queue to the last
    /// min element than `rhs`. Both pointers refer to values of this queue.
    pub fn is_closer_to_last_min_than(&self, lhs: &Pointer, rhs: &Pointer) -> bool {
        !lhs.equals(rhs) && !self.is_closer_to_first_max_than(lhs, rhs)
    }

    /// `FindIf`: the first value, in the order of decreasing priority and then
    /// FIFO, for which `pred` returns true. Returns a null pointer if there is
    /// none.
    pub fn find_if(&self, pred: impl Fn(&T) -> bool) -> Pointer {
        let mut pointer = self.first_max();
        while !pointer.is_null() {
            if self.value(&pointer).is_some_and(&pred) {
                return pointer;
            }
            pointer = self.get_next_towards_last_min(&pointer);
        }
        Pointer::null()
    }

    /// `Pointer::value`: the value that `pointer` refers to, or `None` if
    /// `pointer` does not refer to a value of this queue.
    pub fn value(&self, pointer: &Pointer) -> Option<&T> {
        let index = self.valid_index_opt(pointer)?;
        self.slot(index).map(|node| &node.value)
    }

    /// `Clear`: empties the queue. All pointers become invalid.
    pub fn clear(&mut self) {
        self.nodes.clear();
        self.free.clear();
        self.heads.fill(None);
        self.tails.fill(None);
        self.size = 0;
    }

    /// `num_priorities`: the number of priorities the queue supports.
    pub fn num_priorities(&self) -> usize {
        self.heads.len()
    }

    /// `empty`: whether the queue holds no value.
    pub fn is_empty(&self) -> bool {
        self.size == 0
    }

    /// `size`: the number of values in the queue.
    pub fn size(&self) -> usize {
        self.size
    }

    /// Checks a priority of a caller and returns it as an index.
    ///
    /// # Panics
    ///
    /// If `priority` is not less than [`Self::num_priorities`].
    fn level(&self, priority: Priority) -> usize {
        let level = priority as usize;
        assert!(
            level < self.num_priorities(),
            "PriorityQueue: priority {priority} is not below the number of priorities"
        );
        level
    }

    fn allocate(&mut self, node: Node<T>) -> usize {
        match self.free.pop() {
            Some(index) => {
                if let Some(slot) = self.nodes.get_mut(index) {
                    *slot = Some(node);
                }
                index
            }
            None => {
                self.nodes.push(Some(node));
                self.nodes.len() - 1
            }
        }
    }

    fn slot(&self, index: usize) -> Option<&Node<T>> {
        self.nodes.get(index)?.as_ref()
    }

    fn slot_mut(&mut self, index: usize) -> Option<&mut Node<T>> {
        self.nodes.get_mut(index)?.as_mut()
    }

    /// The slot of `pointer` if it refers to a value of this queue.
    fn valid_index_opt(&self, pointer: &Pointer) -> Option<usize> {
        let node = self.slot(pointer.index)?;
        (node.id == pointer.id && node.priority == pointer.priority).then_some(pointer.index)
    }

    /// The slot of `pointer`.
    ///
    /// # Panics
    ///
    /// If `pointer` does not refer to a value of this queue.
    fn valid_index(&self, pointer: &Pointer) -> usize {
        match self.valid_index_opt(pointer) {
            Some(index) => index,
            None => panic!("PriorityQueue: the pointer is not valid for this queue"),
        }
    }

    /// A pointer to the value in `index`, or a null pointer for `None`.
    fn ptr_from(&self, index: Option<usize>) -> Pointer {
        let Some(index) = index else {
            return Pointer::null();
        };
        match self.slot(index) {
            Some(node) => Pointer {
                priority: node.priority,
                index,
                id: node.id,
            },
            None => Pointer::null(),
        }
    }

    /// Unlinks and removes the value of `pointer`, if the pointer is valid.
    fn remove_node(&mut self, pointer: &Pointer) -> Option<Node<T>> {
        let index = self.valid_index_opt(pointer)?;
        let node = self.nodes.get_mut(index)?.take()?;
        self.free.push(index);
        self.size = self.size.saturating_sub(1);
        let level = node.priority as usize;
        match node.prev {
            Some(prev) => {
                if let Some(prev_node) = self.slot_mut(prev) {
                    prev_node.next = node.next;
                }
            }
            None => {
                if let Some(head) = self.heads.get_mut(level) {
                    *head = node.next;
                }
            }
        }
        match node.next {
            Some(next) => {
                if let Some(next_node) = self.slot_mut(next) {
                    next_node.prev = node.prev;
                }
            }
            None => {
                if let Some(tail) = self.tails.get_mut(level) {
                    *tail = node.prev;
                }
            }
        }
        Some(node)
    }
}

// The tests index the tables of the C++ test by queue and element, as the C++ does.
#[cfg(test)]
#[allow(clippy::needless_range_loop)]
mod tests {
    use super::*;

    // Queue 0 has empty lists for first and last priorities.
    // Queue 1 has multiple empty lists in a row, and occupied first and last
    // priorities.
    // Queue 2 has multiple empty lists in a row at the first and last
    // priorities.
    //             Queue 0    Queue 1   Queue 2
    // Priority 0: {}         {3, 7}    {}
    // Priority 1: {2, 3, 7}  {2}       {}
    // Priority 2: {1, 5}     {1, 5}    {1, 2, 3, 5, 7}
    // Priority 3: {0}        {}        {0, 4, 6}
    // Priority 4: {}         {}        {}
    // Priority 5: {4, 6}     {6}       {}
    // Priority 6: {}         {0, 4}    {}
    const NUM_PRIORITIES: Priority = 7;
    const NUM_ELEMENTS: usize = 8;
    const NUM_QUEUES: usize = 3;
    const PRIORITIES: [[Priority; NUM_ELEMENTS]; NUM_QUEUES] = [
        [3, 2, 1, 1, 5, 2, 5, 1],
        [6, 2, 1, 0, 6, 2, 5, 0],
        [3, 2, 2, 2, 3, 2, 3, 2],
    ];
    const FIRST_MIN_ORDER: [[i32; NUM_ELEMENTS]; NUM_QUEUES] = [
        [2, 3, 7, 1, 5, 0, 4, 6],
        [3, 7, 2, 1, 5, 6, 0, 4],
        [1, 2, 3, 5, 7, 0, 4, 6],
    ];
    const LAST_MAX_ORDER_ERASE: [[i32; NUM_ELEMENTS]; NUM_QUEUES] = [
        [6, 4, 0, 5, 1, 7, 3, 2],
        [4, 0, 6, 5, 1, 2, 7, 3],
        [6, 4, 0, 7, 5, 3, 2, 1],
    ];
    const FIRST_MAX_ORDER: [[i32; NUM_ELEMENTS]; NUM_QUEUES] = [
        [4, 6, 0, 1, 5, 2, 3, 7],
        [0, 4, 6, 1, 5, 2, 3, 7],
        [0, 4, 6, 1, 2, 3, 5, 7],
    ];
    const LAST_MIN_ORDER: [[i32; NUM_ELEMENTS]; NUM_QUEUES] = [
        [7, 3, 2, 5, 1, 0, 6, 4],
        [7, 3, 2, 5, 1, 6, 4, 0],
        [7, 5, 3, 2, 1, 6, 4, 0],
    ];

    struct Fixture {
        queue: PriorityQueue<i32>,
        pointers: Vec<Pointer>,
    }

    fn value_of(queue: &PriorityQueue<i32>, pointer: &Pointer) -> i32 {
        *queue.value(pointer).expect("the pointer is valid")
    }

    fn check_empty(queue: &PriorityQueue<i32>) {
        assert!(queue.is_empty());
        assert_eq!(0, queue.size());
        assert!(queue.first_min().is_null());
        assert!(queue.last_min().is_null());
        assert!(queue.first_max().is_null());
        assert!(queue.last_max().is_null());
    }

    fn setup(q: usize) -> Fixture {
        let mut queue = PriorityQueue::new(NUM_PRIORITIES);
        check_empty(&queue);
        let mut pointers = Vec::new();
        for i in 0..NUM_ELEMENTS {
            assert_eq!(i, queue.size());
            pointers.push(queue.insert(i as i32, PRIORITIES[q][i]));
            assert!(!queue.is_empty());
        }
        assert_eq!(NUM_ELEMENTS, queue.size());
        Fixture { queue, pointers }
    }

    #[test]
    fn add_and_clear() {
        for q in 0..NUM_QUEUES {
            let Fixture {
                mut queue,
                pointers,
            } = setup(q);
            for i in 0..NUM_ELEMENTS {
                assert_eq!(PRIORITIES[q][i], pointers[i].priority());
                assert_eq!(i as i32, value_of(&queue, &pointers[i]));
            }
            queue.clear();
            check_empty(&queue);
        }
    }

    #[test]
    fn pointer_comparison() {
        for q in 0..NUM_QUEUES {
            let queue = setup(q).queue;
            let last_min = queue.last_min();
            let mut p = queue.first_max();
            while !p.equals(&last_min) {
                let mut r = queue.get_next_towards_last_min(&p);
                while !r.is_null() {
                    assert!(queue.is_closer_to_first_max_than(&p, &r));
                    assert!(!queue.is_closer_to_first_max_than(&r, &p));
                    assert!(!queue.is_closer_to_last_min_than(&p, &r));
                    assert!(queue.is_closer_to_last_min_than(&r, &p));
                    assert!(!p.equals(&r));
                    r = queue.get_next_towards_last_min(&r);
                }
                p = queue.get_next_towards_last_min(&p);
            }

            let first_max = queue.first_max();
            let mut p = queue.last_min();
            while !p.equals(&first_max) {
                let mut r = queue.get_previous_towards_first_max(&p);
                while !r.is_null() {
                    assert!(!queue.is_closer_to_first_max_than(&p, &r));
                    assert!(queue.is_closer_to_first_max_than(&r, &p));
                    assert!(queue.is_closer_to_last_min_than(&p, &r));
                    assert!(!queue.is_closer_to_last_min_than(&r, &p));
                    assert!(!p.equals(&r));
                    r = queue.get_previous_towards_first_max(&r);
                }
                p = queue.get_previous_towards_first_max(&p);
            }
        }
    }

    #[test]
    fn first_min_order() {
        for q in 0..NUM_QUEUES {
            let Fixture {
                mut queue,
                pointers,
            } = setup(q);
            for i in 0..NUM_ELEMENTS {
                assert_eq!(NUM_ELEMENTS - i, queue.size());
                // Also check equals.
                let first = queue.first_min();
                assert!(first.equals(&pointers[FIRST_MIN_ORDER[q][i] as usize]));
                assert_eq!(FIRST_MIN_ORDER[q][i], value_of(&queue, &first));
                queue.erase(&first);
            }
            check_empty(&queue);
        }
    }

    #[test]
    fn last_min_order() {
        for q in 0..NUM_QUEUES {
            let mut queue = setup(q).queue;
            for i in 0..NUM_ELEMENTS {
                let last = queue.last_min();
                assert_eq!(LAST_MIN_ORDER[q][i], value_of(&queue, &last));
                queue.erase(&last);
            }
            check_empty(&queue);
        }
    }

    #[test]
    fn first_max_order() {
        for q in 0..NUM_QUEUES {
            let mut queue = setup(q).queue;
            let mut p = queue.first_max();
            let mut i = 0;
            while !p.is_null() && i < NUM_ELEMENTS {
                assert_eq!(FIRST_MAX_ORDER[q][i], value_of(&queue, &p));
                p = queue.get_next_towards_last_min(&p);
                i += 1;
            }
            assert!(p.is_null());
            assert_eq!(NUM_ELEMENTS, i);
            queue.clear();
            check_empty(&queue);
        }
    }

    #[test]
    fn get_next_towards_last_min_and_erase() {
        for q in 0..NUM_QUEUES {
            let mut queue = setup(q).queue;
            let mut current = queue.first_max();
            for i in 0..NUM_ELEMENTS {
                assert!(!current.is_null());
                assert_eq!(FIRST_MAX_ORDER[q][i], value_of(&queue, &current));
                let next = queue.get_next_towards_last_min(&current);
                queue.erase(&current);
                current = next;
            }
            assert!(current.is_null());
            check_empty(&queue);
        }
    }

    #[test]
    fn get_previous_towards_first_max_and_erase() {
        for q in 0..NUM_QUEUES {
            let mut queue = setup(q).queue;
            let mut current = queue.last_min();
            for i in 0..NUM_ELEMENTS {
                assert!(!current.is_null());
                assert_eq!(LAST_MIN_ORDER[q][i], value_of(&queue, &current));
                let next = queue.get_previous_towards_first_max(&current);
                queue.erase(&current);
                current = next;
            }
            assert!(current.is_null());
            check_empty(&queue);
        }
    }

    #[test]
    fn first_max_order_erase() {
        for q in 0..NUM_QUEUES {
            let mut queue = setup(q).queue;
            for i in 0..NUM_ELEMENTS {
                let first = queue.first_max();
                assert_eq!(FIRST_MAX_ORDER[q][i], value_of(&queue, &first));
                queue.erase(&first);
            }
            check_empty(&queue);
        }
    }

    #[test]
    fn last_max_order_erase() {
        for q in 0..NUM_QUEUES {
            let mut queue = setup(q).queue;
            for i in 0..NUM_ELEMENTS {
                let last = queue.last_max();
                assert_eq!(LAST_MAX_ORDER_ERASE[q][i], value_of(&queue, &last));
                queue.erase(&last);
            }
            check_empty(&queue);
        }
    }

    #[test]
    fn erase_from_middle() {
        const EXPECTED_ORDER: [[i32; NUM_ELEMENTS - 2]; NUM_QUEUES] =
            [[3, 7, 1, 5, 4, 6], [3, 7, 1, 5, 6, 4], [1, 3, 5, 7, 4, 6]];
        for q in 0..NUM_QUEUES {
            let Fixture {
                mut queue,
                pointers,
            } = setup(q);
            queue.erase(&pointers[2]);
            queue.erase(&pointers[0]);
            for value in EXPECTED_ORDER[q] {
                let first = queue.first_min();
                assert_eq!(value, value_of(&queue, &first));
                queue.erase(&first);
            }
            check_empty(&queue);
        }
    }

    #[test]
    fn insert_at_front() {
        const EXPECTED_ORDER: [[i32; NUM_ELEMENTS + 5]; NUM_QUEUES] = [
            [10, 12, 11, 2, 3, 7, 9, 1, 5, 0, 4, 6, 8],
            [10, 3, 7, 12, 11, 2, 9, 1, 5, 6, 8, 0, 4],
            [10, 12, 11, 9, 1, 2, 3, 5, 7, 0, 4, 6, 8],
        ];
        for q in 0..NUM_QUEUES {
            let mut queue = setup(q).queue;
            queue.insert_at_front(8, 6);
            queue.insert_at_front(9, 2);
            queue.insert_at_front(10, 0);
            queue.insert_at_front(11, 1);
            queue.insert_at_front(12, 1);
            for value in EXPECTED_ORDER[q] {
                let first = queue.first_min();
                assert_eq!(value, value_of(&queue, &first));
                queue.erase(&first);
            }
            check_empty(&queue);
        }
    }

    #[test]
    fn find_if() {
        for q in 0..NUM_QUEUES {
            let mut queue = setup(q).queue;
            for i in 0..NUM_ELEMENTS {
                let wanted = i as i32;
                let pointer = queue.find_if(|value| *value == wanted);
                assert!(!pointer.is_null());
                assert_eq!(wanted, value_of(&queue, &pointer));
                queue.erase(&pointer);
                let pointer = queue.find_if(|value| *value == wanted);
                assert!(pointer.is_null());
            }
        }
    }

    #[test]
    fn erased_pointer_is_not_valid() {
        let mut fixture = setup(0);
        let pointer = fixture.pointers[1];
        assert_eq!(Some(&1), fixture.queue.value(&pointer));
        fixture.queue.erase(&pointer);
        assert_eq!(None, fixture.queue.value(&pointer));
        // A later insert reuses the slot, but not the pointer.
        let new = fixture.queue.insert(100, PRIORITIES[0][1]);
        assert_eq!(None, fixture.queue.value(&pointer));
        assert_eq!(Some(&100), fixture.queue.value(&new));
    }

    #[test]
    fn null_pointer_defaults() {
        let mut pointer = Pointer::default();
        assert!(pointer.is_null());
        let queue = setup(1).queue;
        assert_eq!(None, queue.value(&pointer));
        pointer = queue.first_min();
        assert!(!pointer.is_null());
        pointer.reset();
        assert!(pointer.is_null());
    }
}
