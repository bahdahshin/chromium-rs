// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Rust port of files from Chromium's `content/browser/background_fetch`,
//! `content/browser/devtools`, `content/browser/media/capture`,
//! `content/browser/preloading`, `content/browser/renderer_host`,
//! `content/browser/ssl`, `content/browser/cache_storage`,
//! `content/browser/gpu`, `content/browser/ssl_private_key_impl`,
//! `content/public/browser` and other files of `content/browser` in this slice.
//!
//! ## State
//!
//! This crate has been accepted. Files with missing rows in `PORTED.tsv` do
//! not count as ported.
//!
//! ## Files ported
//!
//! Each file is ported with its function rows in `PORTED.tsv`.
//!
//! - `content/browser/background_fetch/background_fetch_registration_notifier.h`
//!   and `.cc`: [`background_fetch_registration_notifier`]. Its unit test file
//!   is ported in its `tests` module, with the same six tests. The mojom
//!   interface `blink::mojom::BackgroundFetchRegistrationObserver` is the trait
//!   [`background_fetch_registration_notifier::BackgroundFetchRegistrationObserver`].
//! - `content/browser/cache_storage/cache_storage_ref.h`: [`cache_storage_ref`].
//! - `content/browser/devtools/devtools_response_store.h` and `.cc`:
//!   [`devtools_response_store`]. Its unit test file is ported in its `tests`
//!   module, with the same nineteen tests.
//! - `content/browser/media/capture/web_contents_auto_scaler.h` and `.cc`:
//!   [`web_contents_auto_scaler`]. Its unit test file is ported in its `tests`
//!   module, with the same nine tests.
//! - `content/browser/preloading/prerender/reserved_prerender_host_info.h` and
//!   `.cc`: [`reserved_prerender_host_info`].
//! - `content/browser/preloading/speculation_rules/speculation_rules_params.h`
//!   and `.cc`: [`speculation_rules_params`].
//! - `content/browser/renderer_host/visible_time_request_trigger.h` and `.cc`:
//!   [`visible_time_request_trigger`]. Its unit test file is ported in its
//!   `tests` module, with the same test.
//! - `content/browser/ssl/ssl_error_handler.h` and `.cc`: [`ssl_error_handler`].
//!   No unit test file exists in the slice.
//! - `content/browser/ssl_private_key_impl.h` and `.cc`:
//!   [`ssl_private_key_impl`]. No unit test file exists in the slice.
//! - `content/public/browser/browser_plugin_guest_delegate.h` and `.cc`:
//!   [`browser_plugin_guest_delegate`].
//! - `content/public/browser/file_system_access_entry_factory.h`:
//!   [`file_system_access_entry_factory`].
//! - `content/public/browser/frame_eviction_opt_out_client.h` and `.cc`:
//!   [`frame_eviction_opt_out_client`].
//! - `content/public/browser/prerender_handle.h`: [`prerender_handle`].
//! - `content/public/browser/service_worker_version_base_info.h` and `.cc`:
//!   [`service_worker_version_base_info`].
//! - `content/public/browser/stored_payment_app.h` and `.cc`:
//!   [`stored_payment_app`].
//! - `content/public/browser/tts_platform.h`: [`tts_platform`].
//! - `content/public/browser/webrtc_event_logger.h` and `.cc`:
//!   [`webrtc_event_logger`].
//! - `content/public/browser/clear_site_data_utils.h`:
//!   [`clear_site_data_utils`], except for `ClearSiteData`, see below.
//!
//! [`hashing_lru_cache`] is the port of `base/containers/hashing_lru_cache.h`,
//! which no crate has. It is used by the DevTools response store.
//!
//! ## Not ported
//!
//! - `content/public/browser/clear_site_data_utils.h`: the function
//!   `content::ClearSiteData`. Its definition is not in the source tree, since
//!   there is no `clear_site_data_utils.cc`.
//! - `content/browser/gpu/browser_child_process_backgrounded_bridge.h` and its
//!   class `BrowserChildProcessBackgroundedBridge`. The class derives from
//!   `base::PortProvider::Observer`. `base::PortProvider` is declared in
//!   `base/process/port_provider_mac.h`, which includes `<mach/mach.h>`. The
//!   header has no preprocessor condition of its own. Its row in `PORTED.tsv`
//!   is `missing`.
//!
//! ## Tests not ported
//!
//! None. Every test of the unit test files of this crate is ported.
//!
//! ## Differences from the C++
//!
//! - `FindsRecordWithEqualUrl` checks the certificate through a fake
//!   `X509Certificate` that holds the DER bytes of `ok_cert.pem`. The base64
//!   body of the PEM file is copied into the test, and the bytes are compared,
//!   as `equals_excluding_chain` compares them. No X.509 parser is used.
//! - `ClearSiteDataTypeSet` is a `BTreeSet`, so it can also hold `kUndefined`.
//!   The C++ `EnumSet` covers only `kCookies` to `kPrerenderCache`.
//! - `WebContentsAutoScaler` has one test more than the C++ file, for the count
//!   of scale override changes and the histogram sample.
//! - `DVLOG` and `TRACE_EVENT_INSTANT` calls are not ported. They only log and
//!   trace; they do not change any result.
//! - `WebContentsAutoScaler::Delegate` is a trait whose methods take `&self`.
//!   The scaler holds a shared reference to the delegate, which the caller
//!   reads back while the scaler is alive. The delegate keeps its state in a
//!   cell.
//! - The UMA histogram of the auto scaler is recorded into a
//!   [`chromium_base::metrics::Histograms`] value that the caller passes in,
//!   not into a process-wide histogram.
//! - `DevToolsResponseStore::new` takes the SHA-256 implementation as a
//!   `crypto_s1::primitives::Primitives` value, since `crypto::hash::Sha256` is
//!   a free function there. Request ids and the protocol name are bytes, as in
//!   C++.
//! - The blink mojom enums `SpeculationTargetHint` and `SpeculationEagerness`
//!   are written in [`speculation_rules_params`], with the values of
//!   `third_party/blink/public/mojom/speculation_rules/speculation_rules.mojom`.
//!   No crate has the generated bindings for that file.
//! - The blink mojom enums and struct of `background_fetch.mojom` are the
//!   stand-ins of `content_browser_s2::background_fetch::types`. The
//!   `BackgroundFetchRegistrationObserver` interface is a trait here, since
//!   `chromium-mojom` has no Background Fetch bindings.
//! - `BackgroundFetchRegistrationNotifier::notify_request_completed` takes the
//!   body-sharing function as a parameter (`RequestBodyShare` of
//!   `content_public_s5`), since a
//!   request body cannot be cloned in Rust. The C++ shares it through
//!   `scoped_refptr`.
//! - `BackgroundFetchRegistrationNotifier::get_weak_ptr` returns a `Weak`
//!   pointer that is upgraded to the notifier. `task_queue()` is added: the
//!   copies of requests and responses are posted to the notifier's queue.
//! - `SSLErrorHandler` keeps its `WebContents` as a reference to a type `W`.
//!   The trait has associated types, so the handler takes any `W`. The
//!   `CHECK_CURRENTLY_ON(BrowserThread::UI)` calls of the constructor and of
//!   the three request methods are made through the
//!   `BrowserThreadRuntime` that the caller passes in.
//! - `SSLPrivateKeyImpl` takes the `network::mojom::SSLPrivateKey` interface as
//!   the trait in `chromium-mojom`, and `net::SSLPrivateKey` as an
//!   `Arc<dyn SSLPrivateKey>`. The C++ `Callback` helper is the closure in
//!   `sign`.
//! - `BrowserPluginGuestDelegate` takes the WebContents and RenderFrameHost
//!   types as type parameters. The default bodies are the C++ defaults; the
//!   `NOTREACHED()` defaults panic. `create_new_guest_window` takes the
//!   create parameters as `&dyn Any`, since `WebContents::CreateParams` needs
//!   the WebContents trait.
//! - `ServiceWorkerVersionBaseInfo::ancestor_frame_type` is `Option`: the C++
//!   default constructor leaves the field unset.
//! - `FileSystemAccessEntryFactory::BindingContext` has two named constructors,
//!   `new_for_frame` and `new_for_worker`, where C++ overloads the constructor.
//! - `WebRtcEventLogger::Get()` is a `thread_local!`, since the registered
//!   logger is an `Rc`. `register` and `unregister` are the constructor and
//!   destructor registration of the C++ class.
//! - `CacheStorageRef` keeps a `Weak` pointer to its target. A target that is
//!   already gone gives an empty reference.
//! - `PrerenderHandle::Observer` objects are held as `Weak` pointers, in place
//!   of the C++ `ObserverList` of raw pointers.
//! - `TtsPlatform` takes the utterance and browser context types as type
//!   parameters. `TtsPlatform::GetInstance()` is [`tts_platform::get_instance`],
//!   which takes the platform that the content client gives. The C++ fallback
//!   to `TtsPlatformImpl` after its `NOTREACHED()` is not ported.
//! - `DevToolsResponseStore::new` and the other `new` functions of this crate
//!   replace the C++ constructors.
//! - The `base::PassKey` of `FrameEvictionOptOutClient` is a token with a
//!   private field. The friend classes of the C++ are in other crates and
//!   cannot be named here.

pub mod background_fetch_registration_notifier;
pub mod browser_plugin_guest_delegate;
pub mod cache_storage_ref;
pub mod clear_site_data_utils;
pub mod devtools_response_store;
pub mod file_system_access_entry_factory;
pub mod frame_eviction_opt_out_client;
pub mod hashing_lru_cache;
pub mod prerender_handle;
pub mod reserved_prerender_host_info;
pub mod service_worker_version_base_info;
pub mod speculation_rules_params;
pub mod ssl_error_handler;
pub mod ssl_private_key_impl;
pub mod stored_payment_app;
pub mod tts_platform;
pub mod visible_time_request_trigger;
pub mod web_contents_auto_scaler;
pub mod webrtc_event_logger;
