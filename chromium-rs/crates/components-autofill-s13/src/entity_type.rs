// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `components/autofill/core/browser/data_model/autofill_ai/entity_type.h`
//! and `entity_type.cc`.
//!
//! The C++ names come from `entity_type_names.h`, which is generated and is
//! not in the source tree. The enum `EntityTypeName` is known from
//! `autofill_ai_enums.mojom`. The `AttributeTypeName` values are the cases
//! of the switch statements in `entity_type.h`, in the order of
//! `AttributeType::field_type()`. Their numeric values are an assumption.
//!
//! Functions whose logic is in the generated `entity_type_names.cc`
//! (attribute tables, constraints, names, enablement) are not here.

use chromium_base::feature::FeatureList;
use components_autofill_s1::autofill_features::AUTOFILL_AI_WALLET_PRIVATE_PASSES;
use components_autofill_s2::dense_set::DenseEnum;
use components_autofill_s4::field_types::{
    field_types_of_group, FieldType, FieldTypeGroup, FieldTypeSet,
};

use crate::i18n::StringId;

/// `autofill::EntityTypeName`, from `autofill_ai_enums.mojom`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum EntityTypeName {
    Passport = 0,
    DriversLicense = 1,
    Vehicle = 2,
    NationalIdCard = 3,
    KnownTravelerNumber = 4,
    RedressNumber = 5,
    FlightReservation = 6,
    Order = 7,
    Shipment = 8,
}

impl EntityTypeName {
    /// `EntityTypeName::kMaxValue`.
    pub const MAX_VALUE: Self = Self::Shipment;
}

impl DenseEnum for EntityTypeName {
    const MAX: i128 = Self::MAX_VALUE as i128;
    fn to_i128(self) -> i128 {
        self as i128
    }
    fn from_i128(x: i128) -> Self {
        match x {
            0 => Self::Passport,
            1 => Self::DriversLicense,
            2 => Self::Vehicle,
            3 => Self::NationalIdCard,
            4 => Self::KnownTravelerNumber,
            5 => Self::RedressNumber,
            6 => Self::FlightReservation,
            7 => Self::Order,
            _ => Self::Shipment,
        }
    }
}

/// `autofill::AttributeTypeName`. See the module comment on the order.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum AttributeTypeName {
    DriversLicenseName,
    DriversLicenseState,
    DriversLicenseNumber,
    DriversLicenseExpirationDate,
    DriversLicenseIssueDate,
    FlightReservationPassengerName,
    FlightReservationFlightNumber,
    FlightReservationTicketNumber,
    FlightReservationConfirmationCode,
    FlightReservationDepartureAirport,
    FlightReservationArrivalAirport,
    FlightReservationDepartureDate,
    KnownTravelerNumberNumber,
    KnownTravelerNumberExpirationDate,
    KnownTravelerNumberName,
    NationalIdCardName,
    NationalIdCardCountry,
    NationalIdCardNumber,
    NationalIdCardIssueDate,
    NationalIdCardExpirationDate,
    OrderAccount,
    OrderDate,
    OrderId,
    OrderMerchantDomain,
    OrderMerchantName,
    OrderProductNames,
    PassportName,
    PassportNumber,
    PassportCountry,
    PassportExpirationDate,
    PassportIssueDate,
    RedressNumberNumber,
    RedressNumberName,
    ShipmentCarrierName,
    ShipmentCarrierDomain,
    ShipmentTrackingNumber,
    ShipmentDeliveryZipCode,
    ShipmentShippedDate,
    ShipmentMerchantName,
    ShipmentProductNames,
    VehicleOwner,
    VehiclePlateNumber,
    VehicleVin,
    VehicleMake,
    VehicleModel,
    VehicleYear,
    VehiclePlateState,
}

impl AttributeTypeName {
    /// `AttributeTypeName::kMaxValue`.
    pub const MAX_VALUE: Self = Self::VehiclePlateState;
}

