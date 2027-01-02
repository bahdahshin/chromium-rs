// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `third_party/blink/renderer/bindings/core/v8/pass_as_span.h`.
//!
//! The generated bindings convert a `[PassAsSpan]` argument to a span of bytes
//! or of typed elements. This module holds the span types and the marker flags.
//!
//! The V8 calls of the header are the traits [`ArrayBufferBase`] and
//! [`TypedArrayValue`], which the caller implements for its V8 handles.
//!
//! Differences from the C++:
//!
//! - The spans own their bytes. `Assign` copies the bytes it is given, where the
//!   C++ keeps a pointer into the array buffer. The bytes that the generated code
//!   converts are the same, because the conversion is done before the call
//!   runs. The detach check still reads the live buffer.
//! - `SpanWithInlineStorage::as_span` returns a `Cow`: a borrowed slice for a
//!   vector, and an owned slice decoded from the bytes otherwise. A `&[T]` view
//!   of bytes cannot be made in safe Rust.
//! - Element bytes are in native byte order, as in the C++.
//! - The C++ `ReturnType` of `PassAsSpan` is a conditional type. Rust has no
//!   such type, so the generated code names the span type that the flags select:
//!   `SpanOrVector` with `ALLOW_SEQUENCE`, `SpanWithInlineStorage` for a typed
//!   array, and `ByteSpanWithInlineStorage` otherwise.

use std::borrow::Cow;
use std::rc::Rc;

/// `bindings::internal::ByteSpanWithInlineStorage`: the size of the inline
/// storage.
pub const INLINE_STORAGE_SIZE: usize = 64;

/// The `v8::ArrayBufferBase` calls of the header: `Data()` with `ByteLength()`,
/// and `WasDetached()`.
pub trait ArrayBufferBase {
    /// The bytes of the buffer: `Data()` with `ByteLength()`.
    fn data(&self) -> &[u8];
    /// `WasDetached()`.
    fn was_detached(&self) -> bool;
}

/// The `v8::Value` checks that `TypedArrayElementTraits::IsViewOfType` makes.
pub trait TypedArrayValue {
    fn is_int8_array(&self) -> bool;
    fn is_uint8_array(&self) -> bool;
    fn is_uint8_clamped_array(&self) -> bool;
    fn is_int16_array(&self) -> bool;
    fn is_uint16_array(&self) -> bool;
    fn is_float16_array(&self) -> bool;
    fn is_int32_array(&self) -> bool;
    fn is_uint32_array(&self) -> bool;
    fn is_big_int64_array(&self) -> bool;
    fn is_big_uint64_array(&self) -> bool;
    fn is_float32_array(&self) -> bool;
    fn is_float64_array(&self) -> bool;
}

/// A number that can be stored in a span of bytes, in native byte order.
pub trait PlainElement: Copy {
    /// Reads one element from the first `size_of::<Self>()` bytes of `bytes`.
    /// Missing bytes read as zero.
    fn read_ne(bytes: &[u8]) -> Self;
    /// Appends the bytes of the element.
    fn write_ne(self, out: &mut Vec<u8>);
}

/// Marker for the IDL types of the elements. They stand for the types of the same
/// names in `bindings/core/v8/idl_types.h`, which the generated code uses.
pub mod idl {
    /// `IDLByte`.
    pub struct IDLByte;
    /// `IDLOctet`.
    pub struct IDLOctet;
    /// `IDLShort`.
    pub struct IDLShort;
    /// `IDLUnsignedShort`.
    pub struct IDLUnsignedShort;
    /// `IDLLong`.
    pub struct IDLLong;
    /// `IDLUnsignedLong`.
    pub struct IDLUnsignedLong;
    /// `IDLLongLong`.
    pub struct IDLLongLong;
    /// `IDLUnsignedLongLong`.
    pub struct IDLUnsignedLongLong;
    /// `IDLUnrestrictedFloat`.
    pub struct IDLUnrestrictedFloat;
    /// `IDLUnrestrictedDouble`.
    pub struct IDLUnrestrictedDouble;
}

