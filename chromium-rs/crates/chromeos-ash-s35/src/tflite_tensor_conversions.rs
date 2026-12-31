// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/optimization_guide/core/inference/tflite_tensor_conversions.h`
//! and `tflite_tensor_conversions.cc`.
//!
//! TensorFlow Lite keeps the data of a tensor as a raw buffer. The conversions
//! check the element type, the byte length and the alignment of the buffer,
//! and read or write the elements in the native byte order.
//!
//! [`TfLiteTensor`] stands for `TfLiteTensor`. Its storage is an owned byte
//! buffer, and the data starts at `offset` in it, so that a test can place the
//! data at any address. The read functions return a copy of the elements. The
//! mutable view writes its elements back into the buffer when it is dropped.

/// `TfLiteType`, for the element types that the conversions handle, and the
/// string type.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum TfLiteType {
    /// `kTfLiteNoType`.
    #[default]
    NoType,
    /// `kTfLiteFloat32`.
    Float32,
    /// `kTfLiteInt32`.
    Int32,
    /// `kTfLiteUInt8`.
    UInt8,
    /// `kTfLiteInt64`.
    Int64,
    /// `kTfLiteUInt64`.
    UInt64,
    /// `kTfLiteString`.
    String,
    /// `kTfLiteBool`.
    Bool,
    /// `kTfLiteInt16`.
    Int16,
    /// `kTfLiteInt8`.
    Int8,
    /// `kTfLiteFloat64`.
    Float64,
}

/// `TfLiteTensor`: the type, the storage, the length of the data and the shape.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct TfLiteTensor {
    /// `type`.
    pub r#type: TfLiteType,
    /// `data.raw`: the storage. `None` is a null pointer.
    pub raw: Option<Vec<u8>>,
    /// The index in `raw` at which the data starts.
    pub offset: usize,
    /// `bytes`: the length of the data, from `offset`.
    pub bytes: usize,
    /// `dims`: the shape. `None` is a null pointer.
    pub dims: Option<Vec<i32>>,
}

impl TfLiteTensor {
    /// A tensor of type `ty` whose data is all of `storage`, and which has no
    /// shape.
    pub fn with_storage(ty: TfLiteType, storage: Vec<u8>) -> Self {
        let bytes = storage.len();
        Self {
            r#type: ty,
            raw: Some(storage),
            offset: 0,
            bytes,
            dims: None,
        }
    }

    /// The data: `bytes` bytes from `offset`. `None` when there is no storage or
    /// the data does not lie inside it.
    fn data(&self) -> Option<&[u8]> {
        let raw = self.raw.as_ref()?;
        let end = self.offset.checked_add(self.bytes)?;
        raw.get(self.offset..end)
    }

    /// As [`Self::data`], for writing.
    fn data_mut(&mut self) -> Option<&mut [u8]> {
        let raw = self.raw.as_mut()?;
        let end = self.offset.checked_add(self.bytes)?;
        raw.get_mut(self.offset..end)
    }

    /// The address of the data, or `None` when there is no storage.
    fn data_address(&self) -> Option<usize> {
        let raw = self.raw.as_ref()?;
        Some((raw.as_ptr() as usize).wrapping_add(self.offset))
    }
}

/// A numeric element of a tensor, `SupportedNumericTensorType`. The bool type
/// is stored as one byte.
pub trait TensorElement: Copy {
    /// `tflite::typeToTfLiteType<T>()`.
    const TFLITE_TYPE: TfLiteType;
    /// `sizeof(T)`.
    const SIZE: usize;
    /// `alignof(T)`.
    const ALIGN: usize;

    /// Decodes one element from `SIZE` bytes of the native order.
    fn decode(bytes: &[u8]) -> Self;

    /// Appends the `SIZE` bytes of the element, in the native order.
    fn encode(self, out: &mut Vec<u8>);
}

