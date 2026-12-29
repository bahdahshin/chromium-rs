// Copyright 2017 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `components/zucchini/disassembler.h` and `disassembler.cc`.
//!
//! The C++ `Disassembler` is an abstract class, and each architecture has a
//! subclass in another crate. Here `Disassembler` is a trait, and the state
//! that the C++ base class keeps (the image and the number of equivalence
//! iterations) is `DisassemblerBase`.
//!
//! `ReferenceGroup` keeps the C++ member-function pointers as boxed closures.
//! Each closure gets the disassembler as `&dyn Disassembler`, and is expected
//! to downcast it to the concrete type it was made for.

use components_signin_s1::buffer_view::{ConstBufferView, MutableBufferView};
use components_signin_s1::image_utils::{
    ExecutableType, OffsetT, PoolTag, Reference, ReferenceMixer, ReferenceReader,
    ReferenceTypeTraits, ReferenceWriter, TypeTag,
};

/// `EmptyReferenceReader`: a reader that produces no references.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct EmptyReferenceReader;

impl ReferenceReader for EmptyReferenceReader {
    /// `GetNext`: always `None`.
    fn get_next(&mut self) -> Option<Reference> {
        None
    }
}

/// `EmptyReferenceWriter`: a writer that does not write.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct EmptyReferenceWriter;

impl ReferenceWriter for EmptyReferenceWriter {
    /// `PutNext`: does nothing.
    fn put_next(&mut self, _reference: Reference) {}
}

/// The state that every `Disassembler` keeps.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct DisassemblerBase<'a> {
    /// Raw image data. After `parse`, a disassembler shrinks this to the part
    /// that contains the executable file it recognizes.
    image: ConstBufferView<'a>,
    /// The number of iterations to run for equivalence map generation. This
    /// should roughly be the max length of reference indirection chains.
    num_equivalence_iterations: i32,
}

impl<'a> DisassemblerBase<'a> {
    /// `Disassembler(int num_equivalence_iterations)`. The image is empty.
    pub fn new(num_equivalence_iterations: i32) -> Self {
        DisassemblerBase {
            image: ConstBufferView::default(),
            num_equivalence_iterations,
        }
    }

    /// `image()`.
    pub fn image(&self) -> ConstBufferView<'a> {
        self.image
    }

    /// `size()`: the size of the image.
    pub fn size(&self) -> usize {
        self.image.size()
    }

    /// `num_equivalence_iterations()`.
    pub fn num_equivalence_iterations(&self) -> i32 {
        self.num_equivalence_iterations
    }

    /// `set_image`.
    pub fn set_image(&mut self, image: ConstBufferView<'a>) {
        self.image = image;
    }

    /// `shrink_image`.
    ///
    /// # Panics
    ///
    /// Panics if `new_size` is larger than the image.
    pub fn shrink_image(&mut self, new_size: usize) {
        self.image.shrink(new_size);
    }
}

/// `ReferenceGroup::ReaderFactory`: makes a reader for references in
/// `[lower, upper)`.
pub type ReaderFactory<'a> =
    Box<dyn Fn(&dyn Disassembler<'a>, OffsetT, OffsetT) -> Box<dyn ReferenceReader + 'a>>;

/// `ReferenceGroup::WriterFactory`: makes a writer for `image`.
pub type WriterFactory<'a> = Box<
    dyn for<'b> Fn(&dyn Disassembler<'a>, MutableBufferView<'b>) -> Box<dyn ReferenceWriter + 'b>,
>;

/// `ReferenceGroup::MixerFactory`: makes a mixer for two images.
pub type MixerFactory<'a> = Box<
    dyn Fn(
        ConstBufferView<'a>,
        ConstBufferView<'a>,
        &dyn Disassembler<'a>,
    ) -> Box<dyn ReferenceMixer + 'a>,
>;

/// `Disassembler`: encapsulates the operations of one architecture.
///
/// - Describes the types of references that it finds, with traits.
/// - Extracts the references in an image file.
/// - Corrects the target of some references.
pub trait Disassembler<'a> {
    /// The state that the C++ base class keeps.
    fn base(&self) -> &DisassemblerBase<'a>;

    /// The state that the C++ base class keeps, for changing it.
    fn base_mut(&mut self) -> &mut DisassemblerBase<'a>;

    /// `Parse`: parses `image` and sets up the state. Returns true on success.
    /// It is called once, and before any other method.
    fn parse(&mut self, image: ConstBufferView<'a>) -> bool;

    /// `GetExeType`: the type of executable that this handles.
    fn exe_type(&self) -> ExecutableType;

    /// `GetExeTypeString`: a more detailed description of the executable type.
    fn exe_type_string(&self) -> String;

    /// `MakeReferenceGroups`: all groups of references. Groups are aggregated
    /// by pool.
    fn make_reference_groups(&self) -> Vec<ReferenceGroup<'a>>;

    /// `image()`.
    fn image(&self) -> ConstBufferView<'a> {
        self.base().image()
    }

    /// `size()`.
    fn size(&self) -> usize {
        self.base().size()
    }

    /// `num_equivalence_iterations()`.
    fn num_equivalence_iterations(&self) -> i32 {
        self.base().num_equivalence_iterations()
    }
}

