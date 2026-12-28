// Copyright 2023 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/autofill/core/browser/data_model/addresses/autofill_i18n_hierarchies.h`.
//!
//! The C++ file is generated from the autofill i18n model and is not edited by
//! hand. The tables are the same, in the same order. `kAutofillModelRules` is
//! [`AUTOFILL_MODEL_RULES`], a list of (country code, hierarchy) pairs, and
//! `kAutofillSynthesizeNodes` is [`AUTOFILL_SYNTHESIZE_NODES`]. The C++ flat
//! maps are searched with [`autofill_model_rules`] and
//! [`autofill_synthesize_nodes_contains`].

use components_autofill_s4::field_types::FieldType;

/// `FieldTypeDescription`: a field type and the field types that are its
/// children in the hierarchy.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct FieldTypeDescription {
    pub field_type: FieldType,
    pub children: &'static [FieldType],
}

pub const FIELD_TYPE_CHILDREN_AU_ADDRESS_HOME_STREET_LOCATION: &[FieldType] = &[
    FieldType::ADDRESS_HOME_STREET_NAME,
    FieldType::ADDRESS_HOME_HOUSE_NUMBER,
];
pub const FIELD_TYPE_CHILDREN_AU_ADDRESS_HOME_APT: &[FieldType] = &[
    FieldType::ADDRESS_HOME_APT_TYPE,
    FieldType::ADDRESS_HOME_APT_NUM,
];
pub const FIELD_TYPE_CHILDREN_AU_ADDRESS_HOME_SUBPREMISE: &[FieldType] =
    &[FieldType::ADDRESS_HOME_FLOOR, FieldType::ADDRESS_HOME_APT];
pub const FIELD_TYPE_CHILDREN_AU_ADDRESS_HOME_STREET_ADDRESS: &[FieldType] = &[
    FieldType::ADDRESS_HOME_STREET_LOCATION,
    FieldType::ADDRESS_HOME_SUBPREMISE,
];
pub const FIELD_TYPE_CHILDREN_AU_ADDRESS_HOME_ZIP: &[FieldType] = &[
    FieldType::ADDRESS_HOME_ZIP_PREFIX,
    FieldType::ADDRESS_HOME_ZIP_SUFFIX,
];
pub const FIELD_TYPE_CHILDREN_AU_ADDRESS_HOME_ADDRESS: &[FieldType] = &[
    FieldType::ADDRESS_HOME_STREET_ADDRESS,
    FieldType::ADDRESS_HOME_CITY,
    FieldType::ADDRESS_HOME_STATE,
    FieldType::ADDRESS_HOME_ZIP,
    FieldType::ADDRESS_HOME_COUNTRY,
];
pub const FIELD_TYPE_CHILDREN_BR_ADDRESS_HOME_STREET_LOCATION: &[FieldType] = &[
    FieldType::ADDRESS_HOME_STREET_NAME,
    FieldType::ADDRESS_HOME_HOUSE_NUMBER,
];
pub const FIELD_TYPE_CHILDREN_BR_ADDRESS_HOME_APT: &[FieldType] = &[
    FieldType::ADDRESS_HOME_APT_TYPE,
    FieldType::ADDRESS_HOME_APT_NUM,
];
pub const FIELD_TYPE_CHILDREN_BR_ADDRESS_HOME_SUBPREMISE: &[FieldType] =
    &[FieldType::ADDRESS_HOME_FLOOR, FieldType::ADDRESS_HOME_APT];
pub const FIELD_TYPE_CHILDREN_BR_ADDRESS_HOME_OVERFLOW: &[FieldType] =
    &[FieldType::ADDRESS_HOME_SUBPREMISE];