macro_rules! numeric_element {
    ($ty:ty, $tflite:expr) => {
        impl TensorElement for $ty {
            const TFLITE_TYPE: TfLiteType = $tflite;
            const SIZE: usize = std::mem::size_of::<$ty>();
            const ALIGN: usize = std::mem::align_of::<$ty>();

            fn decode(bytes: &[u8]) -> Self {
                let mut array = [0u8; std::mem::size_of::<$ty>()];
                array.copy_from_slice(&bytes[..std::mem::size_of::<$ty>()]);
                <$ty>::from_ne_bytes(array)
            }

            fn encode(self, out: &mut Vec<u8>) {
                out.extend_from_slice(&self.to_ne_bytes());
            }
        }
    };
}

numeric_element!(f32, TfLiteType::Float32);
numeric_element!(f64, TfLiteType::Float64);
numeric_element!(i64, TfLiteType::Int64);
numeric_element!(u64, TfLiteType::UInt64);
numeric_element!(i32, TfLiteType::Int32);
numeric_element!(i16, TfLiteType::Int16);
numeric_element!(u8, TfLiteType::UInt8);
numeric_element!(i8, TfLiteType::Int8);

impl TensorElement for bool {
    const TFLITE_TYPE: TfLiteType = TfLiteType::Bool;
    const SIZE: usize = 1;
    const ALIGN: usize = 1;

    fn decode(bytes: &[u8]) -> Self {
        bytes[0] != 0
    }

    fn encode(self, out: &mut Vec<u8>) {
        out.push(u8::from(self));
    }
}

/// `ValidateNumericTensor`: whether the tensor has the type, a byte length that
/// is a whole number of elements, a non-null storage, and data that lies in the
/// storage at an aligned address.
fn validate_numeric_tensor(
    tensor: Option<&TfLiteTensor>,
    ty: TfLiteType,
    element_size: usize,
    alignment: usize,
) -> bool {
    let Some(tensor) = tensor else {
        return false;
    };
    if tensor.r#type != ty {
        return false;
    }
    if tensor.bytes % element_size != 0 {
        return false;
    }
    let Some(address) = tensor.data_address() else {
        return false;
    };
    if !address.is_multiple_of(alignment) {
        return false;
    }
    tensor.data().is_some()
}

/// `TensorData<T>`: the elements of a numeric tensor, or `None` when the tensor
/// is not valid for `T`.
pub fn tensor_data<T: TensorElement>(tensor: Option<&TfLiteTensor>) -> Option<Vec<T>> {
    let tensor = tensor?;
    if !validate_numeric_tensor(Some(tensor), T::TFLITE_TYPE, T::SIZE, T::ALIGN) {
        return None;
    }
    Some(
        tensor
            .data()?
            .chunks_exact(T::SIZE)
            .map(T::decode)
            .collect(),
    )
}

/// `ValueFromTensor<T>`: the only element of a tensor with exactly one element.
pub fn value_from_tensor<T: TensorElement>(tensor: Option<&TfLiteTensor>) -> Option<T> {
    let data = tensor_data::<T>(tensor)?;
    match data.as_slice() {
        [value] => Some(*value),
        _ => None,
    }
}

/// `VectorFromTensor<T>`: the elements of a tensor. The bool type has no
/// vector form.
pub fn vector_from_tensor<T: TensorElement>(tensor: Option<&TfLiteTensor>) -> Option<Vec<T>> {
    if T::TFLITE_TYPE == TfLiteType::Bool {
        return None;
    }
    tensor_data::<T>(tensor)
}

/// `WriteToTensor<T>(span)`: writes `src` into the elements of a tensor. The
/// tensor must have the same number of elements. Returns false otherwise, and
/// the tensor is then unchanged.
pub fn write_to_tensor<T: TensorElement>(src: &[T], tensor: Option<&mut TfLiteTensor>) -> bool {
    let Some(tensor) = tensor else {
        return false;
    };
    if !validate_numeric_tensor(Some(&*tensor), T::TFLITE_TYPE, T::SIZE, T::ALIGN) {
        return false;
    }
    if tensor.bytes / T::SIZE != src.len() {
        return false;
    }
    let mut encoded = Vec::with_capacity(tensor.bytes);
    for value in src {
        value.encode(&mut encoded);
    }
    let Some(data) = tensor.data_mut() else {
        return false;
    };
    data.copy_from_slice(&encoded);
    true
}

