// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `third_party/blink/public/common/unique_name/unique_name_helper.h`
//! and `third_party/blink/common/unique_name/unique_name_helper.cc`.
//!
//! The C++ keeps a raw pointer to the frame. Here the helper borrows the
//! frame, the digest used for long names and the random source used for
//! dynamically created frames. Names are `String`: the C++ names are
//! `std::string` and may hold any bytes, but the frame names that reach this
//! code are text.

use chromium_base::strings::hex_encode;
use chromium_base::token::{Random, UnguessableToken};
use std::cell::Cell;
use third_party_api::crypto::{Digest, HashKind};

/// The prefix of a name that encodes a frame path.
const FRAME_PATH_PREFIX: &str = "<!--framePath /";
/// The length of [`FRAME_PATH_PREFIX`].
const FRAME_PATH_PREFIX_LENGTH: usize = 15;
/// The length of the suffix `-->` of a frame path.
const FRAME_PATH_SUFFIX_LENGTH: usize = 3;
/// The marker of a frame created from script.
const DYNAMIC_FRAME_MARKER: &str = "<!--dynamicFrame";
/// Names longer than this are replaced by a hash.
const MAX_REQUESTED_NAME_SIZE: usize = 80;

thread_local! {
    /// `g_preserve_stable_unique_name_for_testing`. Per thread, so that tests
    /// on other threads are not changed.
    static PRESERVE_STABLE_UNIQUE_NAME_FOR_TESTING: Cell<bool> = const { Cell::new(false) };
}

/// The methods of a frame that the unique name needs.
pub trait FrameAdapter {
    fn is_main_frame(&self) -> bool;
    fn is_candidate_unique(&self, name: &str) -> bool;
    /// Returns the number of sibling frames of this frame. This does not count
    /// this frame.
    fn get_sibling_count(&self) -> i32;
    fn get_child_count(&self) -> i32;
    /// Returns the names of the frames from this frame to the root frame.
    /// `begin_point` is the reference point for the walk up the tree.
    /// `should_stop` tells when to stop collecting names.
    fn collect_ancestor_names(
        &self,
        begin_point: BeginPoint,
        should_stop: fn(&str) -> bool,
    ) -> Vec<String>;
    /// Returns the child index of each frame from this frame to the root.
    fn get_frame_position(&self, begin_point: BeginPoint) -> Vec<i32>;
}

/// The reference point of the walks up the frame tree.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BeginPoint {
    /// The logical iteration began on this frame, so the walk gets the parent
    /// frame as normal.
    ParentFrame,
    /// For a pending child frame, which delegates to its future parent's
    /// adapter. The walk must not skip this frame: it treats this frame as the
    /// parent, since the iteration began with a pending child frame.
    ThisFrame,
}

/// An old name and its replacement, for the migration of PageState v24.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Replacement {
    pub old_name: String,
    pub new_name: String,
}

impl Replacement {
    pub fn new(old_name: String, new_name: String) -> Self {
        Self { old_name, new_name }
    }
}

/// An adapter for a child frame that does not exist yet. It delegates to the
/// future parent's adapter.
struct PendingChildFrameAdapter<'a> {
    parent: &'a dyn FrameAdapter,
}

impl FrameAdapter for PendingChildFrameAdapter<'_> {
    fn is_main_frame(&self) -> bool {
        false
    }

    fn is_candidate_unique(&self, name: &str) -> bool {
        self.parent.is_candidate_unique(name)
    }

    fn get_sibling_count(&self) -> i32 {
        // No adjustment: the parent does not know about this child yet, so it
        // is not in the count.
        self.parent.get_child_count()
    }

    fn get_child_count(&self) -> i32 {
        panic!("NOTREACHED: a pending child frame has no children");
    }

    fn collect_ancestor_names(
        &self,
        begin_point: BeginPoint,
        should_stop: fn(&str) -> bool,
    ) -> Vec<String> {
        debug_assert_eq!(begin_point, BeginPoint::ParentFrame);
        self.parent
            .collect_ancestor_names(BeginPoint::ThisFrame, should_stop)
    }

    fn get_frame_position(&self, begin_point: BeginPoint) -> Vec<i32> {
        debug_assert_eq!(begin_point, BeginPoint::ParentFrame);
        self.parent.get_frame_position(BeginPoint::ThisFrame)
    }
}

/// Replaces the unique names of the ancestors in a legacy frame path. A frame
/// path can embed the unique names of the ancestors, which were replaced already,
/// since the walk starts at the root.
fn replace_ancestor_names(mut legacy_name: String, replacements: &[Replacement]) -> String {
    for replacement in replacements.iter() {
        // As in C++, the search starts at the beginning of the name.
        if let Some(next_index) = legacy_name.find(&replacement.old_name) {
            let end = next_index + replacement.old_name.len();
            legacy_name.replace_range(next_index..end, &replacement.new_name);
        }
    }
    legacy_name
}