const ATTRIBUTE_TYPE_NAMES: [AttributeTypeName; 47] = [
    AttributeTypeName::DriversLicenseName,
    AttributeTypeName::DriversLicenseState,
    AttributeTypeName::DriversLicenseNumber,
    AttributeTypeName::DriversLicenseExpirationDate,
    AttributeTypeName::DriversLicenseIssueDate,
    AttributeTypeName::FlightReservationPassengerName,
    AttributeTypeName::FlightReservationFlightNumber,
    AttributeTypeName::FlightReservationTicketNumber,
    AttributeTypeName::FlightReservationConfirmationCode,
    AttributeTypeName::FlightReservationDepartureAirport,
    AttributeTypeName::FlightReservationArrivalAirport,
    AttributeTypeName::FlightReservationDepartureDate,
    AttributeTypeName::KnownTravelerNumberNumber,
    AttributeTypeName::KnownTravelerNumberExpirationDate,
    AttributeTypeName::KnownTravelerNumberName,
    AttributeTypeName::NationalIdCardName,
    AttributeTypeName::NationalIdCardCountry,
    AttributeTypeName::NationalIdCardNumber,
    AttributeTypeName::NationalIdCardIssueDate,
    AttributeTypeName::NationalIdCardExpirationDate,
    AttributeTypeName::OrderAccount,
    AttributeTypeName::OrderDate,
    AttributeTypeName::OrderId,
    AttributeTypeName::OrderMerchantDomain,
    AttributeTypeName::OrderMerchantName,
    AttributeTypeName::OrderProductNames,
    AttributeTypeName::PassportName,
    AttributeTypeName::PassportNumber,
    AttributeTypeName::PassportCountry,
    AttributeTypeName::PassportExpirationDate,
    AttributeTypeName::PassportIssueDate,
    AttributeTypeName::RedressNumberNumber,
    AttributeTypeName::RedressNumberName,
    AttributeTypeName::ShipmentCarrierName,
    AttributeTypeName::ShipmentCarrierDomain,
    AttributeTypeName::ShipmentTrackingNumber,
    AttributeTypeName::ShipmentDeliveryZipCode,
    AttributeTypeName::ShipmentShippedDate,
    AttributeTypeName::ShipmentMerchantName,
    AttributeTypeName::ShipmentProductNames,
    AttributeTypeName::VehicleOwner,
    AttributeTypeName::VehiclePlateNumber,
    AttributeTypeName::VehicleVin,
    AttributeTypeName::VehicleMake,
    AttributeTypeName::VehicleModel,
    AttributeTypeName::VehicleYear,
    AttributeTypeName::VehiclePlateState,
];

impl DenseEnum for AttributeTypeName {
    const MAX: i128 = Self::MAX_VALUE as i128;
    fn to_i128(self) -> i128 {
        // The declaration order is the order of ATTRIBUTE_TYPE_NAMES.
        self as i128
    }
    fn from_i128(x: i128) -> Self {
        usize::try_from(x)
            .ok()
            .and_then(|i| ATTRIBUTE_TYPE_NAMES.get(i).copied())
            .unwrap_or(Self::MAX_VALUE)
    }
}

/// `AttributeType::DataType`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DataType {
    Country,
    Date,
    Name,
    State,
    String,
}

/// `AttributeType`: one attribute of an entity, such as a passport number.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct AttributeType {
    name: AttributeTypeName,
}

impl AttributeType {
    pub const fn new(name: AttributeTypeName) -> Self {
        Self { name }
    }

    pub const fn name(&self) -> AttributeTypeName {
        self.name
    }

