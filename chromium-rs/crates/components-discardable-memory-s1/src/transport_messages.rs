// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! The `browser_actuator::TransportProbe` messages of
//! `components/stream_transport/internal/proto/transport_messages.proto`.
//!
//! No crate of the tree has the generated types for this file, so this module
//! gives the fields that `probe_payload` uses, with the names of the generated
//! accessors. The `oneof payload` of `TransportProbe` is not needed here.

/// `TransportProbe::ProbeRequest::ResponseSpec`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ProbeRequestResponseSpec {
    payload_size_bytes: i32,
    delay_ms: i32,
}

impl ProbeRequestResponseSpec {
    /// `payload_size_bytes()`: 0 if not set.
    pub fn payload_size_bytes(&self) -> i32 {
        self.payload_size_bytes
    }

    /// `set_payload_size_bytes`.
    pub fn set_payload_size_bytes(&mut self, value: i32) {
        self.payload_size_bytes = value;
    }

    /// `delay_ms()`: 0 if not set.
    pub fn delay_ms(&self) -> i32 {
        self.delay_ms
    }

    /// `set_delay_ms`.
    pub fn set_delay_ms(&mut self, value: i32) {
        self.delay_ms = value;
    }
}

/// `TransportProbe::ProbeRequest`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ProbeRequest {
    probe_id: String,
    response_specs: Vec<ProbeRequestResponseSpec>,
    payload: String,
}

impl ProbeRequest {
    /// `probe_id()`: empty if not set.
    pub fn probe_id(&self) -> &str {
        &self.probe_id
    }

    /// `set_probe_id`.
    pub fn set_probe_id(&mut self, value: &str) {
        self.probe_id = value.to_string();
    }

    /// `payload()`: empty if not set.
    pub fn payload(&self) -> &str {
        &self.payload
    }

    /// `set_payload`.
    pub fn set_payload(&mut self, value: &str) {
        self.payload = value.to_string();
    }

    /// `mutable_payload()`.
    pub fn mutable_payload(&mut self) -> &mut String {
        &mut self.payload
    }

    /// `response_specs_size()`.
    pub fn response_specs_size(&self) -> usize {
        self.response_specs.len()
    }

    /// `response_specs(i)`, or `None` if `i` is out of range.
    pub fn response_specs(&self, index: usize) -> Option<&ProbeRequestResponseSpec> {
        self.response_specs.get(index)
    }

    /// `add_response_specs()`: appends an empty spec and returns it.
    pub fn add_response_specs(&mut self) -> &mut ProbeRequestResponseSpec {
        self.response_specs
            .push(ProbeRequestResponseSpec::default());
        let Some(spec) = self.response_specs.last_mut() else {
            panic!("a spec was just added");
        };
        spec
    }
}

/// `TransportProbe::ProbeResponse`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ProbeResponse {
    probe_id: String,
    response_index: i32,
    total_responses: i32,
    payload: String,
}

impl ProbeResponse {
    /// `probe_id()`: empty if not set.
    pub fn probe_id(&self) -> &str {
        &self.probe_id
    }

    /// `set_probe_id`.
    pub fn set_probe_id(&mut self, value: &str) {
        self.probe_id = value.to_string();
    }

    /// `response_index()`: 0 if not set.
    pub fn response_index(&self) -> i32 {
        self.response_index
    }

    /// `set_response_index`.
    pub fn set_response_index(&mut self, value: i32) {
        self.response_index = value;
    }

    /// `total_responses()`: 0 if not set.
    pub fn total_responses(&self) -> i32 {
        self.total_responses
    }

    /// `set_total_responses`.
    pub fn set_total_responses(&mut self, value: i32) {
        self.total_responses = value;
    }

    /// `payload()`: empty if not set.
    pub fn payload(&self) -> &str {
        &self.payload
    }

    /// `set_payload`.
    pub fn set_payload(&mut self, value: &str) {
        self.payload = value.to_string();
    }

    /// `mutable_payload()`.
    pub fn mutable_payload(&mut self) -> &mut String {
        &mut self.payload
    }
}