/// `WriteToTensor<T>(value)`: writes one value into a tensor with one element.
/// The type `T` is given by the caller, as in the C++ code.
pub fn write_value_to_tensor<T: TensorElement>(
    value: T,
    tensor: Option<&mut TfLiteTensor>,
) -> bool {
    write_to_tensor::<T>(&[value], tensor)
}

/// The layout of TensorFlow Lite's dynamic string buffer: the number of
/// strings, the offset of the first string, the end offset of each string, then
/// the bytes of the strings, in the native order. `None` when an offset does not
/// fit in an `i32`.
fn dynamic_buffer(strings: &[&[u8]]) -> Option<Vec<u8>> {
    let header_size = (2 + strings.len()) * std::mem::size_of::<i32>();
    let mut offsets = Vec::with_capacity(strings.len() + 1);
    offsets.push(header_size);
    let mut end = header_size;
    for string in strings {
        end = end.checked_add(string.len())?;
        offsets.push(end);
    }
    let mut out = Vec::with_capacity(end);
    out.extend_from_slice(&i32::try_from(strings.len()).ok()?.to_ne_bytes());
    for offset in offsets {
        out.extend_from_slice(&i32::try_from(offset).ok()?.to_ne_bytes());
    }
    for string in strings {
        out.extend_from_slice(string);
    }
    Some(out)
}

/// `WriteStringToTensor`: stores one string in a string tensor, and sets the
/// shape to one element. Returns false when the tensor is not a string tensor,
/// or the string is too long, and then the tensor is unchanged.
pub fn write_string_to_tensor(data: &[u8], tensor: Option<&mut TfLiteTensor>) -> bool {
    let Some(tensor) = tensor else {
        return false;
    };
    if tensor.r#type != TfLiteType::String {
        return false;
    }
    let Some(buffer) = dynamic_buffer(&[data]) else {
        return false;
    };
    tensor.bytes = buffer.len();
    tensor.raw = Some(buffer);
    tensor.offset = 0;
    tensor.dims = Some(vec![1]);
    true
}

/// A reader over bytes, in the native order.
struct Reader<'a> {
    bytes: &'a [u8],
    pos: usize,
}

impl Reader<'_> {
    /// `ReadI32NativeEndian`: `None` when fewer than four bytes are left.
    fn read_i32(&mut self) -> Option<i32> {
        let end = self.pos.checked_add(std::mem::size_of::<i32>())?;
        let chunk = self.bytes.get(self.pos..end)?;
        self.pos = end;
        Some(i32::decode(chunk))
    }

    fn remaining(&self) -> usize {
        self.bytes.len() - self.pos
    }
}

/// `StringVectorFromTensor`: the strings of a string tensor. Each string is a
/// byte vector, because the tensor can hold any bytes. `None` when the tensor is
/// not a string tensor with storage, or the storage is malformed.
pub fn string_vector_from_tensor(tensor: Option<&TfLiteTensor>) -> Option<Vec<Vec<u8>>> {
    let tensor = tensor?;
    if tensor.r#type != TfLiteType::String
        || tensor.raw.is_none()
        || tensor.bytes > i32::MAX as usize
    {
        return None;
    }
    let bytes = tensor.data()?;
    let mut reader = Reader { bytes, pos: 0 };
    let count = reader.read_i32()?;
    let previous = reader.read_i32()?;
    if count < 0 || previous < 0 {
        return None;
    }
    let string_count = usize::try_from(count).ok()?;
    if string_count > reader.remaining() / std::mem::size_of::<i32>() {
        return None;
    }
    let header_size = reader.pos + string_count * std::mem::size_of::<i32>();
    if usize::try_from(previous).ok()? != header_size {
        return None;
    }

    // Validate all offsets before allocating strings for a malformed tensor.
    let offsets_start = reader.pos;
    let mut previous_offset = header_size;
    for _ in 0..string_count {
        let next = usize::try_from(reader.read_i32()?).ok()?;
        if next < previous_offset || next > bytes.len() {
            return None;
        }
        previous_offset = next;
    }
    if previous_offset != bytes.len() {
        return None;
    }

    let mut data = Vec::with_capacity(string_count);
    let mut start = header_size;
    let mut offsets = Reader {
        bytes,
        pos: offsets_start,
    };
    for _ in 0..string_count {
        let end = usize::try_from(offsets.read_i32()?).ok()?;
        data.push(bytes.get(start..end)?.to_vec());
        start = end;
    }
    Some(data)
}

