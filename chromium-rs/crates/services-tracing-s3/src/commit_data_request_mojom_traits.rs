// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `tracing::mojom` traits for `perfetto::CommitDataRequest`
//! (`services/tracing/public/mojom/commit_data_request_mojom_traits.{h,cc}`).
//!
//! The Perfetto class is a protobuf message, and it is not in the tree. Here
//! it is a plain struct with the members that the traits copy. The mojom
//! types are the generated structs of `chromium_mojom`.
//!
//! The C++ `Read` functions can fail when a byte string cannot be read. In
//! Rust the mojom structs already hold their byte strings as `Vec<u8>`, so
//! the conversions cannot fail, and they return the value directly.

use chromium_mojom::services::tracing::public::mojom::perfetto_service as mojom;

/// `perfetto::CommitDataRequest::ChunksToMove`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ChunksToMove {
    pub page: u32,
    pub chunk: u32,
    pub target_buffer: u32,
}

/// `perfetto::CommitDataRequest::ChunkToPatch::Patch`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Patch {
    pub offset: u32,
    pub data: Vec<u8>,
}

/// `perfetto::CommitDataRequest::ChunkToPatch`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ChunkToPatch {
    pub target_buffer: u32,
    pub writer_id: u32,
    pub chunk_id: u32,
    pub patches: Vec<Patch>,
    pub has_more_patches: bool,
}

/// `perfetto::CommitDataRequest`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct CommitDataRequest {
    pub chunks_to_move: Vec<ChunksToMove>,
    pub chunks_to_patch: Vec<ChunkToPatch>,
    pub flush_request_id: u64,
}

/// `StructTraits<ChunksToMoveDataView, ChunksToMove>::Read`, and the getters.
impl ChunksToMove {
    /// The mojom struct to the Perfetto one.
    pub fn from_mojom(data: &mojom::ChunksToMove) -> Self {
        Self {
            page: data.page,
            chunk: data.chunk,
            target_buffer: data.target_buffer,
        }
    }

    /// The Perfetto struct to the mojom one.
    pub fn to_mojom(&self) -> mojom::ChunksToMove {
        mojom::ChunksToMove {
            page: self.page,
            chunk: self.chunk,
            target_buffer: self.target_buffer,
        }
    }
}

/// `StructTraits<ChunkPatchDataView, ChunkToPatch::Patch>::Read`, and the
/// getters.
impl Patch {
    /// The mojom struct to the Perfetto one.
    pub fn from_mojom(data: &mojom::ChunkPatch) -> Self {
        Self {
            offset: data.offset,
            data: data.data.clone(),
        }
    }

    /// The Perfetto struct to the mojom one.
    pub fn to_mojom(&self) -> mojom::ChunkPatch {
        mojom::ChunkPatch {
            offset: self.offset,
            data: self.data.clone(),
        }
    }
}

/// `StructTraits<ChunksToPatchDataView, ChunkToPatch>::Read`, and the getters.
impl ChunkToPatch {
    /// The mojom struct to the Perfetto one.
    pub fn from_mojom(data: &mojom::ChunksToPatch) -> Self {
        Self {
            target_buffer: data.target_buffer,
            writer_id: data.writer_id,
            chunk_id: data.chunk_id,
            patches: data.patches.iter().map(Patch::from_mojom).collect(),
            has_more_patches: data.has_more_patches,
        }
    }

    /// The Perfetto struct to the mojom one.
    pub fn to_mojom(&self) -> mojom::ChunksToPatch {
        mojom::ChunksToPatch {
            target_buffer: self.target_buffer,
            writer_id: self.writer_id,
            chunk_id: self.chunk_id,
            patches: self.patches.iter().map(Patch::to_mojom).collect(),
            has_more_patches: self.has_more_patches,
        }
    }
}

/// `StructTraits<CommitDataRequestDataView, CommitDataRequest>::Read`, and the
/// getters.
impl CommitDataRequest {
    /// The mojom struct to the Perfetto one. The moves and patches are kept in
    /// the order they came in.
    pub fn from_mojom(data: &mojom::CommitDataRequest) -> Self {
        Self {
            chunks_to_move: data
                .chunks_to_move
                .iter()
                .map(ChunksToMove::from_mojom)
                .collect(),
            chunks_to_patch: data
                .chunks_to_patch
                .iter()
                .map(ChunkToPatch::from_mojom)
                .collect(),
            flush_request_id: data.flush_request_id,
        }
    }

    /// The Perfetto struct to the mojom one.
    pub fn to_mojom(&self) -> mojom::CommitDataRequest {
        mojom::CommitDataRequest {
            chunks_to_move: self
                .chunks_to_move
                .iter()
                .map(ChunksToMove::to_mojom)
                .collect(),
            chunks_to_patch: self
                .chunks_to_patch
                .iter()
                .map(ChunkToPatch::to_mojom)
                .collect(),
            flush_request_id: self.flush_request_id,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A commit with moves, a patch and a flush id survives the trip to the
    /// mojom struct and back, in the same order.
    #[test]
    fn round_trip_keeps_moves_patches_and_flush_id() {
        let commit = CommitDataRequest {
            chunks_to_move: vec![
                ChunksToMove {
                    page: 1,
                    chunk: 2,
                    target_buffer: 3,
                },
                ChunksToMove {
                    page: 4,
                    chunk: 5,
                    target_buffer: 6,
                },
            ],
            chunks_to_patch: vec![ChunkToPatch {
                target_buffer: 7,
                writer_id: 8,
                chunk_id: 9,
                patches: vec![
                    Patch {
                        offset: 10,
                        data: vec![0, 1, 2],
                    },
                    Patch {
                        offset: 11,
                        data: Vec::new(),
                    },
                ],
                has_more_patches: true,
            }],
            flush_request_id: 12,
        };
        let mojom = commit.to_mojom();
        assert_eq!(mojom.chunks_to_move.len(), 2);
        assert_eq!(mojom.chunks_to_patch[0].patches[1].offset, 11);
        assert_eq!(CommitDataRequest::from_mojom(&mojom), commit);
    }

    /// The default commit is empty, and so is its mojom form.
    #[test]
    fn empty_commit_has_no_chunks() {
        let mojom = CommitDataRequest::default().to_mojom();
        assert!(mojom.chunks_to_move.is_empty());
        assert!(mojom.chunks_to_patch.is_empty());
        assert_eq!(mojom.flush_request_id, 0);
    }
}
