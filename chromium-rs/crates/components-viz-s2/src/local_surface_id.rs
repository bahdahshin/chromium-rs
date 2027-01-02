// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/viz/common/surfaces/local_surface_id.{h,cc}`.

use chromium_base::hash::{hash_ints32, hash_ints64};
use chromium_base::token::{Token, UnguessableToken};
use std::fmt;

pub const K_INVALID_PARENT_SEQUENCE_NUMBER: u32 = 0;
pub const K_INVALID_CHILD_SEQUENCE_NUMBER: u32 = 0;
pub const K_INITIAL_PARENT_SEQUENCE_NUMBER: u32 = 1;
pub const K_INITIAL_CHILD_SEQUENCE_NUMBER: u32 = 1;
pub const K_MAX_PARENT_SEQUENCE_NUMBER: u32 = u32::MAX;
pub const K_MAX_CHILD_SEQUENCE_NUMBER: u32 = u32::MAX;

/// `base::PersistentHash` (`SuperFastHash` of base/third_party/superfasthash).
/// This hash does not change, since it is stored in traces.
fn persistent_hash(data: &[u8]) -> u32 {
    fn get16bits(data: &[u8], at: usize) -> u32 {
        let lo = u32::from(data.get(at).copied().unwrap_or(0));
        let hi = u32::from(data.get(at + 1).copied().unwrap_or(0));
        (hi << 8).wrapping_add(lo)
    }
    if data.is_empty() {
        return 0;
    }
    let rem = data.len() & 3;
    let blocks = data.len() >> 2;
    let mut hash = data.len() as u32;
    let mut pos = 0usize;
    for _ in 0..blocks {
        hash = hash.wrapping_add(get16bits(data, pos));
        let tmp = (get16bits(data, pos + 2) << 11) ^ hash;
        hash = (hash << 16) ^ tmp;
        pos += 4;
        hash = hash.wrapping_add(hash >> 11);
    }
    match rem {
        3 => {
            hash = hash.wrapping_add(get16bits(data, pos));
            hash ^= hash << 16;
            let signed = data.get(pos + 2).copied().unwrap_or(0) as i8;
            hash ^= (signed as i32 as u32) << 18;
            hash = hash.wrapping_add(hash >> 11);
        }
        2 => {
            hash = hash.wrapping_add(get16bits(data, pos));
            hash ^= hash << 11;
            hash = hash.wrapping_add(hash >> 17);
        }
        1 => {
            let signed = data.get(pos).copied().unwrap_or(0) as i8;
            hash = hash.wrapping_add(signed as i32 as u32);
            hash ^= hash << 10;
            hash = hash.wrapping_add(hash >> 1);
        }
        _ => {}
    }
    // Force "avalanching" of final 127 bits.
    hash ^= hash << 3;
    hash = hash.wrapping_add(hash >> 5);
    hash ^= hash << 4;
    hash = hash.wrapping_add(hash >> 17);
    hash ^= hash << 25;
    hash = hash.wrapping_add(hash >> 6);
    hash
}

/// `viz::LocalSurfaceId`.
///
/// The C++ embed token is an `UnguessableToken` that may be empty. Here an
/// empty token is `None`, since `UnguessableToken` cannot hold zero.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct LocalSurfaceId {
    parent_sequence_number: u32,
    child_sequence_number: u32,
    embed_token: Option<UnguessableToken>,
}

impl Default for LocalSurfaceId {
    /// The invalid LocalSurfaceId.
    fn default() -> Self {
        Self {
            parent_sequence_number: K_INVALID_PARENT_SEQUENCE_NUMBER,
            child_sequence_number: K_INVALID_CHILD_SEQUENCE_NUMBER,
            embed_token: None,
        }
    }
}