/// Whether `name` is a frame path: `<!--framePath /...-->`.
fn is_name_with_frame_path(name: &str) -> bool {
    name.starts_with(FRAME_PATH_PREFIX)
        && name.ends_with("-->")
        && (FRAME_PATH_PREFIX_LENGTH + FRAME_PATH_SUFFIX_LENGTH) < name.len()
}

/// Generates a name from the frame path and the number of siblings.
fn generate_candidate(frame: &dyn FrameAdapter) -> String {
    let mut new_name = String::from(FRAME_PATH_PREFIX);
    let mut ancestor_names =
        frame.collect_ancestor_names(BeginPoint::ParentFrame, is_name_with_frame_path);
    ancestor_names.reverse();
    // `ancestor_names[0]` is checked twice, as in C++.
    if let Some(first) = ancestor_names.first_mut() {
        if is_name_with_frame_path(first) {
            let end = first.len() - FRAME_PATH_SUFFIX_LENGTH;
            *first = first[FRAME_PATH_PREFIX_LENGTH..end].to_owned();
        }
    }
    new_name += &ancestor_names.join("/");
    new_name += "/<!--frame";
    new_name += &frame.get_sibling_count().to_string();
    new_name += "-->-->";
    // This name might not be unique, see http://crbug.com/588800.
    new_name
}

/// Generates the frame position, which has a better chance of being unique.
fn generate_frame_position(frame: &dyn FrameAdapter) -> String {
    let mut position_string = String::from("<!--framePosition");
    for position in frame.get_frame_position(BeginPoint::ParentFrame) {
        position_string += "-";
        position_string += &position.to_string();
    }
    position_string
}

/// Appends a deterministic counter to `prefix` until the name is unique. The
/// counter is deterministic so that names are the same after a reload.
fn append_unique_suffix(
    frame: &dyn FrameAdapter,
    prefix: &str,
    likely_unique_suffix: &str,
) -> String {
    debug_assert!(!frame.is_candidate_unique(prefix));
    let mut number_of_retries: i32 = 0;
    let mut candidate = String::from(prefix);
    candidate += likely_unique_suffix;
    candidate += "/";
    loop {
        let current_length = candidate.len();
        candidate += &number_of_retries.to_string();
        number_of_retries += 1;
        candidate += "-->";
        if frame.is_candidate_unique(&candidate) {
            break;
        }
        candidate.truncate(current_length);
    }
    candidate
}

/// Calculates the name of a frame from its requested `name`.
fn calculate_name_internal(frame: &dyn FrameAdapter, name: &str) -> String {
    if !name.is_empty() && frame.is_candidate_unique(name) && name != "_blank" {
        return name.to_owned();
    }
    let candidate = generate_candidate(frame);
    if frame.is_candidate_unique(&candidate) {
        return candidate;
    }
    let likely_unique_suffix = generate_frame_position(frame);
    append_unique_suffix(frame, &candidate, &likely_unique_suffix)
}

/// The hash of a long name: `<!--frameHash` + SHA-256 in hex + `-->`.
fn calculate_frame_hash(name: &str, digest: &dyn Digest) -> String {
    debug_assert!(name.len() > MAX_REQUESTED_NAME_SIZE);
    let hash = digest.hash(HashKind::Sha256, name.as_bytes());
    format!("<!--frameHash{}-->", hex_encode(&hash))
}

/// Calculates the name of a frame, hashing names that are too long.
fn calculate_new_name(frame: &dyn FrameAdapter, name: &str, digest: &dyn Digest) -> String {
    // The browsing context name can be arbitrarily long. The generated name is
    // part of history entries and of FrameState, so long names are hashed.
    if name.len() > MAX_REQUESTED_NAME_SIZE {
        let hashed_name = calculate_frame_hash(name, digest);
        return calculate_name_internal(frame, &hashed_name);
    }
    calculate_name_internal(frame, name)
}

/// Generates and keeps the unique name of one frame.
pub struct UniqueNameHelper<'a> {
    frame: &'a dyn FrameAdapter,
    digest: &'a dyn Digest,
    random: &'a dyn Random,
    unique_name: String,
    frozen: bool,
}

impl<'a> UniqueNameHelper<'a> {
    pub fn new(
        frame: &'a dyn FrameAdapter,
        digest: &'a dyn Digest,
        random: &'a dyn Random,
    ) -> Self {
        Self {
            frame,
            digest,
            random,
            unique_name: String::new(),
            frozen: false,
        }
    }

    /// The generated unique name.
    pub fn value(&self) -> &str {
        &self.unique_name
    }

    /// Propagates an already calculated unique name. The C++ does not assert
    /// that the name is unique, see https://crbug.com/558680#c14.
    pub fn set_propagated_name(&mut self, name: &str) {
        self.unique_name = name.to_owned();
    }

