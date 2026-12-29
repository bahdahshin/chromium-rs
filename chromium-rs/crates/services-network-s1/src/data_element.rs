// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `services/network/public/cpp/data_element.h` and `.cc`.
//!
//! A `DataElement` is one part of an upload body. C++ keeps it in a
//! `std::variant`, here it is an enum. The C++ `DataElement()` default is an
//! invalid element that the mojo deserializer fills in later. Here that is
//! `DataElement::Invalid`.
//!
//! The mojo pipes are `Option`s, because a `PendingRemote` cannot be
//! constructed empty. `None` is the C++ invalid pipe.

use chromium_base::task::TaskQueue;
use chromium_base::time::Time;
use chromium_mojom::bindings::{self, PendingRemote};
use chromium_mojom::services::network::public::mojom::chunked_data_pipe_getter::ChunkedDataPipeGetter;
use chromium_mojom::services::network::public::mojom::data_pipe_getter::DataPipeGetter;
use std::cell::RefCell;
use std::path::{Path, PathBuf};

/// `DataElementBytes`: a copy of bytes that are sent as they are.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct DataElementBytes {
    bytes: Vec<u8>,
}

impl DataElementBytes {
    pub fn new(bytes: Vec<u8>) -> Self {
        Self { bytes }
    }

    pub fn bytes(&self) -> &[u8] {
        &self.bytes
    }

    /// `AsStringView()`. The C++ bytes may be any bytes, so this is not UTF-8.
    pub fn as_string_view(&self) -> &[u8] {
        &self.bytes
    }
}

/// `DataElementDataPipe`: a `DataPipeGetter` that provides the bytes.
#[derive(Debug, Default)]
pub struct DataElementDataPipe {
    // In C++ `CloneDataPipeGetter() const` swaps the remote out and back in.
    data_pipe_getter: RefCell<Option<PendingRemote<dyn DataPipeGetter>>>,
}

impl DataElementDataPipe {
    /// The C++ constructor DCHECKs that the getter is valid.
    pub fn new(data_pipe_getter: PendingRemote<dyn DataPipeGetter>) -> Self {
        Self {
            data_pipe_getter: RefCell::new(Some(data_pipe_getter)),
        }
    }

    /// `ReleaseDataPipeGetter()`. Returns `None` if it was already released.
    pub fn release_data_pipe_getter(&mut self) -> Option<PendingRemote<dyn DataPipeGetter>> {
        debug_assert!(self.data_pipe_getter.borrow().is_some());
        self.data_pipe_getter.get_mut().take()
    }

    /// `CloneDataPipeGetter()`: calls `Clone` on the getter and returns the new
    /// pending remote. The getter stays in this element. Returns `None` if the
    /// getter was released.
    pub fn clone_data_pipe_getter(
        &self,
        queue: &TaskQueue,
    ) -> Option<PendingRemote<dyn DataPipeGetter>> {
        let pending = self.data_pipe_getter.borrow_mut().take();
        let Some(pending) = pending else {
            debug_assert!(false, "DataElementDataPipe getter is not valid");
            return None;
        };
        let owned = pending.bind();
        let (clone, receiver) = bindings::pipe::<dyn DataPipeGetter>(queue);
        owned.call(move |getter| DataPipeGetter::clone(getter, receiver));
        *self.data_pipe_getter.borrow_mut() = Some(owned.unbind());
        Some(clone)
    }

    /// `Clone()`. Returns `None` if the getter was released.
    pub fn clone_element(&self, queue: &TaskQueue) -> Option<DataElementDataPipe> {
        self.clone_data_pipe_getter(queue).map(Self::new)
    }
}

/// Whether a chunked data pipe may be read only once. C++ `StrongAlias<bool>`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct ReadOnlyOnce(pub bool);

/// `DataElementChunkedDataPipe`: a `ChunkedDataPipeGetter` for a body of
/// unknown size.
#[derive(Debug, Default)]
pub struct DataElementChunkedDataPipe {
    chunked_data_pipe_getter: Option<PendingRemote<dyn ChunkedDataPipeGetter>>,
    read_only_once: ReadOnlyOnce,
}

