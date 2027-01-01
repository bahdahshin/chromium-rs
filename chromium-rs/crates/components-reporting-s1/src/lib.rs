//! Rust port of these C++ files:
//!
//! - `components/reporting/util/status.h` and `status.cc`: [`status`].
//! - `components/reporting/resources/resource_manager.h` and `.cc`:
//!   [`resource_manager`].
//! - `components/reporting/storage/storage_configuration.h` and `.cc`:
//!   [`storage_configuration`].
//! - `components/tabs/public/tab_context_menu_command.h`:
//!   [`tab_context_menu_command`].
//! - `components/tabs/public/supports_handles.h`, with the definitions of
//!   `components/tabs/impl/supports_handles.cc` that it declares:
//!   [`supports_handles`].
//! - `components/origin_matcher/origin_matcher_internal.h` and `.cc`:
//!   [`origin_matcher_internal`].
//! - `components/value_store/value_store.h` and `.cc`: [`value_store`].
//! - `components/value_store/value_store_change.h` and `.cc`:
//!   [`value_store_change`].
//! - `components/shared_highlighting/core/common/fragment_directives_constants.h`
//!   and `.cc`: [`fragment_directives_constants`].
//! - `components/shared_highlighting/core/common/text_fragment.h` and `.cc`:
//!   [`text_fragment`].
//! - `components/page_load_metrics/browser/observers/use_counter/at_most_once_enum_uma_deferrer.h`
//!   and `.cc`: [`at_most_once_enum_uma_deferrer`].
//! - `components/page_load_metrics/common/page_load_metrics_util.h` and `.cc`:
//!   [`page_load_metrics_util`].
//! - `components/page_load_metrics/google/browser/gws_session_state.h` and
//!   `.cc`: [`gws_session_state`].
//!
//! Every function of these files is ported, except the ones named below.
//!
//! ## State
//!
//! This crate has been accepted. Files with missing rows in `PORTED.tsv` do
//! not count as ported.
//!
//! ## Not ported
//!
//! - `DECLARE_BASE_HANDLE_FACTORY` with a base class: Rust has no class
//!   hierarchy. One `HandleFactory<T>` serves one object type.
//! - `DECLARE_HANDLE_FACTORY_EXPORT`: Rust needs no export macro. The
//!   `define_handle_factory` macro covers `DECLARE_HANDLE_FACTORY` and
//!   `DEFINE_HANDLE_FACTORY`.
//!
//! ## Tests not ported
//!
//! - `status_unittest.cc`: `CallbackAfterDeletion` is ported without the task
//!   environment and the sequence. The wrapped callback is dropped unrun and
//!   receives the failure, which is the behaviour the test checks.
//! - `status_unittest.cc`: `CheckOK` is ported as a check that the status is
//!   OK. `DCHECK_OK` has no separate test.
//!
//! All other tests of these files are ported with the same inputs and expected
//! values: `resource_manager_unittest.cc` (17 tests, each for the 16 MiB and the
//! 4 MiB totals), `supports_handles_unittest.cc`, `text_fragment_unittest.cc`,
//! `at_most_once_enum_uma_deferrer_unittest.cc` and
//! `value_store_change_unittest.cc`.
//!
//! ## Differences from the C++
//!
//! - `error::Code` is an `i32`, so codes outside the list are kept, as in C++.
//! - `Status::new` takes the message as `impl Into<String>`.
//! - `Scoped` is a struct with `run` and `Drop`, not a subclass of a callback.
//!   Move assignment is the ordinary Rust move.
//! - The `value_store` dictionary is a `BTreeMap`, as `chromium_base::value::Dict`.
//! - `ResourceManager` is used through an `Arc`. Its callbacks run on one
//!   background thread, in the order they were queued, which replaces the
//!   sequenced task runner of the ThreadPool. A waiting callback is posted to
//!   the `RemotePoster` that the caller gives, as `BindPostTaskToCurrentDefault`
//!   does. In the `Actor` test the resource is released at once, where the C++
//!   waits one second of mock time first; the test waits in real time.
//! - `SupportsHandles` objects are created with `SupportsHandles::new_object`
//!   inside an `Rc`. `Handle::get` returns `Rc<T>` and takes the factory as an
//!   argument, instead of a raw pointer from a global factory.
//! - `StorageOptions` and `QueueOptions` take and return the value in their
//!   `set_*` methods. `base::FilePath` is `std::path::PathBuf`.
//! - `ValueStore` is a trait. Its overloads have suffixes: `get_multiple`,
//!   `get_all`, `get_bytes_in_use_keys`, `set_multiple` and so on.
//! - `AtMostOnceEnumUmaDeferrer` records into a `Histograms` that the caller
//!   gives, instead of finding the histogram by name.
//! - `GWSSessionState` records its histograms into a `Histograms` on drop, and
//!   is shared through an `Rc` that the browser context stores.

pub mod at_most_once_enum_uma_deferrer;
pub mod fragment_directives_constants;
pub mod gws_session_state;
pub mod origin_matcher_internal;
pub mod page_load_metrics_util;
pub mod resource_manager;
pub mod status;
pub mod storage_configuration;
pub mod supports_handles;
pub mod tab_context_menu_command;
pub mod text_fragment;
pub mod value_store;
pub mod value_store_change;