pub const FIELD_TYPE_CHILDREN_BR_ADDRESS_HOME_OVERFLOW_AND_LANDMARK: &[FieldType] = &[
    FieldType::ADDRESS_HOME_OVERFLOW,
    FieldType::ADDRESS_HOME_LANDMARK,
];
pub const FIELD_TYPE_CHILDREN_BR_ADDRESS_HOME_STREET_ADDRESS: &[FieldType] = &[
    FieldType::ADDRESS_HOME_STREET_LOCATION,
    FieldType::ADDRESS_HOME_OVERFLOW_AND_LANDMARK,
];
pub const FIELD_TYPE_CHILDREN_BR_ADDRESS_HOME_ZIP: &[FieldType] = &[
    FieldType::ADDRESS_HOME_ZIP_PREFIX,
    FieldType::ADDRESS_HOME_ZIP_SUFFIX,
];
pub const FIELD_TYPE_CHILDREN_BR_ADDRESS_HOME_ADDRESS: &[FieldType] = &[
    FieldType::ADDRESS_HOME_STREET_ADDRESS,
    FieldType::ADDRESS_HOME_CITY,
    FieldType::ADDRESS_HOME_DEPENDENT_LOCALITY,
    FieldType::ADDRESS_HOME_STATE,
    FieldType::ADDRESS_HOME_ZIP,
    FieldType::ADDRESS_HOME_COUNTRY,
];
pub const FIELD_TYPE_CHILDREN_CA_ADDRESS_HOME_ZIP: &[FieldType] = &[
    FieldType::ADDRESS_HOME_ZIP_PREFIX,
    FieldType::ADDRESS_HOME_ZIP_SUFFIX,
];
pub const FIELD_TYPE_CHILDREN_CA_ADDRESS_HOME_ADDRESS: &[FieldType] = &[
    FieldType::ADDRESS_HOME_STREET_ADDRESS,
    FieldType::ADDRESS_HOME_CITY,
    FieldType::ADDRESS_HOME_STATE,
    FieldType::ADDRESS_HOME_ZIP,
    FieldType::ADDRESS_HOME_COUNTRY,
];
pub const FIELD_TYPE_CHILDREN_CO_ADDRESS_HOME_STREET_LOCATION: &[FieldType] = &[
    FieldType::ADDRESS_HOME_STREET_NAME,
    FieldType::ADDRESS_HOME_HOUSE_NUMBER,
];
pub const FIELD_TYPE_CHILDREN_CO_ADDRESS_HOME_BETWEEN_STREETS: &[FieldType] = &[
    FieldType::ADDRESS_HOME_BETWEEN_STREETS_1,
    FieldType::ADDRESS_HOME_BETWEEN_STREETS_2,
];
pub const FIELD_TYPE_CHILDREN_CO_ADDRESS_HOME_SUBPREMISE: &[FieldType] = &[
    FieldType::ADDRESS_HOME_FLOOR,
    FieldType::ADDRESS_HOME_APT_NUM,
];
pub const FIELD_TYPE_CHILDREN_CO_ADDRESS_HOME_STREET_ADDRESS: &[FieldType] = &[
    FieldType::ADDRESS_HOME_STREET_LOCATION,
    FieldType::ADDRESS_HOME_BETWEEN_STREETS,
    FieldType::ADDRESS_HOME_LANDMARK,
    FieldType::ADDRESS_HOME_SUBPREMISE,
];
pub const FIELD_TYPE_CHILDREN_CO_ADDRESS_HOME_ADDRESS: &[FieldType] = &[
    FieldType::ADDRESS_HOME_STREET_ADDRESS,
    FieldType::ADDRESS_HOME_DEPENDENT_SUB_LOCALITY,
    FieldType::ADDRESS_HOME_DEPENDENT_LOCALITY,
    FieldType::ADDRESS_HOME_CITY,
    FieldType::ADDRESS_HOME_STATE,
    FieldType::ADDRESS_HOME_ZIP,
    FieldType::ADDRESS_HOME_COUNTRY,
];
pub const FIELD_TYPE_CHILDREN_DE_ADDRESS_HOME_STREET_LOCATION: &[FieldType] = &[
    FieldType::ADDRESS_HOME_STREET_NAME,
    FieldType::ADDRESS_HOME_HOUSE_NUMBER,
];
pub const FIELD_TYPE_CHILDREN_DE_ADDRESS_HOME_STREET_ADDRESS: &[FieldType] = &[
    FieldType::ADDRESS_HOME_STREET_LOCATION,
    FieldType::ADDRESS_HOME_OVERFLOW,
];
pub const FIELD_TYPE_CHILDREN_DE_ADDRESS_HOME_ZIP: &[FieldType] = &[
    FieldType::ADDRESS_HOME_ZIP_PREFIX,
    FieldType::ADDRESS_HOME_ZIP_SUFFIX,
];
pub const FIELD_TYPE_CHILDREN_DE_ADDRESS_HOME_ADDRESS: &[FieldType] = &[
    FieldType::ADDRESS_HOME_STREET_ADDRESS,
    FieldType::ADDRESS_HOME_CITY,
    FieldType::ADDRESS_HOME_STATE,
    FieldType::ADDRESS_HOME_ZIP,
    FieldType::ADDRESS_HOME_COUNTRY,
];
pub const FIELD_TYPE_CHILDREN_FR_ADDRESS_HOME_STREET_LOCATION: &[FieldType] = &[
    FieldType::ADDRESS_HOME_STREET_NAME,
    FieldType::ADDRESS_HOME_HOUSE_NUMBER,
];
pub const FIELD_TYPE_CHILDREN_FR_ADDRESS_HOME_STREET_ADDRESS: &[FieldType] = &[
    FieldType::ADDRESS_HOME_STREET_LOCATION,
    FieldType::ADDRESS_HOME_OVERFLOW,
];
pub const FIELD_TYPE_CHILDREN_FR_ADDRESS_HOME_ZIP: &[FieldType] = &[
    FieldType::ADDRESS_HOME_ZIP_PREFIX,
    FieldType::ADDRESS_HOME_ZIP_SUFFIX,
];
pub const FIELD_TYPE_CHILDREN_FR_ADDRESS_HOME_ADDRESS: &[FieldType] = &[
    FieldType::ADDRESS_HOME_STREET_ADDRESS,
    FieldType::ADDRESS_HOME_CITY,
    FieldType::ADDRESS_HOME_DEPENDENT_LOCALITY,
    FieldType::ADDRESS_HOME_STATE,
    FieldType::ADDRESS_HOME_ZIP,
    FieldType::ADDRESS_HOME_COUNTRY,
];
pub const FIELD_TYPE_CHILDREN_IN_ADDRESS_HOME_STREET_LOCATION_AND_LOCALITY: &[FieldType] = &[
    FieldType::ADDRESS_HOME_STREET_LOCATION,
    FieldType::ADDRESS_HOME_DEPENDENT_LOCALITY,
];
pub const FIELD_TYPE_CHILDREN_IN_ADDRESS_HOME_DEPENDENT_LOCALITY_AND_LANDMARK: &[FieldType] = &[
    FieldType::ADDRESS_HOME_LANDMARK,
    FieldType::ADDRESS_HOME_DEPENDENT_LOCALITY,
];
pub const FIELD_TYPE_CHILDREN_IN_ADDRESS_HOME_STREET_LOCATION_AND_LANDMARK: &[FieldType] = &[
    FieldType::ADDRESS_HOME_STREET_LOCATION,
    FieldType::ADDRESS_HOME_LANDMARK,
];
pub const FIELD_TYPE_CHILDREN_IN_ADDRESS_HOME_STREET_ADDRESS: &[FieldType] = &[
    FieldType::ADDRESS_HOME_STREET_LOCATION_AND_LOCALITY,
    FieldType::ADDRESS_HOME_LANDMARK,
    FieldType::ADDRESS_HOME_DEPENDENT_LOCALITY_AND_LANDMARK,
    FieldType::ADDRESS_HOME_STREET_LOCATION_AND_LANDMARK,
];
pub const FIELD_TYPE_CHILDREN_IN_ADDRESS_HOME_ZIP: &[FieldType] = &[
    FieldType::ADDRESS_HOME_ZIP_PREFIX,
    FieldType::ADDRESS_HOME_ZIP_SUFFIX,
];
pub const FIELD_TYPE_CHILDREN_IN_ADDRESS_HOME_ADDRESS: &[FieldType] = &[
    FieldType::ADDRESS_HOME_STREET_ADDRESS,
    FieldType::ADDRESS_HOME_CITY,
    FieldType::ADDRESS_HOME_STATE,
    FieldType::ADDRESS_HOME_ZIP,
    FieldType::ADDRESS_HOME_COUNTRY,
];
pub const FIELD_TYPE_CHILDREN_IT_ADDRESS_HOME_STREET_LOCATION: &[FieldType] = &[
    FieldType::ADDRESS_HOME_STREET_NAME,
    FieldType::ADDRESS_HOME_HOUSE_NUMBER,
];
pub const FIELD_TYPE_CHILDREN_IT_ADDRESS_HOME_STREET_ADDRESS: &[FieldType] = &[
    FieldType::ADDRESS_HOME_STREET_LOCATION,
    FieldType::ADDRESS_HOME_OVERFLOW,
];
pub const FIELD_TYPE_CHILDREN_IT_ADDRESS_HOME_ZIP: &[FieldType] = &[
    FieldType::ADDRESS_HOME_ZIP_PREFIX,
    FieldType::ADDRESS_HOME_ZIP_SUFFIX,
];
pub const FIELD_TYPE_CHILDREN_IT_ADDRESS_HOME_ADDRESS: &[FieldType] = &[
    FieldType::ADDRESS_HOME_STREET_ADDRESS,
    FieldType::ADDRESS_HOME_CITY,
    FieldType::ADDRESS_HOME_STATE,
    FieldType::ADDRESS_HOME_ZIP,
    FieldType::ADDRESS_HOME_COUNTRY,
];
pub const FIELD_TYPE_CHILDREN_MX_ADDRESS_HOME_STREET_LOCATION: &[FieldType] = &[
    FieldType::ADDRESS_HOME_STREET_NAME,
    FieldType::ADDRESS_HOME_HOUSE_NUMBER,
];
pub const FIELD_TYPE_CHILDREN_MX_ADDRESS_HOME_APT: &[FieldType] = &[
    FieldType::ADDRESS_HOME_APT_TYPE,
    FieldType::ADDRESS_HOME_APT_NUM,
];
pub const FIELD_TYPE_CHILDREN_MX_ADDRESS_HOME_SUBPREMISE: &[FieldType] =
    &[FieldType::ADDRESS_HOME_FLOOR, FieldType::ADDRESS_HOME_APT];
