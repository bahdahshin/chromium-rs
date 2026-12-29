// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Tests of the share group. These check the id rules with a fake context.

use gpu_command_buffer_s9::gpu::command_buffer::common::gles2_cmd_format::id_namespaces::SharedIdNamespaces;

use super::*;

/// A fake `GLES2Implementation`, which records the calls of the share group.
#[derive(Default)]
struct FakeGl {
    data: ShareGroupContextData,
    flush_generation: u32,
    ordering_barriers: u32,
    deleted: Vec<Vec<GLuint>>,
    deleted_ranges: Vec<(GLuint, GLsizei)>,
    binds: Vec<(GLenum, GLuint)>,
}

impl ShareGroupGl for FakeGl {
    fn share_group_context_data(&mut self) -> &mut ShareGroupContextData {
        &mut self.data
    }

    fn helper_flush_generation(&self) -> u32 {
        self.flush_generation
    }

    fn helper_ordering_barrier(&mut self) {
        self.ordering_barriers += 1;
    }
}

fn delete_buffers(gl: &mut FakeGl, _n: GLsizei, ids: &[GLuint]) {
    gl.deleted.push(ids.to_vec());
}

fn delete_range(gl: &mut FakeGl, first_id: GLuint, range: GLsizei) {
    gl.deleted_ranges.push((first_id, range));
}

fn bind_buffer(gl: &mut FakeGl, target: GLenum, id: GLuint) {
    gl.binds.push((target, id));
}

#[test]
fn strict_ids_are_reused_only_after_a_flush_generation_change() {
    let group: ShareGroup<FakeGl> = ShareGroup::new(1);
    let handler = group.get_id_handler(SharedIdNamespaces::Buffers);
    let mut gl = FakeGl::default();

    let mut ids = [0; 3];
    handler.make_ids(&mut gl, &mut ids);
    assert_eq!(ids, [1, 2, 3]);

    assert!(handler.free_ids(&mut gl, &[2], delete_buffers));
    assert_eq!(gl.deleted, vec![vec![2]]);

    // The same generation does not collect the freed id yet.
    let mut next = [0; 1];
    handler.make_ids(&mut gl, &mut next);
    assert_eq!(next, [4]);

    // A new generation collects it, and the id is reused.
    gl.flush_generation = 1;
    handler.make_ids(&mut gl, &mut next);
    assert_eq!(next, [2]);
}

#[test]
fn freeing_unknown_or_twice_freed_ids_fails() {
    let group: ShareGroup<FakeGl> = ShareGroup::new(1);
    let handler = group.get_id_handler(SharedIdNamespaces::Buffers);
    let mut gl = FakeGl::default();
    let mut ids = [0; 1];
    handler.make_ids(&mut gl, &mut ids);

    // The delete stub runs even when the ids are not valid.
    assert!(!handler.free_ids(&mut gl, &[99], delete_buffers));
    assert_eq!(gl.deleted.len(), 1);

    assert!(handler.free_ids(&mut gl, &[ids[0]], delete_buffers));
    assert!(!handler.free_ids(&mut gl, &[ids[0]], delete_buffers));

    // Id 0 is ignored and is not an error.
    assert!(handler.free_ids(&mut gl, &[0], delete_buffers));
}

#[test]
fn bind_of_an_id_in_use_calls_the_bind_function() {
    let group: ShareGroup<FakeGl> = ShareGroup::new(1);
    let handler = group.get_id_handler(SharedIdNamespaces::Buffers);
    let mut gl = FakeGl::default();
    let mut ids = [0; 1];
    handler.make_ids(&mut gl, &mut ids);

    assert!(handler.mark_as_used_for_bind(&mut gl, 0x8892, ids[0], bind_buffer));
    assert_eq!(gl.binds, vec![(0x8892, ids[0])]);
}

#[test]
fn non_reused_ids_never_bind_and_always_free() {
    let group: ShareGroup<FakeGl> = ShareGroup::new(1);
    let handler = group.get_id_handler(SharedIdNamespaces::ProgramsAndShaders);
    let mut gl = FakeGl::default();

    let mut ids = [0; 2];
    handler.make_ids(&mut gl, &mut ids);
    assert_eq!(ids, [1, 2]);

    assert!(!handler.mark_as_used_for_bind(&mut gl, 0, ids[0], bind_buffer));
    assert!(gl.binds.is_empty());

    assert!(handler.free_ids(&mut gl, &[ids[0]], delete_buffers));
    assert_eq!(gl.deleted, vec![vec![1]]);
    // The freed id is never reused.
    handler.make_ids(&mut gl, &mut ids[..1]);
    assert_eq!(ids[0], 3);
}

#[test]
fn range_ids_are_contiguous_and_freed_with_a_barrier() {
    let group: ShareGroup<FakeGl> = ShareGroup::new(1);
    let range_handler = group.get_range_id_handler(0).expect("range namespace 0");
    let mut gl = FakeGl::default();

    assert_eq!(range_handler.make_id_range(&mut gl, 3), 1);
    assert_eq!(range_handler.make_id_range(&mut gl, 2), 4);

    range_handler.free_id_range(&mut gl, 1, 3, delete_range);
    assert_eq!(gl.deleted_ranges, vec![(1, 3)]);
    assert_eq!(gl.ordering_barriers, 1);
}

#[test]
fn lookups_and_lost_state() {
    let group: ShareGroup<FakeGl> = ShareGroup::new(42);
    assert_eq!(group.tracing_guid(), 42);
    assert!(group.get_range_id_handler(1).is_none());
    assert!(group.get_range_id_handler(-1).is_none());

    assert!(!group.is_lost());
    group.lose();
    assert!(group.is_lost());
}

#[test]
fn program_info_manager_can_be_replaced_for_testing() {
    let mut group: ShareGroup<FakeGl> = ShareGroup::new(7);
    group.set_program_info_manager_for_testing(ProgramInfoManager::new());
    // The other state of the share group is kept.
    assert_eq!(group.tracing_guid(), 7);
    let _manager: &ProgramInfoManager = group.program_info_manager();
}
