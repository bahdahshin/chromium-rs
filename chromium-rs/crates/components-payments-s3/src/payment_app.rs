// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `components/payments/content/payment_app.h` and `payment_app.cc`.
//!
//! `PaymentApp` is an abstract class in C++: the Rust trait [`PaymentApp`]
//! has the same virtual methods, and the fields that the C++ base class keeps
//! are in [`PaymentAppBase`], which every implementation holds.

use std::cmp::Ordering;
use std::collections::BTreeSet;
use std::rc::Weak;

use components_payments_s2::payment_item::PaymentItem;
use components_visited_url_ranking_s1::payment_details_converter::PaymentRequestDetailsUpdate;
use services_metrics_s1::ukm_source_id::{SourceId, INVALID_SOURCE_ID};
use ui_gfx_codec_s1::skia::SkBitmap;
use url_s2::gurl::GURL;
use url_s3::origin::Origin;

use crate::payer_data::PayerData;
use crate::secure_payment_confirmation_model::String16;

/// `payments::PaymentApp::Type`: the type of an app instance.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PaymentAppType {
    /// Undefined type of payment app. Can be used for setting the default
    /// return value of an abstract class or an interface.
    Undefined,
    /// A 3rd-party platform-specific mobile app, such as an Android app.
    NativeMobileApp,
    /// A 3rd-party cross-platform service worker based payment app.
    ServiceWorkerApp,
    /// An internal 1st-party payment app, e.g., Google Pay on Chrome.
    Internal,
}

/// `payments::mojom::PaymentEventResponseType` from
/// `third_party/blink/public/mojom/payments/payment_app_events.mojom`. No crate
/// has the generated type, so it is written out here in the declaration order
/// of the mojom enum, which gives the same numbers.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PaymentEventResponseType {
    PayerNameEmpty,
    PayerEmailEmpty,
    PayerPhoneEmpty,
    PaymentDetailsAbsent,
    PaymentDetailsNotObject,
    PaymentDetailsStringifyError,
    PaymentEventBrowserError,
    PaymentEventInternalError,
    PaymentEventNoResponse,
    PaymentEventReject,
    PaymentEventServiceWorkerError,
    PaymentEventSuccess,
    PaymentEventTimeout,
    PaymentHandlerActivityDied,
    PaymentHandlerFailToLoadMainFrame,
    PaymentHandlerInsecureNavigation,
    PaymentHandlerInstallFailed,
    PaymentHandlerWindowClosing,
    PaymentMethodNameEmpty,
    ShippingAddressInvalid,
    ShippingOptionEmpty,
}

/// `PaymentApp::Delegate`: receives the result of an invoked payment app.
///
/// C++ passes the delegate as a `base::WeakPtr`, so the callbacks take `&self`
/// here; an implementation that keeps state uses interior mutability.
pub trait PaymentAppDelegate {
    /// Called with the method name (e.g., "https://google.com/pay") and the
    /// JSON-serialized stringified details.
    fn on_instrument_details_ready(
        &self,
        method_name: &str,
        stringified_details: &str,
        payer_data: &PayerData,
    );

    /// Called with a developer-facing error message to be used when rejecting
    /// `PaymentRequest.show()`.
    fn on_instrument_details_error(&self, error: PaymentEventResponseType, error_message: &str);
}

/// `PaymentApp::PaymentEntityLogo`: an accessibility label, an icon and its
/// URL. The icon may be null, as the C++ `unique_ptr` may be.
#[derive(Debug, Default)]
pub struct PaymentEntityLogo {
    /// The accessibility label.
    pub label: String16,
    /// The icon, or `None`.
    pub icon: Option<Box<SkBitmap>>,
    /// The URL of the entity.
    pub url: GURL,
}

impl PaymentEntityLogo {
    /// `PaymentEntityLogo(std::u16string, std::unique_ptr<SkBitmap>, GURL)`.
    pub fn new(label: String16, icon: Option<Box<SkBitmap>>, url: GURL) -> Self {
        Self { label, icon, url }
    }
}

/// The fields that the C++ `PaymentApp` base class holds: the icon resource
/// id, the type, and the set of payment methods the app supports.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PaymentAppBase {
    icon_resource_id: i32,
    type_: PaymentAppType,
    /// The set of payment methods supported by this app.
    app_method_names: BTreeSet<String>,
}

impl PaymentAppBase {
    /// `PaymentApp(int icon_resource_id, Type type)`.
    pub fn new(icon_resource_id: i32, type_: PaymentAppType) -> Self {
        Self {
            icon_resource_id,
            type_,
            app_method_names: BTreeSet::new(),
        }
    }

    /// The set of payment methods, for subclasses that fill it in.
    pub fn app_method_names_mut(&mut self) -> &mut BTreeSet<String> {
        &mut self.app_method_names
    }
}