impl LocalSurfaceId {
    /// `LocalSurfaceId(parent_sequence_number, embed_token)`: child starts at 1.
    pub fn new(parent_sequence_number: u32, embed_token: UnguessableToken) -> Self {
        Self {
            parent_sequence_number,
            child_sequence_number: K_INITIAL_CHILD_SEQUENCE_NUMBER,
            embed_token: Some(embed_token),
        }
    }

    /// `LocalSurfaceId(parent, child, embed_token)`.
    pub fn with_child(
        parent_sequence_number: u32,
        child_sequence_number: u32,
        embed_token: UnguessableToken,
    ) -> Self {
        Self {
            parent_sequence_number,
            child_sequence_number,
            embed_token: Some(embed_token),
        }
    }

    /// `LocalSurfaceId(parent, child, base::UnguessableToken())`: an empty
    /// embed token.
    pub fn with_empty_token(parent_sequence_number: u32, child_sequence_number: u32) -> Self {
        Self {
            parent_sequence_number,
            child_sequence_number,
            embed_token: None,
        }
    }

    /// `MaxSequenceId()`.
    pub fn max_sequence_id() -> Self {
        Self::with_empty_token(K_MAX_PARENT_SEQUENCE_NUMBER, K_MAX_CHILD_SEQUENCE_NUMBER)
    }

    /// `is_valid()`.
    pub fn is_valid(&self) -> bool {
        self.parent_sequence_number != K_INVALID_PARENT_SEQUENCE_NUMBER
            && self.child_sequence_number != K_INVALID_CHILD_SEQUENCE_NUMBER
            && self.embed_token.is_some()
    }

    pub fn parent_sequence_number(&self) -> u32 {
        self.parent_sequence_number
    }

    pub fn child_sequence_number(&self) -> u32 {
        self.child_sequence_number
    }

    /// `embed_token()`. `None` when the token is empty.
    pub fn embed_token(&self) -> Option<UnguessableToken> {
        self.embed_token
    }

    /// The embed token as a `Token`. An empty token gives zero.
    fn embed_token_value(&self) -> Token {
        self.embed_token
            .map(UnguessableToken::token)
            .unwrap_or_default()
    }

    /// `embed_trace_id()`: the id for trace events of embedding this id.
    pub fn embed_trace_id(&self) -> u64 {
        (self.persistent_hash() as u64) << 1
    }

    /// `submission_trace_id()`: the id for trace events of submitting a
    /// CompositorFrame to a surface with this id.
    pub fn submission_trace_id(&self) -> u64 {
        ((self.persistent_hash() as u64) << 1) | 1
    }

    /// `hash()`: fast and suitable for a hash table. It differs per process.
    ///
    /// # Panics
    ///
    /// Debug builds panic when the id is not valid (`DCHECK`).
    pub fn hash(&self) -> u64 {
        debug_assert!(self.is_valid());
        let t = self.embed_token_value();
        hash_ints64(
            hash_ints32(self.parent_sequence_number, self.child_sequence_number),
            hash_ints64(t.high, t.low),
        )
    }

    /// `persistent_hash()`: slower, but the same in every process. Used for
    /// tracing.
    ///
    /// # Panics
    ///
    /// Debug builds panic when the id is not valid (`DCHECK`).
    pub fn persistent_hash(&self) -> u32 {
        debug_assert!(self.is_valid());
        let text = format!(
            "{}, {}, {}",
            self.embed_token_value(),
            self.parent_sequence_number,
            self.child_sequence_number
        );
        persistent_hash(text.as_bytes())
    }

    /// `ToString()` with the verbose or the brief embed token.
    /// `verbose` is `VLOG_IS_ON(1)` in C++.
    pub fn to_string_with_verbose(&self, verbose: bool) -> String {
        let token = self.embed_token_value().to_string();
        let embed_token = if verbose {
            token
        } else {
            format!("{}...", token.get(..4).unwrap_or(&token))
        };
        format!(
            "LocalSurfaceId({}, {}, {})",
            self.parent_sequence_number, self.child_sequence_number, embed_token
        )
    }

