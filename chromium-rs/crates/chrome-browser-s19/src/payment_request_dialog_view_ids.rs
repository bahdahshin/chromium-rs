// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chrome/browser/ui/views/payments/payment_request_dialog_view_ids.h`.
//!
//! The values continue after the Autofill field types, as in C++: the first
//! value is `MAX_VALID_FIELD_TYPE`.

use components_autofill_s4::field_types::FieldType;

/// `payments::DialogViewID`. Each value is the number of a view in the
/// payment dialog.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[repr(i32)]
pub enum DialogViewId {
    ViewIdNone = FieldType::MAX_VALID_FIELD_TYPE as i32,
    ContentView,
    // The following are views::Button (clickable).
    PaymentSheetContactInfoSection,
    PaymentSheetSummarySection,
    PaymentSheetPaymentMethodSection,
    PaymentSheetShippingAddressSection,
    PaymentSheetShippingOptionSection,
    PaymentMethodAddCardButton,
    PaymentMethodAddShippingButton,
    PaymentMethodAddContactButton,
    EditorSaveButton,
    PayButton,
    CancelButton,
    BackButton,
    CvcPromptConfirmButton,
    AddBillingAddressButton,
    SaveAddressButton,
    EditItemButton,
    // The following are buttons that are displayed inline in the Payment Sheet
    // sections when no option is selected or available.
    PaymentSheetContactInfoSectionButton,
    PaymentSheetPaymentMethodSectionButton,
    PaymentSheetShippingAddressSectionButton,
    PaymentSheetShippingOptionSectionButton,
    // The following are StyledLabel objects.
    OrderSummaryTotalAmountLabel,
    OrderSummaryTotalCurrencyLabel,
    OrderSummaryLineItem1,
    OrderSummaryLineItem2,
    OrderSummaryLineItem3,
    DataSourceLabel,
    // This is the title used at the top of each sheet.
    SheetTitle,
    // The following are Label objects.
    ShippingOptionDescription,
    ShippingOptionAmount,
    // Used in warning labels. This is unique at the scope of the each sheet.
    WarningLabel,
    // Used in profile labels to annotate each line of the grouping.
    ProfileLabelLine1,
    ProfileLabelLine2,
    ProfileLabelLine3,
    ProfileLabelError,
    // The following are views contained within the Payment Method Sheet.
    ContactInfoSheetListView,
    PaymentMethodSheetListView,
    ShippingAddressSheetListView,
    // Used in selectable rows. Each row in a view reuses this ID, but the ID is
    // unique at the scope of the parent row.
    CheckmarkView,
    // The CVC text field in the unmask sheet. Deprecated; remove usage.
    CvcPromptTextField,
    // The following are the ids for the individual sheets.
    ContactInfoEditorSheet,
    CreditCardEditorSheet,
    ErrorSheet,
    OrderSummarySheet,
    PaymentRequestSheet,
    ShippingAddressEditorSheet,
    // The sheet opens payment app window.
    PaymentAppOpenedWindowSheet,
    // The icon displayed in the header for a payment app's window.
    PaymentAppHeaderIcon,
    // The header view of a payment app's window.
    PaymentAppHeader,
    // The scroll view of the payment sheet.
    PaymentSheetScrollView,
    // Used to offset the IDs of input fields, which gets added to the Autofill
    // type value they represent.
    InputFieldTypeOffset,
    // Used to label the error labels with an offset, which gets added to the
    // Autofill type value they represent: INPUT_FIELD_TYPE_OFFSET (273) plus
    // MAX_VALID_FIELD_TYPE (222).
    ErrorLabelOffset = 495,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn numbering_follows_the_field_types() {
        let max = FieldType::MAX_VALID_FIELD_TYPE as i32;
        assert_eq!(DialogViewId::ViewIdNone as i32, max);
        assert_eq!(DialogViewId::ContentView as i32, max + 1);
        assert_eq!(
            DialogViewId::InputFieldTypeOffset as i32,
            DialogViewId::PaymentSheetScrollView as i32 + 1
        );
        assert_eq!(
            DialogViewId::ErrorLabelOffset as i32,
            DialogViewId::InputFieldTypeOffset as i32 + max
        );
    }
}