impl DataElementChunkedDataPipe {
    /// The C++ constructor DCHECKs that the getter is valid.
    pub fn new(
        chunked_data_pipe_getter: PendingRemote<dyn ChunkedDataPipeGetter>,
        read_only_once: ReadOnlyOnce,
    ) -> Self {
        Self {
            chunked_data_pipe_getter: Some(chunked_data_pipe_getter),
            read_only_once,
        }
    }

    /// `chunked_data_pipe_getter()`. `None` when released.
    pub fn chunked_data_pipe_getter(&self) -> Option<&PendingRemote<dyn ChunkedDataPipeGetter>> {
        self.chunked_data_pipe_getter.as_ref()
    }

    /// `ReleaseChunkedDataPipeGetter()`. Returns `None` if already released.
    pub fn release_chunked_data_pipe_getter(
        &mut self,
    ) -> Option<PendingRemote<dyn ChunkedDataPipeGetter>> {
        debug_assert!(self.chunked_data_pipe_getter.is_some());
        self.chunked_data_pipe_getter.take()
    }

    pub fn read_only_once(&self) -> ReadOnlyOnce {
        self.read_only_once
    }
}

/// `DataElementFile`: a byte range of a file.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct DataElementFile {
    path: PathBuf,
    offset: u64,
    length: u64,
    expected_modification_time: Time,
}

impl DataElementFile {
    pub fn new(path: PathBuf, offset: u64, length: u64, expected_modification_time: Time) -> Self {
        Self {
            path,
            offset,
            length,
            expected_modification_time,
        }
    }

    pub fn path(&self) -> &Path {
        &self.path
    }

    pub fn offset(&self) -> u64 {
        self.offset
    }

    pub fn length(&self) -> u64 {
        self.length
    }

    pub fn expected_modification_time(&self) -> Time {
        self.expected_modification_time
    }
}

/// `DataElement::Tag`: the kind of element. C++ takes it from the mojom
/// `DataElementDataView::Tag`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DataElementTag {
    Bytes,
    DataPipe,
    ChunkedDataPipe,
    File,
}

/// `DataElement`.
#[derive(Debug, Default)]
pub enum DataElement {
    /// The C++ `std::monostate`: an element that the mojo deserializer fills in.
    #[default]
    Invalid,
    Bytes(DataElementBytes),
    DataPipe(DataElementDataPipe),
    ChunkedDataPipe(DataElementChunkedDataPipe),
    File(DataElementFile),
}

/// A type that a `DataElement` can hold. Used by `DataElement::get`.
pub trait DataElementVariant: Sized {
    fn from_element(element: &DataElement) -> Option<&Self>;
    fn from_element_mut(element: &mut DataElement) -> Option<&mut Self>;
}

macro_rules! data_element_variant {
    ($type:ident, $variant:ident) => {
        impl DataElementVariant for $type {
            fn from_element(element: &DataElement) -> Option<&Self> {
                match element {
                    DataElement::$variant(value) => Some(value),
                    _ => None,
                }
            }
            fn from_element_mut(element: &mut DataElement) -> Option<&mut Self> {
                match element {
                    DataElement::$variant(value) => Some(value),
                    _ => None,
                }
            }
        }
        impl From<$type> for DataElement {
            fn from(value: $type) -> Self {
                DataElement::$variant(value)
            }
        }
    };
}

data_element_variant!(DataElementBytes, Bytes);
data_element_variant!(DataElementDataPipe, DataPipe);
data_element_variant!(DataElementChunkedDataPipe, ChunkedDataPipe);
data_element_variant!(DataElementFile, File);