/// `TypedArrayElementTraits<T>`: the typed array that holds the elements `T`,
/// and the IDL type that the generated code converts them to.
pub trait TypedArrayElement: PlainElement {
    type IdlType;
    /// `IsViewOfType(value)`.
    fn is_view_of_type<V: TypedArrayValue + ?Sized>(value: &V) -> bool;
}

macro_rules! plain_element {
    ($t:ty, $n:expr) => {
        impl PlainElement for $t {
            fn read_ne(bytes: &[u8]) -> Self {
                let mut arr = [0u8; $n];
                for (dst, src) in arr.iter_mut().zip(bytes) {
                    *dst = *src;
                }
                <$t>::from_ne_bytes(arr)
            }
            fn write_ne(self, out: &mut Vec<u8>) {
                out.extend_from_slice(&self.to_ne_bytes());
            }
        }
    };
}

macro_rules! typed_element {
    ($t:ty, $n:expr, $pred:ident, $idl:ident) => {
        plain_element!($t, $n);
        impl TypedArrayElement for $t {
            type IdlType = idl::$idl;
            fn is_view_of_type<V: TypedArrayValue + ?Sized>(value: &V) -> bool {
                value.$pred()
            }
        }
    };
}

typed_element!(i8, 1, is_int8_array, IDLByte);
typed_element!(i16, 2, is_int16_array, IDLShort);
typed_element!(i32, 4, is_int32_array, IDLLong);
typed_element!(u32, 4, is_uint32_array, IDLUnsignedLong);
typed_element!(i64, 8, is_big_int64_array, IDLLongLong);
typed_element!(u64, 8, is_big_uint64_array, IDLUnsignedLongLong);
typed_element!(f32, 4, is_float32_array, IDLUnrestrictedFloat);
typed_element!(f64, 8, is_float64_array, IDLUnrestrictedDouble);

// Uint8Array and Uint8ClampedArray are one type, and so are Uint16Array and
// Float16Array. They are not declared as typed_element! above.
plain_element!(u8, 1);
impl TypedArrayElement for u8 {
    type IdlType = idl::IDLOctet;
    fn is_view_of_type<V: TypedArrayValue + ?Sized>(value: &V) -> bool {
        value.is_uint8_array() || value.is_uint8_clamped_array()
    }
}

plain_element!(u16, 2);
impl TypedArrayElement for u16 {
    type IdlType = idl::IDLUnsignedShort;
    fn is_view_of_type<V: TypedArrayValue + ?Sized>(value: &V) -> bool {
        value.is_float16_array() || value.is_uint16_array()
    }
}

/// `GetArrayData(array)`: the bytes of the array buffer.
pub fn get_array_data<B: ArrayBufferBase + ?Sized>(array: &B) -> &[u8] {
    array.data()
}

/// `bindings::internal::ByteSpanWithInlineStorage<kPerformDetachCheck>`.
///
/// With `PERFORM_DETACH_CHECK`, the span is empty once the array buffer it came
/// from is detached. The buffer is kept for that check.
pub struct ByteSpanWithInlineStorage<B: ArrayBufferBase, const PERFORM_DETACH_CHECK: bool> {
    span: Vec<u8>,
    /// Whether `span` came from `assign_inline`, so that it is the inline storage.
    span_in_inline_storage: bool,
    inline_storage: [u8; INLINE_STORAGE_SIZE],
    orig_buffer_for_detach_check: Option<Rc<B>>,
}

impl<B: ArrayBufferBase, const PERFORM_DETACH_CHECK: bool> Default
    for ByteSpanWithInlineStorage<B, PERFORM_DETACH_CHECK>
{
    fn default() -> Self {
        Self {
            span: Vec::new(),
            span_in_inline_storage: false,
            inline_storage: [0; INLINE_STORAGE_SIZE],
            orig_buffer_for_detach_check: None,
        }
    }
}