    /// Returns the unique name of a new child frame. Call this on the parent of
    /// the new frame, before the frame is created. Frames created from script
    /// get a random name, so that they are never confused with history entries.
    pub fn generate_name_for_new_child_frame(
        &self,
        name: &str,
        is_created_by_script: bool,
    ) -> String {
        let mut unique_name_of_new_child = String::new();
        // The deterministic part is included when the frame is not created by
        // script, or when the stable part is asked for by a test.
        if !is_created_by_script || PRESERVE_STABLE_UNIQUE_NAME_FOR_TESTING.with(Cell::get) {
            let adapter = PendingChildFrameAdapter { parent: self.frame };
            unique_name_of_new_child = calculate_new_name(&adapter, name, self.digest);
        }
        // The random part is only included for frames created from script.
        if is_created_by_script {
            unique_name_of_new_child += DYNAMIC_FRAME_MARKER;
            unique_name_of_new_child += &UnguessableToken::create(self.random).to_string();
            unique_name_of_new_child += "-->";
        }
        unique_name_of_new_child
    }

    /// Calculates a new unique name after the browsing context name changed.
    /// Call it only while the frame shows the initial empty document.
    pub fn update_name(&mut self, name: &str) {
        // A frozen name does not change.
        if self.frozen {
            return;
        }
        // The unique name of the main frame is always empty.
        if self.frame.is_main_frame() {
            return;
        }
        // Clear the name before calculating the new one: the calculation checks
        // the names that exist already.
        self.unique_name.clear();
        self.unique_name = calculate_new_name(self.frame, name, self.digest);
    }

    /// Prevents later changes of the unique name.
    pub fn freeze(&mut self) {
        self.frozen = true;
    }

    /// Updates a legacy name of PageState v24 and earlier. Call it from the root
    /// of the tree downwards, with one `replacements` list per frame tree.
    pub fn update_legacy_name_from_v24(
        legacy_name: String,
        replacements: &mut Vec<Replacement>,
        digest: &dyn Digest,
    ) -> String {
        if is_name_with_frame_path(&legacy_name) {
            return replace_ancestor_names(legacy_name, replacements);
        }
        Self::hash_long_legacy_name(legacy_name, replacements, digest)
    }

    /// `UpdateLegacyNameFromV24` for a name that needs no digest. A frame path is
    /// updated as above. A long name needs the digest to be hashed, so `None` is
    /// returned for it, and the caller must decide what to do. Other names are
    /// returned as they are.
    pub fn update_legacy_name_from_v24_without_digest(
        legacy_name: String,
        replacements: &[Replacement],
    ) -> Option<String> {
        if is_name_with_frame_path(&legacy_name) {
            return Some(replace_ancestor_names(legacy_name, replacements));
        }
        if legacy_name.len() > MAX_REQUESTED_NAME_SIZE {
            return None;
        }
        Some(legacy_name)
    }

    fn hash_long_legacy_name(
        legacy_name: String,
        replacements: &mut Vec<Replacement>,
        digest: &dyn Digest,
    ) -> String {
        if legacy_name.len() > MAX_REQUESTED_NAME_SIZE {
            let hashed_name = calculate_frame_hash(&legacy_name, digest);
            // The search and replacement strings are wrapped in `/`, to match the
            // path delimiter of the frame paths.
            let original_string = format!("/{legacy_name}/");
            let new_string = format!("/{hashed_name}/");
            replacements.push(Replacement::new(original_string, new_string));
            return hashed_name;
        }
        legacy_name
    }

    /// The name that the legacy calculation gives, for tests.
    pub fn calculate_legacy_name_for_testing(frame: &dyn FrameAdapter, name: &str) -> String {
        calculate_name_internal(frame, name)
    }

    /// Makes future calls of [`UniqueNameHelper::generate_name_for_new_child_frame`]
    /// keep the stable unique name, so that
    /// [`UniqueNameHelper::extract_stable_name_for_testing`] can recover it. This
    /// is off by default, since it makes the names longer.
    pub fn preserve_stable_unique_name_for_testing() {
        PRESERVE_STABLE_UNIQUE_NAME_FOR_TESTING.with(|flag| flag.set(true));
    }

