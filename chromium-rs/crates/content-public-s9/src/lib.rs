// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Rust port of files from Chromium's `content/public/browser`, and of a few
//! `content/public` files of the other folders.
//!
//! ## State
//!
//! This crate has been accepted. Files with missing rows in `PORTED.tsv` do
//! not count as ported.
//!
//! ## Ported
//!
//! Every file of the slice is ported, except the Objective-C header and the
//! Windows-only functions listed under "Not ported".
//!
//! - `content/public/browser/weak_document_ptr.{h,cc}`: `weak_document_ptr`.
//! - `content/public/browser/cookie_access_details.{h,cc}`: `cookie_access_details`.
//! - `content/public/browser/legacy_tech_cookie_issue_details.{h,cc}`:
//!   `legacy_tech_cookie_issue_details`.
//! - `content/public/browser/navigation_details.{h,cc}`: `navigation_details`.
//! - `content/public/browser/preconnect_request.{h,cc}`: `preconnect_request`.
//! - `content/public/browser/child_process_data.{h,cc}`: `child_process_data`.
//! - `content/public/browser/browser_main_parts.{h,cc}`: `browser_main_parts`.
//! - `content/public/browser/browser_plugin_guest_manager.{h,cc}`:
//!   `browser_plugin_guest_manager`.
//! - `content/public/browser/supported_delegations.{h,cc}`: `supported_delegations`.
//! - `content/public/browser/background_sync_controller.h`:
//!   `background_sync_controller`.
//! - `content/public/browser/browser_accessibility_state.h`:
//!   `browser_accessibility_state`.
//! - `content/public/browser/browsing_data_filter_builder.h`:
//!   `browsing_data_filter_builder`.
//! - `content/public/browser/content_index_provider.{h,cc}`:
//!   `content_index_provider`.
//! - `content/public/browser/content_index_context.h`: `content_index_context`.
//! - `content/public/browser/cookie_store_factory.h`: `cookie_store_factory`.
//! - `content/public/browser/desktop_streams_registry.h`:
//!   `desktop_streams_registry`.
//! - `content/public/browser/devtools_frontend_host.h`: `devtools_frontend_host`.
//! - `content/public/browser/file_url_loader.h`: `file_url_loader`.
//! - `content/public/browser/gpu_data_manager.h`, with
//!   `gpu_data_manager_observer.h`: `gpu_data_manager`.
//! - `content/public/browser/immersive_playback_options.h`:
//!   `immersive_playback_options`.
//! - `content/public/browser/notification_event_dispatcher.h`:
//!   `notification_event_dispatcher`.
//! - `content/public/common/persistent_notification_status.h`:
//!   `persistent_notification_status`.
//! - `content/public/browser/preconnect_manager.h`: `preconnect_manager`.
//! - `content/public/browser/speech_recognition_event_listener.h`:
//!   `speech_recognition_event_listener`.
//! - `content/public/browser/speech_recognition_manager_delegate.{h,cc}`:
//!   `speech_recognition_manager_delegate`.
//! - `content/public/browser/ssl_host_state_delegate.h`: `ssl_host_state_delegate`.
//! - `content/public/browser/url_loader_request_interceptor.{h,cc}`:
//!   `url_loader_request_interceptor`.
//! - `content/public/browser/web_authentication_request_proxy.h`:
//!   `web_authentication_request_proxy`.
//! - `content/public/browser/webauth_request_security_checker.{h,cc}`:
//!   `webauth_request_security_checker`.
//! - `content/public/browser/webid/federated_identity_api_permission_context_delegate.{h,cc}`:
//!   `federated_identity_api_permission_context_delegate`.
//! - `content/public/browser/webid/native_idp_fetcher.{h,cc}`:
//!   `native_idp_fetcher`.
//! - `content/public/child/child_thread.h`: `child_thread`.
//! - `content/public/common/mhtml_generation_params.{h,cc}`:
//!   `mhtml_generation_params`.
//! - `content/public/common/webplugininfo.{h,cc}`: `webplugininfo`.
//! - `content/public/common/zygote/zygote_fork_delegate_linux.h`:
//!   `zygote_fork_delegate_linux`.
//! - `content/public/renderer/render_frame_observer_tracker.h`:
//!   `render_frame_observer_tracker`.
//!
//! ## Not ported
//!
//! - `content/app_shim_remote_cocoa/render_widget_host_ns_view_host_helper.h`
//!   is an Objective-C header (`@class NSWindow`, `id`). It is compiled only
//!   for macOS, so its functions are `other-system Apple` in `PORTED.tsv`.
//! - `ChildThread::PreCacheFont` and `ChildThread::ReleaseCachedFonts` are in a
//!   `#if BUILDFLAG(IS_WIN)` block, so they are `other-system Windows`.
//!
//! ## Tests not ported
//!
//! None. The four tests of `cookie_access_details_unittest.cc` are ported in
//! `cookie_access_details`. Their move tests check that the heap buffer of the
//! cookie list stays with the object, as a Rust move does too. Their fixture
//! has no IDNA (no ICU), as in the C++ cookie tests.
//!
//! ## Differences from the C++
//!
//! - `WeakDocumentPtr` holds a `std::rc::Weak`, and the document is an `Rc`.
//! - `LoadCommittedDetails` and `EntryChangedDetails` borrow the navigation
//!   entry. The C++ `raw_ptr` may be null, which is `None` here.
//! - `LegacyTechCookieIssueDetails` and `CookieAccessDetails` default their
//!   enum and bool members to the first enumerator and to false.
//! - `ChildProcessData::name` is `Vec<u16>`, as `std::u16string` is.
//! - `BrowserPluginGuestManager`, `BrowserMainParts` and the other interfaces
//!   are traits with the C++ default bodies.
//! - `SupportedDelegations::provides_all` takes a `PaymentOptionsFlags` trait in
//!   place of `payments::mojom::PaymentOptions`, which is not in `chromium-mojom`.
//! - The interfaces whose implementation is in `content/browser` (for example
//!   `GpuDataManager`, `NotificationEventDispatcher`, `CookieStoreFactory`)
//!   are traits. The C++ `GetInstance` and `Create` functions are the
//!   embedder's, so the traits do not have them.
//! - Mojom types that `chromium-mojom` does not generate (`ContentDescription`,
//!   `ContentCategory`, `ContentIndexError`, the `BackgroundSyncParameters`
//!   struct, `DesktopMediaID`)
//!   are associated types or type parameters.
//! - `CookieStoreConfig`, `BrowsingDataFilterBuilder` and the other builders
//!   keep the C++ names. Their strings are `String` when the C++ holds text,
//!   and `Vec<u8>` or `Rc<[u8]>` when it holds bytes (frontend resources).
//! - `PreconnectStats::start_time` is `None` until the manager sets it, as the
//!   `base::TimeTicks` default is null.
//! - `RenderFrameObserverTracker` keeps the observer in a thread-local map of
//!   `Weak` references, keyed by the frame id.
//! - `FocusedNodeDetails` and `GlobalDOMNodeId`, whose headers are in no crate,
//!   are ported in `browser_accessibility_state`. The document is a type
//!   parameter, since `WeakDocumentPtr` is generic.
//! - `FileUrlLoaderService` takes the network types of the service: the
//!   `ResourceRequest` and Mojo receivers and remotes of `chromium-mojom`, and
//!   the CORS origin access list as an associated type.
//! - `PreconnectManagerFactory` takes the browser context, as
//!   `PreconnectManager::Create` does.

