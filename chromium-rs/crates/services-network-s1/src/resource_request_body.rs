// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `services/network/public/cpp/resource_request_body.h` and `.cc`.
//!
//! C++ shares the body with `scoped_refptr`. Here the body is built with
//! `&mut self` methods and then shared as an `Rc`, which is how the
//! `Create...` functions return it.

use crate::data_element::{
    DataElement, DataElementBytes, DataElementChunkedDataPipe, DataElementDataPipe,
    DataElementFile, DataElementTag,
};
use chromium_base::time::Time;
use chromium_mojom::bindings::PendingRemote;
use chromium_mojom::services::network::public::mojom::chunked_data_pipe_getter::ChunkedDataPipeGetter;
use chromium_mojom::services::network::public::mojom::data_pipe_getter::DataPipeGetter;
use std::path::PathBuf;
use std::rc::Rc;

pub use crate::data_element::ReadOnlyOnce;

/// `ResourceRequestBody`: the upload body of a request.
#[derive(Debug, Default)]
pub struct ResourceRequestBody {
    elements: Vec<DataElement>,
    identifier: i64,
    contains_sensitive_info: bool,
    allow_http1_for_streaming_upload: bool,
}

impl ResourceRequestBody {
    /// `CreateFromCopyOfBytes()`: a body that holds a copy of `bytes`. Empty
    /// bytes add no element.
    pub fn create_from_copy_of_bytes(bytes: &[u8]) -> Rc<Self> {
        let mut result = Self::default();
        result.append_copy_of_bytes(bytes);
        Rc::new(result)
    }

    /// `CreateFromBytes()`: moves `bytes` into the body, without a copy.
    pub fn create_from_bytes(bytes: Vec<u8>) -> Rc<Self> {
        let mut result = Self::default();
        result.append_bytes(bytes);
        Rc::new(result)
    }

    /// `SetAllowHTTP1ForStreamingUpload()`.
    pub fn set_allow_http1_for_streaming_upload(&mut self, allow: bool) {
        self.allow_http1_for_streaming_upload = allow;
    }

    pub fn allow_http1_for_streaming_upload(&self) -> bool {
        self.allow_http1_for_streaming_upload
    }

    /// `elements()`.
    pub fn elements(&self) -> &[DataElement] {
        &self.elements
    }

    /// `elements_mutable()`.
    pub fn elements_mutable(&mut self) -> &mut Vec<DataElement> {
        &mut self.elements
    }

    /// `swap_elements()`: exchanges the elements with `elements`.
    pub fn swap_elements(&mut self, elements: &mut Vec<DataElement>) {
        std::mem::swap(&mut self.elements, elements);
    }

    /// `set_identifier()`. The identifier is used by the cache to build a key.
    pub fn set_identifier(&mut self, id: i64) {
        self.identifier = id;
    }

    pub fn identifier(&self) -> i64 {
        self.identifier
    }

    /// `set_contains_sensitive_info()`: whether the body has passwords or the like.
    pub fn set_contains_sensitive_info(&mut self, contains_sensitive_info: bool) {
        self.contains_sensitive_info = contains_sensitive_info;
    }

    pub fn contains_sensitive_info(&self) -> bool {
        self.contains_sensitive_info
    }

    /// `EnableToAppendElement()`. A chunked pipe must be the only element.
    fn enable_to_append_element(&self) -> bool {
        self.elements.is_empty()
            || self.elements.first().and_then(DataElement::r#type)
                != Some(DataElementTag::ChunkedDataPipe)
    }

    /// `AppendBytes()`. Empty bytes add no element.
    pub fn append_bytes(&mut self, bytes: Vec<u8>) {
        debug_assert!(self.enable_to_append_element());
        if !bytes.is_empty() {
            self.elements
                .push(DataElement::Bytes(DataElementBytes::new(bytes)));
        }
    }

    /// `AppendCopyOfBytes()`.
    pub fn append_copy_of_bytes(&mut self, bytes: &[u8]) {
        self.append_bytes(bytes.to_vec());
    }

    /// `AppendFileRange()`.
    pub fn append_file_range(
        &mut self,
        file_path: PathBuf,
        offset: u64,
        length: u64,
        expected_modification_time: Time,
    ) {
        debug_assert!(self.enable_to_append_element());
        self.elements.push(DataElement::File(DataElementFile::new(
            file_path,
            offset,
            length,
            expected_modification_time,
        )));
    }

    /// `AppendDataPipe()`.
    pub fn append_data_pipe(&mut self, data_pipe_getter: PendingRemote<dyn DataPipeGetter>) {
        debug_assert!(self.enable_to_append_element());
        self.elements
            .push(DataElement::DataPipe(DataElementDataPipe::new(
                data_pipe_getter,
            )));
    }

    /// `SetToChunkedDataPipe()`. The body is then only this element.
    pub fn set_to_chunked_data_pipe(
        &mut self,
        chunked_data_pipe_getter: PendingRemote<dyn ChunkedDataPipeGetter>,
        read_only_once: ReadOnlyOnce,
    ) {
        debug_assert!(self.elements.is_empty());
        self.elements.push(DataElement::ChunkedDataPipe(
            DataElementChunkedDataPipe::new(chunked_data_pipe_getter, read_only_once),
        ));
    }

    /// `GetReferencedFiles()`: the paths of the file elements, in order.
    pub fn get_referenced_files(&self) -> Vec<PathBuf> {
        self.elements
            .iter()
            .filter_map(|element| element.get::<DataElementFile>())
            .map(|file| file.path().to_path_buf())
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn copy_of_bytes_adds_one_element() {
        let body = ResourceRequestBody::create_from_copy_of_bytes(b"abc");
        assert_eq!(body.elements().len(), 1);
        assert_eq!(
            body.elements()[0]
                .get::<DataElementBytes>()
                .map(|b| b.bytes().to_vec()),
            Some(b"abc".to_vec())
        );
    }

    #[test]
    fn empty_bytes_add_nothing() {
        let body = ResourceRequestBody::create_from_bytes(Vec::new());
        assert!(body.elements().is_empty());
        let copy = ResourceRequestBody::create_from_copy_of_bytes(&[]);
        assert!(copy.elements().is_empty());
    }

    #[test]
    fn files_are_referenced_in_order() {
        let mut body = ResourceRequestBody::default();
        body.append_bytes(vec![1]);
        body.append_file_range(PathBuf::from("/a"), 0, 1, Time::default());
        body.append_file_range(PathBuf::from("/b"), 2, 3, Time::default());
        assert_eq!(
            body.get_referenced_files(),
            vec![PathBuf::from("/a"), PathBuf::from("/b")]
        );
    }

    #[test]
    fn defaults_and_setters() {
        let mut body = ResourceRequestBody::default();
        assert_eq!(body.identifier(), 0);
        assert!(!body.contains_sensitive_info());
        assert!(!body.allow_http1_for_streaming_upload());
        body.set_identifier(42);
        body.set_contains_sensitive_info(true);
        body.set_allow_http1_for_streaming_upload(true);
        assert_eq!(body.identifier(), 42);
        assert!(body.contains_sensitive_info());
        assert!(body.allow_http1_for_streaming_upload());
    }

    #[test]
    fn swap_elements_exchanges_both_ways() {
        let mut body = ResourceRequestBody::default();
        body.append_bytes(vec![7]);
        let mut other = vec![DataElement::default()];
        body.swap_elements(&mut other);
        assert!(body.elements().len() == 1 && body.elements()[0].r#type().is_none());
        assert_eq!(other.len(), 1);
        assert_eq!(other[0].r#type(), Some(DataElementTag::Bytes));
    }
}