pub const FIELD_TYPE_CHILDREN_MX_ADDRESS_HOME_BETWEEN_STREETS: &[FieldType] = &[
    FieldType::ADDRESS_HOME_BETWEEN_STREETS_1,
    FieldType::ADDRESS_HOME_BETWEEN_STREETS_2,
];
pub const FIELD_TYPE_CHILDREN_MX_ADDRESS_HOME_BETWEEN_STREETS_OR_LANDMARK: &[FieldType] = &[
    FieldType::ADDRESS_HOME_LANDMARK,
    FieldType::ADDRESS_HOME_BETWEEN_STREETS,
];
pub const FIELD_TYPE_CHILDREN_MX_ADDRESS_HOME_OVERFLOW: &[FieldType] =
    &[FieldType::ADDRESS_HOME_BETWEEN_STREETS_OR_LANDMARK];
pub const FIELD_TYPE_CHILDREN_MX_ADDRESS_HOME_STREET_ADDRESS: &[FieldType] = &[
    FieldType::ADDRESS_HOME_STREET_LOCATION,
    FieldType::ADDRESS_HOME_SUBPREMISE,
    FieldType::ADDRESS_HOME_OVERFLOW,
];
pub const FIELD_TYPE_CHILDREN_MX_ADDRESS_HOME_ZIP: &[FieldType] = &[
    FieldType::ADDRESS_HOME_ZIP_PREFIX,
    FieldType::ADDRESS_HOME_ZIP_SUFFIX,
];
pub const FIELD_TYPE_CHILDREN_MX_ADDRESS_HOME_ADDRESS: &[FieldType] = &[
    FieldType::ADDRESS_HOME_STREET_ADDRESS,
    FieldType::ADDRESS_HOME_CITY,
    FieldType::ADDRESS_HOME_DEPENDENT_LOCALITY,
    FieldType::ADDRESS_HOME_STATE,
    FieldType::ADDRESS_HOME_ADMIN_LEVEL2,
    FieldType::ADDRESS_HOME_ZIP,
    FieldType::ADDRESS_HOME_COUNTRY,
];
pub const FIELD_TYPE_CHILDREN_NL_ADDRESS_HOME_APT: &[FieldType] = &[
    FieldType::ADDRESS_HOME_APT_TYPE,
    FieldType::ADDRESS_HOME_APT_NUM,
];
pub const FIELD_TYPE_CHILDREN_NL_ADDRESS_HOME_HOUSE_NUMBER_AND_APT: &[FieldType] = &[
    FieldType::ADDRESS_HOME_HOUSE_NUMBER,
    FieldType::ADDRESS_HOME_APT,
];
pub const FIELD_TYPE_CHILDREN_NL_ADDRESS_HOME_STREET_LOCATION: &[FieldType] = &[
    FieldType::ADDRESS_HOME_STREET_NAME,
    FieldType::ADDRESS_HOME_HOUSE_NUMBER_AND_APT,
];
pub const FIELD_TYPE_CHILDREN_NL_ADDRESS_HOME_STREET_ADDRESS: &[FieldType] =
    &[FieldType::ADDRESS_HOME_STREET_LOCATION];
