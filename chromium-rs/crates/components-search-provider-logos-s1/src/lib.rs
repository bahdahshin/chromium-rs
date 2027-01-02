// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Rust port of the files of `components/search_provider_logos`, and of the
//! small files of other components that were assigned to this slice.
//!
//! ## State
//!
//! This crate has been accepted. Files with missing rows in `PORTED.tsv` do
//! not count as ported.
//!
//! ## Ported
//!
//! - `components/search_provider_logos/logo_common.h` and `logo_common.cc`:
//!   [`logo_common`].
//! - `components/search_provider_logos/logo_cache_dir.h` and
//!   `logo_cache_dir_posix.cc`: [`logo_cache_dir`], with its unit tests.
//! - `components/search_provider_logos/logo_cache.h` and `logo_cache.cc`:
//!   [`logo_cache`], with the unit tests of `logo_cache_unittest.cc`.
//! - `components/offline_items_collection/core/update_delta.h` and `.cc`:
//!   [`update_delta`].
//! - `components/fcm/engine/checkin_info.h` and `.cc`: [`checkin_info`], with
//!   its unit tests.
//! - `components/application_locale_storage/application_locale_storage.h` and
//!   `.cc`: [`application_locale_storage`], with its unit tests. The locale tag
//!   type is a parameter, because `base::i18n::LanguageTag` is in no crate.
//! - `components/safety_check/features.h` and `.cc`: [`safety_check_features`].
//! - `components/web_distiller/core/web_distiller_switches.h` and `.cc`:
//!   [`web_distiller_switches`].
//! - `components/page_info/core/page_info_action.h` and `.cc`:
//!   [`page_info_action`].
//! - `components/lens/lens_overlay_invocation_source.h`:
//!   [`lens_overlay_invocation_source`].
//! - `components/tabs/public/tab_alert.h`: [`tab_alert`].
//! - `components/regional_capabilities/access/country_access_reason.h`:
//!   [`country_access_reason`].
//! - `components/browsing_data/content/shared_worker_info.h` and `.cc`:
//!   [`shared_worker_info`].
//! - `components/openscreen_platform/socket_factory.h` and `.cc`:
//!   [`socket_factory`].
//! - `components/favicon/content/large_icon_service_getter.h` and `.cc`:
//!   [`large_icon_service_getter`].
//! - `components/gapis/gapis_manager.h` and `.cc`: [`gapis_manager`].
//! - `components/contextual_search/footprints/public/fpop_service.h`:
//!   [`fpop_service`].
//! - `components/proxy_config/dynamic_routing_overlay_provider.h`:
//!   [`dynamic_routing_overlay_provider`].
//! - `components/global_media_controls/public/media_item_manager.h`:
//!   [`media_item_manager`], with the observer, producer and dialog delegate
//!   traits.
//! - `components/global_media_controls/media_item_manager_impl.cc` and `.h`:
//!   [`media_item_manager_impl`], with `create` (`MediaItemManager::Create`)
//!   and its unit tests.
//! - `components/contextual_search/footprints/internal/fpop_service_impl.cc`
//!   and `.h`: [`fpop_service_impl`], with `create` (`FpopService::Create`) and
//!   its unit tests.
//! - `components/metrics_services_manager/metrics_services_manager_client.h`:
//!   [`metrics_services_manager_client`].
//! - `components/live_caption/caption_bubble_settings.h`:
//!   [`caption_bubble_settings`].
//!
//! ## Not ported
//!
//! - `components/search_provider_logos/logo_cache_dir_default.cc`: the
//!   implementation for systems that are not POSIX, which is Windows. The file
//!   has no preprocessor condition of its own. The condition is in
//!   `logo_cache_dir.h`: under `BUILDFLAG(IS_POSIX)` the class holds a
//!   descriptor (`dir_fd_`), and this file defines the constructor for the
//!   `dir_path_` member of the other branch, so it cannot compile on Linux or
//!   ChromeOS. The build file is not in the source tree, so the build's own
//!   exclusion is not checked here.
//! - `FpopServiceImpl` sends the footprints request and response protocol
//!   buffers of `footprints::oneplatform`. `chromium-proto` has no Rust code
//!   for them, so the service takes them as the
//!   [`fpop_service_impl::FootprintsMessages`] type parameter.
//! - `kFpopTrafficAnnotation`: only its unique ID is passed on, in
//!   [`fpop_service_impl::PostRequest::traffic_annotation`]. The semantics and
//!   the policy text of the annotation are not ported.
//! - `MetricsServicesManagerClient`: the feature
//!   `kOffloadUpdateRunningServicesWin` is defined in
//!   `metrics_services_manager.cc`, not here. Its name and default are ported
//!   as [`metrics_services_manager_client::OFFLOAD_UPDATE_RUNNING_SERVICES_WIN`].
//!
//! ## Tests not ported
//!
//! - `components/search_provider_logos/logo_cache_dir_unittest.cc`: all seven
//!   tests are ported. `WriteDoesNotModifyHardLinkTarget` and the POSIX tests
//!   run on Linux. `ReadRejectsFifoWithoutBlocking` creates the FIFO with the
//!   `mkfifo` command, because `std` has no `mkfifo`.
//! - `components/search_provider_logos/logo_cache_unittest.cc`: all eleven
//!   tests are ported.
//! - `components/application_locale_storage/application_locale_storage_unittest.cc`:
//!   both tests are ported, with a test tag type.
//! - `components/fcm/engine/checkin_info_unittest.cc`: both tests are ported.
//! - `components/global_media_controls/media_item_manager_impl_unittest.cc`:
//!   all four tests are ported, with fake producers, dialog delegates and
//!   observers. The source-histogram check and the other tests of the manager
//!   are extra.
//! - `components/contextual_search/footprints/internal/fpop_service_impl_unittest.cc`:
//!   all three tests are ported. The fake identity manager answers the token
//!   request when the test asks, and the fake URL loader answers the requests
//!   it holds. The extra tests check the body and headers of a request, the
//!   sharing of one token fetch, and that the callbacks are dropped when the
//!   service is gone.
//!
//! ## Differences from the C++
//!
//! - `LogoCacheDir` keeps the directory open, as the C++ does. The entries are
//!   reached through `/proc/self/fd/<n>`, which names the open directory, so a
//!   directory replaced by a symbolic link after `open` does not redirect later
//!   operations. This is what `openat` does in the C++.
//! - `LogoCache` is not virtual, and has no `SEQUENCE_CHECKER`.
//! - Encoded images are `Rc<Vec<u8>>`. The fingerprint is bytes. A
//!   fingerprint that is not UTF-8 makes the metadata file empty, as the C++
//!   JSON writer fails on it.
//! - GURL specs are written as text with `from_utf8_lossy`; canonical specs are
//!   ASCII.
//! - The unit tests of `logo_cache_unittest.cc` take the expiration times from
//!   the UTC dates of the C++ strings, computed in the test: "98-05-05 05:05:06
//!   GMT" and "17-04-04 07:10:58 GMT". Every check compares a value with itself
//!   after a round trip, so the year does not change any result.
//! - `MediaItemManagerImpl` and `FpopServiceImpl` hold their observers,
//!   producers and dialog delegate (or identity manager and URL loader factory)
//!   as `Weak` or `Rc`. The producers are kept in insertion order, not in
//!   pointer order, so the order in which two producers with the same item
//!   are asked is the order in which they were added.
//! - The manager's observers are called through `ObserverList::notify`, which
//!   holds no borrow during a call. The producers and dialog delegate take
//!   `&self`, because the manager holds them shared.
//! - Histogram samples go to `chromium_base::metrics::Histograms`, which
//!   `create` takes. `RecordConcurrentNotificationCount` is written in the
//!   manager with the name of `media_notification_util.cc`; its
//!   `UMA_HISTOGRAM_EXACT_LINEAR` overflow bucket above 20 is not modelled: the
//!   sample is the count itself.
//! - `FpopServiceImpl` writes no log lines (`DLOG(ERROR)` and `LOG(ERROR)`).
//!   A `CHECK` on the identity manager is not needed, as the service takes an
//!   `Rc`, which cannot be null.
//! - `AccessTokenFetcher` is a trait with no methods. Dropping the fetcher
//!   cancels the request, as in C++; the fake in the tests does not model the
//!   cancellation.
//! - Classes from other slices are traits or type parameters: the locale tag,
//!   the Open Screen socket factory, the large icon service, the media items
//!   and observers, the metrics services and the footprints messages.
//! - The process-wide singletons (`GapisManager`, the socket factory getter,
//!   the large icon service getter) are held per thread, or in a value that
//!   the owner keeps.
//! - `SharedWorkerSameSiteCookies` is written here from its mojom, as
//!   `chromium-mojom` has no such enum.

pub mod application_locale_storage;
pub mod caption_bubble_settings;
pub mod checkin_info;
pub mod country_access_reason;
pub mod dynamic_routing_overlay_provider;
pub mod fpop_service;
pub mod fpop_service_impl;
pub mod gapis_manager;
pub mod large_icon_service_getter;
pub mod lens_overlay_invocation_source;
pub mod logo_cache;
pub mod logo_cache_dir;
pub mod logo_common;
pub mod media_item_manager;
pub mod media_item_manager_impl;
pub mod metrics_services_manager_client;
pub mod page_info_action;
pub mod safety_check_features;
pub mod shared_worker_info;
pub mod socket_factory;
pub mod tab_alert;
pub mod update_delta;
pub mod web_distiller_switches;