/// `payments::PaymentApp`: the base of a payment app in Payment Request.
///
/// Methods that the C++ declares pure virtual have no body here. Methods with
/// a body in the C++ have a default with the same behaviour.
pub trait PaymentApp {
    /// The fields of the C++ base class.
    fn base(&self) -> &PaymentAppBase;

    /// `InvokePaymentApp(base::WeakPtr<Delegate> delegate)`: calls into the
    /// delegate on success or error.
    fn invoke_payment_app(&mut self, delegate: Weak<dyn PaymentAppDelegate>);

    /// `OnPaymentAppWindowClosed()`: called when the payment app window has
    /// closed.
    fn on_payment_app_window_closed(&mut self) {}

    /// Whether the app is complete to be used for payment without further
    /// editing.
    fn is_complete_for_payment(&self) -> bool;

    /// Whether the app can be preselected in the payment sheet.
    fn can_preselect(&self) -> bool;

    /// A message for the user about what is missing for the app to be
    /// complete for payment.
    fn get_missing_info_label(&self) -> String16;

    /// This app's answer for `PaymentRequest.hasEnrolledInstrument()`.
    fn has_enrolled_instrument(&self) -> bool;

    /// Whether this payment app needs installation before it can be used.
    fn needs_installation(&self) -> bool;

    /// The non-human readable identifier for this payment app.
    fn get_id(&self) -> String;

    /// The origin of the payment handler, if applicable.
    fn get_payment_handler_origin(&self) -> Option<Origin> {
        None
    }

    /// The sub/label of the payment app, to be displayed to the user.
    fn get_label(&self) -> String16;

    /// The sublabel of the payment app, to be displayed to the user.
    fn get_sublabel(&self) -> String16;

    /// The icon bitmap, or `None`.
    fn icon_bitmap(&self) -> Option<&SkBitmap> {
        None
    }

    /// The payment entities logos to be displayed to the user.
    fn get_payment_entities_logos(&mut self) -> Vec<&mut PaymentEntityLogo> {
        Vec::new()
    }

    /// The total amount for this payment app. Only the secure payment
    /// confirmation app has one. For any other app this is a programming error
    /// and it panics, as `NOTREACHED()` does in C++.
    fn get_total_for_spc(&self) -> Option<&PaymentItem> {
        unreachable!("Only SecurePaymentConfirmationApp is expected to return the total.")
    }

    /// The identifier for another payment app that should be hidden when this
    /// payment app is present.
    fn get_application_identifier_to_hide(&self) -> String {
        String::new()
    }

    /// The set of identifiers of other apps that would cause this app to be
    /// hidden, if any of them are present.
    fn get_application_identifiers_that_hide_this_app(&self) -> BTreeSet<String> {
        BTreeSet::new()
    }

    /// Whether this payment app can be used to fulfill a request specifying
    /// `method` as supported method of payment.
    fn is_valid_for_modifier(&self, method: &str) -> bool;

    /// `IsValidForPaymentMethodIdentifier`: whether this payment app can handle
    /// payments for the given payment method identifier.
    fn is_valid_for_payment_method_identifier(&self, payment_method_identifier: &str) -> bool {
        self.base()
            .app_method_names
            .contains(payment_method_identifier)
    }

    /// Whether this payment app can collect and return the shipping address.
    fn handles_shipping_address(&self) -> bool;

    /// Whether this payment app can collect and return the payer name.
    fn handles_payer_name(&self) -> bool;

    /// Whether this payment app can collect and return the payer email.
    fn handles_payer_email(&self) -> bool;

    /// Whether this payment app can collect and return the payer phone.
    fn handles_payer_phone(&self) -> bool;

    /// `GetAppMethodNames()`: the set of payment methods supported by this app.
    fn get_app_method_names(&self) -> &BTreeSet<String> {
        &self.base().app_method_names
    }

    /// `icon_resource_id()`.
    fn icon_resource_id(&self) -> i32 {
        self.base().icon_resource_id
    }

    /// `type()`.
    fn type_(&self) -> PaymentAppType {
        self.base().type_
    }

    /// `UkmSourceId()`: the invalid source id unless the app has one.
    fn ukm_source_id(&mut self) -> SourceId {
        INVALID_SOURCE_ID
    }

    /// `SetPaymentHandlerHost(base::WeakPtr<PaymentHandlerHost>)`: optionally
    /// bind to the events generated by the invoked payment handler. The host
    /// type is not in a crate yet, so any `Weak` is accepted here and the
    /// default ignores it.
    fn set_payment_handler_host<H: ?Sized>(&mut self, _payment_handler_host: Weak<H>)
    where
        Self: Sized,
    {
    }

    /// `IsWaitingForPaymentDetailsUpdate()`: whether the merchant is expected to
    /// update the purchase price.
    fn is_waiting_for_payment_details_update(&self) -> bool {
        false
    }