pub const FIELD_TYPE_CHILDREN_NL_ADDRESS_HOME_ZIP: &[FieldType] = &[
    FieldType::ADDRESS_HOME_ZIP_PREFIX,
    FieldType::ADDRESS_HOME_ZIP_SUFFIX,
];
pub const FIELD_TYPE_CHILDREN_NL_ADDRESS_HOME_ADDRESS: &[FieldType] = &[
    FieldType::ADDRESS_HOME_STREET_ADDRESS,
    FieldType::ADDRESS_HOME_CITY,
    FieldType::ADDRESS_HOME_STATE,
    FieldType::ADDRESS_HOME_ZIP,
    FieldType::ADDRESS_HOME_COUNTRY,
];
pub const FIELD_TYPE_CHILDREN_PL_ADDRESS_HOME_APT: &[FieldType] = &[
    FieldType::ADDRESS_HOME_APT_TYPE,
    FieldType::ADDRESS_HOME_APT_NUM,
];
pub const FIELD_TYPE_CHILDREN_PL_ADDRESS_HOME_HOUSE_NUMBER_AND_APT: &[FieldType] = &[
    FieldType::ADDRESS_HOME_HOUSE_NUMBER,
    FieldType::ADDRESS_HOME_APT,
];
pub const FIELD_TYPE_CHILDREN_PL_ADDRESS_HOME_STREET_LOCATION: &[FieldType] = &[
    FieldType::ADDRESS_HOME_STREET_NAME,
    FieldType::ADDRESS_HOME_HOUSE_NUMBER_AND_APT,
];
pub const FIELD_TYPE_CHILDREN_PL_ADDRESS_HOME_STREET_ADDRESS: &[FieldType] =
    &[FieldType::ADDRESS_HOME_STREET_LOCATION];
