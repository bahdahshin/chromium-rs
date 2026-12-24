// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `country_type.h`. The C++ file only declares two `StrongAlias`
//! types, so this module has only two newtypes.

/// Country code in the format of uppercase ISO 3166-1 alpha-2 (for example
/// `US`, `BR`, `IN`). Empty if unknown. It is estimated by the
/// `VariationsService`. It is distinct from language codes and from countries
/// in address profiles.
#[derive(Clone, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct GeoIpCountryCode(pub String);

/// Country code in the format of uppercase ISO 3166-1 alpha-2. Empty if
/// unknown. It is distinct from the GeoIP country code and from language codes.
#[derive(Clone, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct AddressCountryCode(pub String);
