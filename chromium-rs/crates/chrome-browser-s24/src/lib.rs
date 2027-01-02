//! Rust port of files of Chromium's `chrome/browser/` (context hub, Glic,
//! dictation, enterprise, extensions, printing history, and other areas).
//!
//! ## State
//!
//! This crate has been accepted. Files with missing rows in `PORTED.tsv` do
//! not count as ported.
//!
//! ## Files ported
//!
//! Fully ported. The unit tests are ported too, except those listed under
//! "Tests not ported":
//!
//! - `chrome/browser/context_hub/auto_todos/auto_todo_entry.h`: [`auto_todo_entry`]
//! - `chrome/browser/context_hub/storage/context_hub_backend.h`: [`context_hub_backend`]
//! - `chrome/browser/contextual_tasks/contextual_tasks_context_scoring_utils.{h,cc}`: [`contextual_tasks_context_scoring_utils`]
//! - `chrome/browser/data_sharing/data_sharing_navigation_utils.{h,cc}`: [`data_sharing_navigation_utils`]
//! - `chrome/browser/dictation/dictation_multiplexer.{h,cc}`: [`dictation_multiplexer`]
//! - `chrome/browser/dictation/format_transcription.{h,cc}`: [`format_transcription`]
//! - `chrome/browser/dictation/session_state.{h,cc}`: [`session_state`]
//! - `chrome/browser/enterprise/connectors/device_trust/key_management/browser/commands/key_rotation_command.h`: [`key_rotation_command`]
//! - `chrome/browser/enterprise/data_controls/data_controls_dialog_factory.{h,cc}`: [`data_controls_dialog_factory`]
//! - `chrome/browser/enterprise/platform_auth/extensible_enterprise_sso_metadata.{h,cc}`: [`extensible_enterprise_sso_metadata`]
//! - `chrome/browser/enterprise/signin/enterprise_signin_prefs.{h,cc}`: [`enterprise_signin_prefs`]
//! - `chrome/browser/enterprise/signin/signals_disclaimer_metrics.h`: [`signals_disclaimer_metrics`]
//! - `chrome/browser/browser_actuator/profile_registry/profile_registry_metrics.h`: [`profile_registry_metrics`]
//! - `chrome/browser/extensions/api/downloads/download_extension_errors.h`: [`download_extension_errors`]
//! - `chrome/browser/extensions/api/image_writer_private/extraction_properties.{h,cc}`: [`extraction_properties`]
//! - `chrome/browser/extensions/api/sessions/session_id.{h,cc}`: [`session_id`]
//! - `chrome/browser/extensions/bookmarks/bookmarks_error_constants.{h,cc}`: [`bookmarks_error_constants`]
//! - `chrome/browser/glic/common/future_browser_features.h`: [`future_browser_features`]
//! - `chrome/browser/glic/public/glic_cui_tracker.{h,cc}`: [`glic_cui_tracker`]
//! - `chrome/browser/new_tab_page/modules/modules_constants.h`: [`modules_constants`]
//! - `chrome/browser/ash/printing/history/print_job_database_impl.{h,cc}`: [`print_job_database_impl`]
//! - `chrome/browser/glic/host/glic_skills_manager.h`: [`glic_skills_manager`]
//!
//! Partly ported, see "Differences from the C++" for what is missing:
//!
//! - `chrome/browser/browsing_data/chrome_browsing_data_lifetime_manager_delegate.h`: [`chrome_browsing_data_lifetime_manager_delegate`]
//! - `chrome/browser/chromeos/extensions/telemetry/api/diagnostics/diagnostics_api_metrics.{h,cc}`: [`diagnostics_api_metrics`]
//! - `chrome/browser/extensions/api/web_navigation/web_navigation_api_constants.{h,cc}`: [`web_navigation_api_constants`]
//!
//! ## Not ported
//!
//! - `chrome/browser/browsing_data/chrome_browsing_data_lifetime_manager_delegate_chromeos.cc`
//!   is not in this slice. It defines the ChromeOS `Create()` and the ChromeOS
//!   delegate. See [`chrome_browsing_data_lifetime_manager_delegate`].
//!
//! ## Tests not ported
//!
//! - `chrome/browser/glic/public/glic_cui_tracker_unittest.cc`: these tests
//!   are not ported, because their subclasses are in files that are not part
//!   of this slice: `WindowInvocationTrackerUsesCorrectPrefix`
//!   (`GlicWindowInvocationTracker`), `SubmitQueryTrackerUsesCorrectPrefix`,
//!   `SubmitQueryTrackerResolvesOnEvents`,
//!   `SubmitQueryTrackerCancelsOnNewSubmission`
//!   (`GlicSubmitQueryCuiTracker`),
//!   `ResponseCompletionTrackerCancelsOnNewSubmission`,
//!   `ResponseCompletionTrackerResolvesOnResponseStoppedSuccess`,
//!   `ResponseCompletionTrackerAbandonsOnCloseOrHide`,
//!   `ResponseCompletionTrackerAbandonsOnResponseStoppedByUser`,
//!   `ResponseCompletionTrackerFailsOnResponseStoppedOther`
//!   (`GlicResponseCompletionCuiTracker`),
//!   `FreImpressionTrackerResolvesOnOptInImpression`,
//!   `FreImpressionTrackerCancelsOnUserInputSubmittedForMessageFirstFre`,
//!   `FreImpressionTrackerAbandonsOnCloseOrHide` (`GlicFreImpressionCuiTracker`).
//!   The five base-class tests are ported in [`glic_cui_tracker`], with the
//!   same histogram names and values.
//! - Every other unit test of the slice is ported: the diagnostics API
//!   metrics, contextual tasks scoring, format transcription, and
//!   extensible enterprise SSO metadata.
//!
//! ## Differences from the C++
//!
//! - Histograms go to a [`chromium_base::metrics::Histograms`] handle passed
//!   in by the caller, not to the global UMA. Time comes from a
//!   [`chromium_base::time::Clock`], not the global `TimeTicks::Now()`.
//! - ICU character properties (`format_transcription`) are the
//!   `CharacterProperties` trait. The tests use a reference table in place of
//!   ICU.
//! - Null callbacks are `Option`. Callbacks that C++ runs on a sequence are
//!   plain boxed `FnOnce` values; the sequencing is the caller's job.
//! - `GlicCuiTracker` overridable methods are the `GlicCuiTrackerHooks` trait.
//! - `DataSharingNavigationUtils` is keyed by the `usize` web-contents id, not
//!   by a pointer, and its singleton is a thread-local with `with_instance`.
//! - `ContextualTasks` scoring takes the web contents as a generic
//!   `W: ?Sized` behind `Weak`, so the crate does not depend on the web
//!   contents crate.
//! - `DictationMultiplexer` holds `&mut dyn StreamProvider` in a map, and
//!   `StreamId` is a local newtype starting at 1.
//! - `OSStatus` is an `i32`. `RoutineArgumentTag` is a local enum with the 23
//!   union members, because the generated diagnostics routines module is not
//!   in `chromium-mojom`.
//! - `SessionId::parse` returns `Option` instead of a null `unique_ptr`.
//! - `ExtractionProperties` holds optional boxed or reference-counted closures.
//! - `ChromeBrowsingDataLifetimeManagerDelegate` ports the traits, the feature
//!   `kDeferClearBrowsingDataOnExitDuringChromeOSShutdown` (as
//!   `DEFER_CLEAR_BROWSING_DATA_ON_EXIT_DURING_CHROMEOS_SHUTDOWN`, disabled by
//!   default), and the non-ChromeOS `Create()` as `create_default_delegate`.
//!   The default handle's `ScopedKeepAlive` is the
//!   [`chrome_browsing_data_lifetime_manager_delegate::KeepAliveSource`] trait.
//!   The ChromeOS `Create()` is not ported, see "Not ported".
//! - `PrintJobDatabaseImpl` takes the storage from `ProtoDatabaseProvider`, and
//!   runs the storage's requests and callbacks on the task queue that it is
//!   given. The C++ uses a database sequence of its own. The entries are keyed
//!   by the bytes of the print job id. `get_print_jobs_from_proto_database` is
//!   public, where the C++ keeps it private for its test.
//! - `GlicSkillsManager` is a trait. Its Mojo handles, profile, tab and skill
//!   preview are associated types. `SkillsDialogType` is a local enum of
//!   `components/skills/public/skill.mojom`.
//! - `web_navigation_api_constants` ports the 17 key constants. The nine
//!   `kOn*` event names are declared `extern` in the header, but no file in the
//!   tree defines them, so they are not ported.
//! - `future_browser_features` functions take `&B` where the C++ takes a
//!   raw pointer. `get_browser_window_interface_weak_ptr` takes an `Option`,
//!   because the C++ `GetBrowserWindowInterfaceWeakPtr` accepts null and
//!   returns a null weak pointer for it.

pub mod auto_todo_entry;
pub mod bookmarks_error_constants;
pub mod chrome_browsing_data_lifetime_manager_delegate;
pub mod context_hub_backend;
pub mod contextual_tasks_context_scoring_utils;
pub mod data_controls_dialog_factory;
pub mod data_sharing_navigation_utils;
pub mod diagnostics_api_metrics;
pub mod dictation_multiplexer;
pub mod download_extension_errors;
pub mod enterprise_signin_prefs;
pub mod extensible_enterprise_sso_metadata;
pub mod extraction_properties;
pub mod format_transcription;
pub mod future_browser_features;
pub mod glic_cui_tracker;
pub mod glic_skills_manager;
pub mod key_rotation_command;
pub mod modules_constants;
pub mod print_job_database_impl;
pub mod profile_registry_metrics;
pub mod session_id;
pub mod session_state;
pub mod signals_disclaimer_metrics;
pub mod web_navigation_api_constants;