    /// `AttributeType::data_type()`.
    pub const fn data_type(&self) -> DataType {
        use AttributeTypeName as N;
        match self.name {
            N::DriversLicenseName
            | N::FlightReservationPassengerName
            | N::KnownTravelerNumberName
            | N::NationalIdCardName
            | N::PassportName
            | N::RedressNumberName
            | N::VehicleOwner => DataType::Name,
            N::NationalIdCardCountry | N::PassportCountry => DataType::Country,
            N::DriversLicenseExpirationDate
            | N::DriversLicenseIssueDate
            | N::FlightReservationDepartureDate
            | N::KnownTravelerNumberExpirationDate
            | N::NationalIdCardIssueDate
            | N::NationalIdCardExpirationDate
            | N::OrderDate
            | N::PassportExpirationDate
            | N::PassportIssueDate
            | N::ShipmentShippedDate => DataType::Date,
            N::DriversLicenseState | N::VehiclePlateState => DataType::State,
            N::DriversLicenseNumber
            | N::FlightReservationFlightNumber
            | N::FlightReservationTicketNumber
            | N::FlightReservationConfirmationCode
            | N::FlightReservationDepartureAirport
            | N::FlightReservationArrivalAirport
            | N::KnownTravelerNumberNumber
            | N::OrderAccount
            | N::OrderId
            | N::OrderMerchantDomain
            | N::OrderMerchantName
            | N::OrderProductNames
            | N::NationalIdCardNumber
            | N::PassportNumber
            | N::RedressNumberNumber
            | N::ShipmentCarrierName
            | N::ShipmentCarrierDomain
            | N::ShipmentTrackingNumber
            | N::ShipmentDeliveryZipCode
            | N::ShipmentMerchantName
            | N::ShipmentProductNames
            | N::VehiclePlateNumber
            | N::VehicleVin
            | N::VehicleMake
            | N::VehicleModel
            | N::VehicleYear => DataType::String,
        }
    }

    /// `AttributeType::field_type()`. `None` for attributes that have no
    /// single field type.
    pub const fn field_type(&self) -> Option<FieldType> {
        use AttributeTypeName as N;
        Some(match self.name {
            N::DriversLicenseName => FieldType::NAME_FULL,
            N::DriversLicenseState => FieldType::DRIVERS_LICENSE_REGION,
            N::DriversLicenseNumber => FieldType::DRIVERS_LICENSE_NUMBER,
            N::DriversLicenseExpirationDate => FieldType::DRIVERS_LICENSE_EXPIRATION_DATE,
            N::DriversLicenseIssueDate => FieldType::DRIVERS_LICENSE_ISSUE_DATE,
            N::FlightReservationPassengerName => FieldType::NAME_FULL,
            N::FlightReservationFlightNumber => FieldType::FLIGHT_RESERVATION_FLIGHT_NUMBER,
            N::FlightReservationTicketNumber => FieldType::FLIGHT_RESERVATION_TICKET_NUMBER,
            N::FlightReservationConfirmationCode => FieldType::FLIGHT_RESERVATION_CONFIRMATION_CODE,
            N::FlightReservationDepartureAirport => FieldType::FLIGHT_RESERVATION_DEPARTURE_AIRPORT,
            N::FlightReservationArrivalAirport => FieldType::FLIGHT_RESERVATION_ARRIVAL_AIRPORT,
            N::FlightReservationDepartureDate => FieldType::FLIGHT_RESERVATION_DEPARTURE_DATE,
            N::KnownTravelerNumberNumber => FieldType::KNOWN_TRAVELER_NUMBER,
            N::KnownTravelerNumberExpirationDate => {
                FieldType::KNOWN_TRAVELER_NUMBER_EXPIRATION_DATE
            }
            N::KnownTravelerNumberName => FieldType::NAME_FULL,
            N::NationalIdCardName => FieldType::NAME_FULL,
            N::NationalIdCardCountry => FieldType::NATIONAL_ID_CARD_ISSUING_COUNTRY,
            N::NationalIdCardNumber => FieldType::NATIONAL_ID_CARD_NUMBER,
            N::NationalIdCardIssueDate => FieldType::NATIONAL_ID_CARD_ISSUE_DATE,
            N::NationalIdCardExpirationDate => FieldType::NATIONAL_ID_CARD_EXPIRATION_DATE,
            N::OrderAccount => FieldType::EMAIL_ADDRESS,
            N::OrderDate => FieldType::ORDER_DATE,
            N::OrderId => FieldType::ORDER_ID,
            N::OrderMerchantDomain => return None,
            N::OrderMerchantName => FieldType::ORDER_MERCHANT_NAME,
            N::OrderProductNames => return None,
            N::PassportName => FieldType::NAME_FULL,
            N::PassportNumber => FieldType::PASSPORT_NUMBER,
            N::PassportCountry => FieldType::PASSPORT_ISSUING_COUNTRY,
            N::PassportExpirationDate => FieldType::PASSPORT_EXPIRATION_DATE,
            N::PassportIssueDate => FieldType::PASSPORT_ISSUE_DATE,
            N::RedressNumberNumber => FieldType::REDRESS_NUMBER,
            N::RedressNumberName => FieldType::NAME_FULL,
            N::ShipmentCarrierName => return None,
            N::ShipmentCarrierDomain => return None,
            N::ShipmentTrackingNumber => FieldType::SHIPMENT_TRACKING_NUMBER,
            N::ShipmentDeliveryZipCode => FieldType::ADDRESS_HOME_ZIP,
            N::ShipmentShippedDate | N::ShipmentMerchantName | N::ShipmentProductNames => {
                return None
            }
            N::VehicleOwner => FieldType::NAME_FULL,
            N::VehiclePlateNumber => FieldType::VEHICLE_LICENSE_PLATE,
            N::VehicleVin => FieldType::VEHICLE_VIN,
            N::VehicleMake => FieldType::VEHICLE_MAKE,
            N::VehicleModel => FieldType::VEHICLE_MODEL,
            N::VehicleYear => FieldType::VEHICLE_YEAR,
            N::VehiclePlateState => FieldType::VEHICLE_PLATE_STATE,
        })
    }