    /// Removes the random part of `unique_name`. Only works for names that were
    /// made after [`UniqueNameHelper::preserve_stable_unique_name_for_testing`].
    pub fn extract_stable_name_for_testing(unique_name: &str) -> String {
        match unique_name.rfind(DYNAMIC_FRAME_MARKER) {
            None => unique_name.to_owned(),
            Some(i) => unique_name[..i].to_owned(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::page_state_mojom::FrameStateData;
    use crate::page_state_serialization::{
        decode_page_state_with_digest, legacy_encode_page_state_for_testing, ExplodedPageState,
    };
    use chromium_base::metrics::Histograms;
    use chromium_base::token::Random as RandomTrait;
    use std::cell::RefCell;
    use std::collections::HashSet;

    /// A digest that is not cryptography: it gives a fixed hash of the
    /// length of the input, for tests of the names only.
    struct FakeDigest;

    impl Digest for FakeDigest {
        fn hash(&self, _kind: HashKind, data: &[u8]) -> Vec<u8> {
            let mut out = vec![0u8; 32];
            for (i, byte) in data.iter().enumerate() {
                out[i % 32] ^= byte.wrapping_add(i as u8);
            }
            out
        }
        fn hmac(&self, _kind: HashKind, _key: &[u8], _data: &[u8]) -> Vec<u8> {
            unreachable!("not used by the unique name")
        }
        fn hkdf(
            &self,
            _kind: HashKind,
            _secret: &[u8],
            _salt: &[u8],
            _info: &[u8],
            _len: usize,
        ) -> Vec<u8> {
            unreachable!("not used by the unique name")
        }
    }

    /// Random numbers that count up, for tests.
    struct CountingRandom(std::cell::Cell<u64>);

    impl RandomTrait for CountingRandom {
        fn next_u64(&self) -> u64 {
            let value = self.0.get();
            self.0.set(value + 1);
            value
        }
    }

    /// A frame tree with a fixed set of names, for tests.
    struct FakeFrame {
        is_main: bool,
        used: RefCell<HashSet<String>>,
        ancestors: Vec<String>,
        siblings: i32,
        children: i32,
        positions: Vec<i32>,
    }

    impl FakeFrame {
        fn new(is_main: bool) -> Self {
            Self {
                is_main,
                used: RefCell::new(HashSet::new()),
                ancestors: Vec::new(),
                siblings: 0,
                children: 0,
                positions: Vec::new(),
            }
        }
    }

    impl FrameAdapter for FakeFrame {
        fn is_main_frame(&self) -> bool {
            self.is_main
        }
        fn is_candidate_unique(&self, name: &str) -> bool {
            !self.used.borrow().contains(name)
        }
        fn get_sibling_count(&self) -> i32 {
            self.siblings
        }
        fn get_child_count(&self) -> i32 {
            self.children
        }
        fn collect_ancestor_names(
            &self,
            _begin: BeginPoint,
            should_stop: fn(&str) -> bool,
        ) -> Vec<String> {
            let mut names = Vec::new();
            for name in &self.ancestors {
                if should_stop(name) {
                    break;
                }
                names.push(name.clone());
            }
            names
        }
        fn get_frame_position(&self, _begin: BeginPoint) -> Vec<i32> {
            self.positions.clone()
        }
    }

    #[test]
    fn main_frame_has_empty_name() {
        let frame = FakeFrame::new(true);
        let digest = FakeDigest;
        let random = CountingRandom(std::cell::Cell::new(1));
        let mut helper = UniqueNameHelper::new(&frame, &digest, &random);
        helper.update_name("main");
        assert_eq!(helper.value(), "");
    }

    #[test]
    fn child_keeps_its_unique_name_when_free() {
        let frame = FakeFrame::new(false);
        let digest = FakeDigest;
        let random = CountingRandom(std::cell::Cell::new(1));
        let mut helper = UniqueNameHelper::new(&frame, &digest, &random);
        helper.update_name("frame-a");
        assert_eq!(helper.value(), "frame-a");
        helper.update_name("");
        assert_eq!(helper.value(), "<!--framePath //<!--frame0-->-->");
    }

    #[test]
    fn freeze_stops_updates() {
        let frame = FakeFrame::new(false);
        let digest = FakeDigest;
        let random = CountingRandom(std::cell::Cell::new(1));
        let mut helper = UniqueNameHelper::new(&frame, &digest, &random);
        helper.update_name("first");
        helper.freeze();
        helper.update_name("second");
        assert_eq!(helper.value(), "first");
    }

    #[test]
    fn script_created_child_gets_random_part() {
        let frame = FakeFrame::new(false);
        let digest = FakeDigest;
        let random = CountingRandom(std::cell::Cell::new(7));
        let helper = UniqueNameHelper::new(&frame, &digest, &random);
        let name = helper.generate_name_for_new_child_frame("x", true);
        assert!(name.starts_with("<!--dynamicFrame"), "{name}");
        assert!(name.ends_with("-->"));
        assert_eq!(UniqueNameHelper::extract_stable_name_for_testing(&name), "");
    }

    #[test]
    fn collision_appends_counter() {
        let mut frame = FakeFrame::new(false);
        frame.positions = vec![1, 2];
        frame.used.borrow_mut().insert("dup".to_owned());
        // The candidate from the frame path is not unique either.
        frame
            .used
            .borrow_mut()
            .insert("<!--framePath //<!--frame0-->-->".to_owned());
        let name = UniqueNameHelper::calculate_legacy_name_for_testing(&frame, "dup");
        assert_eq!(
            name,
            "<!--framePath //<!--frame0-->--><!--framePosition-1-2/0-->"
        );
    }

    #[test]
    fn long_names_are_hashed() {
        let digest = FakeDigest;
        let long = "a".repeat(100);
        let mut replacements = Vec::new();
        let hashed =
            UniqueNameHelper::update_legacy_name_from_v24(long.clone(), &mut replacements, &digest);
        assert!(hashed.starts_with("<!--frameHash"));
        assert_eq!(replacements.len(), 1);
        assert_eq!(replacements[0].old_name, format!("/{long}/"));
        assert_eq!(replacements[0].new_name, format!("/{hashed}/"));
    }

    #[test]
    fn extract_stable_name_removes_random_part() {
        assert_eq!(
            UniqueNameHelper::extract_stable_name_for_testing("abc"),
            "abc"
        );
        assert_eq!(
            UniqueNameHelper::extract_stable_name_for_testing("abc<!--dynamicFrame123-->"),
            "abc"
        );
    }

    #[test]
    fn frame_path_detection() {
        assert!(is_name_with_frame_path("<!--framePath /a-->"));
        assert!(!is_name_with_frame_path("<!--framePath /-->"));
        assert!(!is_name_with_frame_path("framePath /a-->"));
    }

    use crypto_s1::hash::HashKind as CryptoHashKind;
    use crypto_s1::primitives::Primitives;
    use crypto_s1::reference::ReferencePrimitives;

    /// SHA-256 from the reference primitives of `crypto-s1`. The expected
    /// hashes of the C++ tests were made with the real SHA-256.
    struct RealDigest;

    impl Digest for RealDigest {
        fn hash(&self, kind: HashKind, data: &[u8]) -> Vec<u8> {
            let kind = match kind {
                HashKind::Sha256 => CryptoHashKind::Sha256,
                HashKind::Sha384 => CryptoHashKind::Sha384,
                HashKind::Sha512 => CryptoHashKind::Sha512,
                HashKind::Sha1 => unreachable!("not used by the unique name"),
            };
            let mut state = ReferencePrimitives.hash_start(kind);
            state.update(data);
            state.finish()
        }
        fn hmac(&self, _kind: HashKind, _key: &[u8], _data: &[u8]) -> Vec<u8> {
            unreachable!("not used by the unique name")
        }
        fn hkdf(
            &self,
            _kind: HashKind,
            _secret: &[u8],
            _salt: &[u8],
            _info: &[u8],
            _len: usize,
        ) -> Vec<u8> {
            unreachable!("not used by the unique name")
        }
    }

    /// One frame of the tree of the C++ `TestFrameAdapter`.
    struct Node {
        parent: Option<usize>,
        children: Vec<usize>,
        virtual_index: i32,
        unique_name: String,
        legacy_name: String,
        frozen: bool,
    }

    /// The frame tree of the tests. The frames are kept in one list, and the
    /// parents are indexes into it.
    #[derive(Default)]
    struct Tree {
        nodes: Vec<Node>,
    }

    /// A frame of a [`Tree`], seen through [`FrameAdapter`]. With `legacy` set,
    /// the legacy names are used, as `generate_legacy_name_` does in C++.
    struct View<'a> {
        tree: &'a Tree,
        index: usize,
        legacy: bool,
    }

    impl View<'_> {
        fn name_of(&self, index: usize) -> &str {
            if self.legacy {
                &self.tree.nodes[index].legacy_name
            } else {
                &self.tree.nodes[index].unique_name
            }
        }

        fn check_uniqueness(&self, index: usize, name: &str) -> bool {
            if name == self.name_of(index) {
                return false;
            }
            self.tree.nodes[index]
                .children
                .iter()
                .all(|&child| self.check_uniqueness(child, name))
        }
    }

    impl FrameAdapter for View<'_> {
        fn is_main_frame(&self) -> bool {
            self.tree.nodes[self.index].parent.is_none()
        }

        fn is_candidate_unique(&self, name: &str) -> bool {
            let mut top = self.index;
            while let Some(parent) = self.tree.nodes[top].parent {
                top = parent;
            }
            self.check_uniqueness(top, name)
        }

        fn get_sibling_count(&self) -> i32 {
            self.tree.nodes[self.index].virtual_index
        }

        fn get_child_count(&self) -> i32 {
            i32::try_from(self.tree.nodes[self.index].children.len()).unwrap_or(i32::MAX)
        }

        fn collect_ancestor_names(
            &self,
            begin_point: BeginPoint,
            should_stop: fn(&str) -> bool,
        ) -> Vec<String> {
            assert_eq!(begin_point, BeginPoint::ParentFrame);
            let mut result = Vec::new();
            let mut current = self.tree.nodes[self.index].parent;
            while let Some(index) = current {
                let name = self.name_of(index).to_owned();
                let stop = should_stop(&name);
                result.push(name);
                if stop {
                    break;
                }
                current = self.tree.nodes[index].parent;
            }
            result
        }

        fn get_frame_position(&self, begin_point: BeginPoint) -> Vec<i32> {
            assert_eq!(begin_point, BeginPoint::ParentFrame);
            let mut result = Vec::new();
            let mut current = self.index;
            while let Some(parent) = self.tree.nodes[current].parent {
                result.push(self.tree.nodes[current].virtual_index);
                current = parent;
            }
            result
        }
    }