impl DataElement {
    /// `type()`. `None` for `Invalid`, where C++ calls NOTREACHED.
    pub fn r#type(&self) -> Option<DataElementTag> {
        match self {
            DataElement::Invalid => None,
            DataElement::Bytes(_) => Some(DataElementTag::Bytes),
            DataElement::DataPipe(_) => Some(DataElementTag::DataPipe),
            DataElement::ChunkedDataPipe(_) => Some(DataElementTag::ChunkedDataPipe),
            DataElement::File(_) => Some(DataElementTag::File),
        }
    }

    /// `As<T>()`. C++ `std::get` throws when the element holds another type. This
    /// returns `None` in that case.
    pub fn get<T: DataElementVariant>(&self) -> Option<&T> {
        T::from_element(self)
    }

    /// Mutable `As<T>()`. `None` when the element holds another type.
    pub fn get_mut<T: DataElementVariant>(&mut self) -> Option<&mut T> {
        T::from_element_mut(self)
    }

    /// `TryAs<T>()`. Same as `get`: the C++ `std::get_if` returns null when the
    /// type does not match.
    pub fn try_get<T: DataElementVariant>(&self) -> Option<&T> {
        T::from_element(self)
    }

    /// Mutable `TryAs<T>()`.
    pub fn try_get_mut<T: DataElementVariant>(&mut self) -> Option<&mut T> {
        T::from_element_mut(self)
    }

    /// `Clone()`. Returns `None` for a chunked data pipe, which C++ does not
    /// copy (it calls NOTREACHED), and for `Invalid`. `queue` is needed to clone
    /// a data pipe getter.
    pub fn try_clone(&self, queue: &TaskQueue) -> Option<DataElement> {
        match self {
            DataElement::Invalid | DataElement::ChunkedDataPipe(_) => None,
            DataElement::Bytes(bytes) => Some(DataElement::Bytes(bytes.clone())),
            DataElement::DataPipe(pipe) => pipe.clone_element(queue).map(DataElement::DataPipe),
            DataElement::File(file) => Some(DataElement::File(file.clone())),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bytes_round_trip_and_clone() {
        let bytes = DataElementBytes::new(vec![1, 2, 3]);
        assert_eq!(bytes.bytes(), &[1, 2, 3]);
        assert_eq!(bytes.as_string_view(), &[1, 2, 3]);
        assert_eq!(bytes.clone(), DataElementBytes::new(vec![1, 2, 3]));
    }

    #[test]
    fn default_element_is_invalid() {
        let element = DataElement::default();
        assert_eq!(element.r#type(), None);
        assert!(element.get::<DataElementBytes>().is_none());
    }

    #[test]
    fn type_and_accessors() {
        let mut element = DataElement::from(DataElementBytes::new(vec![9]));
        assert_eq!(element.r#type(), Some(DataElementTag::Bytes));
        assert_eq!(
            element
                .get::<DataElementBytes>()
                .map(|b| b.bytes().to_vec()),
            Some(vec![9])
        );
        assert!(element.get::<DataElementFile>().is_none());
        assert!(element.try_get_mut::<DataElementBytes>().is_some());
        assert!(element.get_mut::<DataElementFile>().is_none());
    }

    #[test]
    fn file_element_keeps_its_fields() {
        let file = DataElementFile::new(PathBuf::from("/tmp/a"), 5, 10, Time::default());
        assert_eq!(file.path(), Path::new("/tmp/a"));
        assert_eq!(file.offset(), 5);
        assert_eq!(file.length(), 10);
        let element = DataElement::from(file.clone());
        assert_eq!(element.r#type(), Some(DataElementTag::File));
        let queue = TaskQueue::default();
        assert_eq!(
            element
                .try_clone(&queue)
                .and_then(|e| e.get::<DataElementFile>().cloned()),
            Some(file)
        );
    }

    #[test]
    fn chunked_pipe_cannot_be_cloned() {
        let queue = TaskQueue::default();
        assert!(
            DataElement::ChunkedDataPipe(DataElementChunkedDataPipe::default())
                .try_clone(&queue)
                .is_none()
        );
        assert_eq!(ReadOnlyOnce::default(), ReadOnlyOnce(false));
    }
}