    /// `AttributeType::field_subtypes()`.
    pub fn field_subtypes(&self) -> FieldTypeSet {
        if self.data_type() == DataType::Name {
            return field_types_of_group(FieldTypeGroup::Name);
        }
        match self.field_type() {
            Some(field_type) => FieldTypeSet::from_values([field_type]),
            None => FieldTypeSet::default(),
        }
    }

    /// `AttributeType::storable_field_types()`. The C++ reads
    /// `NameInfo::kDatabaseStoredTypes`, which has no crate here, so the set
    /// is a parameter.
    pub fn storable_field_types(&self, name_database_stored_types: &FieldTypeSet) -> FieldTypeSet {
        if self.data_type() == DataType::Name {
            return name_database_stored_types.clone();
        }
        FieldTypeSet::from_values([self.field_type().unwrap_or(FieldType::UNKNOWN_TYPE)])
    }

    /// `AttributeType::GetNameForI18n()`. `features` is the `FeatureList` that
    /// the C++ reads with `base::FeatureList::IsEnabled`.
    pub fn get_name_for_i18n(&self, features: &FeatureList) -> StringId {
        use AttributeTypeName as N;
        let wallet = features.is_enabled(&AUTOFILL_AI_WALLET_PRIVATE_PASSES);
        match self.name {
            N::DriversLicenseName => StringId::DriversLicenseNameAttributeName,
            N::DriversLicenseState => StringId::DriversLicenseStateAttributeName,
            N::DriversLicenseNumber => {
                if wallet {
                    StringId::DriversLicenseNumberAttributeNameNew
                } else {
                    StringId::DriversLicenseNumberAttributeName
                }
            }
            N::DriversLicenseExpirationDate => StringId::DriversLicenseExpirationDateAttributeName,
            N::DriversLicenseIssueDate => StringId::DriversLicenseIssueDateAttributeName,
            N::FlightReservationFlightNumber => {
                StringId::FlightReservationFlightNumberAttributeName
            }
            N::FlightReservationTicketNumber => {
                StringId::FlightReservationTicketNumberAttributeName
            }
            N::FlightReservationConfirmationCode => {
                StringId::FlightReservationConfirmationCodeAttributeName
            }
            N::FlightReservationPassengerName => {
                StringId::FlightReservationPassengerNameAttributeName
            }
            N::FlightReservationDepartureAirport => {
                StringId::FlightReservationDepartureAirportAttributeName
            }
            N::FlightReservationArrivalAirport => {
                StringId::FlightReservationArrivalAirportAttributeName
            }
            N::FlightReservationDepartureDate => {
                StringId::FlightReservationDepartureDateAttributeName
            }
            N::OrderDate => StringId::OrderDateAttributeName,
            N::OrderAccount => StringId::OrderAccountAttributeName,
            N::OrderId => StringId::OrderIdAttributeName,
            N::OrderMerchantDomain => StringId::OrderMerchantDomainAttributeName,
            N::OrderMerchantName => StringId::OrderMerchantNameAttributeName,
            N::OrderProductNames => StringId::OrderProductNamesAttributeName,
            N::ShipmentCarrierName => StringId::ShipmentCarrierNameAttributeName,
            N::ShipmentCarrierDomain => StringId::ShipmentCarrierDomainAttributeName,
            N::ShipmentTrackingNumber => StringId::ShipmentTrackingNumberAttributeName,
            N::ShipmentDeliveryZipCode => StringId::ShipmentDeliveryZipCodeAttributeName,
            N::ShipmentShippedDate => StringId::ShipmentShippedDateAttributeName,
            N::ShipmentMerchantName => StringId::ShipmentMerchantNameAttributeName,
            N::ShipmentProductNames => StringId::ShipmentProductNamesAttributeName,
            N::KnownTravelerNumberName => StringId::KnownTravelerNumberNameAttributeName,
            N::KnownTravelerNumberNumber => StringId::KnownTravelerNumberAttributeName,
            N::KnownTravelerNumberExpirationDate => {
                StringId::KnownTravelerNumberExpirationDateAttributeName
            }
            N::NationalIdCardName => StringId::NationalIdCardNameAttributeName,
            N::NationalIdCardCountry => {
                if wallet {
                    StringId::NationalIdCardCountryAttributeNameNew
                } else {
                    StringId::NationalIdCardCountryAttributeName
                }
            }
            N::NationalIdCardNumber => StringId::NationalIdCardNumberAttributeName,
            N::NationalIdCardIssueDate => {
                if wallet {
                    StringId::NationalIdCardIssueDateAttributeNameNew
                } else {
                    StringId::NationalIdCardIssueDateAttributeName
                }
            }
            N::NationalIdCardExpirationDate => StringId::NationalIdCardExpirationDateAttributeName,
            N::PassportName => StringId::PassportNameAttributeName,
            N::PassportNumber => StringId::PassportNumberAttributeName,
            N::PassportCountry => StringId::PassportCountryAttributeName,
            N::PassportExpirationDate => StringId::PassportExpirationDateAttributeName,
            N::PassportIssueDate => StringId::PassportIssueDateAttributeName,
            N::RedressNumberName => StringId::RedressNumberNameAttributeName,
            N::RedressNumberNumber => StringId::RedressNumberAttributeName,
            N::VehicleOwner => StringId::VehicleOwnerAttributeName,
            N::VehiclePlateNumber => StringId::VehiclePlateNumberAttributeName,
            N::VehiclePlateState => StringId::VehiclePlateStateAttributeName,
            N::VehicleVin => StringId::VehicleVehicleIdentificationNumberAttributeName,
            N::VehicleMake => StringId::VehicleMakeAttributeName,
            N::VehicleModel => StringId::VehicleModelAttributeName,
            N::VehicleYear => StringId::VehicleYearAttributeName,
        }
    }
}