    impl Tree {
        /// Adds a frame, as the C++ constructor does: the frame joins its
        /// parent, gets its name, and then its legacy name.
        fn add_frame(
            &mut self,
            parent: Option<usize>,
            virtual_index: i32,
            requested: &str,
        ) -> usize {
            let index = self.nodes.len();
            self.nodes.push(Node {
                parent,
                children: Vec::new(),
                virtual_index,
                unique_name: String::new(),
                legacy_name: String::new(),
                frozen: false,
            });
            if let Some(parent) = parent {
                self.nodes[parent].children.push(index);
            }
            self.update_name(index, requested);
            if parent.is_some() {
                let legacy = {
                    let view = View {
                        tree: &*self,
                        index,
                        legacy: true,
                    };
                    UniqueNameHelper::calculate_legacy_name_for_testing(&view, requested)
                };
                self.nodes[index].legacy_name = legacy;
            }
            index
        }

        /// `TestFrameAdapter::UpdateName`: the helper of the frame calculates
        /// the name. The frame has an empty name during the calculation, as the
        /// helper clears its name before it calculates a new one.
        fn update_name(&mut self, index: usize, requested: &str) {
            if self.nodes[index].frozen {
                return;
            }
            self.nodes[index].unique_name.clear();
            let name = {
                let view = View {
                    tree: &*self,
                    index,
                    legacy: false,
                };
                let digest = RealDigest;
                let random = CountingRandom(std::cell::Cell::new(1));
                let mut helper = UniqueNameHelper::new(&view, &digest, &random);
                helper.update_name(requested);
                helper.value().to_owned()
            };
            self.nodes[index].unique_name = name;
        }

