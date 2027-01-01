// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/private_ai/attestation/server_evidence.{h,cc}`.

use std::collections::BTreeMap;

/// A message and its signature, from the attestation response of the server.
#[derive(Debug, Default, PartialEq, Eq)]
pub struct Endorsement {
    pub message: Vec<u8>,
    pub signature: Vec<u8>,
}

/// The signed statements of the server for one piece of evidence.
#[derive(Debug, Default, PartialEq, Eq)]
pub struct EndorsedEvidence {
    /// A collection of signed statements from the server.
    pub endorsements: Vec<Endorsement>,
}

/// The attestation evidence, by key.
#[derive(Debug, Default, PartialEq, Eq)]
pub struct AttestationEvidence {
    pub endorsed_evidence: BTreeMap<String, EndorsedEvidence>,
}
