// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! The parts of the autofill entity model that the suppression sync code uses.
//!
//! In C++, `EntityType` and `AttributeType` are generated enums with a schema
//! behind them. Here they are plain values with a name and, for entity types,
//! the merge constraints. The caller builds them from its schema. Two values are
//! equal when their names are equal, which matches the enum identity because
//! names are unique within the schema.

use std::cmp::Ordering;
use std::hash::{Hash, Hasher};

/// An entity type of the schema, for example a passport.
#[derive(Clone, Debug)]
pub struct EntityType {
    name: String,
    merge_constraints: Vec<Vec<AttributeType>>,
}

impl EntityType {
    /// Creates an entity type. `merge_constraints` lists, in schema order, the
    /// attribute sets that together identify an entity of this type.
    pub fn new(name: impl Into<String>, merge_constraints: Vec<Vec<AttributeType>>) -> Self {
        Self {
            name: name.into(),
            merge_constraints,
        }
    }

    /// The name of the type. This is what the C++ `name_as_string()` returns.
    pub fn name_as_string(&self) -> &str {
        &self.name
    }

    /// The merge constraints, each one a set of attribute types.
    pub fn merge_constraints(&self) -> &[Vec<AttributeType>] {
        &self.merge_constraints
    }
}

impl PartialEq for EntityType {
    fn eq(&self, other: &Self) -> bool {
        self.name == other.name
    }
}

impl Eq for EntityType {}

impl PartialOrd for EntityType {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

impl Ord for EntityType {
    fn cmp(&self, other: &Self) -> Ordering {
        self.name.cmp(&other.name)
    }
}

impl Hash for EntityType {
    fn hash<H: Hasher>(&self, state: &mut H) {
        self.name.hash(state);
    }
}

/// An attribute type of the schema, for example a passport number.
#[derive(Clone, Debug)]
pub struct AttributeType {
    name: String,
}

impl AttributeType {
    /// Creates an attribute type with the given name.
    pub fn new(name: impl Into<String>) -> Self {
        Self { name: name.into() }
    }

    /// The name of the attribute type. This is what the C++
    /// `name_as_string()` returns.
    pub fn name_as_string(&self) -> &str {
        &self.name
    }
}

impl PartialEq for AttributeType {
    fn eq(&self, other: &Self) -> bool {
        self.name == other.name
    }
}

impl Eq for AttributeType {}

impl PartialOrd for AttributeType {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

impl Ord for AttributeType {
    fn cmp(&self, other: &Self) -> Ordering {
        self.name.cmp(&other.name)
    }
}

impl Hash for AttributeType {
    fn hash<H: Hasher>(&self, state: &mut H) {
        self.name.hash(state);
    }
}

/// One attribute value of an entity. The value is kept as UTF-16, as in C++.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AttributeInstance {
    attribute_type: AttributeType,
    complete_raw_info: Vec<u16>,
}

impl AttributeInstance {
    /// Creates an attribute value.
    pub fn new(attribute_type: AttributeType, complete_raw_info: Vec<u16>) -> Self {
        Self {
            attribute_type,
            complete_raw_info,
        }
    }

    /// The type of this attribute.
    pub fn attribute_type(&self) -> &AttributeType {
        &self.attribute_type
    }

    /// The complete raw value, as UTF-16 code units.
    pub fn complete_raw_info(&self) -> &[u16] {
        &self.complete_raw_info
    }
}

/// An entity: a value of an entity type with some attribute values.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct EntityInstance {
    entity_type: EntityType,
    attributes: Vec<AttributeInstance>,
}

impl EntityInstance {
    /// Creates an entity. The caller passes the attributes it has values for.
    pub fn new(entity_type: EntityType, attributes: Vec<AttributeInstance>) -> Self {
        Self {
            entity_type,
            attributes,
        }
    }

    /// The type of the entity.
    pub fn entity_type(&self) -> &EntityType {
        &self.entity_type
    }

    /// The value of the attribute of type `attribute_type`, if the entity has
    /// one. The C++ `attribute()` returns an optional with the same meaning.
    pub fn attribute(&self, attribute_type: &AttributeType) -> Option<&AttributeInstance> {
        self.attributes
            .iter()
            .find(|attribute| attribute.attribute_type() == attribute_type)
    }

    /// All attribute values of the entity, in schema order.
    pub fn attributes(&self) -> &[AttributeInstance] {
        &self.attributes
    }
}