        fn freeze(&mut self, index: usize) {
            self.nodes[index].frozen = true;
        }

        fn unique(&self, index: usize) -> &str {
            &self.nodes[index].unique_name
        }

        fn legacy(&self, index: usize) -> &str {
            &self.nodes[index].legacy_name
        }
    }

    /// The requested names longer than this are hashed.
    const MAX_SIZE: usize = 80;

    /// A name of `n` copies of `c`, for the tests.
    fn too_long(n: usize, c: char) -> String {
        c.to_string().repeat(n)
    }

    /// `PopulateLegacyFrameState` of the C++ test: the legacy name of each frame is
    /// its target, and the children follow the frames of the tree.
    fn legacy_frame_state(t: &Tree, index: usize) -> FrameStateData {
        FrameStateData {
            target: Some(t.legacy(index).encode_utf16().collect()),
            children: t.nodes[index]
                .children
                .iter()
                .map(|&child| legacy_frame_state(t, child))
                .collect(),
            ..Default::default()
        }
    }

    /// `VerifyUpdatedFrameState` of the C++ test: the target of each frame of the
    /// decoded state is the unique name of the frame.
    fn verify_updated_frame_state(t: &Tree, index: usize, frame: &FrameStateData) {
        let target = frame.target.clone().unwrap_or_default();
        assert_eq!(t.unique(index), String::from_utf16_lossy(&target));
        assert_eq!(t.nodes[index].children.len(), frame.children.len());
        for (&child, frame_child) in t.nodes[index].children.iter().zip(&frame.children) {
            verify_updated_frame_state(t, child, frame_child);
        }
    }

    /// `VerifyPageStateForTargetUpdate` of the C++ test. The legacy names of the
    /// frames are written as a version 24 page state, and decoded, which rebuilds
    /// the long names with the digest. The decoded targets must be the unique
    /// names.
    fn verify_page_state_for_target_update(t: &Tree, root: usize) {
        let in_state = ExplodedPageState {
            referenced_files: Vec::new(),
            top: legacy_frame_state(t, root),
        };
        // Version 24 is the last version with unlimited size unique names.
        let encoded = legacy_encode_page_state_for_testing(&in_state, 24).expect("encodes");
        let histograms = Histograms::default();
        let out_state =
            decode_page_state_with_digest(&encoded, &RealDigest, &histograms).expect("decodes");
        verify_updated_frame_state(t, root, &out_state.top);
    }

