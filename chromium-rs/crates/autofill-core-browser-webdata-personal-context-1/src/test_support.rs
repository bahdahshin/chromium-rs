// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Test-only fakes for `Environment`, the schema and the entity builders.
//!
//! The fake hash is not SHA-256. It is a simple mixing function that only needs
//! to give different outputs for different inputs, so that the tests can check
//! equality and inequality. Tests that need the real digests are not ported (see
//! the crate documentation). The fake case folding handles ASCII only, and the
//! fake whitespace collapsing handles ASCII whitespace only.

use std::cell::{Cell, RefCell};
use std::collections::VecDeque;

use chromium_base::time::{Time, TimeDelta};

use crate::entity::{AttributeInstance, AttributeType, EntityInstance, EntityType};
use crate::env::Environment;
use crate::sync::LoadDropReason;

const PASSPORT: &str = "passport";
const DRIVERS_LICENSE: &str = "drivers_license";
const VEHICLE: &str = "vehicle";

/// The attribute names of each entity type of the test schema.
fn attribute_names(entity_type: &str) -> &'static [&'static str] {
    match entity_type {
        PASSPORT => &[
            "passport_name",
            "passport_number",
            "passport_country",
            "passport_expiry_date",
            "passport_issue_date",
        ],
        DRIVERS_LICENSE => &[
            "drivers_license_name",
            "drivers_license_region",
            "drivers_license_number",
            "drivers_license_expiration_date",
            "drivers_license_issue_date",
        ],
        VEHICLE => &["vehicle_plate_number", "vehicle_vin"],
        _ => &[],
    }
}

/// The entity type of the test schema with the given name.
pub fn entity_type(name: &str) -> Option<EntityType> {
    let attribute = |name: &str| AttributeType::new(name);
    match name {
        PASSPORT => Some(EntityType::new(
            PASSPORT,
            vec![vec![attribute("passport_number")]],
        )),
        DRIVERS_LICENSE => Some(EntityType::new(
            DRIVERS_LICENSE,
            vec![vec![attribute("drivers_license_number")]],
        )),
        VEHICLE => Some(EntityType::new(
            VEHICLE,
            vec![
                vec![attribute("vehicle_plate_number")],
                vec![attribute("vehicle_vin")],
            ],
        )),
        _ => None,
    }
}

/// The attribute type `name` of the entity type `entity_type_name`.
pub fn attribute_type(entity_type_name: &str, name: &str) -> AttributeType {
    assert!(attribute_names(entity_type_name).contains(&name));
    AttributeType::new(name)
}

/// Builds an entity. Each `(attribute name, value)` pair is an attribute with a
/// value. A `None` value is an attribute that is not set. Empty strings are set
/// attributes, as in C++.
pub fn entity(entity_type_name: &str, attributes: &[(&str, Option<&str>)]) -> EntityInstance {
    let entity_type = entity_type(entity_type_name).unwrap_or_else(|| EntityType::new("", vec![]));
    let attributes = attributes
        .iter()
        .filter_map(|(name, value)| {
            value.map(|value| {
                AttributeInstance::new(
                    attribute_type(entity_type_name, name),
                    value.encode_utf16().collect(),
                )
            })
        })
        .collect();
    EntityInstance::new(entity_type, attributes)
}

/// A passport with the given name, number, country, expiry date and issue date.
pub fn passport_entity(
    name: Option<&str>,
    number: Option<&str>,
    country: Option<&str>,
    expiry_date: Option<&str>,
    issue_date: Option<&str>,
) -> EntityInstance {
    entity(
        PASSPORT,
        &[
            ("passport_name", name),
            ("passport_number", number),
            ("passport_country", country),
            ("passport_expiry_date", expiry_date),
            ("passport_issue_date", issue_date),
        ],
    )
}

/// A vehicle with the given plate number and VIN.
pub fn vehicle_entity(plate: Option<&str>, vin: Option<&str>) -> EntityInstance {
    entity(
        VEHICLE,
        &[("vehicle_plate_number", plate), ("vehicle_vin", vin)],
    )
}

