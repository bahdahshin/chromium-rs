// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! The `IDS_AUTOFILL_AI_...` string ids that the entity and attribute names
//! use. The numbers are given out at build time, so this is an enum with the
//! C++ names in Rust style. The text comes from [`L10nStrings`].

/// The string ids of `components/strings/grit/components_strings.h` used by
/// `entity_type.cc`. The C++ name is `IDS_AUTOFILL_AI_` followed by the
/// variant name in upper case with underscores.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum StringId {
    DriversLicenseNameAttributeName,
    DriversLicenseStateAttributeName,
    DriversLicenseNumberAttributeName,
    DriversLicenseNumberAttributeNameNew,
    DriversLicenseExpirationDateAttributeName,
    DriversLicenseIssueDateAttributeName,
    FlightReservationFlightNumberAttributeName,
    FlightReservationTicketNumberAttributeName,
    FlightReservationConfirmationCodeAttributeName,
    FlightReservationPassengerNameAttributeName,
    FlightReservationDepartureAirportAttributeName,
    FlightReservationArrivalAirportAttributeName,
    FlightReservationDepartureDateAttributeName,
    OrderDateAttributeName,
    OrderAccountAttributeName,
    OrderIdAttributeName,
    OrderMerchantDomainAttributeName,
    OrderMerchantNameAttributeName,
    OrderProductNamesAttributeName,
    ShipmentCarrierNameAttributeName,
    ShipmentCarrierDomainAttributeName,
    ShipmentTrackingNumberAttributeName,
    ShipmentDeliveryZipCodeAttributeName,
    ShipmentShippedDateAttributeName,
    ShipmentMerchantNameAttributeName,
    ShipmentProductNamesAttributeName,
    KnownTravelerNumberNameAttributeName,
    KnownTravelerNumberAttributeName,
    KnownTravelerNumberExpirationDateAttributeName,
    NationalIdCardNameAttributeName,
    NationalIdCardCountryAttributeName,
    NationalIdCardCountryAttributeNameNew,
    NationalIdCardNumberAttributeName,
    NationalIdCardIssueDateAttributeName,
    NationalIdCardIssueDateAttributeNameNew,
    NationalIdCardExpirationDateAttributeName,
    PassportNameAttributeName,
    PassportNumberAttributeName,
    PassportCountryAttributeName,
    PassportExpirationDateAttributeName,
    PassportIssueDateAttributeName,
    RedressNumberNameAttributeName,
    RedressNumberAttributeName,
    VehicleOwnerAttributeName,
    VehiclePlateNumberAttributeName,
    VehiclePlateStateAttributeName,
    VehicleVehicleIdentificationNumberAttributeName,
    VehicleMakeAttributeName,
    VehicleModelAttributeName,
    VehicleYearAttributeName,
    DriversLicenseEntityName,
    FlightReservationEntityName,
    KnownTravelerNumberEntityName,
    IdCardEntityName,
    NationalIdCardEntityName,
    OrderEntityName,
    PassportEntityName,
    RedressNumberEntityName,
    ShipmentEntityName,
    VehicleEntityName,
}

/// `l10n_util::GetStringUTF16()`: the text of a string id.
pub trait L10nStrings {
    fn get_string_utf16(&self, id: StringId) -> String;
}
