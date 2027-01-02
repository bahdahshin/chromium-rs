// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Rust port of files from Chromium's `media/base`, and of the other files of
//! slice `media-base-s16`.
//!
//! ## State
//!
//! This crate has been accepted. Files with missing rows in `PORTED.tsv` do
//! not count as ported.
//!
//! ## Files ported
//!
//! - `media/base/callback_holder.h`
//! - `media/base/audio_buffer_queue.h` and `.cc`
//! - `media/base/renderer_client.h` and `.cc`
//! - `media/base/audio_limiter.h` and `.cc`
//! - `media/base/limiting_audio_queue.h` and `.cc`
//! - `media/base/metadata_track.h` and `.cc`
//! - `media/base/video_thumbnail_decoder.h` and `.cc`
//! - `media/gfx/resource_sync_token_client.h` and `.cc`
//! - `media/gfx/video_overlay_factory.h` and `.cc`
//! - `media/webrtc/voice_isolation/buffered_voice_isolation.h` and `.cc`
//! - `gpu/ipc/common/context_result_mojom_traits.h`,
//!   `context_type_mojom_traits.h`, `scheduling_priority_mojom_traits.h`,
//!   `shared_image_pool_id_mojom_traits.h` and `.cc`, and
//!   `sync_token_mojom_traits.h`
//! - `gpu/vulkan/vulkan_crash_keys.h` and `.cc`
//! - `third_party/blink/renderer/modules/xr/xr_velocity.h` and `.cc`
//! - `third_party/blink/renderer/platform/graphics/predefined_color_space.h`
//!   and `.cc`
//! - `third_party/blink/renderer/platform/peerconnection/
//!   rtc_video_encoder_media_log.h` and `.cc`
//! - `media/capture/video/chromeos/display_rotation_observer.h` and `.cc`,
//!   with the service manager and the monitor as traits.
//! - `base/moving_window.h` is not a file of this slice. It is ported as
//!   `moving_window.rs`, for the audio limiter.
//!
//! The `color_table_lookup` check is ported through the [`TypefaceTables`]
//! trait, which stands for `SkTypeface::readTableTags`.
//!
//! ## Not ported
//!
//! - `media/cast/openscreen/config_conversions.cc` and `.h` are in no crate.
//!   The `openscreen::cast` config types are not in the tree.
//!
//! ## Tests not ported
//!
//! - `media/base/audio_limiter_unittest.cc`: ported in `audio_limiter_tests.rs`.
//! - `media/base/limiting_audio_queue_unittest.cc`: ported in
//!   `limiting_audio_queue_tests.rs`.
//! - `media/base/metadata_track_unittest.cc`: ported in `metadata_track_tests.rs`.
//! - `media/base/video_thumbnail_decoder_unittest.cc`: ported in
//!   `video_thumbnail_decoder_tests.rs`.
//! - `media/gfx/resource_sync_token_client_unittest.cc`: ported in
//!   `resource_sync_token_client_tests.rs`.
//! - `media/webrtc/voice_isolation/buffered_voice_isolation_unittest.cc`:
//!   ported in `buffered_voice_isolation_tests.rs`. The death tests are
//!   `#[should_panic]` tests.
//! - `third_party/blink/renderer/modules/xr/xr_velocity_test.cc`: ported in
//!   `xr_velocity_tests.rs`.
//! - `third_party/blink/renderer/platform/fonts/opentype/color_table_lookup_test.cc`:
//!   not ported. Both tests load a font through Blink's font code, from
//!   `Ahem.woff` and `NotoColorEmoji.ttf`, and neither file is in the tree. The
//!   check is tested with lists of tags and a fake typeface in
//!   `color_table_lookup.rs`.
//! - `gpu/ipc/common/mojom_traits_unittest.cc`: not ported. It echoes values
//!   through a Mojo pipe. The conversions are tested in a round trip instead.
//! - `media/cast/openscreen/config_conversions_unittest.cc`: not ported, as the
//!   code it tests is not ported.
//!
//! ## Differences from the C++
//!
//! - `CallbackHolder` takes the argument tuple of the callback as its type
//!   parameter, and the arguments of `RunOrHold` as one tuple value.
//! - `AudioBufferQueue::Append` wraps the frame counter like the C++ counter
//!   does, and then checks that it is positive.
//! - `AudioLimiter` owns its output channels. Each output is a `Vec<u8>` per
//!   channel, passed in and handed back to the callback, where C++ uses
//!   unowned spans and an `OnceClosure`.
//! - `LimitingAudioQueue` makes the `AudioBuffer` when the output is filled,
//!   not when the input is pushed. The buffer has the same contents.
//! - `VideoThumbnailDecoder` takes its `TaskQueue` in `start`, where C++ uses
//!   `BindPostTaskToCurrentDefault`. Calls to the decoder that are requested
//!   while a decoder call is active wait in a queue, so the decoder is never
//!   re-entered.
//! - `MetadataTrack` uses a `BTreeMap` interval map. The `IntervalMap` of
//!   `media-base-s14` needs `Copy` values, and `HdrMetadata` is not `Copy`. The
//!   parser is passed as a trait object, as Skia's AGTM parser is not in the
//!   tree.
//! - `MovingMax` (`base/moving_window.h`) is ported in `moving_window.rs`, which
//!   is not a file of this slice.
//! - `XRVelocityFromMojo` takes [`xr_velocity::XrVelocityMojo`], which has the
//!   two optional fields of `device::mojom::blink::XRVelocity`. That mojom type
//!   is not in the tree.
//! - `display_rotation_observer`: the service manager and the system event
//!   monitor are the traits `ServiceManager` and `SystemEventMonitor`. The
//!   observer is a closure that the monitor keeps, and it holds only the
//!   callback.
//! - `VideoOverlayFactory::create_frame` returns `None` where the C++ returns a
//!   null `scoped_refptr`. Its DCHECK is a `debug_assert!`.
//! - `AudioLimiter::new` requires a positive channel count.
//! - `VideoThumbnailDecoder::start` panics when it is called twice. The C++
//!   replaces the callback and initializes the decoder again.
//! - `vulkan_crash_keys`: `VK_MAX_PHYSICAL_DEVICE_NAME_SIZE` is set to 256, the
//!   value of the Vulkan headers. Those headers are not in the tree, so the
//!   value is not compared with them.
//! - `ResourceSyncTokenClient::generate_sync_token` keeps the old value of the
//!   output when the GL token does not parse.
//! - `RtcVideoEncoderMediaLog` writes to stderr with `eprintln!`, as `LOG(INFO)`
//!   does. The C++ null check on the record is not needed.
//! - `BufferedVoiceIsolation::new` takes an `Option` for the internal component,
//!   as the C++ `nullptr` check does. `process_audio_in_place` is the C++
//!   in-place `ProcessAudio`.
//! - `OutputsFilledSequentially` in the limiter tests cannot read the guard
//!   value inside the callback, as the second output is moved into the
//!   limiter. It checks the callback order and the returned buffer after the
//!   call instead.

pub mod audio_buffer_queue;
pub mod audio_limiter;
pub mod buffered_voice_isolation;
pub mod callback_holder;
pub mod color_table_lookup;
pub mod context_result_mojom_traits;
pub mod context_type_mojom_traits;
pub mod display_rotation_observer;
pub mod limiting_audio_queue;
pub mod metadata_track;
pub mod moving_window;
pub mod predefined_color_space;
pub mod renderer_client;
pub mod resource_sync_token_client;
pub mod rtc_video_encoder_media_log;
pub mod scheduling_priority_mojom_traits;
pub mod shared_image_pool_id_mojom_traits;
pub mod sync_token_mojom_traits;
pub mod video_overlay_factory;
pub mod video_thumbnail_decoder;
pub mod vulkan_crash_keys;
pub mod xr_velocity;

#[cfg(test)]
pub mod test_support;
