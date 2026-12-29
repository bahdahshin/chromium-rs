// Copyright 2016 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `services/data_decoder/data_decoder_service.h` and
//! `data_decoder_service.cc`: [`DataDecoderService`], the in-process Data
//! Decoder service that binds an XML parser and a gzipper for each receiver.
//!
//! The C++ service binds `XmlParser` and `Gzipper` objects that it creates. The
//! libxml reader and the zlib library are not in any crate, so the caller
//! supplies their factories: [`NewXmlReader`] and the `ZlibBackend` of
//! `services-data-decoder-s1`. The image decoder is not supported on
//! non-Blink platforms, where the C++ `LOG(FATAL)`s, so it is a panic here.

use std::rc::{Rc, Weak};

use chromium_mojom::bindings::{PendingReceiver, ReceiverSet};
use chromium_mojom::services::data_decoder::public::mojom::data_decoder_service::DataDecoderService as DataDecoderServiceMojom;
use chromium_mojom::services::data_decoder::public::mojom::gzipper::Gzipper as GzipperMojom;
use chromium_mojom::services::data_decoder::public::mojom::image_decoder::ImageDecoder;
use chromium_mojom::services::data_decoder::public::mojom::xml_parser::XmlParser as XmlParserMojom;
use services_data_decoder_s1::gzipper::{Gzipper, ZlibBackend};
use services_data_decoder_s1::xml_parser::{XmlParser, XmlReader};

/// Creates the libxml reader that each XML parse uses. The caller supplies it,
/// since libxml is not in any crate.
pub type NewXmlReader = Rc<dyn Fn() -> Box<dyn XmlReader>>;

/// `data_decoder::DataDecoderService`: the service that the in-process Data
/// Decoder uses. Each receiver that it binds gets its own `XmlParser` or
/// `Gzipper`, which lives until the receiver disconnects.
///
/// The C++ class keeps its receivers in a `mojo::ReceiverSet`, with the service
/// as the target. Here each receiver's target holds the service weakly, so the
/// service does not own itself through its receivers.
pub struct DataDecoderService<Z: ZlibBackend + 'static> {
    new_xml_reader: NewXmlReader,
    new_zlib: Rc<dyn Fn() -> Z>,
    /// `receivers_`: the receivers of the service itself.
    receivers: ReceiverSet<dyn DataDecoderServiceMojom>,
    /// The XML parsers that were bound. `MakeSelfOwnedReceiver` in the C++ keeps
    /// each one alive as long as its pipe.
    xml_parsers: ReceiverSet<dyn XmlParserMojom>,
    /// The gzippers that were bound, kept alive in the same way.
    gzippers: ReceiverSet<dyn GzipperMojom>,
}

/// The target of a receiver of the service. It holds the service weakly, so a
/// dropped service is not kept alive by its own receivers.
struct WeakService<Z: ZlibBackend + 'static>(Weak<DataDecoderService<Z>>);

impl<Z: ZlibBackend + 'static> DataDecoderServiceMojom for WeakService<Z> {
    fn bind_image_decoder(&self, receiver: PendingReceiver<dyn ImageDecoder>) {
        if let Some(service) = self.0.upgrade() {
            DataDecoderServiceMojom::bind_image_decoder(service.as_ref(), receiver);
        }
    }

    fn bind_xml_parser(&self, receiver: PendingReceiver<dyn XmlParserMojom>) {
        if let Some(service) = self.0.upgrade() {
            DataDecoderServiceMojom::bind_xml_parser(service.as_ref(), receiver);
        }
    }

    fn bind_gzipper(&self, receiver: PendingReceiver<dyn GzipperMojom>) {
        if let Some(service) = self.0.upgrade() {
            DataDecoderServiceMojom::bind_gzipper(service.as_ref(), receiver);
        }
    }
}

impl<Z: ZlibBackend + 'static> DataDecoderService<Z> {
    /// `DataDecoderService()`: a service with no receivers yet. It is shared
    /// through the returned `Rc`, which the receivers hold weakly.
    pub fn new(new_xml_reader: NewXmlReader, new_zlib: Rc<dyn Fn() -> Z>) -> Rc<Self> {
        Rc::new(Self {
            new_xml_reader,
            new_zlib,
            receivers: ReceiverSet::default(),
            xml_parsers: ReceiverSet::default(),
            gzippers: ReceiverSet::default(),
        })
    }

    /// `BindReceiver(receiver)`: binds `receiver` to this service. The C++
    /// constructor that takes a receiver is `new` followed by this call.
    pub fn bind_receiver(self: &Rc<Self>, receiver: PendingReceiver<dyn DataDecoderServiceMojom>) {
        self.receivers
            .add(Rc::new(WeakService(Rc::downgrade(self))), receiver);
    }
}