    /// `IsNewerThan(other)`: the same embed token, and newer by sequence.
    pub fn is_newer_than(&self, other: &LocalSurfaceId) -> bool {
        self.embed_token == other.embed_token && self.is_newer_than_ignoring_embed_token(other)
    }

    /// `IsNewerThanIgnoringEmbedToken(other)`.
    pub fn is_newer_than_ignoring_embed_token(&self, other: &LocalSurfaceId) -> bool {
        // Sequence numbers can wrap around, so look at their difference.
        self.child_sequence_number
            .wrapping_sub(other.child_sequence_number)
            < (1u32 << 31)
            && self
                .parent_sequence_number
                .wrapping_sub(other.parent_sequence_number)
                < (1u32 << 31)
            && (self.child_sequence_number != other.child_sequence_number
                || self.parent_sequence_number != other.parent_sequence_number)
    }

    /// `IsNewerThanOrEmbeddingChanged(other)`.
    pub fn is_newer_than_or_embedding_changed(&self, other: &LocalSurfaceId) -> bool {
        self.is_newer_than(other) || self.embed_token != other.embed_token
    }

    /// `IsSameOrNewerThan(other)`.
    pub fn is_same_or_newer_than(&self, other: &LocalSurfaceId) -> bool {
        self.is_newer_than(other) || self == other
    }

    /// `ToSmallestId()`: the smallest valid id with the same embed token.
    pub fn to_smallest_id(&self) -> LocalSurfaceId {
        LocalSurfaceId {
            parent_sequence_number: K_INITIAL_PARENT_SEQUENCE_NUMBER,
            child_sequence_number: K_INITIAL_CHILD_SEQUENCE_NUMBER,
            embed_token: self.embed_token,
        }
    }

    /// `WriteIntoTrace`: writes the sequence numbers and the embed token into
    /// the trace protocol buffer. An empty token is written as zeros.
    pub fn write_into_trace(&self, proto: &mut dyn LocalSurfaceIdTraceWriter) {
        proto.set_parent_sequence_number(self.parent_sequence_number);
        proto.set_child_sequence_number(self.child_sequence_number);
        let token = self.embed_token_value();
        let unguessable_token = proto.set_unguessable_token();
        unguessable_token.set_low_token(token.low);
        unguessable_token.set_high_token(token.high);
    }
}

/// The setters of `perfetto::protos::pbzero::LocalSurfaceId` that
/// `WriteIntoTrace` calls. Perfetto is in no crate, so the trace writer
/// implements this trait.
pub trait LocalSurfaceIdTraceWriter {
    fn set_parent_sequence_number(&mut self, value: u32);
    fn set_child_sequence_number(&mut self, value: u32);
    /// `set_unguessable_token()`: the sub-message of the embed token.
    fn set_unguessable_token(&mut self) -> &mut dyn ChromeUnguessableTokenTraceWriter;
}

/// `perfetto::protos::pbzero::ChromeUnguessableToken`, the setters that
/// `WriteIntoTrace` calls.
pub trait ChromeUnguessableTokenTraceWriter {
    fn set_low_token(&mut self, value: u64);
    fn set_high_token(&mut self, value: u64);
}

