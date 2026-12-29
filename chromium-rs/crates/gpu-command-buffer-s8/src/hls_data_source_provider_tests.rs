// Copyright 2024 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `media/filters/hls_data_source_provider_unittest.cc`.

use std::cell::RefCell;
use std::rc::Rc;

use media_base_s6::data_source::CacheMode;
use media_formats_s2::types::ByteRange;
use url_parse_s1::{gurl, Url};
use url_s3::origin::Origin;

use crate::hls_data_source_provider::{HlsDataSourceStream, StreamId, UrlDataSegment};

/// The fake of the C++ test fixture: it makes streams with unique IDs, and
/// records each stream that is released.
struct Fixture {
    next_id: i32,
    released: Rc<RefCell<Vec<StreamId>>>,
}

impl Fixture {
    fn new() -> Self {
        Self {
            next_id: 1,
            released: Rc::new(RefCell::new(Vec::new())),
        }
    }

    fn create_stream(&mut self, range: Option<ByteRange>) -> Box<HlsDataSourceStream> {
        let segment = UrlDataSegment::new(gurl("https://example.com"), range, CacheMode::HitCache);
        self.create_stream_with_segment(segment)
    }

    fn create_stream_with_segment(&mut self, segment: UrlDataSegment) -> Box<HlsDataSourceStream> {
        let stream_id = StreamId::from_unsafe_value(self.next_id);
        self.next_id += 1;
        let released = Rc::clone(&self.released);
        Box::new(HlsDataSourceStream::new(
            stream_id,
            segment,
            Box::new(move || released.borrow_mut().push(stream_id)),
        ))
    }

    /// The streams that were released, in release order.
    fn released_count(&self) -> usize {
        self.released.borrow().len()
    }
}

fn origin(url: &str) -> Origin {
    Origin::create(&Url::default(), &gurl(url))
}

#[test]
fn test_new_stream_has_properties() {
    let mut fixture = Fixture::new();
    {
        let mut stream = fixture.create_stream(None);
        assert_eq!(stream.read_position(), 0);
        assert_eq!(stream.buffer_size(), 0);
        assert_eq!(stream.max_read_position(), None);
        assert!(stream.can_read_more());
        assert!(stream.requires_init());
        let (uri, _, _, _) = stream.get_segment_info();
        assert_eq!(uri, gurl("https://example.com"));
        assert!(!stream.requires_init());
    }
    {
        let mut capped = fixture.create_stream(ByteRange::validate(10, 20));
        assert_eq!(capped.read_position(), 0);
        assert_eq!(capped.buffer_size(), 0);
        assert_eq!(capped.max_read_position(), None);
        assert!(capped.can_read_more());
        assert!(capped.requires_init());
        let (uri, _, _, _) = capped.get_segment_info();
        assert_eq!(uri, gurl("https://example.com"));
        assert!(!capped.requires_init());
    }
    assert_eq!(fixture.released_count(), 2);
}

#[test]
fn test_writes_and_clears() {
    let mut fixture = Fixture::new();
    let mut stream = fixture.create_stream(None);
    assert_eq!(stream.lock_stream_for_writing(10).len(), 10);
    assert_eq!(stream.read_position(), 0);
    assert_eq!(stream.buffer_size(), 10);
    assert_eq!(stream.max_read_position(), None);
    assert!(stream.can_read_more());

    // No changes, because no write.
    stream.unlock_stream_post_write(0, false);
    assert_eq!(stream.lock_stream_for_writing(10).len(), 10);
    assert_eq!(stream.read_position(), 0);
    assert_eq!(stream.buffer_size(), 10);
    assert_eq!(stream.max_read_position(), None);
    assert!(stream.can_read_more());

    stream.unlock_stream_post_write(10, false);
    assert_eq!(stream.read_position(), 10);
    assert_eq!(stream.buffer_size(), 10);
    assert_eq!(stream.max_read_position(), None);
    assert!(stream.can_read_more());

    stream.lock_stream_for_writing(10);
    assert_eq!(stream.read_position(), 10);
    assert_eq!(stream.buffer_size(), 20);
    assert_eq!(stream.max_read_position(), None);
    assert!(stream.can_read_more());

    stream.unlock_stream_post_write(10, false);
    stream.clear();
    assert_eq!(stream.read_position(), 20);
    assert_eq!(stream.buffer_size(), 0);
    assert_eq!(stream.max_read_position(), None);
    assert!(stream.can_read_more());
}