impl<B: ArrayBufferBase, const PERFORM_DETACH_CHECK: bool> Clone
    for ByteSpanWithInlineStorage<B, PERFORM_DETACH_CHECK>
{
    /// The copy of `operator=`: a span that points into the inline storage is
    /// copied into the new storage, and the array buffer is not copied with it.
    /// Any other span keeps the array buffer.
    fn clone(&self) -> Self {
        let orig_buffer_for_detach_check = if self.span_in_inline_storage {
            None
        } else {
            self.orig_buffer_for_detach_check.clone()
        };
        Self {
            span: self.span.clone(),
            span_in_inline_storage: self.span_in_inline_storage,
            inline_storage: self.inline_storage,
            orig_buffer_for_detach_check,
        }
    }
}

impl<B: ArrayBufferBase, const PERFORM_DETACH_CHECK: bool>
    ByteSpanWithInlineStorage<B, PERFORM_DETACH_CHECK>
{
    /// `Assign(span)`: the span becomes a copy of `span`.
    pub fn assign(&mut self, span: &[u8]) {
        self.span = span.to_vec();
        self.span_in_inline_storage = false;
    }

    /// `Assign(GetInlineStorage().first(len))`: the span becomes the first `len`
    /// bytes of the inline storage, which the caller has written. `len` is at
    /// most [`INLINE_STORAGE_SIZE`].
    pub fn assign_inline(&mut self, len: usize) {
        let len = len.min(INLINE_STORAGE_SIZE);
        self.span = self.inline_storage.iter().take(len).copied().collect();
        self.span_in_inline_storage = true;
    }

    /// `MaybeSetArrayBuffer(array_buffer)`: keeps the buffer for the detach check.
    /// Nothing is kept without the check, as in C++.
    pub fn maybe_set_array_buffer(&mut self, array_buffer: Option<Rc<B>>) {
        if PERFORM_DETACH_CHECK {
            self.orig_buffer_for_detach_check = array_buffer;
        }
    }

    /// `as_span()`: empty when the check is on and the buffer was detached.
    pub fn as_span(&self) -> &[u8] {
        if PERFORM_DETACH_CHECK {
            if let Some(buffer) = &self.orig_buffer_for_detach_check {
                if buffer.was_detached() {
                    return &[];
                }
            }
        }
        &self.span
    }

    /// `GetInlineStorage()`: the bytes that the caller writes before
    /// [`Self::assign_inline`].
    pub fn get_inline_storage(&mut self) -> &mut [u8] {
        &mut self.inline_storage
    }
}

/// `bindings::internal::SpanWithInlineStorage<T, kPerformDetachCheck>`.
pub struct SpanWithInlineStorage<
    T: TypedArrayElement,
    B: ArrayBufferBase,
    const PERFORM_DETACH_CHECK: bool,
> {
    bytes: ByteSpanWithInlineStorage<B, PERFORM_DETACH_CHECK>,
    _element: std::marker::PhantomData<T>,
}

impl<T: TypedArrayElement, B: ArrayBufferBase, const PERFORM_DETACH_CHECK: bool> Default
    for SpanWithInlineStorage<T, B, PERFORM_DETACH_CHECK>
{
    fn default() -> Self {
        Self {
            bytes: ByteSpanWithInlineStorage::default(),
            _element: std::marker::PhantomData,
        }
    }
}

impl<T: TypedArrayElement, B: ArrayBufferBase, const PERFORM_DETACH_CHECK: bool> Clone
    for SpanWithInlineStorage<T, B, PERFORM_DETACH_CHECK>
{
    fn clone(&self) -> Self {
        Self {
            bytes: self.bytes.clone(),
            _element: std::marker::PhantomData,
        }
    }
}