/// `operator<<`: the brief form of `ToString()`.
impl fmt::Display for LocalSurfaceId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.to_string_with_verbose(false))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use chromium_base::token::SystemRandom;

    fn tok(high: u64, low: u64) -> UnguessableToken {
        UnguessableToken::deserialize(high, low).unwrap_or_else(|| panic!("zero token"))
    }

    #[test]
    fn default_is_invalid() {
        let id = LocalSurfaceId::default();
        assert!(!id.is_valid());
        assert_eq!(0, id.parent_sequence_number());
        assert_eq!(0, id.child_sequence_number());
        assert_eq!(None, id.embed_token());
    }

    #[test]
    fn constructors_and_validity() {
        let t = tok(1, 2);
        let id = LocalSurfaceId::new(5, t);
        assert!(id.is_valid());
        assert_eq!(5, id.parent_sequence_number());
        assert_eq!(K_INITIAL_CHILD_SEQUENCE_NUMBER, id.child_sequence_number());
        assert_eq!(Some(t), id.embed_token());

        assert!(!LocalSurfaceId::with_empty_token(5, 5).is_valid());
        assert!(!LocalSurfaceId::with_child(0, 5, t).is_valid());
        assert!(!LocalSurfaceId::with_child(5, 0, t).is_valid());
        assert!(!LocalSurfaceId::max_sequence_id().is_valid());
        assert_eq!(
            u32::MAX,
            LocalSurfaceId::max_sequence_id().parent_sequence_number()
        );
    }

    /// `LocalSurfaceIdTest.VerifyToString`.
    #[test]
    fn verify_to_string() {
        let token = tok(0x111111, 0);
        let big_token = tok(0x123456789, 0xABCABCABC);
        let small_token = tok(0, 0x1);
        let local_surface_id = LocalSurfaceId::with_child(11, 22, token);
        let big_local_surface_id = LocalSurfaceId::with_child(11, 22, big_token);
        let small_local_surface_id = LocalSurfaceId::with_child(11, 22, small_token);

        // Verbose form.
        assert_eq!(
            format!("LocalSurfaceId(11, 22, {token})"),
            local_surface_id.to_string_with_verbose(true)
        );
        assert_eq!(
            format!("LocalSurfaceId(11, 22, {big_token})"),
            big_local_surface_id.to_string_with_verbose(true)
        );
        assert_eq!(
            format!("LocalSurfaceId(11, 22, {small_token})"),
            small_local_surface_id.to_string_with_verbose(true)
        );

        // Brief form, as with the default log level.
        let brief = |t: UnguessableToken| format!("{}...", &t.to_string()[..4]);
        assert_eq!(
            format!("LocalSurfaceId(11, 22, {})", brief(token)),
            local_surface_id.to_string_with_verbose(false)
        );
        assert_eq!(
            format!("LocalSurfaceId(11, 22, {})", brief(big_token)),
            big_local_surface_id.to_string_with_verbose(false)
        );
        assert_eq!(
            format!("LocalSurfaceId(11, 22, {})", brief(small_token)),
            small_local_surface_id.to_string_with_verbose(false)
        );
        assert_eq!(
            local_surface_id.to_string_with_verbose(false),
            local_surface_id.to_string()
        );
    }

    /// `LocalSurfaceIdTest.NewerThan`.
    #[test]
    fn newer_than() {
        let token = UnguessableToken::create(&SystemRandom);
        // Consider a base case of (6, 2). Here `id1` has only the child
        // advancing, while `id2` only the parent advanced.
        let id1 = LocalSurfaceId::with_child(6, 3, token);
        let id2 = LocalSurfaceId::with_child(8, 2, token);
        let id3 = LocalSurfaceId::with_child(8, 3, token);

        // Both sequences advanced in parallel: neither is newer.
        assert!(!id1.is_newer_than(&id2));
        assert!(!id2.is_newer_than(&id1));
        // The merged id is newer than both.
        assert!(id3.is_newer_than(&id1));
        assert!(id3.is_newer_than(&id2));
    }

    #[test]
    fn newer_than_handles_wrap_around() {
        let t = tok(3, 4);
        let before = LocalSurfaceId::with_child(u32::MAX, u32::MAX, t);
        let after = LocalSurfaceId::with_child(0, 0, t);
        assert!(after.is_newer_than(&before));
        assert!(!before.is_newer_than(&after));
    }

    #[test]
    fn embedding_changed_and_same_or_newer() {
        let t1 = tok(1, 1);
        let t2 = tok(2, 2);
        let a = LocalSurfaceId::with_child(3, 3, t1);
        let b = LocalSurfaceId::with_child(3, 4, t1);
        let other_embed = LocalSurfaceId::with_child(3, 4, t2);
        assert!(b.is_newer_than(&a));
        assert!(!other_embed.is_newer_than(&a));
        assert!(other_embed.is_newer_than_or_embedding_changed(&a));
        // Same sequence numbers, so neither is newer once the token is ignored.
        assert!(!b.is_newer_than_ignoring_embed_token(&other_embed));
        assert!(a.is_same_or_newer_than(&a));
        assert!(b.is_same_or_newer_than(&a));
        assert!(!a.is_same_or_newer_than(&b));
    }

    #[test]
    fn to_smallest_id_keeps_token() {
        let t = tok(9, 9);
        let id = LocalSurfaceId::with_child(40, 50, t);
        let smallest = id.to_smallest_id();
        assert_eq!(1, smallest.parent_sequence_number());
        assert_eq!(1, smallest.child_sequence_number());
        assert_eq!(Some(t), smallest.embed_token());
        assert!(smallest.is_valid());
    }

    #[test]
    fn write_into_trace_writes_sequences_and_token() {
        #[derive(Default)]
        struct TokenWriter {
            low: u64,
            high: u64,
        }
        impl ChromeUnguessableTokenTraceWriter for TokenWriter {
            fn set_low_token(&mut self, value: u64) {
                self.low = value;
            }
            fn set_high_token(&mut self, value: u64) {
                self.high = value;
            }
        }
        #[derive(Default)]
        struct Recorder {
            parent: u32,
            child: u32,
            token: TokenWriter,
        }
        impl LocalSurfaceIdTraceWriter for Recorder {
            fn set_parent_sequence_number(&mut self, value: u32) {
                self.parent = value;
            }
            fn set_child_sequence_number(&mut self, value: u32) {
                self.child = value;
            }
            fn set_unguessable_token(&mut self) -> &mut dyn ChromeUnguessableTokenTraceWriter {
                &mut self.token
            }
        }

        let mut recorder = Recorder::default();
        LocalSurfaceId::with_child(40, 50, tok(0x111, 0x222)).write_into_trace(&mut recorder);
        assert_eq!((40, 50), (recorder.parent, recorder.child));
        assert_eq!((0x111, 0x222), (recorder.token.high, recorder.token.low));

        // An empty token is written as zeros.
        let mut empty = Recorder::default();
        LocalSurfaceId::with_empty_token(1, 2).write_into_trace(&mut empty);
        assert_eq!((1, 2), (empty.parent, empty.child));
        assert_eq!((0, 0), (empty.token.high, empty.token.low));
    }

    #[test]
    fn persistent_hash_of_known_text() {
        // The hash must not change: the empty input gives zero, and the trace
        // ids are the hash shifted left, with the low bit set for submissions.
        assert_eq!(0, persistent_hash(b""));
        let id = LocalSurfaceId::with_child(1, 2, tok(3, 4));
        assert_eq!(id.embed_trace_id() & 1, 0);
        assert_eq!(id.submission_trace_id(), id.embed_trace_id() | 1);
        assert_eq!(id.submission_trace_id() >> 1, id.persistent_hash() as u64);
    }

    #[test]
    fn super_fast_hash_distinguishes_inputs() {
        // One, two and three trailing bytes, and a full block.
        assert_eq!(persistent_hash(b"a"), persistent_hash(b"a"));
        assert_ne!(persistent_hash(b"ab"), persistent_hash(b"ba"));
        assert_ne!(persistent_hash(b"abc"), persistent_hash(b"abd"));
        assert_ne!(persistent_hash(b"abcd"), persistent_hash(b"abce"));
    }

    #[test]
    fn hash_is_stable_for_equal_ids() {
        let t = tok(7, 8);
        let a = LocalSurfaceId::with_child(1, 1, t);
        let b = LocalSurfaceId::with_child(1, 1, t);
        assert_eq!(a.hash(), b.hash());
        assert_eq!(a.persistent_hash(), b.persistent_hash());
    }
}
