// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Rust port of files from Chromium's `content/browser` (slice 5).
//!
//! ## State
//!
//! This crate has been accepted. Files with missing rows in `PORTED.tsv` do
//! not count as ported.
//!
//! ## C++ files covered
//!
//! - `content/browser/ai/echo_ai_proofreader`, `echo_ai_rewriter`,
//!   `echo_ai_semantic_embedder`, `echo_ai_summarizer`, `echo_ai_writer`
//!   (modules of the same names). The blink mojom interfaces they implement are
//!   traits in `blink_ai`.
//! - `content/browser/about_url_loader_factory` (`about_url_loader_factory`).
//! - `content/browser/back_forward_cache/back_forward_cache_disable`
//!   (`back_forward_cache_disable`).
//! - `content/browser/background_sync/background_sync_metrics`
//!   (`background_sync_metrics`).
//! - `content/browser/background_sync/background_sync_op_scheduler`
//!   (`background_sync_op_scheduler`).
//! - `content/browser/cache_storage/cache_storage_index` (`cache_storage_index`).
//! - `content/browser/date_time_chooser/date_time_chooser` (`date_time_chooser`).
//! - `content/browser/devtools/protocol/devtools_network_resource_loader`
//!   (`devtools_network_resource_loader`).
//! - `content/browser/field_trial_recorder` (`field_trial_recorder`).
//! - `content/browser/loader/subresource_proxying_url_loader`
//!   (`subresource_proxying_url_loader`).
//! - `content/browser/media/audio_muting_session` (`audio_muting_session`).
//! - `content/browser/media/capture/desktop_capture_device_uma_types`
//!   (`desktop_capture_device_uma_types`).
//! - `content/browser/media/capture/screen_capture_kit_fullscreen_module.h` is
//!   for macOS only, and is not ported.
//! - `content/browser/media/media_interface_factory_holder`
//!   (`media_interface_factory_holder`).
//! - `content/browser/media/session/audio_focus_delegate` (`audio_focus_delegate`).
//! - `content/browser/media/session/audio_focus_delegate_default`
//!   (`audio_focus_delegate_default`), which defines `AudioFocusDelegate::Create`
//!   as `audio_focus_delegate_default::create`. The calls on `MediaSessionImpl`
//!   are the trait `MediaSessionForAudioFocus`.
//! - `content/browser/network/shared_dictionary_util` (`shared_dictionary_util`).
//! - `content/browser/preloading/preloading` (`preloading`).
//! - `content/browser/preloading/speculation_rules/speculation_rules_tags`
//!   (`speculation_rules_tags`).
//! - `content/browser/renderer_host/cookie_access_observers`
//!   (`cookie_access_observers`), except `TakeReceiversWithContext`.
//!
//! `bad_message` is not a C++ file: it is the trait for `mojo::ReportBadMessage`,
//! which the classes that report a bad message take as a parameter.
//!
//! The per-function status is in `PORTED.tsv`.
//!
//! ## Not ported
//!
//! - `CookieAccessObservers::TakeReceiversWithContext`. It needs the pending
//!   receivers back from a `ReceiverSet`. The bindings of `chromium-mojom` have
//!   no `Receiver::unbind`, and no way to take a receiver out of a set, so the
//!   set cannot give a receiver back as a `PendingReceiver`. The one accessor
//!   that `chromium-mojom` would need is `ReceiverSet::take(id)`, which returns
//!   the `PendingReceiver` of an entry and ends its binding. It is named in
//!   `missing_from_dependencies`.
//!
//! ## Tests not ported
//!
//! - `content/browser/media/session/audio_focus_delegate_default_browsertest.cc`
//!   (4 `IN_PROC_BROWSER_TEST_F` tests). They check how the audio focus service
//!   pauses other media sessions when two WebContents start playing. That
//!   behaviour is in `services/media_session/audio_focus_manager`, the
//!   `AudioFocusManagerImpl`, which no crate has. A fake manager cannot show it.
//! - `content/browser/loader/subresource_proxying_url_loader` and
//!   `date_time_chooser` have no C++ unit test. The `date_time_chooser` browser
//!   test is for Android only.
//! - All the tests of `background_sync_metrics_unittest`,
//!   `background_sync_op_scheduler_unittest`, `cache_storage_index_unittest` and
//!   `speculation_rules_tags_unittest` are ported with their inputs and expected
//!   values.
//!
//! ## Differences from the C++
//!
//! - The mojo pending responder of the echo files is passed as
//!   `Box<dyn ModelStreamingResponder>`; the echo implementations call it
//!   synchronously, where the C++ sends the calls over a pipe.
//! - `EchoAIProofreader`, `EchoAISummarizer` and `EchoAISemanticEmbedder` keep
//!   no responder set, since the C++ never uses its set.
//! - `IncrementDesktopCaptureCounter` takes the `Histograms` to record into.
//! - Histograms are passed in, since there is no global histogram state
//!   (`background_sync_metrics`, `desktop_capture_device_uma_types`).
//! - The interfaces that are not generated in `chromium-mojom` are traits here:
//!   `FieldTrialRecorderInterface` (`content/common/field_trial_recorder.mojom`),
//!   `MediaService` (`media/mojo/mojom/media_service.mojom`), and the blink
//!   `DateTimeChooserInterface` with its `DateTimeDialogValue` types.
//! - `field_trial_recorder` activates trials with the stand-in
//!   `components_variations_s2::field_trial::FieldTrialList`.
//! - `field_trial_recorder` and `media_interface_factory_holder` check the thread
//!   that they were created on when they are used, and do not bind it at first
//!   use.
//! - `audio_muting_session::AudioMutingSession::new` takes the queue that serves
//!   its pipe. The C++ `AssociatedRemote` is a plain `Remote` on a pipe of its
//!   own, since associated endpoints are not modelled.
//! - `shared_dictionary_util`: the size is computed on a background thread. The
//!   reply runs on the queue, and the caller must run that queue on the thread
//!   that called it, since the reply is kept in a thread-local table. The
//!   sums of sizes saturate instead of overflowing.
//! - `background_sync_op_scheduler::BackgroundSyncOpScheduler` is kept in an
//!   `Rc`, since the wrapped callbacks hold a `Weak` reference to it.
//!   `wrap_callback_to_run_next` takes one argument: several arguments are
//!   passed as a tuple. The C++ `DoneStartingAvailableOperations` virtual is a
//!   hook that `set_done_starting_available_operations` sets.
//! - `cache_storage_index`: the ordered list is a `Vec`, and a lookup is a search
//!   by name. Names are UTF-16 code units. The C++ constructor does not set
//!   `padding_version`, which is zero here.
//! - `cookie_access_observers`: each receiver has its own target, which holds
//!   the source of the receiver and a `Weak` reference to the owner.
//! - `media_interface_factory_holder`: `get` connects again when the connection
//!   has ended, instead of resetting the remote on disconnect. `get` returns a
//!   `Remote`, since the C++ pointer cannot be used the same way.
//! - `subresource_proxying_url_loader`: the C++ copies the request and lets the
//!   interceptors change the copy. The interceptors are empty, since the C++
//!   constructor only reads them, so the request is sent as it was made. The
//!   conversion of `network::ResourceRequest` to the mojom request is given as a
//!   parameter. The struct has no `URLLoader` implementation of its own.
//! - `speculation_rules_tags`: tags are `String`, and a tag with a character that
//!   is not printable ASCII panics, as the C++ `CHECK` does.
//! - `about_url_loader_factory`: the data pipe of the empty response cannot
//!   fail in this port, so the `ERR_INSUFFICIENT_RESOURCES` reply of the C++ is
//!   never sent.
//! - `background_sync_metrics` and `desktop_capture_device_uma_types` record
//!   the samples without the enumeration boundary of the C++ macros. Every
//!   sample the port records is inside the boundary.
//! - `blink_ai::SemanticEmbedderResult` is never null here: the echo embedder
//!   always replies with a result, where the C++ callback may get a null one.
//! - `preloading`: the predictors are constants of the module
//!   `content_preloading_predictor`.
//! - `date_time_chooser`: the platform dialog is a trait with default methods
//!   that do nothing, which is the C++ base class. `report_bad_message` takes
//!   the reporter as a parameter, and reports only while a receiver is bound.
//! - `subresource_proxying_url_loader::follow_redirect` takes the bad-message
//!   reporter as a parameter. It calls no interceptor: the interceptors are
//!   always empty, since the constructor only reads them, so the loop of the C++
//!   that calls `WillFollowRedirect` has nothing to do.
//! - `devtools_network_resource_loader_browsertest.cc` (9 `IN_PROC_BROWSER_TEST_F`
//!   tests) are ported as unit tests of this crate, against a scripted
//!   `URLLoaderFactory`. The fake answers each URL from a script with a response,
//!   a redirect, or a failure. The `EmbeddedTestServer` answers of the C++ tests
//!   are the script: `/echoheader?Cache-Control` answers `no-cache` when the
//!   request sets the bypass flag. The source map of the C++ tests
//!   (`content/test/data/devtools/source.map`) is not in the tree, so the tests
//!   serve a body of their own and compare with it. ORB is not modelled, since
//!   the fake does not check cross-origin responses.
//! - `audio_focus_delegate_default`: `AudioFocusDelegate::Create` is
//!   `audio_focus_delegate_default::create`. The media session is the trait
//!   `MediaSessionForAudioFocus`, held through a `Weak` reference, since the
//!   session owns its delegate. The media session service is the trait
//!   `MediaSessionService`. A delegate whose session is gone returns `Failed`
//!   from `request_audio_focus`, where the C++ raw pointer would be dangling.
//!   The feature flag is read from the `FeatureList` given to `create`. The
//!   `CHECK_CURRENTLY_ON(UI)` calls are not made. `media_session_info_changed`
//!   sends nothing before a client is bound, and a `None` info is stored as
//!   none and sent to nobody. Before the first info, a request sends the
//!   default info, where the C++ sends a null pointer. The
//!   group id of the browser is created once per process. The first request
//!   is sent as `RequestGroupedAudioFocus`, and a later one to the client.
//! - `devtools_network_resource_loader`: `create` returns a `Box`, as the C++
//!   `unique_ptr` does. The completion call-back gets a handle to the loader,
//!   which `is_same_loader` compares. The body is `Vec<u8>`. The response
//!   headers are parsed with a dependency that does not parse dates or content
//!   types. The `ResourceRequest` is moved into the loader, not copied. The
//!   `Remote` of the factory is forwarded through `RemoteURLLoaderFactory`.
//!   The loader and its stream consumer point to each other only through a
//!   `Weak` reference. `create` takes the task queue of the loader, since the
//!   C++ loader takes the current sequence.

pub mod about_url_loader_factory;
pub mod audio_focus_delegate;
pub mod audio_focus_delegate_default;
pub mod audio_muting_session;
pub mod back_forward_cache_disable;
pub mod background_sync_metrics;
pub mod background_sync_op_scheduler;
pub mod bad_message;
pub mod blink_ai;
pub mod cache_storage_index;
pub mod cookie_access_observers;
pub mod date_time_chooser;
pub mod desktop_capture_device_uma_types;
pub mod devtools_network_resource_loader;
pub mod echo_ai_proofreader;
pub mod echo_ai_rewriter;
pub mod echo_ai_semantic_embedder;
pub mod echo_ai_summarizer;
pub mod echo_ai_writer;
pub mod field_trial_recorder;
pub mod media_interface_factory_holder;
pub mod preloading;
pub mod shared_dictionary_util;
pub mod speculation_rules_tags;
pub mod subresource_proxying_url_loader;