pub const FIELD_TYPE_CHILDREN_PL_ADDRESS_HOME_ZIP: &[FieldType] = &[
    FieldType::ADDRESS_HOME_ZIP_PREFIX,
    FieldType::ADDRESS_HOME_ZIP_SUFFIX,
];
pub const FIELD_TYPE_CHILDREN_PL_ADDRESS_HOME_ADDRESS: &[FieldType] = &[
    FieldType::ADDRESS_HOME_STREET_ADDRESS,
    FieldType::ADDRESS_HOME_CITY,
    FieldType::ADDRESS_HOME_STATE,
    FieldType::ADDRESS_HOME_ZIP,
    FieldType::ADDRESS_HOME_COUNTRY,
];
pub const FIELD_TYPE_CHILDREN_US_ADDRESS_HOME_ZIP: &[FieldType] = &[
    FieldType::ADDRESS_HOME_ZIP_PREFIX,
    FieldType::ADDRESS_HOME_ZIP_SUFFIX,
];
pub const FIELD_TYPE_CHILDREN_US_ADDRESS_HOME_ADDRESS: &[FieldType] = &[
    FieldType::ADDRESS_HOME_STREET_ADDRESS,
    FieldType::ADDRESS_HOME_CITY,
    FieldType::ADDRESS_HOME_STATE,
    FieldType::ADDRESS_HOME_ZIP,
    FieldType::ADDRESS_HOME_COUNTRY,
];
pub const FIELD_TYPE_CHILDREN_XX_ADDRESS_HOME_STREET_LOCATION: &[FieldType] = &[
    FieldType::ADDRESS_HOME_STREET_NAME,
    FieldType::ADDRESS_HOME_HOUSE_NUMBER,
];
pub const FIELD_TYPE_CHILDREN_XX_ADDRESS_HOME_SUBPREMISE: &[FieldType] = &[
    FieldType::ADDRESS_HOME_FLOOR,
    FieldType::ADDRESS_HOME_APT_NUM,
];
pub const FIELD_TYPE_CHILDREN_XX_ADDRESS_HOME_STREET_ADDRESS: &[FieldType] = &[
    FieldType::ADDRESS_HOME_STREET_LOCATION,
    FieldType::ADDRESS_HOME_SUBPREMISE,
];
pub const FIELD_TYPE_CHILDREN_XX_ADDRESS_HOME_ZIP: &[FieldType] = &[
    FieldType::ADDRESS_HOME_ZIP_PREFIX,
    FieldType::ADDRESS_HOME_ZIP_SUFFIX,
];
pub const FIELD_TYPE_CHILDREN_XX_ADDRESS_HOME_ADDRESS: &[FieldType] = &[
    FieldType::ADDRESS_HOME_STREET_ADDRESS,
    FieldType::ADDRESS_HOME_CITY,
    FieldType::ADDRESS_HOME_DEPENDENT_LOCALITY,
    FieldType::ADDRESS_HOME_STATE,
    FieldType::ADDRESS_HOME_ADMIN_LEVEL2,
    FieldType::ADDRESS_HOME_ZIP,
    FieldType::ADDRESS_HOME_SORTING_CODE,
    FieldType::ADDRESS_HOME_COUNTRY,
];
pub const MODEL_AU: &[FieldTypeDescription] = &[
    FieldTypeDescription {
        field_type: FieldType::ADDRESS_HOME_STREET_LOCATION,
        children: FIELD_TYPE_CHILDREN_AU_ADDRESS_HOME_STREET_LOCATION,
    },
    FieldTypeDescription {
        field_type: FieldType::ADDRESS_HOME_APT,
        children: FIELD_TYPE_CHILDREN_AU_ADDRESS_HOME_APT,
    },
    FieldTypeDescription {
        field_type: FieldType::ADDRESS_HOME_SUBPREMISE,
        children: FIELD_TYPE_CHILDREN_AU_ADDRESS_HOME_SUBPREMISE,
    },
    FieldTypeDescription {
        field_type: FieldType::ADDRESS_HOME_STREET_ADDRESS,
        children: FIELD_TYPE_CHILDREN_AU_ADDRESS_HOME_STREET_ADDRESS,
    },
    FieldTypeDescription {
        field_type: FieldType::ADDRESS_HOME_ZIP,
        children: FIELD_TYPE_CHILDREN_AU_ADDRESS_HOME_ZIP,
    },
    FieldTypeDescription {
        field_type: FieldType::ADDRESS_HOME_ADDRESS,
        children: FIELD_TYPE_CHILDREN_AU_ADDRESS_HOME_ADDRESS,
    },
];
pub const MODEL_BR: &[FieldTypeDescription] = &[
    FieldTypeDescription {
        field_type: FieldType::ADDRESS_HOME_STREET_LOCATION,
        children: FIELD_TYPE_CHILDREN_BR_ADDRESS_HOME_STREET_LOCATION,
    },
    FieldTypeDescription {
        field_type: FieldType::ADDRESS_HOME_APT,
        children: FIELD_TYPE_CHILDREN_BR_ADDRESS_HOME_APT,
    },
    FieldTypeDescription {
        field_type: FieldType::ADDRESS_HOME_SUBPREMISE,
        children: FIELD_TYPE_CHILDREN_BR_ADDRESS_HOME_SUBPREMISE,
    },
    FieldTypeDescription {
        field_type: FieldType::ADDRESS_HOME_OVERFLOW,
        children: FIELD_TYPE_CHILDREN_BR_ADDRESS_HOME_OVERFLOW,
    },
    FieldTypeDescription {
        field_type: FieldType::ADDRESS_HOME_OVERFLOW_AND_LANDMARK,
        children: FIELD_TYPE_CHILDREN_BR_ADDRESS_HOME_OVERFLOW_AND_LANDMARK,
    },
    FieldTypeDescription {
        field_type: FieldType::ADDRESS_HOME_STREET_ADDRESS,
        children: FIELD_TYPE_CHILDREN_BR_ADDRESS_HOME_STREET_ADDRESS,
    },
    FieldTypeDescription {
        field_type: FieldType::ADDRESS_HOME_ZIP,
        children: FIELD_TYPE_CHILDREN_BR_ADDRESS_HOME_ZIP,
    },
    FieldTypeDescription {
        field_type: FieldType::ADDRESS_HOME_ADDRESS,
        children: FIELD_TYPE_CHILDREN_BR_ADDRESS_HOME_ADDRESS,
    },
];
pub const MODEL_CA: &[FieldTypeDescription] = &[
    FieldTypeDescription {
        field_type: FieldType::ADDRESS_HOME_ZIP,
        children: FIELD_TYPE_CHILDREN_CA_ADDRESS_HOME_ZIP,
    },
    FieldTypeDescription {
        field_type: FieldType::ADDRESS_HOME_ADDRESS,
        children: FIELD_TYPE_CHILDREN_CA_ADDRESS_HOME_ADDRESS,
    },
];
pub const MODEL_CO: &[FieldTypeDescription] = &[
    FieldTypeDescription {
        field_type: FieldType::ADDRESS_HOME_STREET_LOCATION,
        children: FIELD_TYPE_CHILDREN_CO_ADDRESS_HOME_STREET_LOCATION,
    },
    FieldTypeDescription {
        field_type: FieldType::ADDRESS_HOME_BETWEEN_STREETS,
        children: FIELD_TYPE_CHILDREN_CO_ADDRESS_HOME_BETWEEN_STREETS,
    },
    FieldTypeDescription {
        field_type: FieldType::ADDRESS_HOME_SUBPREMISE,
        children: FIELD_TYPE_CHILDREN_CO_ADDRESS_HOME_SUBPREMISE,
    },
    FieldTypeDescription {
        field_type: FieldType::ADDRESS_HOME_STREET_ADDRESS,
        children: FIELD_TYPE_CHILDREN_CO_ADDRESS_HOME_STREET_ADDRESS,
    },
    FieldTypeDescription {
        field_type: FieldType::ADDRESS_HOME_ADDRESS,
        children: FIELD_TYPE_CHILDREN_CO_ADDRESS_HOME_ADDRESS,
    },
];
pub const MODEL_DE: &[FieldTypeDescription] = &[
    FieldTypeDescription {
        field_type: FieldType::ADDRESS_HOME_STREET_LOCATION,
        children: FIELD_TYPE_CHILDREN_DE_ADDRESS_HOME_STREET_LOCATION,
    },
    FieldTypeDescription {
        field_type: FieldType::ADDRESS_HOME_STREET_ADDRESS,
        children: FIELD_TYPE_CHILDREN_DE_ADDRESS_HOME_STREET_ADDRESS,
    },
    FieldTypeDescription {
        field_type: FieldType::ADDRESS_HOME_ZIP,
        children: FIELD_TYPE_CHILDREN_DE_ADDRESS_HOME_ZIP,
    },
    FieldTypeDescription {
        field_type: FieldType::ADDRESS_HOME_ADDRESS,
        children: FIELD_TYPE_CHILDREN_DE_ADDRESS_HOME_ADDRESS,
    },
];
pub const MODEL_FR: &[FieldTypeDescription] = &[
    FieldTypeDescription {
        field_type: FieldType::ADDRESS_HOME_STREET_LOCATION,
        children: FIELD_TYPE_CHILDREN_FR_ADDRESS_HOME_STREET_LOCATION,
    },
    FieldTypeDescription {
        field_type: FieldType::ADDRESS_HOME_STREET_ADDRESS,
        children: FIELD_TYPE_CHILDREN_FR_ADDRESS_HOME_STREET_ADDRESS,
    },
    FieldTypeDescription {
        field_type: FieldType::ADDRESS_HOME_ZIP,
        children: FIELD_TYPE_CHILDREN_FR_ADDRESS_HOME_ZIP,
    },
    FieldTypeDescription {
        field_type: FieldType::ADDRESS_HOME_ADDRESS,
        children: FIELD_TYPE_CHILDREN_FR_ADDRESS_HOME_ADDRESS,
    },
];
pub const MODEL_IN: &[FieldTypeDescription] = &[
    FieldTypeDescription {
        field_type: FieldType::ADDRESS_HOME_STREET_LOCATION_AND_LOCALITY,
        children: FIELD_TYPE_CHILDREN_IN_ADDRESS_HOME_STREET_LOCATION_AND_LOCALITY,
    },
    FieldTypeDescription {
        field_type: FieldType::ADDRESS_HOME_DEPENDENT_LOCALITY_AND_LANDMARK,
        children: FIELD_TYPE_CHILDREN_IN_ADDRESS_HOME_DEPENDENT_LOCALITY_AND_LANDMARK,
    },
    FieldTypeDescription {
        field_type: FieldType::ADDRESS_HOME_STREET_LOCATION_AND_LANDMARK,
        children: FIELD_TYPE_CHILDREN_IN_ADDRESS_HOME_STREET_LOCATION_AND_LANDMARK,
    },
    FieldTypeDescription {
        field_type: FieldType::ADDRESS_HOME_STREET_ADDRESS,
        children: FIELD_TYPE_CHILDREN_IN_ADDRESS_HOME_STREET_ADDRESS,
    },
    FieldTypeDescription {
        field_type: FieldType::ADDRESS_HOME_ZIP,
        children: FIELD_TYPE_CHILDREN_IN_ADDRESS_HOME_ZIP,
    },
    FieldTypeDescription {
        field_type: FieldType::ADDRESS_HOME_ADDRESS,
        children: FIELD_TYPE_CHILDREN_IN_ADDRESS_HOME_ADDRESS,
    },
];
pub const MODEL_IT: &[FieldTypeDescription] = &[
    FieldTypeDescription {
        field_type: FieldType::ADDRESS_HOME_STREET_LOCATION,
        children: FIELD_TYPE_CHILDREN_IT_ADDRESS_HOME_STREET_LOCATION,
    },
    FieldTypeDescription {
        field_type: FieldType::ADDRESS_HOME_STREET_ADDRESS,
        children: FIELD_TYPE_CHILDREN_IT_ADDRESS_HOME_STREET_ADDRESS,
    },
    FieldTypeDescription {
        field_type: FieldType::ADDRESS_HOME_ZIP,
        children: FIELD_TYPE_CHILDREN_IT_ADDRESS_HOME_ZIP,
    },
    FieldTypeDescription {
        field_type: FieldType::ADDRESS_HOME_ADDRESS,
        children: FIELD_TYPE_CHILDREN_IT_ADDRESS_HOME_ADDRESS,
    },
];
pub const MODEL_MX: &[FieldTypeDescription] = &[
    FieldTypeDescription {
        field_type: FieldType::ADDRESS_HOME_STREET_LOCATION,
        children: FIELD_TYPE_CHILDREN_MX_ADDRESS_HOME_STREET_LOCATION,
    },
    FieldTypeDescription {
        field_type: FieldType::ADDRESS_HOME_APT,
        children: FIELD_TYPE_CHILDREN_MX_ADDRESS_HOME_APT,
    },
    FieldTypeDescription {
        field_type: FieldType::ADDRESS_HOME_SUBPREMISE,
        children: FIELD_TYPE_CHILDREN_MX_ADDRESS_HOME_SUBPREMISE,
    },
    FieldTypeDescription {
        field_type: FieldType::ADDRESS_HOME_BETWEEN_STREETS,
        children: FIELD_TYPE_CHILDREN_MX_ADDRESS_HOME_BETWEEN_STREETS,
    },
    FieldTypeDescription {
        field_type: FieldType::ADDRESS_HOME_BETWEEN_STREETS_OR_LANDMARK,
        children: FIELD_TYPE_CHILDREN_MX_ADDRESS_HOME_BETWEEN_STREETS_OR_LANDMARK,
    },
    FieldTypeDescription {
        field_type: FieldType::ADDRESS_HOME_OVERFLOW,
        children: FIELD_TYPE_CHILDREN_MX_ADDRESS_HOME_OVERFLOW,
    },
    FieldTypeDescription {
        field_type: FieldType::ADDRESS_HOME_STREET_ADDRESS,
        children: FIELD_TYPE_CHILDREN_MX_ADDRESS_HOME_STREET_ADDRESS,
    },
    FieldTypeDescription {
        field_type: FieldType::ADDRESS_HOME_ZIP,
        children: FIELD_TYPE_CHILDREN_MX_ADDRESS_HOME_ZIP,
    },
    FieldTypeDescription {
        field_type: FieldType::ADDRESS_HOME_ADDRESS,
        children: FIELD_TYPE_CHILDREN_MX_ADDRESS_HOME_ADDRESS,
    },
];
pub const MODEL_NL: &[FieldTypeDescription] = &[
    FieldTypeDescription {
        field_type: FieldType::ADDRESS_HOME_APT,
        children: FIELD_TYPE_CHILDREN_NL_ADDRESS_HOME_APT,
    },
    FieldTypeDescription {
        field_type: FieldType::ADDRESS_HOME_HOUSE_NUMBER_AND_APT,
        children: FIELD_TYPE_CHILDREN_NL_ADDRESS_HOME_HOUSE_NUMBER_AND_APT,
    },
    FieldTypeDescription {
        field_type: FieldType::ADDRESS_HOME_STREET_LOCATION,
        children: FIELD_TYPE_CHILDREN_NL_ADDRESS_HOME_STREET_LOCATION,
    },
    FieldTypeDescription {
        field_type: FieldType::ADDRESS_HOME_STREET_ADDRESS,
        children: FIELD_TYPE_CHILDREN_NL_ADDRESS_HOME_STREET_ADDRESS,
    },
    FieldTypeDescription {
        field_type: FieldType::ADDRESS_HOME_ZIP,
        children: FIELD_TYPE_CHILDREN_NL_ADDRESS_HOME_ZIP,
    },
    FieldTypeDescription {
        field_type: FieldType::ADDRESS_HOME_ADDRESS,
        children: FIELD_TYPE_CHILDREN_NL_ADDRESS_HOME_ADDRESS,
    },
];
pub const MODEL_PL: &[FieldTypeDescription] = &[
    FieldTypeDescription {
        field_type: FieldType::ADDRESS_HOME_APT,
        children: FIELD_TYPE_CHILDREN_PL_ADDRESS_HOME_APT,
    },
    FieldTypeDescription {
        field_type: FieldType::ADDRESS_HOME_HOUSE_NUMBER_AND_APT,
        children: FIELD_TYPE_CHILDREN_PL_ADDRESS_HOME_HOUSE_NUMBER_AND_APT,
    },
    FieldTypeDescription {
        field_type: FieldType::ADDRESS_HOME_STREET_LOCATION,
        children: FIELD_TYPE_CHILDREN_PL_ADDRESS_HOME_STREET_LOCATION,
    },
    FieldTypeDescription {
        field_type: FieldType::ADDRESS_HOME_STREET_ADDRESS,
        children: FIELD_TYPE_CHILDREN_PL_ADDRESS_HOME_STREET_ADDRESS,
    },
    FieldTypeDescription {
        field_type: FieldType::ADDRESS_HOME_ZIP,
        children: FIELD_TYPE_CHILDREN_PL_ADDRESS_HOME_ZIP,
    },
    FieldTypeDescription {
        field_type: FieldType::ADDRESS_HOME_ADDRESS,
        children: FIELD_TYPE_CHILDREN_PL_ADDRESS_HOME_ADDRESS,
    },
];
pub const MODEL_US: &[FieldTypeDescription] = &[
    FieldTypeDescription {
        field_type: FieldType::ADDRESS_HOME_ZIP,
        children: FIELD_TYPE_CHILDREN_US_ADDRESS_HOME_ZIP,
    },
    FieldTypeDescription {
        field_type: FieldType::ADDRESS_HOME_ADDRESS,
        children: FIELD_TYPE_CHILDREN_US_ADDRESS_HOME_ADDRESS,
    },
];
pub const MODEL_XX: &[FieldTypeDescription] = &[
    FieldTypeDescription {
        field_type: FieldType::ADDRESS_HOME_STREET_LOCATION,
        children: FIELD_TYPE_CHILDREN_XX_ADDRESS_HOME_STREET_LOCATION,
    },
    FieldTypeDescription {
        field_type: FieldType::ADDRESS_HOME_SUBPREMISE,
        children: FIELD_TYPE_CHILDREN_XX_ADDRESS_HOME_SUBPREMISE,
    },
    FieldTypeDescription {
        field_type: FieldType::ADDRESS_HOME_STREET_ADDRESS,
        children: FIELD_TYPE_CHILDREN_XX_ADDRESS_HOME_STREET_ADDRESS,
    },
    FieldTypeDescription {
        field_type: FieldType::ADDRESS_HOME_ZIP,
        children: FIELD_TYPE_CHILDREN_XX_ADDRESS_HOME_ZIP,
    },
    FieldTypeDescription {
        field_type: FieldType::ADDRESS_HOME_ADDRESS,
        children: FIELD_TYPE_CHILDREN_XX_ADDRESS_HOME_ADDRESS,
    },
];
/// `kAutofillModelRules`: the hierarchy of each country, by country code.
pub const AUTOFILL_MODEL_RULES: &[(&str, &[FieldTypeDescription])] = &[
    ("AU", MODEL_AU),
    ("BR", MODEL_BR),
    ("CA", MODEL_CA),
    ("CO", MODEL_CO),
    ("DE", MODEL_DE),
    ("FR", MODEL_FR),
    ("IN", MODEL_IN),
    ("IT", MODEL_IT),
    ("MX", MODEL_MX),
    ("NL", MODEL_NL),
    ("PL", MODEL_PL),
    ("US", MODEL_US),
    ("XX", MODEL_XX),
];
/// `kAutofillSynthesizeNodes`: the (country code, field type) pairs of the synthesized nodes.
pub const AUTOFILL_SYNTHESIZE_NODES: &[(&str, FieldType)] = &[
    (
        "IN",
        FieldType::ADDRESS_HOME_DEPENDENT_LOCALITY_AND_LANDMARK,
    ),
    ("IN", FieldType::ADDRESS_HOME_STREET_LOCATION_AND_LANDMARK),
];

/// `base::MakeFixedFlatMap` lookup of `kAutofillModelRules`: the hierarchy of
/// `country_code`, or `None` when the map has no such country.
pub fn autofill_model_rules(country_code: &str) -> Option<&'static [FieldTypeDescription]> {
    AUTOFILL_MODEL_RULES
        .iter()
        .find(|(code, _)| *code == country_code)
        .map(|&(_, rules)| rules)
}

/// Whether `kAutofillSynthesizeNodes` contains the pair (`country_code`,
/// `field_type`).
pub fn autofill_synthesize_nodes_contains(country_code: &str, field_type: FieldType) -> bool {
    AUTOFILL_SYNTHESIZE_NODES
        .iter()
        .any(|&(code, ft)| code == country_code && ft == field_type)
}
