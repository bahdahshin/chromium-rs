// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of these C++ files from `chromeos/ash/components` and `remoting/host`:
//!
//! - `tether/active_host.h` and `.cc`: [`tether::active_host`]
//! - `tether/message_wrapper.h` and `.cc`: [`tether::message_wrapper`]
//! - `tether/tether_host.h` and `.cc`: [`tether::tether_host`]
//! - `tether/host_connection.h` and `.cc`: [`tether::host_connection`]
//! - `tether/asynchronous_shutdown_object_container.h`:
//!   [`tether::asynchronous_shutdown_object_container`]
//! - `tether/host_scan_cache_entry.h` and `.cc`: [`tether::host_scan_cache_entry`]
//! - `tether/host_scan_cache.h` and `.cc`: [`tether::host_scan_cache`]
//! - `tether/host_scan_scheduler.h`: [`tether::host_scan_scheduler`]
//! - `tether/host_scanner.h` and `.cc`: [`tether::host_scanner`]
//! - `tether/tether_host_response_recorder.h` and `.cc`:
//!   [`tether::tether_host_response_recorder`]
//! - `tether/tether_session_completion_logger.h` and `.cc`:
//!   [`tether::tether_session_completion_logger`]
//! - `wifi_p2p/wifi_p2p_group.h` and `.cc`: [`wifi_p2p::wifi_p2p_group`]
//!
//! ## State
//!
//! This crate has been accepted. Files with missing rows in `PORTED.tsv` do
//! not count as ported.
//!
//! ## Not ported
//!
//! - `remoting/host/polling_desktop_display_info_monitor.h` and `.cc` are not
//!   ported. The class posts `GetCurrentDisplayInfo` to the UI sequence and
//!   gets the reply back on the calling sequence. Its `GetLatestDisplayInfo()`
//!   returns a pointer into the state that the reply writes. The trait
//!   `DesktopDisplayInfoMonitor` in `remoting-host-s1` returns a borrow of that
//!   state, and no safe Rust version of the shared state can return one.
//! - `nearby::presence::PresenceDevice` is not in any crate. The trait
//!   [`tether::tether_host::PresenceDevice`] has the two calls that `TetherHost`
//!   makes on it.
//! - `NetworkConfigurationRemover` and `WifiHotspotDisconnector` are not in any
//!   crate. [`tether::asynchronous_shutdown_object_container::AsynchronousShutdownObjectContainer`]
//!   takes them as associated types.
//! - The implementations of `HostConnection`, `HostConnection::Factory`,
//!   `ActiveHost` callers and the fakes (`fake_*.cc`) are in other files.
//! - `base::CheckedObserver` is not ported. The observer lists are
//!   [`chromium_base::observers::ObserverList`].
//! - `PA_LOG` and `LOG` calls are left out, as logging is left out.
//! - `SEQUENCE_CHECKER` and `DCHECK_CALLED_ON_VALID_SEQUENCE` are left out. A
//!   caller on the wrong thread cannot be built in safe single-threaded Rust.
//!
//! ## Tests not ported
//!
//! - None of the tests of the six unit test files is left out. They are ported
//!   with the same inputs and expected values as: `active_host_unittest.cc`
//!   (5 tests), `host_scan_cache_unittest.cc` (1), `message_wrapper_unittest.cc`
//!   (14), `tether_host_response_recorder_unittest.cc` (2),
//!   `tether_host_unittest.cc` (7) and `tether_session_completion_logger_unittest.cc`
//!   (11). The fixtures are different: the C++ `TestingPrefServiceSyncable`
//!   and the fake classes are replaced by the helpers in `test_util`.
//!
//! ## Differences from the C++
//!
//! - `ActiveHost::GetActiveHostStatus()` casts the stored number to the enum in
//!   C++. Here a number that is not 0, 1 or 2 is read as `Disconnected`.
//! - `ActiveHost` and `TetherHostResponseRecorder` borrow the preferences and
//!   `TetherHostFetcher`, as the C++ keeps raw pointers to them. The
//!   `ActiveHost` callback is a `Box<dyn FnOnce>`, and it runs before
//!   `get_active_host` returns, as in C++.
//! - `MessageWrapper::from_raw_message` takes `&[u8]`. Bytes that are not UTF-8
//!   are not valid JSON, so they give `None`, as in C++.
//! - `TetherHost` is an enum with one of the two sources, so a host with neither
//!   cannot be built. The C++ has two optional members.
//! - `HostConnectionBase` keeps the payload listener in an `Rc`, where C++ keeps
//!   a `raw_ptr`.
//! - `TetherSessionCompletionLogger` records into a `Histograms` that the caller
//!   passes in, in place of the UMA macro.
//! - `HostScanCache`, `HostScanner` and `HostScanScheduler` are traits. Their
//!   observer lists are kept by the implementation and returned by the
//!   `observers()` method, as the C++ base classes keep them.
//! - `HostScanCacheEntry::Builder` consumes and returns itself in the setters,
//!   instead of returning a reference.
//! - `ActiveHost` and the message classes have no `ForTest` functions.
//! - `test_util` is a test-only module. It keeps an in-memory pref store, and
//!   registers the preferences of `ActiveHost` on a `PrefRegistry`, because
//!   `PrefRegistrySimple` does not give its registry away.

pub mod tether {
    pub mod active_host;
    pub mod asynchronous_shutdown_object_container;
    pub mod host_connection;
    pub mod host_scan_cache;
    pub mod host_scan_cache_entry;
    pub mod host_scan_scheduler;
    pub mod host_scanner;
    pub mod message_wrapper;
    pub mod tether_host;
    pub mod tether_host_response_recorder;
    pub mod tether_session_completion_logger;
}

pub mod wifi_p2p {
    pub mod wifi_p2p_group;
}

#[cfg(test)]
mod test_util;