    /// `UpdateWith(mojom::PaymentRequestDetailsUpdatePtr)`: notifies the app of
    /// the updated details.
    fn update_with(&mut self, _details_update: PaymentRequestDetailsUpdate) {}

    /// `OnPaymentDetailsNotUpdated()`: the merchant did not change the details.
    fn on_payment_details_not_updated(&mut self) {}

    /// `AbortPaymentApp(base::OnceCallback<void(bool)>)`: requests the invoked
    /// payment app to abort. The default reports that nothing was aborted.
    fn abort_payment_app(&mut self, abort_callback: Box<dyn FnOnce(bool)>) {
        abort_callback(false);
    }

    /// `IsPreferred()`: whether this app should be chosen over other apps.
    fn is_preferred(&self) -> bool {
        false
    }

    /// `SetAppSpecificResponseFields(mojom::PaymentResponsePtr)`: the response
    /// type is generated from the payment mojom, which no crate has, so the
    /// response type is a parameter. The default returns it unchanged. Not
    /// callable through `dyn PaymentApp`.
    fn set_app_specific_response_fields<R>(&self, response: R) -> R
    where
        Self: Sized,
    {
        response
    }
}

/// `PaymentApp::AsWeakPtr()`: a weak reference to an app that its owner holds
/// in an `Rc`. The C++ method is virtual and returns `WeakPtr<PaymentApp>`; in
/// Rust the owner that holds the `Rc` makes the weak reference.
pub fn as_weak_ptr<T: PaymentApp + 'static>(app: &std::rc::Rc<T>) -> Weak<T> {
    std::rc::Rc::downgrade(app)
}

/// `GetSortingGroup(const PaymentApp&)`: orders the apps by their group.
/// 1. Built-in available 1st-party payment handlers.
/// 2. Installed or just-in-time installable payment handlers.
fn get_sorting_group(app: &dyn PaymentApp) -> i32 {
    match app.type_() {
        PaymentAppType::Internal => 1,
        PaymentAppType::ServiceWorkerApp | PaymentAppType::NativeMobileApp => 2,
        PaymentAppType::Undefined => unreachable!(),
    }
}

/// `PaymentApp::operator<`: true if `lhs` sorts before `rhs`.
fn payment_app_less(lhs: &dyn PaymentApp, rhs: &dyn PaymentApp) -> bool {
    let sorting_group = get_sorting_group(lhs);
    let other_sorting_group = get_sorting_group(rhs);
    // First sort payment apps by their sorting group.
    if sorting_group != other_sorting_group {
        return sorting_group < other_sorting_group;
    }

    // SW based payment apps are sorted based on whether they will handle
    // shipping delegation or not.
    if lhs.handles_shipping_address() != rhs.handles_shipping_address() {
        return lhs.handles_shipping_address();
    }

    // SW based payment apps are sorted based on the number of the contact
    // field delegations that they will handle.
    let contact_count = |app: &dyn PaymentApp| -> i32 {
        i32::from(app.handles_payer_email())
            + i32::from(app.handles_payer_name())
            + i32::from(app.handles_payer_phone())
    };
    let contact_delegations_diff = contact_count(lhs) - contact_count(rhs);
    if contact_delegations_diff != 0 {
        return contact_delegations_diff > 0;
    }

    // SW based payment apps are sorted based on whether they can be
    // pre-selected or not.
    if lhs.can_preselect() != rhs.can_preselect() {
        return lhs.can_preselect();
    }
    false
}

/// The three-way order that the sort uses, built from `payment_app_less`.
fn payment_app_order(lhs: &dyn PaymentApp, rhs: &dyn PaymentApp) -> Ordering {
    if payment_app_less(lhs, rhs) {
        Ordering::Less
    } else if payment_app_less(rhs, lhs) {
        Ordering::Greater
    } else {
        Ordering::Equal
    }
}

/// `PaymentApp::SortApps(std::vector<std::unique_ptr<PaymentApp>>*)`: sorts
/// the apps with the order of `PaymentApp`. The sort is stable; `std::sort` in
/// C++ is not, so apps that compare equal can end in another order.
pub fn sort_apps_owned(apps: &mut [Box<dyn PaymentApp>]) {
    apps.sort_by(|lhs, rhs| payment_app_order(lhs.as_ref(), rhs.as_ref()));
}

/// `PaymentApp::SortApps(std::vector<PaymentApp*>*)`: the same sort for apps
/// that are borrowed.
pub fn sort_apps(apps: &mut [&dyn PaymentApp]) {
    apps.sort_by(|lhs, rhs| payment_app_order(*lhs, *rhs));
}

#[cfg(test)]
mod unittest;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn mojom_enum_values_follow_declaration_order() {
        assert_eq!(PaymentEventResponseType::PayerNameEmpty as i32, 0);
        assert_eq!(PaymentEventResponseType::PaymentEventSuccess as i32, 11);
        assert_eq!(PaymentEventResponseType::ShippingOptionEmpty as i32, 20);
    }
}
