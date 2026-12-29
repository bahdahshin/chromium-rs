// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Rust port of files from Chromium's `components/autofill`,
//! `components/password_manager` and `storage/browser`.
//!
//! The modules follow the C++ paths. Each C++ header and source pair is one
//! module with the same name.
//!
//! ## C++ files covered
//!
//! - `components/autofill/content/renderer/prefilled_values_detector.h` and `.cc`
//! - `components/autofill/core/browser/integrators/custom_form_controls/metrics/custom_form_control_metrics.h` and `.cc`
//! - `components/autofill/core/browser/payments/card_unmask_delegate.h` and `.cc`
//! - `components/autofill/core/browser/payments/wait_for_signal_or_timeout.h` and `.cc`
//! - `components/autofill/core/browser/payments/webauthn_callback_types.h`
//! - `components/autofill/core/browser/webdata/autocomplete/autocomplete_entry_label_sensitive.h` and `.cc`
//! - `components/autofill/core/browser/webdata/autofill_sync_bridge_util.h`
//! - `components/autofill/core/browser/webdata/payments/payments_sync_util.h` and `.cc`
//! - `components/autofill/core/common/autofill_l10n_util.h` and `.cc`
//! - `components/autofill/core/common/logging/stream_operator_util.h`
//! - `components/password_manager/core/browser/credentials_filter.h`
//! - `components/password_manager/core/browser/form_submission_observer.h`
//! - `components/password_manager/core/browser/leak_detection/leak_detection_types.h`
//! - `components/password_manager/core/browser/manage_passwords_referrer.h`
//! - `components/password_manager/core/browser/password_form_prediction_waiter.h` and `.cc`
//! - `components/password_manager/core/browser/password_manual_fallback_metrics_recorder.h` and `.cc`
//! - `components/password_manager/core/browser/password_store/encrypt_decrypt_interface.h`
//! - `components/password_manager/core/browser/password_store/smart_bubble_stats_store.h`
//! - `components/password_manager/core/browser/password_suggestion_flow.h`
//! - `components/password_manager/core/browser/split_stores_and_local_upm.h` and `.cc`
//! - `components/password_manager/core/browser/webauthn_credentials_delegate.h`
//! - `components/password_manager/core/common/browser_assisted_login_type.h`
//! - `components/password_manager/core/common/credential_manager_types.h` and `.cc`
//! - `storage/browser/blob/blob_storage_constants.h` and `.cc`
//! - `storage/browser/blob/features.h` and `.cc`
//! - `storage/browser/file_system/copy_or_move_file_validator.h`
//! - `storage/browser/file_system/file_permission_policy.h`
//! - `storage/browser/file_system/file_system_features.h` and `.cc`
//! - `storage/browser/file_system/file_system_options.h` and `.cc`
//! - `storage/browser/file_system/open_file_system_mode.h`
//! - `storage/browser/file_system/quota/quota_limit_type.h`
//! - `storage/browser/file_system/task_runner_bound_observer_list.h`
//! - `storage/browser/quota/quota_device_info_helper.h` and `.cc`
//! - `storage/browser/quota/quota_features.h` and `.cc`
//! - `storage/browser/quota/quota_settings.h` and `.cc`
//!
//! ## Not ported
//!
//! - `GetDefaultDeviceInfoHelper` in `quota_settings.cc`. It returns a
//!   process-wide helper that asks the operating system for the disk and the
//!   memory. The port has no operating system query; callers pass their own
//!   [`QuotaDeviceInfoHelper`](storage::browser::quota::quota_device_info_helper::QuotaDeviceInfoHelper).
//! - The Android branch of `blob_storage_constants.h`: the values for Android
//!   are not ported. The values for the other systems are.
//!
//! ## Tests not ported
//!
//! - `storage/browser/file_system/copy_or_move_file_validator_unittest.cc`, five
//!   tests. They copy and move files through the file system context, with its
//!   backends and the quota manager. No crate ports these, and the copy and move
//!   operations are not in this slice. The validator and its factory are ported
//!   as traits.
//! - `components/password_manager/core/browser/password_manual_fallback_metrics_recorder_unittest.cc`
//!   has a fixture but no tests.
//!
//! ## Differences from the C++
//!
//! - The C++ records to the global UMA histograms. The ports take a
//!   `chromium_base::metrics::Histograms` handle, and record the values there.
//! - The C++ callbacks are `base::OnceCallback`s and `base::RepeatingCallback`s.
//!   They are `Box<dyn FnOnce(..)>` and `Fn` closures here.
//! - `GetNominalDynamicSettings` runs on the calling thread and calls its
//!   callback before it returns. The C++ runs on a thread pool.
//! - `PasswordFormPredictionWaiter` and `WaitForSignalOrTimeout` post their
//!   timers to the `chromium_base::task::TaskQueue` they are given. A client that
//!   is no longer alive gets no calls. The C++ holds a raw pointer to it.
//! - `TaskRunnerBoundObserverList` keeps its observers in the order they were
//!   added. The C++ `std::map` is ordered by pointer.
//! - `BlobStorageLimits::from_command_line` returns an error where the C++ CHECKs
//!   a switch that cannot be parsed, or an invalid result.
//! - `RandomizeByPercentage` returns `None` where the C++ CHECKs its arguments.
//! - Overloaded C++ functions have a Rust name each, such as
//!   `encrypted_string` and `encrypted_secure_string`.
//! - Types that are not ported in any crate are type parameters of the traits
//!   that use them: `PasswordForm`, `PasswordStoreConsumer`, `PasskeyCredential`,
//!   `FileSystemURL` and `base::File::Error`. ICU collators and the Android
//!   device information are traits that the caller supplies.
//! - The C++ `CredentialInfo` constructor assigns to its parameters after they
//!   have been moved into the members. That does not change the object, and the
//!   port stores the fields as given.
//! - Strings are UTF-16 as `Vec<u16>`, as the C++ `std::u16string` is. Bytes that
//!   are logged are printed as UTF-8, with U+FFFD for bytes that are not UTF-8.
//! - `get_hard_coded_settings` wraps on overflow of its product.

