// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Rust port of the `components-payments-s3` slice of Chromium's payments,
//! PDF, blocked content, input, UI and history components.
//!
//! ## State
//!
//! This crate has not been accepted, because the tests of the web payments
//! table and some parts of the payment apps are not ported.
//!
//! ## C++ files covered
//! - `components/payments/core/payer_data.h` and `.cc`: [`payer_data`].
//! - `components/payments/core/payment_address.h` and `.cc`: [`payment_address`].
//! - `components/payments/core/url_util.h` and `.cc`: [`url_util`].
//! - `components/payments/core/web_payments_table.h` and `.cc`: [`web_payments_table`].
//! - `components/payments/content/payment_app.h` and `.cc`: [`payment_app`].
//! - `components/payments/content/secure_payment_confirmation_model.h` and `.cc`:
//!   [`secure_payment_confirmation_model`].
//! - `components/payments/content/secure_payment_confirmation_view.h`:
//!   [`secure_payment_confirmation_view`].
//! - `components/payments/content/browser_binding/browser_bound_key_store.h`:
//!   [`browser_bound_key_store`].
//! - `components/ttc/app/public/conversation.h`: [`ttc_conversation`].
//! - `components/pdf/browser/pdf_document_helper_client.h`:
//!   [`pdf_document_helper_client`].
//! - `components/blocked_content/popup_navigation_delegate.h`:
//!   [`popup_navigation_delegate`].
//! - `components/input/input_event_ack_state.h` and `.cc`:
//!   [`input_event_ack_state`].
//! - `components/renderer_context_menu/render_view_context_menu_observer.h` and `.cc`:
//!   [`render_view_context_menu_observer`].
//! - `components/history_clusters/core/similar_visit.h`: [`similar_visit`].
//! - `components/visited_url_ranking/public/fetch_result.h` and `.cc`:
//!   [`fetch_result`].
//! - `components/feedback/redaction_tool/url_canon_stdstring.h` and `.cc`:
//!   [`url_canon_stdstring`].
//! - `components/find_in_page/find_notification_details.h`:
//!   [`find_notification_details`].
//! - `components/media_message_center/notification_theme.h` and `.cc`:
//!   [`notification_theme`].
//! - `components/web_modal/modal_dialog_host.h` and `.cc`: [`modal_dialog_host`].
//! - `components/activity_reporter/features.h` and `.cc`:
//!   [`activity_reporter_features`].
//! - `components/on_device_translation/public/pref_names.h` and `.cc`:
//!   [`on_device_translation_pref_names`].
//! - `components/actor/core/shared_types.h` and `.cc`: [`actor_shared_types`].
//! - `components/web_distiller/core/article_entry.h` and `.cc`: [`article_entry`].
//! - `components/webui/flags/flags_ui_constants.h` and `.cc`: [`flags_ui_constants`].
//!
//! ## Not ported
//! - `components/payments/content/payment_app.h` is ported with the mojom and
//!   `PaymentHandlerHost` types written out where no crate has them: see
//!   `PaymentEventResponseType` and the generic `set_app_specific_response_fields`.
//! - `components/remote_cocoa/browser/application_host.h`: Apple only.
//! - `components/payments/content/browser_binding/browser_bound_key_store.h`:
//!   `GetBrowserBoundKeyStoreInstance` is defined in the desktop and Android
//!   sources, which are not in this slice. Its key-store class needs
//!   `crypto::UnexportableKeyProvider`, which no crate has.
//! - `components/payments/content/secure_payment_confirmation_view.h`: the
//!   static `Create` factory is defined by the platform views, which are not in
//!   this slice.
//! - `components/payments/core/web_payments_table.cc`: `RazeForTest` needs
//!   `sql::Database::Raze`, which the `sql` trait of `third_party_api` does not have.
//!
//! ## Tests not ported
//! - `components/payments/core/web_payments_table_unittest.cc` (833 lines):
//!   the tests run the table on a real SQLite database. The workspace has no
//!   SQLite engine behind the `sql::Database` trait.
//! - `components/payments/content/payment_app_unittest.cc` (two tests,
//!   `SortApps` and `SortAppsBasedOnSupportedDelegations`): they build
//!   `ServiceWorkerPaymentApp` and `PaymentRequestSpec`, whose implementation
//!   files `components/payments/content/service_worker_payment_app.cc` and
//!   `payment_request_spec.cc` are in no slice. This slice has only the
//!   `PaymentApp` interface.
//! - Ported: `payment_address_unittest` (earlier pass), `url_util_unittest`
//!   (all 12 tests), `secure_payment_confirmation_model_unittest` (its
//!   `SmokeTest`), `article_entry_unittest`, `shared_types_unittest`.
//!
//! ## Differences from the C++
//! - `std::u16string` values are `Vec<u16>` (`String16`). Text from the
//!   payment data is kept as `String`.
//! - `base::WeakPtr` is `std::rc::Weak`. A `PaymentApp` that hands out a weak
//!   reference is held in an `Rc` by its owner, and `as_weak_ptr` takes that `Rc`.
//! - The `std::sort` of the payment apps is stable in the port. Apps that compare
//!   equal can end in another order than in C++.
//! - `PaymentApp` methods such as `set_app_specific_response_fields` and
//!   `set_payment_handler_host` are generic over the response or host type, so
//!   they are callable only on a concrete type, not through `dyn PaymentApp`.
//! - The `LOG` calls of `web_payments_table.cc` are not written.
//! - Callbacks that the C++ stores as `base::OnceCallback` or
//!   `base::RepeatingCallback` are `Box<dyn FnOnce>` or `Box<dyn FnMut>`.
//! - `PaymentEntityLogo` and `SecurePaymentConfirmationModel` hold the logos and the
//!   instrument icon as references with the lifetime of the payment app that owns them.
//! - `UrlUtil` takes its `UrlUtilDeps` (the URL functions and the secure origin
//!   allowlist) as an argument. The C++ reads the allowlist from the command line.
//! - `PDFDocumentHelperClient`, `ModalDialogHost`, `PopupNavigationDelegate` and
//!   the other interface headers are traits with associated types for the
//!   browser classes that are not in a crate.

pub mod activity_reporter_features;
pub mod actor_shared_types;
pub mod article_entry;
pub mod browser_bound_key_store;
pub mod fetch_result;
pub mod find_notification_details;
pub mod flags_ui_constants;
pub mod input_event_ack_state;
pub mod modal_dialog_host;
pub mod notification_theme;
pub mod on_device_translation_pref_names;
pub mod payer_data;
pub mod payment_address;
pub mod payment_app;
pub mod pdf_document_helper_client;
pub mod popup_navigation_delegate;
pub mod render_view_context_menu_observer;
pub mod secure_payment_confirmation_model;
pub mod secure_payment_confirmation_view;
pub mod similar_visit;
pub mod ttc_conversation;
pub mod url_canon_stdstring;
pub mod url_util;
pub mod web_payments_table;