/// `MutableTensorData<T>`: the elements of a numeric tensor, which can be
/// changed. The changes are encoded back into the tensor's storage when this
/// value is dropped. The C++ span writes the storage directly.
pub struct MutableTensorData<'a, T: TensorElement> {
    tensor: &'a mut TfLiteTensor,
    data: Vec<T>,
}

impl<T: TensorElement> std::ops::Deref for MutableTensorData<'_, T> {
    type Target = [T];

    fn deref(&self) -> &[T] {
        &self.data
    }
}

impl<T: TensorElement> std::ops::DerefMut for MutableTensorData<'_, T> {
    fn deref_mut(&mut self) -> &mut [T] {
        &mut self.data
    }
}

impl<T: TensorElement> Drop for MutableTensorData<'_, T> {
    fn drop(&mut self) {
        let mut encoded = Vec::with_capacity(self.data.len() * T::SIZE);
        for value in &self.data {
            value.encode(&mut encoded);
        }
        if let Some(data) = self.tensor.data_mut() {
            if data.len() == encoded.len() {
                data.copy_from_slice(&encoded);
            }
        }
    }
}

/// `MutableTensorData<T>(tensor)`: a changeable view of the elements of a
/// numeric tensor. `None` when the tensor is not valid for `T`.
pub fn mutable_tensor_data<T: TensorElement>(
    tensor: Option<&mut TfLiteTensor>,
) -> Option<MutableTensorData<'_, T>> {
    let tensor = tensor?;
    let data = tensor_data::<T>(Some(&*tensor))?;
    Some(MutableTensorData { tensor, data })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn encode<T: TensorElement>(values: &[T]) -> Vec<u8> {
        let mut out = Vec::new();
        for value in values {
            value.encode(&mut out);
        }
        out
    }

    /// `MakeTensor`: a tensor of the type of `T` whose data is `values`.
    fn make_tensor<T: TensorElement>(values: &[T]) -> TfLiteTensor {
        TfLiteTensor::with_storage(T::TFLITE_TYPE, encode(values))
    }

    fn string_tensor(strings: &[&[u8]]) -> TfLiteTensor {
        let buffer = dynamic_buffer(strings).expect("the strings fit");
        TfLiteTensor::with_storage(TfLiteType::String, buffer)
    }

    /// The bytes of the data of a tensor.
    fn stored(tensor: &TfLiteTensor) -> Vec<u8> {
        tensor.data().unwrap_or(&[]).to_vec()
    }

    /// One numeric test module per element type of `NumericTypes`.
    macro_rules! numeric_conversion_tests {
        ($module:ident, $ty:ty) => {
            mod $module {
                use super::*;

                #[test]
                fn copies_span_and_reads_every_element() {
                    let input: [$ty; 3] = [<$ty>::from(1u8), <$ty>::from(2u8), <$ty>::from(3u8)];
                    let mut tensor = make_tensor(&[<$ty>::from(0u8); 3]);
                    assert!(write_to_tensor::<$ty>(&input, Some(&mut tensor)));
                    assert_eq!(stored(&tensor), encode(&input));
                    assert_eq!(
                        vector_from_tensor::<$ty>(Some(&tensor)),
                        Some(input.to_vec())
                    );
                }

                #[test]
                fn copies_scalar() {
                    let mut tensor = make_tensor(&[<$ty>::from(0u8)]);
                    assert!(write_value_to_tensor::<$ty>(
                        <$ty>::from(7u8),
                        Some(&mut tensor)
                    ));
                    assert_eq!(
                        value_from_tensor::<$ty>(Some(&tensor)),
                        Some(<$ty>::from(7u8))
                    );
                }

                #[test]
                fn views_refer_to_tensor_storage() {
                    let mut tensor =
                        make_tensor(&[<$ty>::from(1u8), <$ty>::from(2u8), <$ty>::from(3u8)]);
                    {
                        let Some(mut write) = mutable_tensor_data::<$ty>(Some(&mut tensor)) else {
                            panic!("a valid tensor must give a mutable view");
                        };
                        assert_eq!(write.len(), 3);
                        write[1] = <$ty>::from(7u8);
                    }
                    assert_eq!(
                        tensor_data::<$ty>(Some(&tensor)),
                        Some(vec![<$ty>::from(1u8), <$ty>::from(7u8), <$ty>::from(3u8)])
                    );
                    assert_eq!(value_from_tensor::<$ty>(Some(&tensor)), None);
                }

                #[test]
                fn reads_scalar() {
                    let tensor = make_tensor(&[<$ty>::from(7u8)]);
                    assert_eq!(
                        value_from_tensor::<$ty>(Some(&tensor)),
                        Some(<$ty>::from(7u8))
                    );
                }
            }
        };
    }

    numeric_conversion_tests!(float32, f32);
    numeric_conversion_tests!(float64, f64);
    numeric_conversion_tests!(int64, i64);
    numeric_conversion_tests!(uint64, u64);
    numeric_conversion_tests!(int32, i32);
    numeric_conversion_tests!(int16, i16);
    numeric_conversion_tests!(uint8, u8);

    #[test]
    fn copies_boolean_scalar() {
        let mut tensor = make_tensor(&[false]);
        assert!(write_value_to_tensor::<bool>(true, Some(&mut tensor)));
        assert_eq!(stored(&tensor), vec![1]);
    }

    #[test]
    fn copies_boolean_span() {
        let input = [true, false];
        let mut tensor = make_tensor(&[false, true]);
        assert!(write_to_tensor::<bool>(&input, Some(&mut tensor)));
        assert_eq!(stored(&tensor), vec![1, 0]);
    }

    #[test]
    fn reads_boolean_scalar() {
        let tensor = make_tensor(&[true]);
        assert_eq!(value_from_tensor::<bool>(Some(&tensor)), Some(true));
    }

    #[test]
    fn rejects_boolean_vector() {
        let tensor = make_tensor(&[true, false]);
        assert_eq!(vector_from_tensor::<bool>(Some(&tensor)), None);
    }

    #[test]
    fn rejects_misaligned_storage_without_writing() {
        // Find an offset at which the data is not aligned for f32.
        let raw = vec![0u8; 2 * std::mem::size_of::<f32>() + 4];
        let base = raw.as_ptr() as usize;
        let Some(offset) = (0..4).find(|offset| !(base + offset).is_multiple_of(4)) else {
            panic!("some offset in four bytes is misaligned");
        };
        let mut tensor = TfLiteTensor {
            r#type: TfLiteType::Float32,
            raw: Some(raw.clone()),
            offset,
            bytes: std::mem::size_of::<f32>(),
            dims: None,
        };
        assert_eq!(tensor_data::<f32>(Some(&tensor)), None);
        assert!(mutable_tensor_data::<f32>(Some(&mut tensor)).is_none());
        assert_eq!(value_from_tensor::<f32>(Some(&tensor)), None);
        assert_eq!(vector_from_tensor::<f32>(Some(&tensor)), None);
        assert!(!write_to_tensor::<f32>(&[7.0], Some(&mut tensor)));
        assert_eq!(tensor.raw, Some(raw));
    }

    #[test]
    fn empty_allocated_tensor_has_an_empty_view() {
        let mut tensor = make_tensor(&[7.0f32]);
        tensor.bytes = 0;
        assert_eq!(tensor_data::<f32>(Some(&tensor)), Some(Vec::new()));
        {
            let Some(write) = mutable_tensor_data::<f32>(Some(&mut tensor)) else {
                panic!("an empty tensor must give an empty view");
            };
            assert!(write.is_empty());
        }
        assert_eq!(vector_from_tensor::<f32>(Some(&tensor)), Some(Vec::new()));
        assert!(write_to_tensor::<f32>(&[], Some(&mut tensor)));
        assert_eq!(value_from_tensor::<f32>(Some(&tensor)), None);
        assert_eq!(tensor.raw, Some(encode(&[7.0f32])));
    }

    #[test]
    fn accepts_vector_input() {
        let input = vec![1.0f32, 2.0];
        let mut tensor = make_tensor(&[0.0f32, 0.0]);
        assert!(write_to_tensor::<f32>(&input, Some(&mut tensor)));
        assert_eq!(
            vector_from_tensor::<f32>(Some(&tensor)),
            Some(vec![1.0, 2.0])
        );
    }

    #[test]
    fn rejects_mismatched_input_type_without_changing_tensor() {
        let mut tensor = make_tensor(&[7i32, 8]);
        let before = tensor.clone();
        assert!(!write_to_tensor::<f32>(&[1.0, 2.0], Some(&mut tensor)));
        assert_eq!(tensor, before);
    }

    #[test]
    fn rejects_mismatched_input_size_without_changing_tensor() {
        let mut tensor = make_tensor(&[7.0f32, 8.0]);
        let before = tensor.clone();
        assert!(!write_to_tensor::<f32>(&[1.0], Some(&mut tensor)));
        assert!(!write_to_tensor::<f32>(&[1.0, 2.0, 3.0], Some(&mut tensor)));
        assert_eq!(tensor, before);
    }

    #[test]
    fn rejects_scalar_with_incorrect_storage_size() {
        let mut tensor = make_tensor(&[7i64, 8]);
        let before = tensor.clone();
        assert!(!write_value_to_tensor::<i64>(1, Some(&mut tensor)));
        tensor.bytes = std::mem::size_of::<i64>() - 1;
        assert!(!write_value_to_tensor::<i64>(1, Some(&mut tensor)));
        tensor.bytes = 0;
        assert!(!write_value_to_tensor::<i64>(1, Some(&mut tensor)));
        tensor.bytes = before.bytes;
        assert_eq!(tensor.raw, before.raw);
    }

    #[test]
    fn rejects_null_tensor() {
        assert!(!write_to_tensor::<f32>(&[1.0], None));
        assert!(!write_value_to_tensor::<f32>(1.0, None));
        assert_eq!(vector_from_tensor::<f32>(None), None);
        assert_eq!(tensor_data::<f32>(None), None);
        assert!(mutable_tensor_data::<f32>(None).is_none());
        assert_eq!(value_from_tensor::<f32>(None), None);
    }

    #[test]
    fn rejects_unallocated_numeric_storage() {
        let mut tensor = TfLiteTensor {
            r#type: TfLiteType::Float32,
            bytes: std::mem::size_of::<f32>(),
            ..Default::default()
        };
        assert!(!write_to_tensor::<f32>(&[1.0], Some(&mut tensor)));
        assert!(!write_value_to_tensor::<f32>(1.0, Some(&mut tensor)));
        assert_eq!(vector_from_tensor::<f32>(Some(&tensor)), None);
    }

    #[test]
    fn rejects_empty_numeric_tensor_without_storage() {
        let mut tensor = TfLiteTensor {
            r#type: TfLiteType::Float32,
            ..Default::default()
        };
        assert!(!write_to_tensor::<f32>(&[], Some(&mut tensor)));
        assert_eq!(vector_from_tensor::<f32>(Some(&tensor)), None);
    }

    #[test]
    fn rejects_partial_element() {
        let mut tensor = make_tensor(&[2i64, 3]);
        tensor.bytes -= 1;
        assert_eq!(vector_from_tensor::<i64>(Some(&tensor)), None);
        assert!(mutable_tensor_data::<i64>(Some(&mut tensor)).is_none());
    }

    #[test]
    fn rejects_mismatched_output_type() {
        let tensor = make_tensor(&[2i32, 3]);
        assert_eq!(vector_from_tensor::<f32>(Some(&tensor)), None);
    }

    #[test]
    fn reads_strings_including_empty_and_embedded_null() {
        let input: [&[u8]; 3] = [b"hello", b"", b"a\0b"];
        let tensor = string_tensor(&input);
        assert_eq!(
            string_vector_from_tensor(Some(&tensor)),
            Some(input.iter().map(|s| s.to_vec()).collect())
        );
    }

    #[test]
    fn reads_empty_string_list() {
        let tensor = string_tensor(&[]);
        assert_eq!(string_vector_from_tensor(Some(&tensor)), Some(Vec::new()));
    }

    #[test]
    fn copies_scalar_string_view() {
        let mut tensor = TfLiteTensor::with_storage(TfLiteType::String, Vec::new());
        assert!(write_string_to_tensor(b"a\0b", Some(&mut tensor)));
        assert_eq!(tensor.dims, Some(vec![1]));
        assert_eq!(
            string_vector_from_tensor(Some(&tensor)),
            Some(vec![b"a\0b".to_vec()])
        );
    }

    #[test]
    fn replaces_existing_strings_and_shape() {
        let mut tensor = TfLiteTensor::with_storage(TfLiteType::String, Vec::new());
        assert!(write_string_to_tensor(b"old", Some(&mut tensor)));
        assert!(write_string_to_tensor(b"new", Some(&mut tensor)));
        assert_eq!(tensor.dims, Some(vec![1]));
        assert_eq!(
            string_vector_from_tensor(Some(&tensor)),
            Some(vec![b"new".to_vec()])
        );
    }

    #[test]
    fn copies_empty_string() {
        let mut tensor = TfLiteTensor::with_storage(TfLiteType::String, Vec::new());
        assert!(write_string_to_tensor(b"", Some(&mut tensor)));
        assert_eq!(
            string_vector_from_tensor(Some(&tensor)),
            Some(vec![Vec::new()])
        );
    }

    #[test]
    fn rejects_string_type_mismatch_without_mutation() {
        let mut tensor = make_tensor(&[7i32]);
        let before = tensor.clone();
        assert!(!write_string_to_tensor(b"new", Some(&mut tensor)));
        assert_eq!(string_vector_from_tensor(Some(&tensor)), None);
        assert_eq!(tensor, before);
        assert_eq!(tensor.r#type, TfLiteType::Int32);
        assert_eq!(tensor.dims, None);
    }

    #[test]
    fn rejects_null_string_tensor() {
        assert!(!write_string_to_tensor(b"new", None));
        assert_eq!(string_vector_from_tensor(None), None);
    }

    #[test]
    fn rejects_unallocated_string_storage() {
        let tensor = TfLiteTensor {
            r#type: TfLiteType::String,
            ..Default::default()
        };
        assert_eq!(string_vector_from_tensor(Some(&tensor)), None);
    }

    #[test]
    fn reads_unaligned_string_buffer() {
        // The header starts at byte 1 of the storage, so it is not aligned.
        let mut storage = vec![0u8; 13];
        storage[1..13].copy_from_slice(&encode(&[1i32, 12, 12]));
        let tensor = TfLiteTensor {
            r#type: TfLiteType::String,
            raw: Some(storage),
            offset: 1,
            bytes: 12,
            dims: None,
        };
        assert_eq!(
            string_vector_from_tensor(Some(&tensor)),
            Some(vec![Vec::new()])
        );
    }

    #[test]
    fn rejects_malformed_string_buffer() {
        let cases: [(&str, Vec<i32>); 9] = [
            ("negative count", vec![-1, 8]),
            ("count exceeds offset table", vec![i32::MAX, 8]),
            ("missing first offset", vec![1]),
            ("last offset past end", vec![1, 12, 20, 0]),
            ("first offset inside header", vec![1, 8, 16, 0]),
            ("negative first offset", vec![1, -1, 16, 0]),
            ("decreasing offsets", vec![2, 16, 12, 20, 0]),
            ("first offset past header", vec![1, 16, 16, 0]),
            ("trailing bytes after last offset", vec![1, 12, 12, 0]),
        ];
        for (name, buffer) in cases {
            let tensor = TfLiteTensor::with_storage(TfLiteType::String, encode(&buffer));
            assert_eq!(string_vector_from_tensor(Some(&tensor)), None, "{name}");
        }
    }
}