    #[test]
    fn basic() {
        let mut t = Tree::default();
        let main_frame = t.add_frame(None, -1, "my main frame");
        assert_eq!(t.unique(main_frame), "");
        assert_eq!(t.legacy(main_frame), "");

        let frame_0 = t.add_frame(Some(main_frame), 0, "child frame with name");
        assert_eq!(t.unique(frame_0), "child frame with name");
        assert_eq!(t.legacy(frame_0), "child frame with name");

        let frame_7 = t.add_frame(Some(main_frame), 7, "");
        assert_eq!(t.unique(frame_7), "<!--framePath //<!--frame7-->-->");
        assert_eq!(t.legacy(frame_7), "<!--framePath //<!--frame7-->-->");

        let frame_2 = t.add_frame(Some(main_frame), 2, "child frame with name");
        assert_eq!(t.unique(frame_2), "<!--framePath //<!--frame2-->-->");
        assert_eq!(t.legacy(frame_2), "<!--framePath //<!--frame2-->-->");

        let frame_2a = t.add_frame(Some(main_frame), 2, "");
        assert_eq!(
            t.unique(frame_2a),
            "<!--framePath //<!--frame2-->--><!--framePosition-2/0-->"
        );
        assert_eq!(
            t.legacy(frame_2a),
            "<!--framePath //<!--frame2-->--><!--framePosition-2/0-->"
        );

        let frame_2a_5 = t.add_frame(Some(frame_2a), 5, "");
        assert_eq!(
            t.unique(frame_2a_5),
            "<!--framePath //<!--frame2-->--><!--framePosition-2/0/<!--frame5-->-->"
        );
        assert_eq!(
            t.legacy(frame_2a_5),
            "<!--framePath //<!--frame2-->--><!--framePosition-2/0/<!--frame5-->-->"
        );

        let frame_2b = t.add_frame(Some(main_frame), 2, "child frame with name");
        assert_eq!(
            t.unique(frame_2b),
            "<!--framePath //<!--frame2-->--><!--framePosition-2/1-->"
        );
        assert_eq!(
            t.legacy(frame_2b),
            "<!--framePath //<!--frame2-->--><!--framePosition-2/1-->"
        );
        verify_page_state_for_target_update(&t, main_frame);
    }

    #[test]
    fn hashing() {
        let mut t = Tree::default();
        let main_frame = t.add_frame(None, -1, "my main frame");
        assert_eq!(t.unique(main_frame), "");
        assert_eq!(t.legacy(main_frame), "");

        let too_long_name = too_long(MAX_SIZE + 1, 'a');
        let frame_0 = t.add_frame(Some(main_frame), 0, &too_long_name);
        assert_eq!(
            t.unique(frame_0),
            "<!--frameHash8C48280D57FB88F161ADF34D9F597D93CA32B7EDFCD23B2AFE64C3789B3F7855-->"
        );
        assert_eq!(t.legacy(frame_0), too_long_name);

        let frame_7 = t.add_frame(Some(main_frame), 7, "");
        assert_eq!(t.unique(frame_7), "<!--framePath //<!--frame7-->-->");
        assert_eq!(t.legacy(frame_7), "<!--framePath //<!--frame7-->-->");

        let frame_2 = t.add_frame(Some(main_frame), 2, &too_long_name);
        assert_eq!(t.unique(frame_2), "<!--framePath //<!--frame2-->-->");
        assert_eq!(t.legacy(frame_2), "<!--framePath //<!--frame2-->-->");

        let frame_2a = t.add_frame(Some(main_frame), 2, "");
        assert_eq!(
            t.unique(frame_2a),
            "<!--framePath //<!--frame2-->--><!--framePosition-2/0-->"
        );
        assert_eq!(
            t.legacy(frame_2a),
            "<!--framePath //<!--frame2-->--><!--framePosition-2/0-->"
        );

        let frame_2a_5 = t.add_frame(Some(frame_2a), 5, "");
        assert_eq!(
            t.unique(frame_2a_5),
            "<!--framePath //<!--frame2-->--><!--framePosition-2/0/<!--frame5-->-->"
        );
        assert_eq!(
            t.legacy(frame_2a_5),
            "<!--framePath //<!--frame2-->--><!--framePosition-2/0/<!--frame5-->-->"
        );

        let frame_2b = t.add_frame(Some(main_frame), 2, &too_long_name);
        assert_eq!(
            t.unique(frame_2b),
            "<!--framePath //<!--frame2-->--><!--framePosition-2/1-->"
        );
        assert_eq!(
            t.legacy(frame_2b),
            "<!--framePath //<!--frame2-->--><!--framePosition-2/1-->"
        );
        verify_page_state_for_target_update(&t, main_frame);
    }

    #[test]
    fn basic_generated_frame_path() {
        let mut t = Tree::default();
        let main_frame = t.add_frame(None, -1, "my main frame");
        assert_eq!(t.unique(main_frame), "");
        assert_eq!(t.legacy(main_frame), "");

        let frame_2 = t.add_frame(Some(main_frame), 2, "");
        assert_eq!(t.unique(frame_2), "<!--framePath //<!--frame2-->-->");
        assert_eq!(t.legacy(frame_2), "<!--framePath //<!--frame2-->-->");

        let frame_2_3 = t.add_frame(Some(frame_2), 3, "named grandchild");
        assert_eq!(t.unique(frame_2_3), "named grandchild");
        assert_eq!(t.legacy(frame_2_3), "named grandchild");

        let frame_2_3_5 = t.add_frame(Some(frame_2_3), 5, "");
        assert_eq!(
            t.unique(frame_2_3_5),
            "<!--framePath //<!--frame2-->/named grandchild/<!--frame5-->-->"
        );
        assert_eq!(
            t.legacy(frame_2_3_5),
            "<!--framePath //<!--frame2-->/named grandchild/<!--frame5-->-->"
        );
        verify_page_state_for_target_update(&t, main_frame);
    }

