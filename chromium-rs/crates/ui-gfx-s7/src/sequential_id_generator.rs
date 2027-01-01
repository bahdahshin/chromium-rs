// Copyright 2013 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Generates a series of sequential IDs, `ui::SequentialIDGenerator`
//! (`ui/gfx/sequential_id_generator.h` and `.cc`).

use std::collections::HashMap;

/// The IDs are below this bound. When the search reaches it, it starts again
/// at the minimum.
const MAX_ID: u32 = 128;

/// A new ID is always the lowest available ID that is at least `min_id`.
#[derive(Debug)]
pub struct SequentialIdGenerator {
    number_to_id: HashMap<u32, u32>,
    id_to_number: HashMap<u32, u32>,
    min_id: u32,
    min_available_id: u32,
}

/// Removes `key` from `first`, and `first[key]` from `second`.
///
/// Panics if the entry of `first` has no matching entry in `second`, as the
/// C++ `CHECK` does.
fn remove(key: u32, first: &mut HashMap<u32, u32>, second: &mut HashMap<u32, u32>) {
    let Some(second_key) = first.remove(&key) else {
        return;
    };
    let removed = second.remove(&second_key);
    assert!(removed.is_some(), "SequentialIdGenerator maps out of step");
}

impl SequentialIdGenerator {
    /// Creates a generator whose IDs are at least `min_id`.
    pub fn new(min_id: u32) -> Self {
        Self {
            number_to_id: HashMap::new(),
            id_to_number: HashMap::new(),
            min_id,
            min_available_id: min_id,
        }
    }

    /// Returns the ID for `number`, generating one if needed. The generated
    /// ID is the smallest available ID that is at least the minimum.
    pub fn get_generated_id(&mut self, number: u32) -> u32 {
        if let Some(&id) = self.number_to_id.get(&number) {
            return id;
        }
        let id = self.get_next_available_id();
        self.number_to_id.insert(number, id);
        self.id_to_number.insert(id, number);
        id
    }

    /// Returns true if an ID has been generated for `number`.
    pub fn has_generated_id_for(&self, number: u32) -> bool {
        self.number_to_id.contains_key(&number)
    }

    /// Removes the ID generated for `number`. Does nothing if the number is
    /// not mapped.
    pub fn release_number(&mut self, number: u32) {
        if let Some(&id) = self.number_to_id.get(&number) {
            self.update_next_available_id_after_release(id);
            remove(number, &mut self.number_to_id, &mut self.id_to_number);
        }
    }

    /// Releases the ID `id`. Does nothing if the ID is not mapped.
    pub fn release_id(&mut self, id: u32) {
        if let Some(&number) = self.id_to_number.get(&id) {
            self.update_next_available_id_after_release(id);
            remove(number, &mut self.number_to_id, &mut self.id_to_number);
        }
    }

    /// Clears all mappings and restores the minimum search position.
    pub fn reset_for_test(&mut self) {
        self.number_to_id.clear();
        self.id_to_number.clear();
        self.min_available_id = self.min_id;
    }

    fn get_next_available_id(&mut self) -> u32 {
        while self.id_to_number.contains_key(&self.min_available_id)
            && self.min_available_id < MAX_ID
        {
            self.min_available_id += 1;
        }
        if self.min_available_id >= MAX_ID {
            self.min_available_id = self.min_id;
        }
        self.min_available_id
    }

    fn update_next_available_id_after_release(&mut self, id: u32) {
        if id < self.min_available_id {
            self.min_available_id = id;
            debug_assert!(self.min_available_id >= self.min_id);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn remove_multiple_numbers() {
        let min_id = 4;
        let mut generator = SequentialIdGenerator::new(min_id);
        assert_eq!(4, generator.get_generated_id(45));
        assert_eq!(5, generator.get_generated_id(55));
        assert_eq!(6, generator.get_generated_id(15));
        generator.release_number(45);
        assert!(!generator.has_generated_id_for(45));
        generator.release_number(15);
        assert!(!generator.has_generated_id_for(15));
        assert_eq!(5, generator.get_generated_id(55));
        assert_eq!(4, generator.get_generated_id(12));
        generator.release_number(12);
        generator.release_number(55);
        assert_eq!(4, generator.get_generated_id(0));
    }

    #[test]
    fn maybe_remove_numbers() {
        let min_id = 0;
        let mut generator = SequentialIdGenerator::new(min_id);
        assert_eq!(0, generator.get_generated_id(42));
        generator.release_number(42);
        assert!(!generator.has_generated_id_for(42));
        generator.release_number(42);
    }

    #[test]
    fn release_id_frees_the_number() {
        let mut generator = SequentialIdGenerator::new(10);
        assert_eq!(10, generator.get_generated_id(7));
        assert_eq!(11, generator.get_generated_id(8));
        generator.release_id(10);
        assert!(!generator.has_generated_id_for(7));
        assert!(generator.has_generated_id_for(8));
        assert_eq!(10, generator.get_generated_id(9));
        // Releasing an unmapped ID does nothing.
        generator.release_id(99);
        assert!(generator.has_generated_id_for(8));
    }

    #[test]
    fn reset_for_test_clears_everything() {
        let mut generator = SequentialIdGenerator::new(3);
        assert_eq!(3, generator.get_generated_id(1));
        assert_eq!(4, generator.get_generated_id(2));
        generator.reset_for_test();
        assert!(!generator.has_generated_id_for(1));
        assert_eq!(3, generator.get_generated_id(5));
    }

    #[test]
    fn search_wraps_at_the_bound() {
        // With a minimum above the bound, the search resets to the minimum
        // and returns it, even if it is already in use, as the C++ does.
        let mut generator = SequentialIdGenerator::new(200);
        assert_eq!(200, generator.get_generated_id(1));
        assert_eq!(200, generator.get_generated_id(2));
    }
}