impl DenseEnum for AttributeType {
    const MIN: i128 = 0;
    const MAX: i128 = <AttributeTypeName as DenseEnum>::MAX;
    fn to_i128(self) -> i128 {
        self.name.to_i128()
    }
    fn from_i128(x: i128) -> Self {
        Self::new(AttributeTypeName::from_i128(x))
    }
}

/// `EntityType::SuggestionVisibility::SameEtldPlusOneVisibility`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SameEtldPlusOneVisibility {
    pub attribute: AttributeType,
    pub submenu_fallback: bool,
}

/// `EntityType::SuggestionVisibility`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SuggestionVisibility {
    AllHostnames,
    SameEtldPlusOne(SameEtldPlusOneVisibility),
}

/// `EntityType`: one kind of entity, such as a passport.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct EntityType {
    name: EntityTypeName,
}

impl EntityType {
    pub const fn new(name: EntityTypeName) -> Self {
        Self { name }
    }

    pub const fn name(&self) -> EntityTypeName {
        self.name
    }

    /// `EntityType::ImportOrder()`.
    pub fn import_order(lhs: &Self, rhs: &Self) -> bool {
        import_rank(lhs.name) < import_rank(rhs.name)
    }

    /// `EntityType::ListOrder()`.
    pub fn list_order(lhs: &Self, rhs: &Self) -> bool {
        list_rank(lhs.name) < list_rank(rhs.name)
    }

