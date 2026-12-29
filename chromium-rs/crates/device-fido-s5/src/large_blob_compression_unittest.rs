// Copyright 2020 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `device/fido/large_blob_compression_unittest.cc`, except
//! `CrossImplementationInterop`, which needs zlib.
//!
//! The C++ tests use zlib. This port uses [`StoredCompression`], a stand-in
//! format with a 4-byte length prefix. It is enough to test the logic of this
//! crate (the metrics and the failure paths), but not zlib's bit stream.

use std::cell::RefCell;
use std::rc::Rc;

use chromium_base::task::TaskQueue;
use chromium_mojom::bindings::{PendingReceiver, Receiver};
use chromium_mojom::services::data_decoder::public::mojom::data_decoder_service::DataDecoderService;
use chromium_mojom::services::data_decoder::public::mojom::gzipper::Gzipper;
use chromium_mojom::services::data_decoder::public::mojom::image_decoder::ImageDecoder;
use chromium_mojom::services::data_decoder::public::mojom::xml_parser::XmlParser;
use services_device_s3::data_decoder::{set_in_process_service, DataDecoder};

use crate::large_blob::LargeBlob;
use crate::large_blob_compression::{
    clear_uma_histograms, deflate_large_blob_sync, deflate_large_blob_with_data_decoder,
    inflate_large_blob_sync, inflate_large_blob_with_data_decoder, uma_histograms, Compression,
};

/// A stand-in for DEFLATE: the data with its length in front. Inflation fails
/// if the length does not match the data or is over the limit.
struct StoredCompression;

impl Compression for StoredCompression {
    fn deflate(&self, data: &[u8]) -> Option<Vec<u8>> {
        let mut out = u32::try_from(data.len()).ok()?.to_le_bytes().to_vec();
        out.extend_from_slice(data);
        Some(out)
    }

    fn inflate(&self, data: &[u8], max_uncompressed_size: usize) -> Option<Vec<u8>> {
        let (length, rest) = data.split_first_chunk::<4>()?;
        let length = usize::try_from(u32::from_le_bytes(*length)).ok()?;
        if rest.len() != length || length > max_uncompressed_size {
            return None;
        }
        Some(rest.to_vec())
    }
}

/// The `Gzipper` of the in-process Data Decoder service in these tests. It
/// uses [`StoredCompression`] in place of zlib. Only `deflate` and `inflate`
/// are used by this crate, so the other two calls are not expected.
struct StoredGzipper;

impl Gzipper for StoredGzipper {
    fn deflate(&self, data: Vec<u8>, callback: Box<dyn FnOnce(Option<Vec<u8>>)>) {
        callback(StoredCompression.deflate(&data));
    }

    fn inflate(
        &self,
        data: Vec<u8>,
        max_uncompressed_size: u64,
        callback: Box<dyn FnOnce(Option<Vec<u8>>)>,
    ) {
        let Ok(max_uncompressed_size) = usize::try_from(max_uncompressed_size) else {
            callback(None);
            return;
        };
        callback(StoredCompression.inflate(&data, max_uncompressed_size));
    }

    fn compress(&self, _data: Vec<u8>, _callback: Box<dyn FnOnce(Option<Vec<u8>>)>) {
        panic!("compress is not used by these tests");
    }

    fn uncompress(&self, _compressed_data: Vec<u8>, _callback: Box<dyn FnOnce(Option<Vec<u8>>)>) {
        panic!("uncompress is not used by these tests");
    }
}

/// The in-process Data Decoder service of these tests. It binds the gzipper
/// and keeps its receivers. The image decoder and the XML parser are not used.
#[derive(Default)]
struct StoredService {
    gzippers: RefCell<Vec<Receiver<dyn Gzipper>>>,
}

impl DataDecoderService for StoredService {
    fn bind_image_decoder(&self, receiver: PendingReceiver<dyn ImageDecoder>) {
        drop(receiver);
    }

    fn bind_xml_parser(&self, receiver: PendingReceiver<dyn XmlParser>) {
        drop(receiver);
    }

    fn bind_gzipper(&self, receiver: PendingReceiver<dyn Gzipper>) {
        self.gzippers
            .borrow_mut()
            .push(receiver.bind(Rc::new(StoredGzipper)));
    }
}

/// Installs a fresh in-process service for the calling thread, and returns a
/// queue for the data decoder to run on.
fn install_stored_service() -> TaskQueue {
    let service: Rc<dyn DataDecoderService> = Rc::new(StoredService::default());
    set_in_process_service(Some(service));
    TaskQueue::default()
}

/// The result that a callback stored. The outer `None` means the callback did
/// not run.
type Output = Rc<RefCell<Option<Option<Vec<u8>>>>>;

/// The callback that the data decoder calls with the result.
type OutputCallback = Box<dyn FnOnce(Option<Vec<u8>>)>;

/// A callback that stores its result in the returned slot.
fn output_slot() -> (Output, OutputCallback) {
    let slot: Output = Rc::new(RefCell::new(None));
    let out = Rc::clone(&slot);
    (
        slot,
        Box::new(move |result| *out.borrow_mut() = Some(result)),
    )
}