impl<T: TypedArrayElement, B: ArrayBufferBase, const PERFORM_DETACH_CHECK: bool>
    SpanWithInlineStorage<T, B, PERFORM_DETACH_CHECK>
{
    /// `as_span()`: the elements of the bytes. A trailing part shorter than one
    /// element is left out, as `bytes.size() / sizeof(T)` does.
    pub fn as_span(&self) -> Cow<'_, [T]> {
        let size = std::mem::size_of::<T>();
        Cow::Owned(
            self.bytes
                .as_span()
                .chunks_exact(size)
                .map(T::read_ne)
                .collect(),
        )
    }

    /// `MaybeSetArrayBuffer(array_buffer)`.
    pub fn maybe_set_array_buffer(&mut self, array_buffer: Option<Rc<B>>) {
        self.bytes.maybe_set_array_buffer(array_buffer);
    }

    /// `Assign(span)` with bytes.
    pub fn assign(&mut self, span: &[u8]) {
        self.bytes.assign(span);
    }

    /// `GetInlineStorage()`.
    pub fn get_inline_storage(&mut self) -> &mut [u8] {
        self.bytes.get_inline_storage()
    }
}

/// `bindings::internal::SpanOrVector<T, kPerformDetachCheck>`: a span of bytes,
/// or a vector of elements that the span reads.
pub struct SpanOrVector<T: TypedArrayElement, B: ArrayBufferBase, const PERFORM_DETACH_CHECK: bool>
{
    span: SpanWithInlineStorage<T, B, PERFORM_DETACH_CHECK>,
    vector: Vec<T>,
}

impl<T: TypedArrayElement, B: ArrayBufferBase, const PERFORM_DETACH_CHECK: bool> Default
    for SpanOrVector<T, B, PERFORM_DETACH_CHECK>
{
    fn default() -> Self {
        Self {
            span: SpanWithInlineStorage::default(),
            vector: Vec::new(),
        }
    }
}

impl<T: TypedArrayElement, B: ArrayBufferBase, const PERFORM_DETACH_CHECK: bool>
    SpanOrVector<T, B, PERFORM_DETACH_CHECK>
{
    /// `as_span()`.
    pub fn as_span(&self) -> Cow<'_, [T]> {
        self.span.as_span()
    }

    /// `MaybeSetArrayBuffer(array_buffer)`.
    pub fn maybe_set_array_buffer(&mut self, array_buffer: Option<Rc<B>>) {
        self.span.maybe_set_array_buffer(array_buffer);
    }

    /// `Assign(span)` with bytes.
    pub fn assign(&mut self, span: &[u8]) {
        self.span.assign(span);
    }

    /// `Assign(Vector<T> vec)`: keeps the vector, and the span reads its bytes
    /// in native byte order.
    pub fn assign_vector(&mut self, vec: Vec<T>) {
        let mut bytes = Vec::with_capacity(vec.len() * std::mem::size_of::<T>());
        for element in &vec {
            element.write_ne(&mut bytes);
        }
        self.vector = vec;
        self.span.assign(&bytes);
    }

    /// `GetInlineStorage()`.
    pub fn get_inline_storage(&mut self) -> &mut [u8] {
        self.span.get_inline_storage()
    }
}

/// `PassAsSpanMarkerBase::Flags`.
pub mod flags {
    pub const K_NONE: u32 = 0;
    pub const K_ALLOW_SHARED: u32 = 1 << 0;
    pub const K_ALLOW_SEQUENCE: u32 = 1 << 1;
    pub const K_PERFORM_DETACH_CHECK: u32 = 1 << 2;
    pub const K_ALLOW_UNLIMITED_SIZE: u32 = 1 << 3;
}

/// `operator|(Flags, Flags)`.
pub const fn flags_or(a: u32, b: u32) -> u32 {
    a | b
}

/// `PassAsSpanMarkerBase`: the marker type for the argument conversions.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct PassAsSpanMarkerBase;

/// The element type of a [`PassAsSpan`]. `()` means bytes, as the C++ `void`.
pub trait PassAsSpanElement {
    /// Whether the span holds typed elements.
    const IS_TYPED: bool;
}

impl PassAsSpanElement for () {
    const IS_TYPED: bool = false;
}

impl<T: TypedArrayElement> PassAsSpanElement for T {
    const IS_TYPED: bool = true;
}

