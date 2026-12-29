// Copyright 2018 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `gpu/command_buffer/service/multi_draw_manager.h` and `.cc`: collects the
//! draw calls of a `glMultiDraw*` sequence, so that they can be issued as one
//! draw call with arrays of parameters.
//!
//! A sequence is `Begin(drawcount)`, then one or more `MultiDraw*` calls whose
//! arrays add up to `drawcount` entries, then `End`. The calls must all use the
//! same draw function and the same mode (and, for elements, the same type).
//!
//! The GL types are the ones of the GL headers.

/// `GLenum`.
pub type GLenum = u32;
/// `GLsizei`.
pub type GLsizei = i32;
/// `GLint`.
pub type GLint = i32;
/// `GLuint`.
pub type GLuint = u32;

/// `gpu::gles2::MultiDrawManager`.
#[derive(Debug)]
pub struct MultiDrawManager {
    draw_state: DrawState,
    current_draw_offset: GLsizei,
    index_type: IndexStorageType,
    result: ResultData,
}

/// `MultiDrawManager::DrawFunction`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DrawFunction {
    DrawArrays,
    DrawArraysInstanced,
    DrawArraysInstancedBaseInstance,
    DrawElements,
    DrawElementsInstanced,
    DrawElementsInstancedBaseVertexBaseInstance,
}

/// `MultiDrawManager::IndexStorageType`: whether element indices are stored as
/// offsets, or as pointers.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum IndexStorageType {
    /// The indices are byte offsets.
    Offset,
    /// The indices are pointer values. Here they are the integers that the
    /// C++ `reinterpret_cast` gives.
    Pointer,
}

/// `MultiDrawManager::ResultData`: the arrays of a sequence of draw calls.
#[derive(Clone, Debug)]
pub struct ResultData {
    /// The draw function. The C++ leaves it uninitialized until a draw call
    /// sets it, and `End` only returns data after one has.
    pub draw_function: DrawFunction,
    /// The number of draws.
    pub drawcount: GLsizei,
    /// The mode of the draws.
    pub mode: GLenum,
    /// The type of the indices, for element draws.
    pub r#type: GLenum,
    /// The first vertices, for array draws.
    pub firsts: Vec<GLint>,
    /// The vertex counts.
    pub counts: Vec<GLsizei>,
    /// The index offsets, for element draws with offsets.
    pub offsets: Vec<GLsizei>,
    /// The index pointers, for element draws with pointers. A pointer is kept
    /// as its integer value.
    pub indices: Vec<usize>,
    /// The instance counts.
    pub instance_counts: Vec<GLsizei>,
    /// The base vertices.
    pub basevertices: Vec<GLint>,
    /// The base instances.
    pub baseinstances: Vec<GLuint>,
}

impl Default for ResultData {
    fn default() -> Self {
        Self {
            draw_function: DrawFunction::DrawArrays,
            drawcount: 0,
            mode: 0,
            r#type: 0,
            firsts: Vec::new(),
            counts: Vec::new(),
            offsets: Vec::new(),
            indices: Vec::new(),
            instance_counts: Vec::new(),
            basevertices: Vec::new(),
            baseinstances: Vec::new(),
        }
    }
}