    #[test]
    fn generated_frame_path_hashing() {
        let mut t = Tree::default();
        let main_frame = t.add_frame(None, -1, "my main frame");
        assert_eq!(t.unique(main_frame), "");
        assert_eq!(t.legacy(main_frame), "");

        let frame_0 = t.add_frame(Some(main_frame), 0, "");
        assert_eq!(t.unique(frame_0), "<!--framePath //<!--frame0-->-->");
        assert_eq!(t.legacy(frame_0), "<!--framePath //<!--frame0-->-->");

        // At the limit, so the hashing is not triggered.
        let just_fits_name = too_long(MAX_SIZE, 'a');
        let frame_0_0 = t.add_frame(Some(frame_0), 0, &just_fits_name);
        assert_eq!(t.unique(frame_0_0), just_fits_name);
        assert_eq!(t.legacy(frame_0_0), just_fits_name);

        // Anything over the limit is hashed.
        let too_long_name = too_long(MAX_SIZE + 1, 'a');
        let frame_0_1 = t.add_frame(Some(frame_0), 1, &too_long_name);
        assert_eq!(
            t.unique(frame_0_1),
            "<!--frameHash8C48280D57FB88F161ADF34D9F597D93CA32B7EDFCD23B2AFE64C3789B3F7855-->"
        );
        assert_eq!(t.legacy(frame_0_1), too_long_name);

        // A child incorporates the hashed requested name of its parent.
        let frame_0_1_0 = t.add_frame(Some(frame_0_1), 0, "");
        assert_eq!(
            t.unique(frame_0_1_0),
            "<!--framePath //<!--frame0-->/<!--frameHash8C48280D57FB88F161ADF34D9F597D93CA32B7EDFCD23B2AFE64C3789B3F7855-->/<!--frame0-->-->"
        );
        assert_eq!(
            t.legacy(frame_0_1_0),
            format!("<!--framePath //<!--frame0-->/{too_long_name}/<!--frame0-->-->")
        );

        // The replacement of the legacy names must not match a substring.
        let too_long_name2 = too_long(MAX_SIZE + 10, 'a');
        let frame_0_2 = t.add_frame(Some(frame_0), 2, &too_long_name2);
        assert_eq!(
            t.unique(frame_0_2),
            "<!--frameHash6B2EC79170F50EA57B886DC81A2CF78721C651A002C8365A524019A7ED5A8A40-->"
        );
        assert_eq!(t.legacy(frame_0_2), too_long_name2);

        // Several replacements in one frame path.
        let too_long_name3 = too_long(MAX_SIZE * 2, 'b');
        let frame_0_1_1 = t.add_frame(Some(frame_0_1), 1, &too_long_name3);
        assert_eq!(
            t.unique(frame_0_1_1),
            "<!--frameHash3A0B065A4255F95EF6E206B11004B8805FB631A68F468A72CE26F7592C88C27A-->"
        );
        assert_eq!(t.legacy(frame_0_1_1), too_long_name3);

        let too_long_name4 = too_long(MAX_SIZE * 3, 'c');
        let frame_0_1_1_0 = t.add_frame(Some(frame_0_1_1), 0, &too_long_name4);
        assert_eq!(
            t.unique(frame_0_1_1_0),
            "<!--frameHashE00D028A784E645656638F4D461B81E779E5225CA9824C8E09664956CF4DAE31-->"
        );
        assert_eq!(t.legacy(frame_0_1_1_0), too_long_name4);

        let frame_0_1_1_0_0 = t.add_frame(Some(frame_0_1_1_0), 0, "");
        assert_eq!(
            t.unique(frame_0_1_1_0_0),
            "<!--framePath //<!--frame0-->/<!--frameHash8C48280D57FB88F161ADF34D9F597D93CA32B7EDFCD23B2AFE64C3789B3F7855-->/<!--frameHash3A0B065A4255F95EF6E206B11004B8805FB631A68F468A72CE26F7592C88C27A-->/<!--frameHashE00D028A784E645656638F4D461B81E779E5225CA9824C8E09664956CF4DAE31-->/<!--frame0-->-->"
        );
        assert_eq!(
            t.legacy(frame_0_1_1_0_0),
            format!(
                "<!--framePath //<!--frame0-->/{too_long_name}/{too_long_name3}/{too_long_name4}/<!--frame0-->-->"
            )
        );
        verify_page_state_for_target_update(&t, main_frame);
    }

    #[test]
    fn update_name() {
        let mut t = Tree::default();
        let main_frame = t.add_frame(None, -1, "my main frame");
        assert_eq!(t.unique(main_frame), "");

        let frame_0 = t.add_frame(Some(main_frame), 0, "name1");
        assert_eq!(t.unique(frame_0), "name1");

        t.update_name(frame_0, "name2");
        assert_eq!(t.unique(frame_0), "name2");

        t.freeze(frame_0);
        t.update_name(frame_0, "name3");
        assert_eq!(t.unique(frame_0), "name2");
    }
}
