// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `media/base/data_source.h` and `data_source.cc`.
//!
//! [`DataSourceInfo`] and [`DataSource`] are the interfaces of a source of
//! media bytes. Each C++ method with a default has a default here, and
//! `DataSource::GetMemoryUsage` is [`data_source_get_memory_usage`]: a
//! `DataSourceInfo` impl calls it, since Rust has no virtual call to a
//! supertrait default.
//!
//! The C++ `GURL` is `url_s2::gurl::GURL`.

use std::rc::Rc;
use url_s2::gurl::GURL;

/// `DataSource::kReadError`: the read failed.
pub const READ_ERROR: i32 = -1;
/// `DataSource::kAborted`: the read was aborted.
pub const ABORTED: i32 = -2;

/// `DataSource::ReadCB`. It is called with the number of bytes read, or
/// [`READ_ERROR`].
pub type ReadCb = Box<dyn FnOnce(i32)>;

/// `DataSource::DataSourceCb`. It is called with the new data source.
pub type DataSourceCb = Box<dyn FnOnce(Box<dyn DataSource>)>;

/// `DataSource::EventCb`. It is called with the data source that the event is
/// about.
pub type EventCb = Rc<dyn Fn(&dyn DataSource)>;

/// `DataSource::RangeMode`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum RangeMode {
    RangeRequest,
    FullRequest,
}

/// `DataSource::CacheMode`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum CacheMode {
    BypassCache,
    HitCache,
}

/// `DataSource::EncodingMode`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum EncodingMode {
    Identity,
    AllowGzip,
}

/// `DataSource::CorsMode`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum CorsMode {
    Default,
    RequireCors,
}

/// `DataSource::Preload`: a hint on how much to load and buffer, as in the
/// HTML spec.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Preload {
    None,
    Metadata,
    Auto,
}

/// `media::DataSourceInfo`: what a data source reports about itself.
pub trait DataSourceInfo {
    /// The total memory size used. See [`data_source_get_memory_usage`].
    fn get_memory_usage(&mut self) -> i64;

    /// True if the source may taint the origin. Sources that make requests
    /// must keep this accurate for cross-origin resources.
    fn would_taint_origin(&self) -> bool;

    /// True if the source streams. In this case seeking is not possible.
    fn is_streaming(&self) -> bool;
}

/// `media::DataSource`: a source of media bytes.
pub trait DataSource: DataSourceInfo {
    /// Reads `data.len()` bytes from `position` into `data`. When the read is
    /// done or failed, `read_cb` is called with the number of bytes read, or
    /// [`READ_ERROR`].
    fn read(&mut self, position: i64, data: &mut [u8], read_cb: ReadCb);

    /// Stops the source. After this, every read returns an error. The source
    /// must not be used after this, and it should be dropped soon after.
    fn stop(&mut self);

    /// Like [`DataSource::stop`], but only the current reads are aborted, and
    /// future reads still work.
    fn abort(&mut self);

    /// The file size, or `None` if it cannot be retrieved. The C++ method
    /// returns a bool and an out parameter.
    #[must_use]
    fn get_size(&mut self) -> Option<i64>;

    /// Tells the source the bitrate of the media. A `bitrate` of 0 or less is
    /// invalid and is ignored.
    fn set_bitrate(&mut self, bitrate: i32);

    /// True if no HTTP response so far has failed the timing allow origin
    /// check. The source defers to its multi-buffer, if it has one.
    fn passed_timing_allow_origin_check(&mut self) -> bool;

    /// Assumes that the source is fully buffered. The default is true.
    fn assume_fully_buffered(&self) -> bool {
        true
    }

    /// Adjusts the buffering algorithm, if there is one, to `preload`. The
    /// default does nothing.
    fn set_preload(&mut self, preload: Preload) {
        let _ = preload;
    }

    /// True if the source was part of a web redirect. The default is false.
    fn did_redirect(&self) -> bool {
        false
    }

    /// The URL of the source, if any, after redirects. The default is an empty
    /// URL.
    fn get_url_after_redirects(&self) -> GURL {
        GURL::default()
    }

    /// The final URL that data was loaded from. A service worker may have
    /// replaced the request, so this can differ from
    /// [`DataSource::get_url_after_redirects`].
    fn get_url_data_origin(&self) -> GURL {
        self.get_url_after_redirects()
    }

    /// True if the source loaded an opaque cross-origin response that a
    /// redirect or a service worker substituted. The default is false.
    fn has_opaque_service_worker_substitution(&self) -> bool {
        false
    }

    /// Stops any speculative loading. Active and future reads are not stopped.
    /// `on_media_is_playing` or `on_media_playback_rate_changed` with a rate
    /// above 0 resets this. The default does nothing.
    fn stop_preloading(&mut self) {}

    /// Tells the source the playback rate. The default does nothing.
    fn on_media_playback_rate_changed(&mut self, playback_rate: f64) {
        let _ = playback_rate;
    }

    /// Tells the source that media is playing. The default does nothing.
    fn on_media_is_playing(&mut self) {}
}

/// `DataSource::GetMemoryUsage()`: the size of the source, or 0 if the size
/// is not known. A `DataSourceInfo` impl for a data source calls this.
pub fn data_source_get_memory_usage<D: DataSource + ?Sized>(data_source: &mut D) -> i64 {
    data_source.get_size().unwrap_or(0)
}