    /// `EntityType::GetNameForI18n()`. `features` is the `FeatureList` that
    /// the C++ reads with `base::FeatureList::IsEnabled`.
    pub fn get_name_for_i18n(&self, features: &FeatureList) -> StringId {
        let wallet = features.is_enabled(&AUTOFILL_AI_WALLET_PRIVATE_PASSES);
        match self.name {
            EntityTypeName::DriversLicense => StringId::DriversLicenseEntityName,
            EntityTypeName::FlightReservation => StringId::FlightReservationEntityName,
            EntityTypeName::KnownTravelerNumber => StringId::KnownTravelerNumberEntityName,
            EntityTypeName::NationalIdCard => {
                if wallet {
                    StringId::IdCardEntityName
                } else {
                    StringId::NationalIdCardEntityName
                }
            }
            EntityTypeName::Order => StringId::OrderEntityName,
            EntityTypeName::Passport => StringId::PassportEntityName,
            EntityTypeName::RedressNumber => StringId::RedressNumberEntityName,
            EntityTypeName::Shipment => StringId::ShipmentEntityName,
            EntityTypeName::Vehicle => StringId::VehicleEntityName,
        }
    }
}

impl DenseEnum for EntityType {
    const MIN: i128 = 0;
    const MAX: i128 = <EntityTypeName as DenseEnum>::MAX;
    fn to_i128(self) -> i128 {
        self.name.to_i128()
    }
    fn from_i128(x: i128) -> Self {
        Self::new(EntityTypeName::from_i128(x))
    }
}

/// `ToSafeEntityTypeName()`: the enum value for a raw number, if it is valid.
pub fn to_safe_entity_type_name(raw_value: i64) -> Option<EntityTypeName> {
    if raw_value < 0 || raw_value > EntityTypeName::MAX_VALUE as i64 {
        return None;
    }
    Some(EntityTypeName::from_i128(raw_value as i128))
}

const fn import_rank(name: EntityTypeName) -> i32 {
    match name {
        EntityTypeName::DriversLicense => 4,
        EntityTypeName::FlightReservation => 7,
        EntityTypeName::KnownTravelerNumber => 5,
        EntityTypeName::NationalIdCard => 2,
        EntityTypeName::Order => 8,
        EntityTypeName::Passport => 1,
        EntityTypeName::RedressNumber => 6,
        EntityTypeName::Shipment => 9,
        EntityTypeName::Vehicle => 3,
    }
}

