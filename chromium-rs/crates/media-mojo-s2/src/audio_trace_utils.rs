// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `media/audio/audio_trace_utils.h` and `.cc`.
//!
//! The trace IDs of the shared memory of an audio stream, and the Perfetto
//! flows that link the audio service and the renderer for each buffer.
//!
//! The C++ hashes the dump name with SHA-256 through `base::trace_event`. No
//! crate has the hash as a function, and cryptography is not written by ports,
//! so the caller passes a [`Sha256`] of `crypto`. Perfetto is not in any crate:
//! [`GlobalFlow`] and [`GlobalTerminatingFlow`] hold the flow ID that
//! `perfetto::Flow::Global` and `perfetto::TerminatingFlow::Global` take, and
//! the caller passes it to the trace.

use chromium_base::token::UnguessableToken;

/// A SHA-256 hash. The caller supplies it from the cryptography of the
/// platform.
pub trait Sha256 {
    /// The 32-byte SHA-256 digest of `data`.
    fn sha256(&self, data: &[u8]) -> [u8; 32];
}

/// `base::SharedMemoryTracker::kDumpRootName`.
const DUMP_ROOT_NAME: &str = "shared_memory";

/// `SharedMemoryTracker::GetDumpNameForTracing`: `shared_memory/<token>`.
fn dump_name_for_tracing(shared_memory_guid: &UnguessableToken) -> String {
    debug_assert!(!shared_memory_guid.token().is_zero());
    format!("{DUMP_ROOT_NAME}/{shared_memory_guid}")
}

/// `trace_event::MemoryAllocatorDumpGuid(const std::string&)`: the first eight
/// bytes of the SHA-256 of `name`, read as a little-endian number.
fn memory_allocator_dump_guid_from_name(sha256: &dyn Sha256, name: &str) -> u64 {
    sha256
        .sha256(name.as_bytes())
        .iter()
        .take(8)
        .enumerate()
        .fold(0u64, |value, (index, byte)| {
            value | (u64::from(*byte) << (8 * index))
        })
}

/// `GetAudioSharedMemoryTraceId`: the trace ID for the shared memory region
/// with `shared_memory_guid`. Both processes compute the same value, as it is
/// a hash of the GUID and not the GUID itself.
pub fn get_audio_shared_memory_trace_id(
    sha256: &dyn Sha256,
    shared_memory_guid: &UnguessableToken,
) -> u64 {
    // Reuse the global ID for the region, which hashes its dump name.
    memory_allocator_dump_guid_from_name(sha256, &dump_name_for_tracing(shared_memory_guid))
}

/// `GetAudioTraceFlowId`: the flow ID of buffer `buffer_index`. The audio
/// service counts buffers with 32-bit indices that wrap.
pub const fn get_audio_trace_flow_id(base_id: u64, buffer_index: u32) -> u64 {
    base_id ^ (buffer_index as u64)
}

/// The flow ID that `perfetto::Flow::Global` takes. Starts the work on a
/// buffer.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct GlobalFlow(pub u64);

/// The flow ID that `perfetto::TerminatingFlow::Global` takes. Finishes the
/// work on a buffer.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct GlobalTerminatingFlow(pub u64);

/// `AudioBufferFlow`: the flow of the event that starts work on buffer
/// `buffer_index`, e.g. the audio service requesting or writing it.
pub const fn audio_buffer_flow(base_id: u64, buffer_index: u32) -> GlobalFlow {
    GlobalFlow(get_audio_trace_flow_id(base_id, buffer_index))
}

/// `AudioBufferTerminatingFlow`: the flow of the event that finishes work on
/// buffer `buffer_index`, e.g. the other process consuming it.
pub const fn audio_buffer_terminating_flow(
    base_id: u64,
    buffer_index: u32,
) -> GlobalTerminatingFlow {
    GlobalTerminatingFlow(get_audio_trace_flow_id(base_id, buffer_index))
}

#[cfg(test)]
mod tests {
    use super::*;
    use chromium_base::token::TestRandom;
    use crypto_s1::reference::ReferencePrimitives;
    use crypto_s1::sha2::sha256_hash;
    use std::cell::Cell;

    /// SHA-256 from the reference implementation of the tests.
    struct ReferenceSha256;

    impl Sha256 for ReferenceSha256 {
        fn sha256(&self, data: &[u8]) -> [u8; 32] {
            sha256_hash(&ReferencePrimitives, data)
        }
    }

    const BUFFER_INDEX: u32 = 42;

    /// Two tokens from a generator with different seeds.
    fn token(seed: u64) -> UnguessableToken {
        UnguessableToken::create(&TestRandom(Cell::new(seed)))
    }

    #[test]
    fn ids_match_for_the_same_region_and_differ_for_others() {
        let region_guid = token(1);
        // The renderer has its own handle to the region, with the same GUID.
        let renderer_guid = region_guid;
        let other_guid = token(2);

        let base_id = get_audio_shared_memory_trace_id(&ReferenceSha256, &region_guid);
        assert_eq!(
            get_audio_shared_memory_trace_id(&ReferenceSha256, &renderer_guid),
            base_id
        );
        assert_ne!(
            get_audio_shared_memory_trace_id(&ReferenceSha256, &other_guid),
            base_id
        );
        assert_ne!(
            get_audio_trace_flow_id(base_id, BUFFER_INDEX),
            get_audio_trace_flow_id(base_id, BUFFER_INDEX + 1)
        );
    }

    #[test]
    fn the_flow_id_is_the_xor_of_the_base_and_the_index() {
        assert_eq!(get_audio_trace_flow_id(0, 0), 0);
        assert_eq!(get_audio_trace_flow_id(0xff, 0x0f), 0xf0);
        assert_eq!(
            get_audio_trace_flow_id(u64::MAX, u32::MAX),
            u64::MAX ^ 0xffff_ffff
        );
    }

    #[test]
    fn the_buffer_flows_carry_the_flow_id() {
        let base_id = 0x1234_5678_9abc_def0;
        assert_eq!(
            audio_buffer_flow(base_id, BUFFER_INDEX),
            GlobalFlow(get_audio_trace_flow_id(base_id, BUFFER_INDEX))
        );
        assert_eq!(
            audio_buffer_terminating_flow(base_id, BUFFER_INDEX),
            GlobalTerminatingFlow(get_audio_trace_flow_id(base_id, BUFFER_INDEX))
        );
    }

    #[test]
    fn the_dump_name_is_the_root_and_the_token() {
        let guid = token(7);
        assert_eq!(
            dump_name_for_tracing(&guid),
            format!("shared_memory/{guid}")
        );
    }
}