/// `Disassembler::Make`: makes a disassembler of type `D` that has parsed
/// `image`. Returns `None` if parsing fails.
pub fn make_disassembler<'a, D>(image: ConstBufferView<'a>) -> Option<D>
where
    D: Disassembler<'a> + Default,
{
    let mut disasm = D::default();
    if !disasm.parse(image) {
        return None;
    }
    Some(disasm)
}

/// `ReferenceGroup`: the references of one type. It is associated with a
/// `type` and gives readers and writers for that type. It does not store
/// references; it is a light class that works on the disassembler.
pub struct ReferenceGroup<'a> {
    traits: ReferenceTypeTraits,
    reader_factory: ReaderFactory<'a>,
    writer_factory: WriterFactory<'a>,
    mixer_factory: Option<MixerFactory<'a>>,
}

impl<'a> ReferenceGroup<'a> {
    /// `ReferenceGroup(traits, reader_factory, writer_factory)`.
    pub fn new(
        traits: ReferenceTypeTraits,
        reader_factory: ReaderFactory<'a>,
        writer_factory: WriterFactory<'a>,
    ) -> Self {
        ReferenceGroup {
            traits,
            reader_factory,
            writer_factory,
            mixer_factory: None,
        }
    }

    /// `ReferenceGroup(traits, reader_factory, writer_factory, mixer_factory)`.
    pub fn with_mixer(
        traits: ReferenceTypeTraits,
        reader_factory: ReaderFactory<'a>,
        writer_factory: WriterFactory<'a>,
        mixer_factory: MixerFactory<'a>,
    ) -> Self {
        ReferenceGroup {
            traits,
            reader_factory,
            writer_factory,
            mixer_factory: Some(mixer_factory),
        }
    }

    /// `GetReader(disasm)`: a reader for all references in the binary.
    pub fn get_reader(&self, disasm: &dyn Disassembler<'a>) -> Box<dyn ReferenceReader + 'a> {
        (self.reader_factory)(disasm, 0, disasm.size() as OffsetT)
    }

    /// `GetReader(lower, upper, disasm)`: a reader for references whose bytes
    /// are entirely inside `[lower, upper)`.
    ///
    /// # Panics
    ///
    /// Debug builds panic if `lower` is after `upper`, or `upper` is after the
    /// end of the image.
    pub fn get_reader_in(
        &self,
        lower: OffsetT,
        upper: OffsetT,
        disasm: &dyn Disassembler<'a>,
    ) -> Box<dyn ReferenceReader + 'a> {
        debug_assert!(lower <= upper);
        debug_assert!(upper as usize <= disasm.size());
        (self.reader_factory)(disasm, lower, upper)
    }

    /// `GetWriter(image, disasm)`: a writer for references in `image`, which is
    /// assumed to be the image that `disasm` parsed.
    ///
    /// # Panics
    ///
    /// Debug builds panic if `image` does not start where, or have the size
    /// that, the image of `disasm` has.
    pub fn get_writer<'b>(
        &self,
        image: MutableBufferView<'b>,
        disasm: &dyn Disassembler<'a>,
    ) -> Box<dyn ReferenceWriter + 'b> {
        debug_assert_eq!(image.begin(), disasm.image().begin());
        debug_assert_eq!(image.size(), disasm.size());
        (self.writer_factory)(disasm, image)
    }

    /// `GetMixer(old_image, new_image, disasm)`: a mixer for references between
    /// the two images. `None` if this group has no mixer.
    pub fn get_mixer(
        &self,
        old_image: ConstBufferView<'a>,
        new_image: ConstBufferView<'a>,
        disasm: &dyn Disassembler<'a>,
    ) -> Option<Box<dyn ReferenceMixer + 'a>> {
        self.mixer_factory
            .as_ref()
            .map(|factory| factory(old_image, new_image, disasm))
    }

    /// `traits()`.
    pub fn traits(&self) -> &ReferenceTypeTraits {
        &self.traits
    }

    /// `width()`: shorthand for `traits().width`.
    pub fn width(&self) -> OffsetT {
        self.traits.width
    }

    /// `type_tag()`: shorthand for `traits().type_tag`.
    pub fn type_tag(&self) -> TypeTag {
        self.traits.type_tag
    }

    /// `pool_tag()`: shorthand for `traits().pool_tag`.
    pub fn pool_tag(&self) -> PoolTag {
        self.traits.pool_tag
    }
}
