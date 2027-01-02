// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! The part of `blink::WebHTTPBody` that `renderer/platform/loader/web_url_request_util.cc`
//! uses: `public/platform/web_http_body.h` is not in any other crate.
//!
//! A `WebHTTPBody` is a shared handle in C++: copies refer to one body. The
//! body is an `Rc` here, so clones share the elements in the same way. A null
//! body is `WebHTTPBody()`, and `Initialize()` makes it an empty body.
//!
//! The file names and the `WebString` values are text. The file path is kept as
//! the `String` that `FilePathToWebString` gives, and the blob and data pipe
//! elements hold the mojo remotes as trait objects, as [`BlobRemote`] and
//! [`DataPipeGetterRemote`].

use std::cell::RefCell;
use std::rc::Rc;

use chromium_base::time::Time;
use chromium_mojom::bindings::PendingRemote;
use chromium_mojom::services::network::public::mojom::data_pipe_getter::DataPipeGetter;

/// The calls that `GetRequestBodyForWebHTTPBody` makes on a
/// `mojo::Remote<blink::mojom::Blob>`.
pub trait BlobRemote {
    /// `AsDataPipeGetter(...)`: the data pipe getter of the blob.
    fn as_data_pipe_getter(&self) -> PendingRemote<dyn DataPipeGetter>;
}

/// The calls that the body makes on a `mojo::Remote<DataPipeGetter>`.
pub trait DataPipeGetterRemote {
    /// `Clone(...)`: a new data pipe getter for the same data. The original
    /// stays in the body.
    fn clone_getter(&self) -> PendingRemote<dyn DataPipeGetter>;
}

/// `blink::WebHTTPBody::Element::Type`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum HttpBodyElementType {
    /// `kTypeData`.
    Data,
    /// `kTypeFile`.
    File,
    /// `kTypeBlob`.
    Blob,
    /// `kTypeDataPipe`.
    DataPipe,
}

/// `blink::WebHTTPBody::Element`.
#[derive(Clone)]
pub struct HttpBodyElement {
    /// `type`.
    pub element_type: HttpBodyElementType,
    /// `data`, for `kTypeData`.
    pub data: Vec<u8>,
    /// `file_path`, for `kTypeFile`.
    pub file_path: String,
    /// `file_start`, for `kTypeFile`.
    pub file_start: i64,
    /// `file_length`, for `kTypeFile`. -1 is the whole file.
    pub file_length: i64,
    /// `modification_time`, for `kTypeFile`. `None` when the file has none.
    pub modification_time: Option<Time>,
    /// `optional_blob`, for `kTypeBlob`.
    pub blob: Option<Rc<dyn BlobRemote>>,
    /// `data_pipe_getter`, for `kTypeDataPipe`.
    pub data_pipe_getter: Option<Rc<dyn DataPipeGetterRemote>>,
}

impl HttpBodyElement {
    /// An element of `type` with every other field empty.
    pub fn new(element_type: HttpBodyElementType) -> Self {
        Self {
            element_type,
            data: Vec::new(),
            file_path: String::new(),
            file_start: 0,
            file_length: 0,
            modification_time: None,
            blob: None,
            data_pipe_getter: None,
        }
    }
}

/// The state that the clones of one `WebHTTPBody` share.
#[derive(Default)]
struct HttpBodyState {
    elements: Vec<HttpBodyElement>,
    identifier: i64,
    contains_password_data: bool,
}

/// `blink::WebHTTPBody`.
#[derive(Clone, Default)]
pub struct WebHttpBody {
    /// `None` is the null body.
    state: Option<Rc<RefCell<HttpBodyState>>>,
}

impl WebHttpBody {
    /// `WebHTTPBody()`: the null body.
    pub fn new() -> Self {
        Self::default()
    }

    /// `IsNull()`.
    pub fn is_null(&self) -> bool {
        self.state.is_none()
    }

    /// `Initialize()`: makes the body an empty body, with no elements.
    pub fn initialize(&mut self) {
        self.state = Some(Rc::new(RefCell::new(HttpBodyState::default())));
    }

    /// `Identifier()`. A null body has identifier 0.
    pub fn identifier(&self) -> i64 {
        self.state
            .as_ref()
            .map_or(0, |state| state.borrow().identifier)
    }

    /// `SetIdentifier(identifier)`.
    ///
    /// # Panics
    ///
    /// Panics on a null body: the C++ requires one that is not null.
    pub fn set_identifier(&mut self, identifier: i64) {
        self.state_mut().identifier = identifier;
    }

    /// `ContainsPasswordData()`. A null body has none.
    pub fn contains_password_data(&self) -> bool {
        self.state
            .as_ref()
            .is_some_and(|state| state.borrow().contains_password_data)
    }

    /// `SetContainsPasswordData(contains_password_data)`.
    ///
    /// # Panics
    ///
    /// Panics on a null body.
    pub fn set_contains_password_data(&mut self, contains_password_data: bool) {
        self.state_mut().contains_password_data = contains_password_data;
    }

    /// `AppendData(WebData)`: the bytes are copied.
    pub fn append_data(&mut self, data: &[u8]) {
        let mut element = HttpBodyElement::new(HttpBodyElementType::Data);
        element.data = data.to_vec();
        self.append(element);
    }

    /// `AppendFileRange(file_path, file_start, file_length, modification_time)`.
    pub fn append_file_range(
        &mut self,
        file_path: &str,
        file_start: i64,
        file_length: i64,
        modification_time: Option<Time>,
    ) {
        let mut element = HttpBodyElement::new(HttpBodyElementType::File);
        element.file_path = file_path.to_string();
        element.file_start = file_start;
        element.file_length = file_length;
        element.modification_time = modification_time;
        self.append(element);
    }

    /// `AppendBlob(blob)`.
    pub fn append_blob(&mut self, blob: Rc<dyn BlobRemote>) {
        let mut element = HttpBodyElement::new(HttpBodyElementType::Blob);
        element.blob = Some(blob);
        self.append(element);
    }

    /// `AppendDataPipe(data_pipe_getter)`.
    pub fn append_data_pipe(&mut self, data_pipe_getter: Rc<dyn DataPipeGetterRemote>) {
        let mut element = HttpBodyElement::new(HttpBodyElementType::DataPipe);
        element.data_pipe_getter = Some(data_pipe_getter);
        self.append(element);
    }

    /// `ElementAt(index, element)`: a copy of the element at `index`. `None`
    /// at the end of the body, and for a null body.
    pub fn element_at(&self, index: usize) -> Option<HttpBodyElement> {
        self.state
            .as_ref()
            .and_then(|state| state.borrow().elements.get(index).cloned())
    }

    /// Appends to the elements of the body.
    ///
    /// # Panics
    ///
    /// Panics on a null body.
    fn append(&mut self, element: HttpBodyElement) {
        self.state_mut().elements.push(element);
    }

    /// The state of a body that is not null.
    ///
    /// # Panics
    ///
    /// Panics on a null body.
    fn state_mut(&mut self) -> std::cell::RefMut<'_, HttpBodyState> {
        match &self.state {
            Some(state) => state.borrow_mut(),
            None => panic!("the body must be initialized before it is changed"),
        }
    }
}
