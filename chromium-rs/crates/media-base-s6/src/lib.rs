//! Port of files in `media/base` (slice `media-base-s6`).
//!
//! ## Files ported
//!
//! - `media/base/bit_reader.h` and `bit_reader.cc`: [`bit_reader`].
//! - `media/base/container_names.h`: [`container_names`]. The enum and the
//!   constant. `DetermineContainer` is not here, see below.
//! - `media/base/decoder_status.h` and `decoder_status.cc`: [`decoder_status`].
//!   The trace calls of `ScopedDecodeTrace` go to a [`decoder_status::DecodeTraceSink`].
//! - `media/base/audio_decoder.h` and `audio_decoder.cc`: [`audio_decoder`].
//! - `media/base/media_log.h` and `media_log.cc`: [`media_log`], except
//!   `NotifyError`.
//! - `media/base/media_log_events.h` and `media_log_events.cc`:
//!   [`media_log_events`].
//! - `media/base/media_log_properties.h` and `media_log_properties.cc`:
//!   [`media_log_properties`].
//! - `media/base/media_log_type_enforcement.h`: the traits
//!   `MediaLogPropertyTypeSupport` and `MediaLogEventTypeSupport`, in
//!   [`media_log_properties`] and [`media_log_events`].
//! - `media/base/media_serializers.h`: [`media_serializers`], for the types
//!   listed under "Not ported" below.
//! - `media/base/media_util.h` and `media_util.cc`: [`media_util`], except the
//!   tracing and H.264 functions.
//! - `media/base/stream_parser_buffer.h` and `stream_parser_buffer.cc`:
//!   [`stream_parser_buffer`].
//! - `media/base/data_source.h` and `data_source.cc`: [`data_source`].
//! - `media/base/demuxer.h` and `demuxer.cc`: [`demuxer`].
//! - `media/base/demuxer_memory_limit.h`: the constants, in
//!   [`demuxer_memory_limit`].
//!
//! Three files are not fully ported: `media_serializers.h`, `media_log.h` and
//! `media_util.cc`. `PORTED.tsv` names the functions that are missing.
//!
//! ## Not ported
//!
//! - `DetermineContainer`, which is declared in `container_names.h` and
//!   defined in `container_names.cc`. That file is not in this slice.
//! - `MediaTraceIsEnabled` and the other tracing code of `media_util.h`.
//!   Tracing may be left out there. `ScopedDecodeTrace` is ported, with its
//!   trace calls going to a [`decoder_status::DecodeTraceSink`] that the caller
//!   installs per thread. Without a sink nothing is traced.
//! - `IsOpenH264SoftwareEncoderEnabled`, which needs the build flag and the
//!   feature list.
//! - The debug console output of `LogHelper`.
//! - `MediaLog::NotifyError`, because `TypedStatus` does not expose its data.
//! - The `kMediaLogCreated` event, which holds a `base::Time`, and the
//!   `MediaSerializer` of `base::Time`.
//! - `MediaSerializer` for `gfx::Rect`, `gfx::HDRMetadata`, `VideoColorSpace`
//!   and its ID types, `gfx::ColorSpace::RangeID`, `VideoDecoderConfig`, and
//!   `TypedStatus<T>` (`MediaSerializerDebug`). Each needs a serializer that
//!   this slice does not have, or a private field of another crate.
//! - The typed marker of `kVideoTracks` (`std::vector<VideoDecoderConfig>`).
//!   The property name is in [`media_log_properties::MediaLogProperty`]. The
//!   marker waits for the `VideoDecoderConfig` serializer above.
//! - `MediaSerializer<std::unique_ptr<T>>`. Rust has no null `unique_ptr`; an
//!   absent value is `Option`.
//! - `demuxer_memory_limit.h` functions, which are defined in a `.cc` file that
//!   is not in this slice.
//!
//! ## Tests not ported
//!
//! - `container_names_unittest.cc`: it tests `DetermineContainer`, which is not
//!   ported, and reads test data files.
//! - `MockMediaLog` is in `media/test`, not in this slice. The tests use a
//!   recording backend instead.
//!
//! ## Differences from the C++
//!
//! - `BitReader` is generic over [`bit_reader::BitInt`], which the C++ template
//!   takes as `base::bits::UnsignedInteger`. The `bool` overload is
//!   `read_bits_to_bool`.
//! - `BitReader::read_string` appends bytes as they are read, so `out` never
//!   holds more bytes than the stream gave.
//! - `BitReader::read_bits` with more than 64 bits returns false in every
//!   build. The C++ code has undefined behaviour there.
//! - `MediaLog` is not subclassed. A subclass is a [`media_log::MediaLogBackend`]
//!   trait object, which the log is made with. `Clone` is `clone_log`.
//! - The C++ `AddMessage` takes a `std::string`. Here it takes bytes, and a
//!   message that is not UTF-8 is replaced by the same warning as in C++.
//! - `LogHelper` takes the system error code as a number, and adds its text as
//!   `SystemErrorCodeToString` does on Linux.
//! - `base::TimeTicks::Now()` is measured from the first call in the process,
//!   since `chromium-base` has no system clock.
//! - The URL events truncate the bytes of the URL, as C++ does, so the result
//!   is bytes, not text.
//! - `AudioDecoder` callbacks are `Box<dyn FnOnce>` and `Rc<dyn Fn>`. The
//!   `CdmContext` is a marker trait, see [`audio_decoder`].
//! - `DecodeTimestamp::int_div` returns the quotient for finite values, and
//!   the largest or smallest `i64` by sign otherwise, as C++ `IntDiv` does. Two
//!   zeros, or two infinite values, stop the process in C++ and panic here.
//! - `StreamParserBuffer` holds a `DecoderBuffer` and derefs to it. It is an
//!   owned value, not a `scoped_refptr`. The allocator of `CopyFrom` is a
//!   parameter, because the global media client is not here. If the allocator
//!   gives nothing, the data is copied normally.
//! - `StreamParserBuffer::from_external_memory` returns `None` for empty
//!   memory, since `DecoderBuffer` does not take it.
//! - `DataSource::GetMemoryUsage` is [`data_source::data_source_get_memory_usage`].
//! - `Demuxer::Initialize` gets the host as `Rc<RefCell<dyn DemuxerHost>>`,
//!   because the demuxer keeps the host.
//!
pub mod audio_decoder;
pub mod bit_reader;
pub mod container_names;
pub mod data_source;
pub mod decoder_status;
pub mod demuxer;
pub mod demuxer_memory_limit;
pub mod media_log;
pub mod media_log_events;
pub mod media_log_properties;
pub mod media_serializers;
pub mod media_util;
pub mod stream_parser_buffer;

#[cfg(test)]
mod bit_reader_tests;
#[cfg(test)]
mod media_log_tests;
#[cfg(test)]
mod media_serializers_tests;