const fn list_rank(name: EntityTypeName) -> i32 {
    match name {
        EntityTypeName::DriversLicense => 1,
        EntityTypeName::NationalIdCard => 2,
        EntityTypeName::Passport => 3,
        EntityTypeName::Order => 4,
        EntityTypeName::FlightReservation => 5,
        EntityTypeName::KnownTravelerNumber => 6,
        EntityTypeName::RedressNumber => 7,
        EntityTypeName::Vehicle => 8,
        EntityTypeName::Shipment => 9,
    }
}

#[cfg(test)]
mod tests {
    use crate::i18n::L10nStrings;
    use components_autofill_s2::dense_set::DenseSet;
    use components_autofill_s4::field_types::{
        group_type_of_field_type, FieldType, FieldTypeGroup,
    };

    use super::*;

    /// `AutofillAttributeTypeTest_FieldTypeRelations, FieldType`: the
    /// co-domain of `AttributeType::field_type()`.
    #[test]
    fn field_type() {
        for attribute in DenseSet::<AttributeType>::all().iter() {
            match attribute.field_type() {
                None => {}
                Some(field_type) => {
                    let ok = group_type_of_field_type(field_type) == FieldTypeGroup::AutofillAi
                        || field_type == FieldType::NAME_FULL
                        || field_type == FieldType::ADDRESS_HOME_ZIP
                        || field_type == FieldType::EMAIL_ADDRESS;
                    assert!(ok, "{attribute:?}: {field_type:?}");
                }
            }
        }
    }

    /// `AutofillAttributeTypeTest_FieldTypeRelations, FieldSubtypes`: the
    /// co-domain of `AttributeType::field_subtypes()`.
    #[test]
    fn field_subtypes() {
        for attribute in DenseSet::<AttributeType>::all().iter() {
            let subtypes = attribute.field_subtypes();
            for subtype in subtypes.iter() {
                let ok = matches!(
                    group_type_of_field_type(subtype),
                    FieldTypeGroup::AutofillAi | FieldTypeGroup::Name
                ) || subtype == FieldType::ADDRESS_HOME_ZIP
                    || subtype == FieldType::EMAIL_ADDRESS;
                assert!(ok, "{attribute:?}: {subtype:?}");
            }
            match attribute.field_type() {
                Some(field_type) => assert!(subtypes.contains(field_type), "{attribute:?}"),
                None => assert!(subtypes.empty(), "{attribute:?}"),
            }
        }
    }

    /// The English texts of the strings that the name tests use. The `.grd`
    /// file of the strings is not in the source tree, so these are the texts
    /// that the C++ tests expect. The tests check the ids, and then the texts
    /// of those ids.
    struct EnglishStrings;

    impl L10nStrings for EnglishStrings {
        fn get_string_utf16(&self, id: StringId) -> String {
            let text = match id {
                StringId::PassportEntityName => "Passport",
                StringId::DriversLicenseEntityName => "Driver's license",
                StringId::OrderEntityName => "Order",
                StringId::ShipmentEntityName => "Shipment",
                StringId::PassportCountryAttributeName => "Country",
                StringId::VehiclePlateNumberAttributeName => "License plate",
                StringId::DriversLicenseExpirationDateAttributeName => "Expiration date",
                StringId::OrderDateAttributeName => "Date",
                StringId::OrderAccountAttributeName => "Account",
                StringId::OrderIdAttributeName => "Id",
                StringId::OrderMerchantDomainAttributeName => "Merchant domain",
                StringId::OrderMerchantNameAttributeName => "Merchant name",
                StringId::OrderProductNamesAttributeName => "Product names",
                StringId::ShipmentTrackingNumberAttributeName => "Tracking number",
                StringId::ShipmentCarrierNameAttributeName => "Carrier name",
                StringId::ShipmentCarrierDomainAttributeName => "Carrier domain",
                StringId::ShipmentDeliveryZipCodeAttributeName => "Delivery zip code",
                StringId::ShipmentShippedDateAttributeName => "Shipped date",
                StringId::ShipmentMerchantNameAttributeName => "Merchant name",
                StringId::ShipmentProductNamesAttributeName => "Product names",
                StringId::FlightReservationFlightNumberAttributeName => "Flight number",
                StringId::FlightReservationTicketNumberAttributeName => "Flight ticket",
                StringId::FlightReservationConfirmationCodeAttributeName => "Booking code",
                StringId::FlightReservationPassengerNameAttributeName => "Passenger",
                StringId::FlightReservationDepartureAirportAttributeName => "Departure airport",
                StringId::FlightReservationArrivalAirportAttributeName => "Arrival airport",
                StringId::FlightReservationDepartureDateAttributeName => "Departure date",
                other => panic!("no English text for {other:?} in these tests"),
            };
            text.to_string()
        }
    }