pub mod background_sync_controller;
pub mod browser_accessibility_state;
pub mod browser_main_parts;
pub mod browser_plugin_guest_manager;
pub mod browsing_data_filter_builder;
pub mod child_process_data;
pub mod child_thread;
pub mod content_index_context;
pub mod content_index_provider;
pub mod cookie_access_details;
pub mod cookie_store_factory;
pub mod desktop_streams_registry;
pub mod devtools_frontend_host;
pub mod federated_identity_api_permission_context_delegate;
pub mod file_url_loader;
pub mod gpu_data_manager;
pub mod immersive_playback_options;
pub mod legacy_tech_cookie_issue_details;
pub mod mhtml_generation_params;
pub mod native_idp_fetcher;
pub mod navigation_details;
pub mod notification_event_dispatcher;
pub mod persistent_notification_status;
pub mod preconnect_manager;
pub mod preconnect_request;
pub mod render_frame_observer_tracker;
pub mod speech_recognition_event_listener;
pub mod speech_recognition_manager_delegate;
pub mod ssl_host_state_delegate;
pub mod supported_delegations;
pub mod url_loader_request_interceptor;
pub mod weak_document_ptr;
pub mod web_authentication_request_proxy;
pub mod webauth_request_security_checker;
pub mod webplugininfo;
pub mod zygote_fork_delegate_linux;
