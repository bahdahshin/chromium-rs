// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `pdf/loader/document_loader.h`: the interface of the loader that
//! gets the PDF in byte ranges. There is no `.cc` for this header in the slice,
//! so the port is the traits [`DocumentLoader`] and [`DocumentLoaderClient`].

use crate::url_loader_wrapper::URLLoaderWrapper;

/// `DocumentLoader::Client`: the callbacks that the loader gives to its owner.
pub trait DocumentLoaderClient {
    /// `CreateURLLoader()`: creates a new loader, based on the settings of the
    /// client.
    fn create_url_loader(&mut self) -> Box<dyn URLLoaderWrapper>;

    /// `OnPendingRequestComplete()`: all the outstanding requests are complete.
    fn on_pending_request_complete(&mut self);

    /// `OnNewDataReceived()`: new data is available.
    fn on_new_data_received(&mut self);

    /// `OnDocumentComplete()`: the document is fully loaded.
    fn on_document_complete(&mut self);

    /// `OnDocumentCanceled()`: the loading of the document was canceled.
    fn on_document_canceled(&mut self);
}

/// `chrome_pdf::DocumentLoader`: loads the document in byte ranges.
pub trait DocumentLoader {
    /// `Init(loader, url)`: starts with `loader` for `url`. Returns `true` on
    /// success.
    fn init(&mut self, loader: Box<dyn URLLoaderWrapper>, url: &str) -> bool;

    /// `GetBlock(position, buf)`: writes the data at offset `position` into
    /// `buf`. Returns `true` when successful.
    fn get_block(&self, position: u32, buf: &mut [u8]) -> bool;

    /// `IsDataAvailable(position, size)`: whether the data is available.
    fn is_data_available(&self, position: u32, size: u32) -> bool;

    /// `RequestData(position, size)`: requests the data.
    fn request_data(&mut self, position: u32, size: u32);

    /// `IsDocumentComplete()`.
    fn is_document_complete(&self) -> bool;

    /// `GetDocumentSize()`.
    fn get_document_size(&self) -> u32;

    /// `BytesReceived()`.
    fn bytes_received(&self) -> u32;

    /// `ClearPendingRequests()`: clears the requests that are in the queue.
    fn clear_pending_requests(&mut self);

    /// `GetFileNameFromContentDisposition()`: the file name of the
    /// `Content-Disposition` header, if any. The name is kept as bytes.
    fn get_file_name_from_content_disposition(&self) -> Vec<u8>;
}