/// `PassAsSpan<kFlags, T>`: the marker that carries the flags of a
/// `[PassAsSpan]` argument. The span type is named by the generated code, as the
/// module documentation says.
pub struct PassAsSpan<const FLAGS: u32, T = ()>(std::marker::PhantomData<T>);

impl<const FLAGS: u32, T: PassAsSpanElement> PassAsSpan<FLAGS, T> {
    /// `flags`.
    pub const FLAGS: u32 = FLAGS;
    /// `allow_shared`: shared array buffers are accepted.
    pub const ALLOW_SHARED: bool = FLAGS & flags::K_ALLOW_SHARED != 0;
    /// `allow_sequence`: a sequence is accepted too.
    pub const ALLOW_SEQUENCE: bool = FLAGS & flags::K_ALLOW_SEQUENCE != 0;
    /// `perform_detach_check`.
    pub const PERFORM_DETACH_CHECK: bool = FLAGS & flags::K_PERFORM_DETACH_CHECK != 0;
    /// `allow_unlimited_size`.
    pub const ALLOW_UNLIMITED_SIZE: bool = FLAGS & flags::K_ALLOW_UNLIMITED_SIZE != 0;
    /// `is_typed`: the element type is not `void`.
    pub const IS_TYPED: bool = T::IS_TYPED;
    /// `static_assert(is_typed || !allow_sequence)`: checked when the marker is
    /// used in a constant.
    pub const SEQUENCE_NEEDS_TYPE: () = assert!(T::IS_TYPED || !Self::ALLOW_SEQUENCE);
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::Cell;

    /// A buffer with bytes and a detach state.
    struct FakeBuffer {
        bytes: Vec<u8>,
        detached: Cell<bool>,
    }

    impl ArrayBufferBase for FakeBuffer {
        fn data(&self) -> &[u8] {
            &self.bytes
        }
        fn was_detached(&self) -> bool {
            self.detached.get()
        }
    }