impl ResultData {
    /// `ResultData::operator=(ResultData&&)`. The scalars are copied from `rhs`,
    /// and the vectors are swapped. So `rhs` keeps the vectors that `self` had.
    fn move_assign_from(&mut self, rhs: &mut ResultData) {
        self.draw_function = rhs.draw_function;
        self.drawcount = rhs.drawcount;
        self.mode = rhs.mode;
        self.r#type = rhs.r#type;
        std::mem::swap(&mut self.firsts, &mut rhs.firsts);
        std::mem::swap(&mut self.counts, &mut rhs.counts);
        std::mem::swap(&mut self.offsets, &mut rhs.offsets);
        std::mem::swap(&mut self.indices, &mut rhs.indices);
        std::mem::swap(&mut self.instance_counts, &mut rhs.instance_counts);
        std::mem::swap(&mut self.basevertices, &mut rhs.basevertices);
        std::mem::swap(&mut self.baseinstances, &mut rhs.baseinstances);
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum DrawState {
    Begin,
    Draw,
    End,
}

/// `CopyArraysHelper` copies `count` values into `dst` at `offset`. An empty
/// source means that the array is not used.
fn copy_into<T: Copy>(dst: &mut [T], offset: usize, src: &[T], count: usize) {
    if src.is_empty() {
        return;
    }
    assert!(
        src.len() >= count,
        "the source is shorter than the draw count"
    );
    let end = offset + count;
    assert!(
        end <= dst.len(),
        "the destination is shorter than the draw count"
    );
    dst[offset..end].copy_from_slice(&src[..count]);
}

/// The length of a slice as the `GLsizei` of the GL API, or `None` when it does
/// not fit.
fn to_glsizei(len: usize) -> Option<GLsizei> {
    GLsizei::try_from(len).ok()
}

impl MultiDrawManager {
    /// `MultiDrawManager(index_type)`.
    pub fn new(index_type: IndexStorageType) -> Self {
        Self {
            draw_state: DrawState::End,
            current_draw_offset: 0,
            index_type,
            result: ResultData::default(),
        }
    }

    /// `Begin(drawcount)`: starts a sequence of `drawcount` draws. Returns false
    /// if a sequence is already started.
    pub fn begin(&mut self, drawcount: GLsizei) -> bool {
        if self.draw_state != DrawState::End {
            return false;
        }
        self.result.drawcount = drawcount;
        self.current_draw_offset = 0;
        self.draw_state = DrawState::Begin;
        true
    }

    /// `End(result)`: ends the sequence, which must have all of its draws. The
    /// arrays go to `result`, and `result` gives this manager the vectors that it
    /// had, as the C++ move assignment does.
    pub fn end(&mut self, result: &mut ResultData) -> bool {
        if self.draw_state != DrawState::Draw || self.current_draw_offset != self.result.drawcount {
            return false;
        }
        self.draw_state = DrawState::End;
        result.move_assign_from(&mut self.result);
        true
    }

    /// `MultiDrawArrays(mode, firsts, counts)`.
    ///
    /// # Panics
    ///
    /// Panics if `firsts` and `counts` have different lengths, which the C++
    /// CHECKs.
    pub fn multi_draw_arrays(
        &mut self,
        mode: GLenum,
        firsts: &[GLint],
        counts: &[GLsizei],
    ) -> bool {
        assert_eq!(
            firsts.len(),
            counts.len(),
            "the arrays must have the same size"
        );
        let Some(drawcount) = to_glsizei(firsts.len()) else {
            return false;
        };
        if !self.ensure_draw_arrays_function(DrawFunction::DrawArrays, mode, drawcount) {
            return false;
        }
        self.copy_arrays_helper(drawcount, firsts, counts, &[], &[], &[], &[]);
        true
    }

    /// `MultiDrawArraysInstanced(mode, firsts, counts, instance_counts)`.
    ///
    /// # Panics
    ///
    /// Panics if the arrays have different lengths.
    pub fn multi_draw_arrays_instanced(
        &mut self,
        mode: GLenum,
        firsts: &[GLint],
        counts: &[GLsizei],
        instance_counts: &[GLsizei],
    ) -> bool {
        assert_eq!(
            firsts.len(),
            counts.len(),
            "the arrays must have the same size"
        );
        assert_eq!(
            firsts.len(),
            instance_counts.len(),
            "the arrays must have the same size"
        );
        let Some(drawcount) = to_glsizei(firsts.len()) else {
            return false;
        };
        if !self.ensure_draw_arrays_function(DrawFunction::DrawArraysInstanced, mode, drawcount) {
            return false;
        }
        self.copy_arrays_helper(drawcount, firsts, counts, &[], instance_counts, &[], &[]);
        true
    }

    /// `MultiDrawArraysInstancedBaseInstance(...)`.
    ///
    /// # Panics
    ///
    /// Panics if the arrays have different lengths.
    pub fn multi_draw_arrays_instanced_base_instance(
        &mut self,
        mode: GLenum,
        firsts: &[GLint],
        counts: &[GLsizei],
        instance_counts: &[GLsizei],
        baseinstances: &[GLuint],
    ) -> bool {
        assert_eq!(
            firsts.len(),
            counts.len(),
            "the arrays must have the same size"
        );
        assert_eq!(
            firsts.len(),
            instance_counts.len(),
            "the arrays must have the same size"
        );
        assert_eq!(
            firsts.len(),
            baseinstances.len(),
            "the arrays must have the same size"
        );
        let Some(drawcount) = to_glsizei(firsts.len()) else {
            return false;
        };
        if !self.ensure_draw_arrays_function(
            DrawFunction::DrawArraysInstancedBaseInstance,
            mode,
            drawcount,
        ) {
            return false;
        }
        self.copy_arrays_helper(
            drawcount,
            firsts,
            counts,
            &[],
            instance_counts,
            &[],
            baseinstances,
        );
        true
    }

    /// `MultiDrawElements(mode, counts, type, offsets)`.
    ///
    /// # Panics
    ///
    /// Panics if `counts` and `offsets` have different lengths.
    pub fn multi_draw_elements(
        &mut self,
        mode: GLenum,
        counts: &[GLsizei],
        type_: GLenum,
        offsets: &[GLsizei],
    ) -> bool {
        assert_eq!(
            counts.len(),
            offsets.len(),
            "the arrays must have the same size"
        );
        let Some(drawcount) = to_glsizei(counts.len()) else {
            return false;
        };
        if !self.ensure_draw_elements_function(DrawFunction::DrawElements, mode, type_, drawcount) {
            return false;
        }
        self.copy_arrays_helper(drawcount, &[], counts, offsets, &[], &[], &[]);
        true
    }

    /// `MultiDrawElementsInstanced(mode, counts, type, offsets, instance_counts)`.
    ///
    /// # Panics
    ///
    /// Panics if the arrays have different lengths.
    pub fn multi_draw_elements_instanced(
        &mut self,
        mode: GLenum,
        counts: &[GLsizei],
        type_: GLenum,
        offsets: &[GLsizei],
        instance_counts: &[GLsizei],
    ) -> bool {
        assert_eq!(
            counts.len(),
            offsets.len(),
            "the arrays must have the same size"
        );
        assert_eq!(
            counts.len(),
            instance_counts.len(),
            "the arrays must have the same size"
        );
        let Some(drawcount) = to_glsizei(counts.len()) else {
            return false;
        };
        if !self.ensure_draw_elements_function(
            DrawFunction::DrawElementsInstanced,
            mode,
            type_,
            drawcount,
        ) {
            return false;
        }
        self.copy_arrays_helper(drawcount, &[], counts, offsets, instance_counts, &[], &[]);
        true
    }

    /// `MultiDrawElementsInstancedBaseVertexBaseInstance(...)`.
    ///
    /// # Panics
    ///
    /// Panics if the arrays have different lengths.
    #[allow(clippy::too_many_arguments)]
    pub fn multi_draw_elements_instanced_base_vertex_base_instance(
        &mut self,
        mode: GLenum,
        counts: &[GLsizei],
        type_: GLenum,
        offsets: &[GLsizei],
        instance_counts: &[GLsizei],
        basevertices: &[GLint],
        baseinstances: &[GLuint],
    ) -> bool {
        assert_eq!(
            counts.len(),
            offsets.len(),
            "the arrays must have the same size"
        );
        assert_eq!(
            counts.len(),
            instance_counts.len(),
            "the arrays must have the same size"
        );
        assert_eq!(
            counts.len(),
            basevertices.len(),
            "the arrays must have the same size"
        );
        assert_eq!(
            counts.len(),
            baseinstances.len(),
            "the arrays must have the same size"
        );
        let Some(drawcount) = to_glsizei(counts.len()) else {
            return false;
        };
        if !self.ensure_draw_elements_function(
            DrawFunction::DrawElementsInstancedBaseVertexBaseInstance,
            mode,
            type_,
            drawcount,
        ) {
            return false;
        }
        self.copy_arrays_helper(
            drawcount,
            &[],
            counts,
            offsets,
            instance_counts,
            basevertices,
            baseinstances,
        );
        true
    }

    /// `ResizeArrays()`: sizes the arrays of the draw function to the draw count.
    fn resize_arrays(&mut self) {
        let drawcount = self.result.drawcount.max(0) as usize;
        let index_type = self.index_type;
        let result = &mut self.result;
        match result.draw_function {
            DrawFunction::DrawArraysInstancedBaseInstance => {
                result.baseinstances.resize(drawcount, 0);
                result.instance_counts.resize(drawcount, 0);
                result.firsts.resize(drawcount, 0);
                result.counts.resize(drawcount, 0);
            }
            DrawFunction::DrawArraysInstanced => {
                result.instance_counts.resize(drawcount, 0);
                result.firsts.resize(drawcount, 0);
                result.counts.resize(drawcount, 0);
            }
            DrawFunction::DrawArrays => {
                result.firsts.resize(drawcount, 0);
                result.counts.resize(drawcount, 0);
            }
            DrawFunction::DrawElementsInstancedBaseVertexBaseInstance => {
                result.basevertices.resize(drawcount, 0);
                result.baseinstances.resize(drawcount, 0);
                result.instance_counts.resize(drawcount, 0);
                result.counts.resize(drawcount, 0);
                resize_indices(result, index_type, drawcount);
            }
            DrawFunction::DrawElementsInstanced => {
                result.instance_counts.resize(drawcount, 0);
                result.counts.resize(drawcount, 0);
                resize_indices(result, index_type, drawcount);
            }
            DrawFunction::DrawElements => {
                result.counts.resize(drawcount, 0);
                resize_indices(result, index_type, drawcount);
            }
        }
    }

    /// `ValidateDrawcount(drawcount)`.
    fn validate_drawcount(&self, drawcount: GLsizei) -> bool {
        if drawcount < 0 {
            return false;
        }
        let Some(new_offset) = self.current_draw_offset.checked_add(drawcount) else {
            return false;
        };
        new_offset <= self.result.drawcount
    }

    /// `EnsureDrawArraysFunction(...)`: checks that the draw can join the
    /// sequence, and starts the sequence on the first draw.
    fn ensure_draw_arrays_function(
        &mut self,
        draw_function: DrawFunction,
        mode: GLenum,
        drawcount: GLsizei,
    ) -> bool {
        if !self.validate_drawcount(drawcount) {
            return false;
        }
        let invalid_draw_state = self.draw_state == DrawState::End;
        let first_call = self.draw_state == DrawState::Begin;
        let enums_match = self.result.mode == mode;
        if invalid_draw_state || (!first_call && !enums_match) {
            return false;
        }
        if first_call {
            self.draw_state = DrawState::Draw;
            self.result.draw_function = draw_function;
            self.result.mode = mode;
            self.resize_arrays();
        }
        true
    }

    /// `EnsureDrawElementsFunction(...)`: like the arrays version, and it also
    /// checks the type.
    fn ensure_draw_elements_function(
        &mut self,
        draw_function: DrawFunction,
        mode: GLenum,
        type_: GLenum,
        drawcount: GLsizei,
    ) -> bool {
        if !self.validate_drawcount(drawcount) {
            return false;
        }
        let invalid_draw_state = self.draw_state == DrawState::End;
        let first_call = self.draw_state == DrawState::Begin;
        let enums_match = self.result.mode == mode && self.result.r#type == type_;
        if invalid_draw_state || (!first_call && !enums_match) {
            return false;
        }
        if first_call {
            self.draw_state = DrawState::Draw;
            self.result.draw_function = draw_function;
            self.result.mode = mode;
            self.result.r#type = type_;
            self.resize_arrays();
        }
        true
    }

    /// `CopyArraysHelper(...)`: copies the arrays of one draw call into the
    /// result, at the current offset, and advances the offset. An empty array is
    /// not copied.
    #[allow(clippy::too_many_arguments)]
    fn copy_arrays_helper(
        &mut self,
        drawcount: GLsizei,
        firsts: &[GLint],
        counts: &[GLsizei],
        offsets: &[GLsizei],
        instance_counts: &[GLsizei],
        basevertices: &[GLint],
        baseinstances: &[GLuint],
    ) {
        let size = drawcount.max(0) as usize;
        let offset = self.current_draw_offset.max(0) as usize;
        let result = &mut self.result;

        copy_into(&mut result.firsts, offset, firsts, size);
        copy_into(&mut result.counts, offset, counts, size);
        copy_into(&mut result.instance_counts, offset, instance_counts, size);
        copy_into(&mut result.basevertices, offset, basevertices, size);
        copy_into(&mut result.baseinstances, offset, baseinstances, size);

        if !offsets.is_empty() {
            assert!(
                offsets.len() >= size,
                "the source is shorter than the draw count"
            );
            let end = offset + size;
            match self.index_type {
                IndexStorageType::Offset => {
                    assert!(end <= result.offsets.len(), "the destination is too short");
                    result.offsets[offset..end].copy_from_slice(&offsets[..size]);
                }
                IndexStorageType::Pointer => {
                    assert!(end <= result.indices.len(), "the destination is too short");
                    for (dst, &offset_value) in result.indices[offset..end]
                        .iter_mut()
                        .zip(offsets[..size].iter())
                    {
                        // The C++ converts the offset to uint32_t, then to an
                        // intptr_t, so a negative offset wraps.
                        *dst = offset_value as u32 as usize;
                    }
                }
            }
        }

        self.current_draw_offset += drawcount;
    }
}

/// Sizes the index array that matches the index storage type.
fn resize_indices(result: &mut ResultData, index_type: IndexStorageType, drawcount: usize) {
    match index_type {
        IndexStorageType::Offset => result.offsets.resize(drawcount, 0),
        IndexStorageType::Pointer => result.indices.resize(drawcount, 0),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const GL_LINES: GLenum = 0x0001;
    const GL_TRIANGLES: GLenum = 0x0004;
    const GL_UNSIGNED_SHORT: GLenum = 0x1403;
    const GL_UNSIGNED_INT: GLenum = 0x1405;

    const ALL_INDEX_TYPES: [IndexStorageType; 2] =
        [IndexStorageType::Offset, IndexStorageType::Pointer];
    const ALL_DRAW_FUNCTIONS: [DrawFunction; 6] = [
        DrawFunction::DrawArrays,
        DrawFunction::DrawArraysInstanced,
        DrawFunction::DrawArraysInstancedBaseInstance,
        DrawFunction::DrawElements,
        DrawFunction::DrawElementsInstanced,
        DrawFunction::DrawElementsInstancedBaseVertexBaseInstance,
    ];

    /// Runs `test` for each index type and draw function, as the parameterized
    /// C++ test does.
    fn for_each_param(mut test: impl FnMut(IndexStorageType, DrawFunction)) {
        for index_type in ALL_INDEX_TYPES {
            for draw_function in ALL_DRAW_FUNCTIONS {
                test(index_type, draw_function);
            }
        }
    }

    /// `DoMultiDraw(count, mode, type)`: calls the draw function with arrays of
    /// `count` zeros.
    fn do_multi_draw(
        manager: &mut MultiDrawManager,
        draw_function: DrawFunction,
        count: usize,
        mode: GLenum,
        type_: GLenum,
    ) -> bool {
        let firsts = vec![0; count];
        let counts = vec![0; count];
        let instance_counts = vec![0; count];
        let offsets = vec![0; count];
        let basevertices = vec![0; count];
        let baseinstances = vec![0; count];
        match draw_function {
            DrawFunction::DrawArrays => manager.multi_draw_arrays(mode, &firsts, &counts),
            DrawFunction::DrawArraysInstanced => {
                manager.multi_draw_arrays_instanced(mode, &firsts, &counts, &instance_counts)
            }
            DrawFunction::DrawArraysInstancedBaseInstance => manager
                .multi_draw_arrays_instanced_base_instance(
                    mode,
                    &firsts,
                    &counts,
                    &instance_counts,
                    &baseinstances,
                ),
            DrawFunction::DrawElements => {
                manager.multi_draw_elements(mode, &counts, type_, &offsets)
            }
            DrawFunction::DrawElementsInstanced => manager.multi_draw_elements_instanced(
                mode,
                &counts,
                type_,
                &offsets,
                &instance_counts,
            ),
            DrawFunction::DrawElementsInstancedBaseVertexBaseInstance => manager
                .multi_draw_elements_instanced_base_vertex_base_instance(
                    mode,
                    &counts,
                    type_,
                    &offsets,
                    &instance_counts,
                    &basevertices,
                    &baseinstances,
                ),
        }
    }

    /// `CheckResultSize(count, result)`.
    fn check_result_size(
        count: usize,
        draw_function: DrawFunction,
        index_type: IndexStorageType,
        result: &ResultData,
    ) {
        assert_eq!(result.draw_function, draw_function);
        let count_i = count;
        match draw_function {
            DrawFunction::DrawArraysInstancedBaseInstance => {
                assert_eq!(result.baseinstances.len(), count_i);
                assert_eq!(result.instance_counts.len(), count_i);
                assert_eq!(result.firsts.len(), count_i);
                assert_eq!(result.counts.len(), count_i);
            }
            DrawFunction::DrawArraysInstanced => {
                assert_eq!(result.instance_counts.len(), count_i);
                assert_eq!(result.firsts.len(), count_i);
                assert_eq!(result.counts.len(), count_i);
            }
            DrawFunction::DrawArrays => {
                assert_eq!(result.firsts.len(), count_i);
                assert_eq!(result.counts.len(), count_i);
            }
            DrawFunction::DrawElementsInstancedBaseVertexBaseInstance => {
                assert_eq!(result.basevertices.len(), count_i);
                assert_eq!(result.baseinstances.len(), count_i);
                assert_eq!(result.instance_counts.len(), count_i);
                assert_eq!(result.counts.len(), count_i);
                check_index_size(count, index_type, result);
            }
            DrawFunction::DrawElementsInstanced => {
                assert_eq!(result.instance_counts.len(), count_i);
                assert_eq!(result.counts.len(), count_i);
                check_index_size(count, index_type, result);
            }
            DrawFunction::DrawElements => {
                assert_eq!(result.counts.len(), count_i);
                check_index_size(count, index_type, result);
            }
        }
    }

    fn check_index_size(count: usize, index_type: IndexStorageType, result: &ResultData) {
        match index_type {
            IndexStorageType::Offset => assert_eq!(result.offsets.len(), count),
            IndexStorageType::Pointer => assert_eq!(result.indices.len(), count),
        }
    }

    #[test]
    fn success() {
        for_each_param(|index_type, draw_function| {
            let mut manager = MultiDrawManager::new(index_type);
            let mut result = ResultData::default();
            assert!(manager.begin(100));
            assert!(do_multi_draw(
                &mut manager,
                draw_function,
                100,
                GL_TRIANGLES,
                GL_UNSIGNED_INT
            ));
            assert!(manager.end(&mut result));
            check_result_size(100, draw_function, index_type, &result);
        });
    }

    #[test]
    fn success_after_success() {
        for_each_param(|index_type, draw_function| {
            let mut manager = MultiDrawManager::new(index_type);
            let mut result = ResultData::default();
            assert!(manager.begin(100));
            assert!(do_multi_draw(
                &mut manager,
                draw_function,
                100,
                GL_TRIANGLES,
                GL_UNSIGNED_INT
            ));
            assert!(manager.end(&mut result));
            check_result_size(100, draw_function, index_type, &result);
            assert!(manager.begin(1000));
            assert!(do_multi_draw(
                &mut manager,
                draw_function,
                1000,
                GL_TRIANGLES,
                GL_UNSIGNED_INT
            ));
            assert!(manager.end(&mut result));
            check_result_size(1000, draw_function, index_type, &result);
        });
    }

    #[test]
    fn success_multiple() {
        for_each_param(|index_type, draw_function| {
            let mut manager = MultiDrawManager::new(index_type);
            let mut result = ResultData::default();
            assert!(manager.begin(100));
            assert!(do_multi_draw(
                &mut manager,
                draw_function,
                83,
                GL_TRIANGLES,
                GL_UNSIGNED_INT
            ));
            assert!(do_multi_draw(
                &mut manager,
                draw_function,
                4,
                GL_TRIANGLES,
                GL_UNSIGNED_INT
            ));
            assert!(do_multi_draw(
                &mut manager,
                draw_function,
                13,
                GL_TRIANGLES,
                GL_UNSIGNED_INT
            ));
            assert!(manager.end(&mut result));
            check_result_size(100, draw_function, index_type, &result);
        });
    }

    #[test]
    fn empty() {
        for_each_param(|index_type, _| {
            let mut manager = MultiDrawManager::new(index_type);
            let mut result = ResultData::default();
            assert!(manager.begin(0));
            assert!(!manager.end(&mut result));
        });
    }

    #[test]
    fn end_before_begin() {
        for_each_param(|index_type, _| {
            let mut manager = MultiDrawManager::new(index_type);
            let mut result = ResultData::default();
            assert!(!manager.end(&mut result));
        });
    }

    #[test]
    fn begin_after_begin() {
        for_each_param(|index_type, _| {
            let mut manager = MultiDrawManager::new(index_type);
            assert!(manager.begin(100));
            assert!(!manager.begin(100));
        });
    }

    #[test]
    fn begin_after_empty_begin() {
        for_each_param(|index_type, _| {
            let mut manager = MultiDrawManager::new(index_type);
            assert!(manager.begin(0));
            assert!(!manager.begin(100));
        });
    }

    #[test]
    fn draw_before_begin() {
        for_each_param(|index_type, draw_function| {
            let mut manager = MultiDrawManager::new(index_type);
            assert!(!do_multi_draw(
                &mut manager,
                draw_function,
                1,
                GL_TRIANGLES,
                GL_UNSIGNED_INT
            ));
        });
    }

    #[test]
    fn double_end() {
        for_each_param(|index_type, draw_function| {
            let mut manager = MultiDrawManager::new(index_type);
            let mut result = ResultData::default();
            assert!(manager.begin(1));
            assert!(do_multi_draw(
                &mut manager,
                draw_function,
                1,
                GL_TRIANGLES,
                GL_UNSIGNED_INT
            ));
            assert!(manager.end(&mut result));
            assert!(!manager.end(&mut result));
        });
    }

    #[test]
    fn underflow() {
        for_each_param(|index_type, draw_function| {
            let mut manager = MultiDrawManager::new(index_type);
            let mut result = ResultData::default();
            assert!(manager.begin(100));
            assert!(do_multi_draw(
                &mut manager,
                draw_function,
                99,
                GL_TRIANGLES,
                GL_UNSIGNED_INT
            ));
            assert!(!manager.end(&mut result));
        });
    }

    #[test]
    fn underflow_multiple() {
        for_each_param(|index_type, draw_function| {
            let mut manager = MultiDrawManager::new(index_type);
            let mut result = ResultData::default();
            assert!(manager.begin(100));
            assert!(do_multi_draw(
                &mut manager,
                draw_function,
                42,
                GL_TRIANGLES,
                GL_UNSIGNED_INT
            ));
            assert!(do_multi_draw(
                &mut manager,
                draw_function,
                31,
                GL_TRIANGLES,
                GL_UNSIGNED_INT
            ));
            assert!(do_multi_draw(
                &mut manager,
                draw_function,
                26,
                GL_TRIANGLES,
                GL_UNSIGNED_INT
            ));
            assert!(!manager.end(&mut result));
        });
    }

    #[test]
    fn overflow() {
        for_each_param(|index_type, draw_function| {
            let mut manager = MultiDrawManager::new(index_type);
            assert!(manager.begin(100));
            assert!(!do_multi_draw(
                &mut manager,
                draw_function,
                101,
                GL_TRIANGLES,
                GL_UNSIGNED_INT
            ));
        });
    }

    #[test]
    fn overflow_multiple() {
        for_each_param(|index_type, draw_function| {
            let mut manager = MultiDrawManager::new(index_type);
            assert!(manager.begin(100));
            assert!(do_multi_draw(
                &mut manager,
                draw_function,
                31,
                GL_TRIANGLES,
                GL_UNSIGNED_INT
            ));
            assert!(do_multi_draw(
                &mut manager,
                draw_function,
                49,
                GL_TRIANGLES,
                GL_UNSIGNED_INT
            ));
            assert!(!do_multi_draw(
                &mut manager,
                draw_function,
                21,
                GL_TRIANGLES,
                GL_UNSIGNED_INT
            ));
        });
    }

    #[test]
    fn draw_mode_mismatch() {
        for_each_param(|index_type, draw_function| {
            let mut manager = MultiDrawManager::new(index_type);
            assert!(manager.begin(100));
            assert!(do_multi_draw(
                &mut manager,
                draw_function,
                50,
                GL_TRIANGLES,
                GL_UNSIGNED_INT
            ));
            assert!(!do_multi_draw(
                &mut manager,
                draw_function,
                50,
                GL_LINES,
                GL_UNSIGNED_INT
            ));
        });
    }

    #[test]
    fn element_type_mismatch() {
        for_each_param(|index_type, draw_function| {
            if draw_function != DrawFunction::DrawElements
                && draw_function != DrawFunction::DrawElementsInstanced
            {
                return;
            }
            let mut manager = MultiDrawManager::new(index_type);
            assert!(manager.begin(100));
            assert!(do_multi_draw(
                &mut manager,
                draw_function,
                50,
                GL_TRIANGLES,
                GL_UNSIGNED_INT
            ));
            assert!(!do_multi_draw(
                &mut manager,
                draw_function,
                50,
                GL_TRIANGLES,
                GL_UNSIGNED_SHORT
            ));
        });
    }

    #[test]
    fn pointer_indices_are_the_offsets() {
        let mut manager = MultiDrawManager::new(IndexStorageType::Pointer);
        let mut result = ResultData::default();
        assert!(manager.begin(3));
        assert!(manager.multi_draw_elements(
            GL_TRIANGLES,
            &[1, 2, 3],
            GL_UNSIGNED_SHORT,
            &[0, 6, 12]
        ));
        assert!(manager.end(&mut result));
        assert_eq!(result.indices, vec![0, 6, 12]);
        assert_eq!(result.counts, vec![1, 2, 3]);
        assert_eq!(result.r#type, GL_UNSIGNED_SHORT);
    }

    #[test]
    fn offset_indices_are_copied() {
        let mut manager = MultiDrawManager::new(IndexStorageType::Offset);
        let mut result = ResultData::default();
        assert!(manager.begin(3));
        assert!(manager.multi_draw_elements(GL_TRIANGLES, &[1, 2], GL_UNSIGNED_SHORT, &[0, 6]));
        assert!(manager.multi_draw_elements(GL_TRIANGLES, &[3], GL_UNSIGNED_SHORT, &[12]));
        assert!(manager.end(&mut result));
        assert_eq!(result.offsets, vec![0, 6, 12]);
        assert_eq!(result.counts, vec![1, 2, 3]);
    }

    #[test]
    fn end_moves_the_vectors_back_to_the_manager() {
        // After `End`, the manager keeps the vectors that the caller's result had,
        // as the C++ swap does. A new sequence resizes them.
        let mut manager = MultiDrawManager::new(IndexStorageType::Offset);
        let mut result = ResultData {
            firsts: vec![9, 9, 9, 9],
            ..ResultData::default()
        };
        assert!(manager.begin(1));
        assert!(manager.multi_draw_arrays(GL_TRIANGLES, &[5], &[7]));
        assert!(manager.end(&mut result));
        assert_eq!(result.firsts, vec![5]);
        assert_eq!(result.counts, vec![7]);
        // The manager has the old vectors of the result.
        assert!(manager.begin(1));
        assert!(manager.multi_draw_arrays(GL_TRIANGLES, &[1], &[2]));
        assert!(manager.end(&mut result));
        assert_eq!(result.firsts, vec![1]);
    }
}
