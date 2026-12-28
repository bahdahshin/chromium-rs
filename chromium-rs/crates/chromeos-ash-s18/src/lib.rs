// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of these Chromium files, from `chromeos/ash/components`:
//!
//! - `kcer/kcer_impl.h` and `kcer/kcer_impl.cc`: [`kcer_impl`].
//! - `login/auth/public/auth_failure.h` and `.cc`: [`auth_failure`].
//! - `metrics/login_event_recorder.h` and `.cc`: [`login_event_recorder`].
//! - `phonehub/combined_access_setup_operation.h` and `.cc`:
//!   [`combined_access_setup_operation`].
//!
//! ## State
//!
//! This crate has been accepted. Files with missing rows in `PORTED.tsv` do
//! not count as ported.
//!
//! ## Not ported
//!
//! - `KcerImpl::ExportPkcs12Cert` (`kcer/kcer_impl.cc`). The C++ body only has
//!   a note that it is not yet written, and it does nothing. The port does the
//!   same, so the callback is dropped and never runs.
//! - The thread checks (`DCHECK_CURRENTLY_ON`, `CurrentUIThread::IsSet`,
//!   `RunsTasksInCurrentSequence`). The port has one thread per recorder and
//!   one per `KcerImpl`, so these checks have no work to do.
//! - Tracing (`TRACE_EVENT_BEGIN` and `TRACE_EVENT_END`) in
//!   `login_event_recorder.cc`.
//! - The posting of a marker from another thread in
//!   `LoginEventRecorder::AddMarker`. See [`login_event_recorder`].
//! - `MultideviceFeatureAccessManager`, the friend of
//!   `CombinedAccessSetupOperation`, is in another crate. Its constructor and
//!   `NotifyCombinedStatusChanged` are `pub` here, so that it can call them.
//! - The `KcerToken` implementations `KcerTokenImpl` and `KcerTokenImplNss`,
//!   which are not in this tree. `KcerImpl` works with any `T: KcerToken`, and
//!   takes the tokens as `Weak<RefCell<T>>`.
//!
//! ## Tests not ported
//!
//! No C++ unit test file exists for these four files in the source tree. The
//! tests in this crate were derived from the C++ code. Some C++ tests in other
//! files use these classes, for example `kcer_nss_unittest.cc`,
//! `multidevice_feature_access_manager_impl_unittest.cc` and
//! `post_login_metrics_recorder_unittest.cc`. They are not ported here.
//!
//! ## Differences from the C++
//!
//! - `kcer_impl`: the token task runner and the UI thread are both
//!   `chromium_base::task::TaskQueue`s. `KcerImpl::new` takes the UI queue, which
//!   the C++ gets from `SequencedTaskRunner::GetCurrentDefault()`. A callback
//!   that the C++ binds with `BindPostTaskToCurrentDefault` is posted to that
//!   queue.
//! - `kcer_impl`: a token is an `Rc<RefCell<T>>`, and the C++ `WeakPtr` is a
//!   `Weak`. A request is skipped when its token is gone, and then its callback
//!   is dropped, as with a C++ `WeakPtr` receiver. The C++ `WeakPtr<KcerImpl>`
//!   is `Weak<Shared<T>>`.
//! - `kcer_impl`: `KcerToken::get_weak_ptr` cannot give a `Weak` to a value
//!   inside a `RefCell`. `KcerImpl` does not call it.
//! - `kcer_impl`: the C++ `!cert` checks in `ImportX509Cert` and `RemoveCert`
//!   are not needed, because the certificate is an `Arc` and not optional.
//! - `kcer_impl`: a request that is posted when no token task runner has been
//!   set is dropped without running its callback. The C++ has no runner only
//!   when no token is available, and then it posts nothing either.
//! - `login_event_recorder`: the thread pool work (`ThreadPool::PostTask`) runs
//!   where it is called, and so does the callback that the C++ runs after it.
//!   The order of the observable effects is the same.
//! - `login_event_recorder`: the histograms are recorded in a
//!   `chromium_base::metrics::Histograms`, which is passed to `new`. The
//!   `base::Histogram` bucket ranges are not kept.
//! - `login_event_recorder`: the singleton of `Get()` is one per thread, and it
//!   is installed with `set_instance`. `get` gives `None` until then.
//! - `login_event_recorder`: `IsRunningOnChromeOS` takes the release text from
//!   the `LSB_RELEASE` environment variable when `LSB_RELEASE_TIME` is set too,
//!   and otherwise from `/etc/lsb-release`, as the C++ does. A file that is not
//!   UTF-8 counts as unreadable. The C++ reads the bytes.
//! - `login_event_recorder`: `GetCollectedLoginEventsForTesting` returns a copy,
//!   not a reference.
//! - `login_event_recorder`: `std::sort` is replaced by a stable sort. Markers
//!   with the same time may come out in another order.
//! - `login_event_recorder`: `WriteTimes` with no markers returns without
//!   writing. The C++ `DCHECK`s that there are markers.
//! - `login_event_recorder`: `Stats::UptimeDouble` returns an `Option`.
//! - `auth_failure`: `GetErrorString` returns a `String`. The C++ `GetNetworkError`
//!   is a `CHECK`. The port gives the generic text when the network error is
//!   missing. A connection failure always has one, so the two agree.
//! - `combined_access_setup_operation`: the delegate is a `&dyn Delegate`, which
//!   the C++ `raw_ptr` is. A delegate that changes its state keeps it in a cell.
//!   The destructor callback runs in `Drop`. `operator<<` is `Display`.

pub mod auth_failure;
pub mod combined_access_setup_operation;
pub mod kcer_impl;
pub mod login_event_recorder;