/// A fake environment. The clock is set by the test. GUIDs come from a queue,
/// and then from a counter.
pub struct FakeEnv {
    now: Cell<Time>,
    guids: RefCell<VecDeque<String>>,
    next_guid: Cell<u32>,
    pub drop_reasons: RefCell<Vec<LoadDropReason>>,
    pub dropped_counts: RefCell<Vec<usize>>,
}

impl Default for FakeEnv {
    fn default() -> Self {
        Self {
            now: Cell::new(Time::from_origin(TimeDelta::from_micros(1_000_000))),
            guids: RefCell::new(VecDeque::new()),
            next_guid: Cell::new(1),
            drop_reasons: RefCell::new(Vec::new()),
            dropped_counts: RefCell::new(Vec::new()),
        }
    }
}

impl FakeEnv {
    pub fn set_now(&self, now: Time) {
        self.now.set(now);
    }

    /// Queues GUIDs that `new_guid()` returns before it counts.
    pub fn queue_guids(&self, guids: &[&str]) {
        self.guids
            .borrow_mut()
            .extend(guids.iter().map(|guid| guid.to_string()));
    }
}

/// A Time `micros` after the Windows epoch.
pub fn time_micros(micros: i64) -> Time {
    Time::from_origin(TimeDelta::from_micros(micros))
}

impl Environment for FakeEnv {
    fn sha256(&self, chunks: &[&[u8]]) -> [u8; 32] {
        // Four 64-bit lanes with FNV-style mixing. Not cryptographic.
        let mut lanes: [u64; 4] = [
            0xcbf2_9ce4_8422_2325,
            0x8422_2325_cbf2_9ce4,
            0x1234_5678_9abc_def0,
            0x0fed_cba9_8765_4321,
        ];
        for byte in chunks.iter().flat_map(|chunk| chunk.iter()) {
            for lane in lanes.iter_mut() {
                *lane = (*lane ^ u64::from(*byte)).wrapping_mul(0x0000_0100_0000_01b3);
            }
        }
        let mut out = [0u8; 32];
        for (index, lane) in lanes.iter().enumerate() {
            let bytes = lane.to_be_bytes();
            for (offset, byte) in bytes.iter().enumerate() {
                if let Some(slot) = out.get_mut(index * 8 + offset) {
                    *slot = *byte;
                }
            }
        }
        out
    }

    fn collapse_whitespace_keep_line_breaks(&self, text: &[u16]) -> Vec<u16> {
        let mut out: Vec<u16> = Vec::new();
        let mut pending_space = false;
        for &unit in text {
            let is_space = matches!(unit, 0x20 | 0x09 | 0x0a | 0x0d);
            if is_space {
                pending_space = true;
                continue;
            }
            if pending_space && !out.is_empty() {
                out.push(0x20);
            }
            pending_space = false;
            out.push(unit);
        }
        out
    }

    fn fold_case(&self, text: &[u16]) -> Vec<u16> {
        text.iter()
            .map(|&unit| {
                if (0x41..=0x5a).contains(&unit) {
                    unit + 0x20
                } else {
                    unit
                }
            })
            .collect()
    }

    fn entity_type_from_name(&self, name: &str) -> Option<EntityType> {
        entity_type(name)
    }

    fn attribute_type_from_name(
        &self,
        entity_type: &EntityType,
        name: &str,
    ) -> Option<AttributeType> {
        attribute_names(entity_type.name_as_string())
            .contains(&name)
            .then(|| AttributeType::new(name))
    }

    fn now(&self) -> Time {
        self.now.get()
    }

    fn new_guid(&self) -> String {
        if let Some(guid) = self.guids.borrow_mut().pop_front() {
            return guid;
        }
        let next = self.next_guid.get();
        self.next_guid.set(next + 1);
        format!("00000000-0000-4000-8000-{next:012}")
    }

    fn record_load_drop_reason(&self, reason: LoadDropReason) {
        self.drop_reasons.borrow_mut().push(reason);
    }

    fn record_dropped_record_count(&self, count: usize) {
        self.dropped_counts.borrow_mut().push(count);
    }
}