/// `LargeBlobCompressionTest.SyncDeflateAndInflateRoundTrip`.
#[test]
fn sync_deflate_and_inflate_round_trip() {
    clear_uma_histograms();
    let input = b"hello world".to_vec();
    let compressed = deflate_large_blob_sync(&StoredCompression, &input);
    let compressed = compressed.expect("deflate failed");
    assert!(!compressed.is_empty());
    let uncompressed = inflate_large_blob_sync(
        &StoredCompression,
        &LargeBlob::new(compressed, input.len() as u64),
    );
    assert_eq!(uncompressed, Some(input.clone()));

    let histograms = uma_histograms();
    assert_eq!(
        histograms.samples("WebAuthentication.LargeBlob.Deflate.Success"),
        vec![1]
    );
    assert_eq!(
        histograms.total("WebAuthentication.LargeBlob.Deflate.Time"),
        1
    );
    assert_eq!(
        histograms.samples("WebAuthentication.LargeBlob.Deflate.InputSize"),
        vec![input.len() as i64]
    );
    assert_eq!(
        histograms.samples("WebAuthentication.LargeBlob.Inflate.Success"),
        vec![1]
    );
    assert_eq!(
        histograms.total("WebAuthentication.LargeBlob.Inflate.Time"),
        1
    );
    assert_eq!(
        histograms.samples("WebAuthentication.LargeBlob.Inflate.OutputSize"),
        vec![input.len() as i64]
    );
}

/// `LargeBlobCompressionTest.SyncEmptyBlobRoundTrip`.
#[test]
fn sync_empty_blob_round_trip() {
    clear_uma_histograms();
    let compressed = deflate_large_blob_sync(&StoredCompression, &[]);
    let compressed = compressed.expect("deflate failed");
    let uncompressed = inflate_large_blob_sync(&StoredCompression, &LargeBlob::new(compressed, 0));
    assert_eq!(uncompressed, Some(Vec::new()));

    let histograms = uma_histograms();
    assert_eq!(
        histograms.samples("WebAuthentication.LargeBlob.Deflate.InputSize"),
        vec![0]
    );
    assert_eq!(
        histograms.samples("WebAuthentication.LargeBlob.Inflate.Success"),
        vec![1]
    );
    assert_eq!(
        histograms.samples("WebAuthentication.LargeBlob.Inflate.OutputSize"),
        vec![0]
    );
}

/// `LargeBlobCompressionTest.SyncInflateInvalidData`.
#[test]
fn sync_inflate_invalid_data() {
    clear_uma_histograms();
    let invalid = LargeBlob::new(vec![0xff, 0xff, 0xff, 0xff], 16);
    assert!(inflate_large_blob_sync(&StoredCompression, &invalid).is_none());

    let histograms = uma_histograms();
    assert_eq!(
        histograms.samples("WebAuthentication.LargeBlob.Inflate.Success"),
        vec![0]
    );
    assert_eq!(
        histograms.total("WebAuthentication.LargeBlob.Inflate.Time"),
        1
    );
    assert_eq!(
        histograms.total("WebAuthentication.LargeBlob.Inflate.OutputSize"),
        0
    );
}

/// `LargeBlobCompressionTest.DataDecoderDeflateAndInflateRoundTrip`.
#[test]
fn data_decoder_deflate_and_inflate_round_trip() {
    clear_uma_histograms();
    let queue = install_stored_service();
    let data_decoder = DataDecoder::new(queue.clone());
    let input = b"data_decoder".to_vec();

    let (compressed_slot, compressed_callback) = output_slot();
    deflate_large_blob_with_data_decoder(&input, &data_decoder, compressed_callback);
    queue.run_until_idle();
    let compressed = compressed_slot.borrow_mut().take().flatten();
    let compressed = compressed.expect("deflate failed");

    let (uncompressed_slot, uncompressed_callback) = output_slot();
    inflate_large_blob_with_data_decoder(
        &LargeBlob::new(compressed, input.len() as u64),
        &data_decoder,
        uncompressed_callback,
    );
    queue.run_until_idle();
    assert_eq!(
        uncompressed_slot.borrow_mut().take(),
        Some(Some(input.clone()))
    );
    set_in_process_service(None);

    let histograms = uma_histograms();
    assert_eq!(
        histograms.samples("WebAuthentication.LargeBlob.Deflate.Success"),
        vec![1]
    );
    assert_eq!(
        histograms.total("WebAuthentication.LargeBlob.Deflate.Time"),
        1
    );
    assert_eq!(
        histograms.samples("WebAuthentication.LargeBlob.Deflate.InputSize"),
        vec![input.len() as i64]
    );
    assert_eq!(
        histograms.samples("WebAuthentication.LargeBlob.Inflate.Success"),
        vec![1]
    );
    assert_eq!(
        histograms.total("WebAuthentication.LargeBlob.Inflate.Time"),
        1
    );
    assert_eq!(
        histograms.samples("WebAuthentication.LargeBlob.Inflate.OutputSize"),
        vec![input.len() as i64]
    );
}

/// `LargeBlobCompressionTest.DataDecoderInflateInvalidData`.
#[test]
fn data_decoder_inflate_invalid_data() {
    clear_uma_histograms();
    let queue = install_stored_service();
    let data_decoder = DataDecoder::new(queue.clone());
    let invalid = LargeBlob::new(vec![0xff, 0xff, 0xff, 0xff], 16);

    let (slot, callback) = output_slot();
    inflate_large_blob_with_data_decoder(&invalid, &data_decoder, callback);
    queue.run_until_idle();
    assert_eq!(slot.borrow_mut().take(), Some(None));
    set_in_process_service(None);

    let histograms = uma_histograms();
    assert_eq!(
        histograms.samples("WebAuthentication.LargeBlob.Inflate.Success"),
        vec![0]
    );
    assert_eq!(
        histograms.total("WebAuthentication.LargeBlob.Inflate.Time"),
        1
    );
    assert_eq!(
        histograms.total("WebAuthentication.LargeBlob.Inflate.OutputSize"),
        0
    );
}