#[test]
fn prepend_init_stream_with_data() {
    let mut fixture = Fixture::new();
    let mut stream = fixture.create_stream(None);
    let mut init_stream = fixture.create_stream(None);

    // Add data to init_stream.
    let init_span = init_stream.lock_stream_for_writing(5);
    for (i, byte) in init_span.iter_mut().enumerate() {
        *byte = (i + 1) as u8;
    }
    init_stream.unlock_stream_post_write(5, false);

    // Add data to the main stream.
    let main_span = stream.lock_stream_for_writing(5);
    for (i, byte) in main_span.iter_mut().enumerate() {
        *byte = (i + 10) as u8;
    }
    stream.unlock_stream_post_write(5, false);

    // Set the security metadata.
    let init_meta = sql_s2::security_metadata::SecurityMetadata {
        would_taint_origin: true,
        response_origins: [origin("https://init.com")].into_iter().collect(),
        ..Default::default()
    };
    init_stream.set_security_info_for_testing(init_meta);
    let main_meta = sql_s2::security_metadata::SecurityMetadata {
        would_taint_origin: false,
        response_origins: [origin("https://main.com")].into_iter().collect(),
        ..Default::default()
    };
    stream.set_security_info_for_testing(main_meta);

    stream.prepend_init_stream(init_stream);

    // The data is prepended.
    assert_eq!(stream.buffer_size(), 10);
    let data = stream.data();
    assert_eq!(data[0], 1);
    assert_eq!(data[4], 5);
    assert_eq!(data[5], 10);
    assert_eq!(data[9], 14);

    // The security metadata is merged.
    assert!(stream.security_info().would_taint_origin);
    assert_eq!(stream.security_info().response_origins.len(), 2);
    assert!(stream
        .security_info()
        .response_origins
        .contains(&origin("https://init.com")));
    assert!(stream
        .security_info()
        .response_origins
        .contains(&origin("https://main.com")));
    drop(stream);
    assert_eq!(fixture.released_count(), 2);
}

#[test]
fn prepend_init_stream_empty() {
    let mut fixture = Fixture::new();
    let mut stream = fixture.create_stream(None);

    // Add data to the main stream.
    let main_span = stream.lock_stream_for_writing(5);
    for (i, byte) in main_span.iter_mut().enumerate() {
        *byte = (i + 10) as u8;
    }
    stream.unlock_stream_post_write(5, false);

    // The init stream is empty, but it has security metadata.
    let mut init_stream = fixture.create_stream(None);
    let init_meta = sql_s2::security_metadata::SecurityMetadata {
        would_taint_origin: true,
        response_origins: [origin("https://init.com")].into_iter().collect(),
        ..Default::default()
    };
    init_stream.set_security_info_for_testing(init_meta);
    let main_meta = sql_s2::security_metadata::SecurityMetadata {
        would_taint_origin: false,
        response_origins: [origin("https://main.com")].into_iter().collect(),
        ..Default::default()
    };
    stream.set_security_info_for_testing(main_meta);

    stream.prepend_init_stream(init_stream);

    // The data is not prepended, so the stream keeps its size.
    assert_eq!(stream.buffer_size(), 5);
    let data = stream.data();
    assert_eq!(data[0], 10);
    assert_eq!(data[4], 14);

    // The security metadata is merged anyway.
    assert!(stream.security_info().would_taint_origin);
    assert_eq!(stream.security_info().response_origins.len(), 2);
    assert!(stream
        .security_info()
        .response_origins
        .contains(&origin("https://init.com")));
    assert!(stream
        .security_info()
        .response_origins
        .contains(&origin("https://main.com")));
    drop(stream);
    assert_eq!(fixture.released_count(), 2);
}

#[test]
fn unlock_at_end_of_stream_resizes_the_buffer_as_the_cpp_does() {
    let mut fixture = Fixture::new();
    let mut stream = fixture.create_stream(None);
    assert_eq!(stream.lock_stream_for_writing(4).len(), 4);
    // More bytes are reported than the locked span holds: the C++ resizes the
    // buffer to the write index, so the buffer ends up as long as the write.
    stream.unlock_stream_post_write(6, true);
    assert_eq!(stream.buffer_size(), 6);
    assert_eq!(stream.read_position(), 6);
    assert!(!stream.can_read_more());
}