    /// `AutofillEntityTypeTest, EntityGetNameForI18n`.
    #[test]
    fn entity_get_name_for_i18n() {
        let features = FeatureList::default();
        let cases = [
            (EntityTypeName::Passport, "Passport"),
            (EntityTypeName::DriversLicense, "Driver's license"),
            (EntityTypeName::Order, "Order"),
            (EntityTypeName::Shipment, "Shipment"),
        ];
        for (name, text) in cases {
            let id = EntityType::new(name).get_name_for_i18n(&features);
            assert_eq!(EnglishStrings.get_string_utf16(id), text, "{name:?}");
        }
        assert_eq!(
            EntityType::new(EntityTypeName::Passport).get_name_for_i18n(&features),
            StringId::PassportEntityName
        );
    }

    /// `AutofillEntityTypeTest, AttributeGetNameForI18n`.
    #[test]
    fn attribute_get_name_for_i18n() {
        use AttributeTypeName as N;
        let features = FeatureList::default();
        let cases = [
            (N::PassportCountry, "Country"),
            (N::VehiclePlateNumber, "License plate"),
            (N::DriversLicenseExpirationDate, "Expiration date"),
            (N::OrderDate, "Date"),
            (N::OrderAccount, "Account"),
            (N::OrderId, "Id"),
            (N::OrderMerchantDomain, "Merchant domain"),
            (N::OrderMerchantName, "Merchant name"),
            (N::OrderProductNames, "Product names"),
            (N::ShipmentTrackingNumber, "Tracking number"),
            (N::ShipmentCarrierName, "Carrier name"),
            (N::ShipmentCarrierDomain, "Carrier domain"),
            (N::ShipmentDeliveryZipCode, "Delivery zip code"),
            (N::ShipmentShippedDate, "Shipped date"),
            (N::ShipmentMerchantName, "Merchant name"),
            (N::ShipmentProductNames, "Product names"),
            (N::FlightReservationFlightNumber, "Flight number"),
            (N::FlightReservationTicketNumber, "Flight ticket"),
            (N::FlightReservationConfirmationCode, "Booking code"),
            (N::FlightReservationPassengerName, "Passenger"),
            (N::FlightReservationDepartureAirport, "Departure airport"),
            (N::FlightReservationArrivalAirport, "Arrival airport"),
            (N::FlightReservationDepartureDate, "Departure date"),
        ];
        for (name, text) in cases {
            let id = AttributeType::new(name).get_name_for_i18n(&features);
            assert_eq!(EnglishStrings.get_string_utf16(id), text, "{name:?}");
        }
    }

    /// `AutofillEntityTypeTest, DataType`.
    #[test]
    fn data_type() {
        use AttributeTypeName as N;
        assert_eq!(
            AttributeType::new(N::PassportName).data_type(),
            DataType::Name
        );
        assert_eq!(
            AttributeType::new(N::PassportCountry).data_type(),
            DataType::Country
        );
        assert_eq!(
            AttributeType::new(N::DriversLicenseIssueDate).data_type(),
            DataType::Date
        );
        assert_eq!(
            AttributeType::new(N::DriversLicenseState).data_type(),
            DataType::State
        );
        assert_eq!(
            AttributeType::new(N::VehicleMake).data_type(),
            DataType::String
        );
    }
}