pub mod components {
    pub mod autofill {
        pub mod content {
            pub mod renderer {
                pub mod prefilled_values_detector;
            }
        }
        pub mod core {
            pub mod browser {
                pub mod integrators {
                    pub mod custom_form_controls {
                        pub mod metrics {
                            pub mod custom_form_control_metrics;
                        }
                    }
                }
                pub mod payments {
                    pub mod card_unmask_delegate;
                    pub mod wait_for_signal_or_timeout;
                    pub mod webauthn_callback_types;
                }
                pub mod webdata {
                    pub mod autocomplete {
                        pub mod autocomplete_entry_label_sensitive;
                    }
                    pub mod autofill_sync_bridge_util;
                    pub mod payments {
                        pub mod payments_sync_util;
                    }
                }
            }
            pub mod common {
                pub mod autofill_l10n_util;
                pub mod logging {
                    pub mod stream_operator_util;
                }
            }
        }
    }
    pub mod password_manager {
        pub mod core {
            pub mod browser {
                pub mod leak_detection {
                    pub mod leak_detection_types;
                }
                pub mod password_store {
                    pub mod encrypt_decrypt_interface;
                    pub mod smart_bubble_stats_store;
                }
                pub mod credentials_filter;
                pub mod form_submission_observer;
                pub mod manage_passwords_referrer;
                pub mod password_form_prediction_waiter;
                pub mod password_manual_fallback_metrics_recorder;
                pub mod password_suggestion_flow;
                pub mod split_stores_and_local_upm;
                pub mod webauthn_credentials_delegate;
            }
            pub mod common {
                pub mod browser_assisted_login_type;
                pub mod credential_manager_types;
            }
        }
    }
}

pub mod storage {
    pub mod browser {
        pub mod blob {
            pub mod blob_storage_constants;
            pub mod features;
        }
        pub mod file_system {
            pub mod copy_or_move_file_validator;
            pub mod file_permission_policy;
            pub mod file_system_features;
            pub mod file_system_options;
            pub mod open_file_system_mode;
            pub mod task_runner_bound_observer_list;
            pub mod quota {
                pub mod quota_limit_type;
            }
        }
        pub mod quota {
            pub mod quota_device_info_helper;
            pub mod quota_features;
            pub mod quota_settings;
        }
    }
}