impl<Z: ZlibBackend + 'static> DataDecoderServiceMojom for DataDecoderService<Z> {
    /// `BindImageDecoder(receiver)`.
    ///
    /// # Panics
    ///
    /// Always. The C++ `LOG(FATAL)`s on platforms without Blink, where the image
    /// decoder is not available.
    fn bind_image_decoder(&self, _receiver: PendingReceiver<dyn ImageDecoder>) {
        panic!("ImageDecoder not supported on non-Blink platforms.");
    }

    /// `BindXmlParser(receiver)`: binds a new `XmlParser` to `receiver`.
    fn bind_xml_parser(&self, receiver: PendingReceiver<dyn XmlParserMojom>) {
        let new_reader = self.new_xml_reader.clone();
        let parser = XmlParser::new(Box::new(move || (*new_reader)()));
        self.xml_parsers.add(Rc::new(parser), receiver);
    }

    /// `BindGzipper(receiver)`: binds a new `Gzipper` to `receiver`.
    fn bind_gzipper(&self, receiver: PendingReceiver<dyn GzipperMojom>) {
        let zlib = (*self.new_zlib)();
        self.gzippers.add(Rc::new(Gzipper::new(zlib)), receiver);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use chromium_base::task::TaskQueue;
    use chromium_mojom::bindings::pipe;
    use chromium_mojom::services::data_decoder::public::mojom::xml_parser::XmlParser_WhitespaceBehavior;
    use std::cell::RefCell;
    use std::collections::BTreeMap;

    /// A reader for a libxml that is not there. Every document fails to load.
    struct UnavailableReader;

    impl XmlReader for UnavailableReader {
        fn load(&mut self, _xml: &str) -> bool {
            false
        }
        fn read(&mut self) -> bool {
            false
        }
        fn is_closing_element(&self) -> bool {
            false
        }
        fn is_element(&self) -> bool {
            false
        }
        fn is_empty_element(&self) -> bool {
            false
        }
        fn node_full_name(&self) -> String {
            String::new()
        }
        fn get_text_if_text_element(&self) -> Option<Vec<u8>> {
            None
        }
        fn get_text_if_cdata_element(&self) -> Option<Vec<u8>> {
            None
        }
        fn get_text_if_significant_whitespace_element(&self) -> Option<String> {
            None
        }
        fn get_all_declared_namespaces(&self) -> Option<BTreeMap<String, String>> {
            None
        }
        fn get_all_node_attributes(&self) -> Option<BTreeMap<String, String>> {
            None
        }
        fn errors(&self) -> &str {
            "libxml is not available"
        }
    }

    /// The zlib stand-in. Compression reverses the data, so that a reply can be
    /// told from the input.
    struct ReversingZlib;

    impl ZlibBackend for ReversingZlib {
        fn compress_raw(&self, data: &[u8]) -> Option<Vec<u8>> {
            Some(data.iter().rev().copied().collect())
        }
        fn uncompress_raw(&self, _data: &[u8], _max_size: usize) -> Option<Vec<u8>> {
            None
        }
        fn gzip_compress(&self, _data: &[u8]) -> Option<Vec<u8>> {
            None
        }
        fn gzip_uncompressed_size(&self, _data: &[u8]) -> usize {
            0
        }
        fn gzip_uncompress(&self, _data: &[u8], _expected_size: usize) -> Option<Vec<u8>> {
            None
        }
    }

    fn new_service() -> Rc<DataDecoderService<ReversingZlib>> {
        let new_reader: NewXmlReader = Rc::new(|| Box::new(UnavailableReader));
        DataDecoderService::new(new_reader, Rc::new(|| ReversingZlib))
    }

    type Reply<T> = Rc<RefCell<Option<T>>>;

    #[test]
    fn a_bound_xml_parser_reports_a_failed_load() {
        let queue = TaskQueue::default();
        let service = new_service();
        let (pending, receiver) = pipe::<dyn XmlParserMojom>(&queue);
        service.bind_xml_parser(receiver);
        let remote = pending.bind();

        let reply: Reply<(Option<chromium_base::value::Value>, Option<String>)> =
            Rc::new(RefCell::new(None));
        let out = reply.clone();
        remote.call(move |parser| {
            parser.parse(
                "<hello/>".to_string(),
                XmlParser_WhitespaceBehavior::kIgnore,
                Box::new(move |value, error| *out.borrow_mut() = Some((value, error))),
            );
        });
        queue.run_until_idle();

        let result = reply.borrow_mut().take();
        assert_eq!(
            result,
            Some((
                None,
                Some("Invalid XML: failed to load: libxml is not available".to_string())
            ))
        );
    }

    #[test]
    fn a_bound_gzipper_deflates_through_the_zlib_backend() {
        let queue = TaskQueue::default();
        let service = new_service();
        let (pending, receiver) = pipe::<dyn GzipperMojom>(&queue);
        service.bind_gzipper(receiver);
        let remote = pending.bind();

        let reply: Reply<Option<Vec<u8>>> = Rc::new(RefCell::new(None));
        let out = reply.clone();
        remote.call(move |gzipper| {
            gzipper.deflate(
                b"abc".to_vec(),
                Box::new(move |data| *out.borrow_mut() = Some(data)),
            );
        });
        queue.run_until_idle();

        assert_eq!(reply.borrow_mut().take(), Some(Some(b"cba".to_vec())));
    }

    #[test]
    fn a_receiver_bound_to_the_service_binds_its_gzipper() {
        let queue = TaskQueue::default();
        let service = new_service();
        let (pending, receiver) = pipe::<dyn DataDecoderServiceMojom>(&queue);
        service.bind_receiver(receiver);
        let remote = pending.bind();

        let (gzipper_pending, gzipper_receiver) = pipe::<dyn GzipperMojom>(&queue);
        remote.call(move |service| service.bind_gzipper(gzipper_receiver));
        let gzipper = gzipper_pending.bind();

        let reply: Reply<Option<Vec<u8>>> = Rc::new(RefCell::new(None));
        let out = reply.clone();
        gzipper.call(move |gzipper| {
            gzipper.deflate(
                b"xyz".to_vec(),
                Box::new(move |data| *out.borrow_mut() = Some(data)),
            );
        });
        queue.run_until_idle();

        assert_eq!(reply.borrow_mut().take(), Some(Some(b"zyx".to_vec())));
    }

    #[test]
    #[should_panic(expected = "ImageDecoder not supported on non-Blink platforms.")]
    fn image_decoders_are_not_supported() {
        let queue = TaskQueue::default();
        let service = new_service();
        let (_pending, receiver) = pipe::<
            dyn chromium_mojom::services::data_decoder::public::mojom::image_decoder::ImageDecoder,
        >(&queue);
        service.bind_image_decoder(receiver);
    }
}
