// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `components/safe_browsing/core/common/threat_enums.h`.

/// Where a threat verdict came from.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum ThreatSource {
    Unknown,
    LocalPver4,
    ClientSideDetection,
    UrlRealTimeCheck,
    NativePver5RealTime,
    AndroidSafebrowsingRealTime,
    AndroidSafebrowsing,
    GlicCounterAbuse,
    LocalPver5LocalBlocklist,
}

/// The subtype of a threat verdict.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum ThreatSubtype {
    Unknown,
    ScamExperimentVerdict1,
    ScamExperimentVerdict2,
    ScamExperimentVerdict3,
    ScamExperimentVerdict4,
    ScamExperimentCatchAllEnforcement,
    ScamExperimentVerdictBilling,
}