    /// A value with one kind of typed array.
    #[derive(Clone, Copy)]
    struct FakeValue(&'static str);

    impl TypedArrayValue for FakeValue {
        fn is_int8_array(&self) -> bool {
            self.0 == "Int8Array"
        }
        fn is_uint8_array(&self) -> bool {
            self.0 == "Uint8Array"
        }
        fn is_uint8_clamped_array(&self) -> bool {
            self.0 == "Uint8ClampedArray"
        }
        fn is_int16_array(&self) -> bool {
            self.0 == "Int16Array"
        }
        fn is_uint16_array(&self) -> bool {
            self.0 == "Uint16Array"
        }
        fn is_float16_array(&self) -> bool {
            self.0 == "Float16Array"
        }
        fn is_int32_array(&self) -> bool {
            self.0 == "Int32Array"
        }
        fn is_uint32_array(&self) -> bool {
            self.0 == "Uint32Array"
        }
        fn is_big_int64_array(&self) -> bool {
            self.0 == "BigInt64Array"
        }
        fn is_big_uint64_array(&self) -> bool {
            self.0 == "BigUint64Array"
        }
        fn is_float32_array(&self) -> bool {
            self.0 == "Float32Array"
        }
        fn is_float64_array(&self) -> bool {
            self.0 == "Float64Array"
        }
    }

    fn buffer(bytes: &[u8]) -> Rc<FakeBuffer> {
        Rc::new(FakeBuffer {
            bytes: bytes.to_vec(),
            detached: Cell::new(false),
        })
    }

    #[test]
    fn get_array_data_is_the_buffer_bytes() {
        let array = buffer(&[1, 2, 3]);
        assert_eq!(get_array_data(array.as_ref()), &[1, 2, 3]);
    }

    #[test]
    fn byte_span_assign_copies_the_bytes() {
        let mut span = ByteSpanWithInlineStorage::<FakeBuffer, false>::default();
        let source = vec![4u8, 5, 6];
        span.assign(&source);
        assert_eq!(span.as_span(), &[4, 5, 6]);
    }

    #[test]
    fn inline_storage_is_assigned_by_length() {
        let mut span = ByteSpanWithInlineStorage::<FakeBuffer, false>::default();
        span.get_inline_storage()[..3].copy_from_slice(&[7, 8, 9]);
        span.assign_inline(2);
        assert_eq!(span.as_span(), &[7, 8]);
        span.assign_inline(1000);
        assert_eq!(span.as_span().len(), INLINE_STORAGE_SIZE);
    }

    #[test]
    fn a_detached_buffer_gives_an_empty_span_with_the_check() {
        let array = buffer(&[1, 2, 3, 4]);
        let mut checked = ByteSpanWithInlineStorage::<FakeBuffer, true>::default();
        checked.assign(&array.bytes);
        checked.maybe_set_array_buffer(Some(Rc::clone(&array)));
        assert_eq!(checked.as_span(), &[1, 2, 3, 4]);
        array.detached.set(true);
        assert!(checked.as_span().is_empty());
    }

    #[test]
    fn without_the_check_the_buffer_is_not_kept() {
        let array = buffer(&[1, 2]);
        let mut unchecked = ByteSpanWithInlineStorage::<FakeBuffer, false>::default();
        unchecked.assign(&array.bytes);
        unchecked.maybe_set_array_buffer(Some(Rc::clone(&array)));
        array.detached.set(true);
        assert_eq!(unchecked.as_span(), &[1, 2]);
    }

    #[test]
    fn a_copy_of_an_inline_span_does_not_keep_the_buffer() {
        let array = buffer(&[0, 0]);
        let mut span = ByteSpanWithInlineStorage::<FakeBuffer, true>::default();
        span.get_inline_storage()[..2].copy_from_slice(&[5, 6]);
        span.assign_inline(2);
        span.maybe_set_array_buffer(Some(Rc::clone(&array)));
        let copy = span.clone();
        array.detached.set(true);
        assert!(span.as_span().is_empty());
        assert_eq!(copy.as_span(), &[5, 6]);
    }

    #[test]
    fn a_copy_of_an_external_span_keeps_the_buffer() {
        let array = buffer(&[1, 2]);
        let mut span = ByteSpanWithInlineStorage::<FakeBuffer, true>::default();
        span.assign(&array.bytes);
        span.maybe_set_array_buffer(Some(Rc::clone(&array)));
        let copy = span.clone();
        array.detached.set(true);
        assert!(copy.as_span().is_empty());
    }

    #[test]
    fn clone_keeps_the_bytes_and_the_inline_storage() {
        let mut span = ByteSpanWithInlineStorage::<FakeBuffer, false>::default();
        span.get_inline_storage()[0] = 42;
        span.assign_inline(1);
        let copy = span.clone();
        assert_eq!(copy.as_span(), &[42]);
    }

    #[test]
    fn typed_span_reads_native_elements() {
        let mut span = SpanWithInlineStorage::<u16, FakeBuffer, false>::default();
        let bytes: Vec<u8> = [0x0102u16, 0xfffe]
            .iter()
            .flat_map(|v| v.to_ne_bytes())
            .collect();
        span.assign(&bytes);
        assert_eq!(span.as_span().as_ref(), &[0x0102u16, 0xfffe]);
    }

    #[test]
    fn typed_span_drops_a_partial_element() {
        let mut span = SpanWithInlineStorage::<u32, FakeBuffer, false>::default();
        span.assign(&[1, 0, 0, 0, 9, 9]);
        assert_eq!(span.as_span().as_ref(), &[1u32]);
    }

    #[test]
    fn typed_span_with_the_check_is_empty_after_detach() {
        let array = buffer(&[0, 0, 0, 0]);
        let mut span = SpanWithInlineStorage::<i32, FakeBuffer, true>::default();
        span.assign(&array.bytes);
        span.maybe_set_array_buffer(Some(Rc::clone(&array)));
        assert_eq!(span.as_span().as_ref(), &[0i32]);
        array.detached.set(true);
        assert!(span.as_span().is_empty());
    }

    #[test]
    fn span_or_vector_reads_the_vector() {
        let mut span = SpanOrVector::<f32, FakeBuffer, false>::default();
        span.assign_vector(vec![1.5f32, -2.0]);
        assert_eq!(span.as_span().as_ref(), &[1.5f32, -2.0]);
    }

    #[test]
    fn span_or_vector_takes_bytes_too() {
        let mut span = SpanOrVector::<u8, FakeBuffer, false>::default();
        span.assign(&[3, 4]);
        assert_eq!(span.as_span().as_ref(), &[3u8, 4]);
    }

    #[test]
    fn uint8_views_are_both_uint8_kinds() {
        assert!(<u8 as TypedArrayElement>::is_view_of_type(&FakeValue(
            "Uint8Array"
        )));
        assert!(<u8 as TypedArrayElement>::is_view_of_type(&FakeValue(
            "Uint8ClampedArray"
        )));
        assert!(!<u8 as TypedArrayElement>::is_view_of_type(&FakeValue(
            "Int8Array"
        )));
    }

    #[test]
    fn uint16_views_are_float16_or_uint16() {
        assert!(<u16 as TypedArrayElement>::is_view_of_type(&FakeValue(
            "Float16Array"
        )));
        assert!(<u16 as TypedArrayElement>::is_view_of_type(&FakeValue(
            "Uint16Array"
        )));
        assert!(!<u16 as TypedArrayElement>::is_view_of_type(&FakeValue(
            "Int16Array"
        )));
    }

    #[test]
    fn each_signed_and_float_element_has_its_own_view() {
        assert!(<i8 as TypedArrayElement>::is_view_of_type(&FakeValue(
            "Int8Array"
        )));
        assert!(<i16 as TypedArrayElement>::is_view_of_type(&FakeValue(
            "Int16Array"
        )));
        assert!(<i32 as TypedArrayElement>::is_view_of_type(&FakeValue(
            "Int32Array"
        )));
        assert!(<u32 as TypedArrayElement>::is_view_of_type(&FakeValue(
            "Uint32Array"
        )));
        assert!(<i64 as TypedArrayElement>::is_view_of_type(&FakeValue(
            "BigInt64Array"
        )));
        assert!(<u64 as TypedArrayElement>::is_view_of_type(&FakeValue(
            "BigUint64Array"
        )));
        assert!(<f32 as TypedArrayElement>::is_view_of_type(&FakeValue(
            "Float32Array"
        )));
        assert!(<f64 as TypedArrayElement>::is_view_of_type(&FakeValue(
            "Float64Array"
        )));
        assert!(!<f64 as TypedArrayElement>::is_view_of_type(&FakeValue(
            "Float32Array"
        )));
    }

    #[test]
    fn flags_and_the_marker_constants() {
        let flags = flags_or(flags::K_ALLOW_SEQUENCE, flags::K_PERFORM_DETACH_CHECK);
        assert_eq!(flags, 6);
        const { assert!(PassAsSpan::<{ flags_or(flags::K_ALLOW_SEQUENCE, 0) }, i32>::ALLOW_SEQUENCE) };
        const { assert!(!PassAsSpan::<{ flags::K_NONE }, ()>::ALLOW_SHARED) };
        const { assert!(PassAsSpan::<{ flags::K_ALLOW_SHARED }, ()>::ALLOW_SHARED) };
        const { assert!(PassAsSpan::<{ flags::K_PERFORM_DETACH_CHECK }, u8>::PERFORM_DETACH_CHECK) };
        const { assert!(PassAsSpan::<{ flags::K_ALLOW_UNLIMITED_SIZE }, ()>::ALLOW_UNLIMITED_SIZE) };
        const { assert!(!PassAsSpan::<{ flags::K_NONE }, ()>::IS_TYPED) };
        const { assert!(PassAsSpan::<{ flags::K_NONE }, u16>::IS_TYPED) };
        assert_eq!(PassAsSpan::<{ flags::K_ALLOW_SHARED }, ()>::FLAGS, 1);
    }

    #[test]
    fn the_marker_base_is_a_plain_marker() {
        assert_eq!(PassAsSpanMarkerBase, PassAsSpanMarkerBase);
    }
}
