// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of the helper functions of `autofill_ai_form_rationalization.cc`.
//!
//! The public entry points of that file call `DetermineAttributeTypes()`,
//! which is in `form_processing/autofill_ai/`, outside this slice. Those entry
//! points are not ported. The helpers below take the already-determined fields
//! as input.

use std::collections::BTreeSet;

/// One field with its determined attribute type, as in
/// `AutofillFieldWithAttributeType`.
pub trait RationalizableField {
    /// The `AttributeType` enum, generated outside this slice.
    type Attribute: Copy + Ord;

    fn attribute_type(&self) -> Self::Attribute;

    /// The field's index in the form (`AutofillField::rank()`).
    fn rank(&self) -> usize;
}

/// `EnforceRequiredFieldsConstraints()`. If the attribute types of `fields` do
/// not contain any of the `required_fields` sets, all fields are removed.
/// `required_fields` is the list of alternatives. A set is satisfied if it is a
/// subset of the attribute types of `fields`. With no alternatives, nothing is
/// satisfied.
pub fn enforce_required_fields_constraints<T: RationalizableField>(
    fields: &mut Vec<T>,
    required_fields: &[BTreeSet<T::Attribute>],
) {
    let types: BTreeSet<T::Attribute> = fields.iter().map(|f| f.attribute_type()).collect();
    let attributes_satisfy_required_fields = required_fields
        .iter()
        .any(|constraint| types.is_superset(constraint));
    if !attributes_satisfy_required_fields {
        fields.clear();
    }
}

/// `RemoveAdjacentLicensePlateNumbers()`. Only applies to vehicle entities
/// (`is_vehicle`). Runs of two or more adjacent `plate` fields are removed when
/// they are close in the form. The run must have at least `3/2` of its length
/// in ranks. The run is `count` fields, and `count * 3 / 2 >= rank_distance`
/// must hold, where `rank_distance` is the last rank minus the first rank plus
/// one. Such runs are split plate-number fields. The heuristics cannot split
/// their values.
pub fn remove_adjacent_license_plate_numbers<T: RationalizableField>(
    fields: &mut Vec<T>,
    is_vehicle: bool,
    plate: T::Attribute,
) {
    if !is_vehicle {
        return;
    }

    let is_plate = |f: &T| f.attribute_type() == plate;
    let mut end = 0usize;
    // Find the start of the next run of plate fields, at or after `end`.
    while let Some(begin) = (end..fields.len()).find(|&i| fields.get(i).is_some_and(is_plate)) {
        // Find the end of the run (exclusive).
        let mut run_end = begin + 1;
        while fields.get(run_end).is_some_and(is_plate) {
            run_end += 1;
        }

        let count = run_end - begin;
        // `begin` and `run_end - 1` are valid indices: `begin` was found by the
        // search above, and `run_end - 1 >= begin`.
        let rank_distance = match (fields.get(begin), fields.get(run_end - 1)) {
            (Some(first), Some(last)) => last.rank() as i128 - first.rank() as i128 + 1,
            _ => i128::MAX,
        };
        if count > 1 && (count as i128) * 3 / 2 >= rank_distance {
            fields.drain(begin..run_end);
            end = begin;
        } else {
            end = run_end;
        }
    }
}

/// `RationalizeAttributeTypes()`: enforces the required-fields constraints, then
/// removes the adjacent license plate numbers.
pub fn rationalize_attribute_types<T: RationalizableField>(
    mut fields: Vec<T>,
    required_fields: &[BTreeSet<T::Attribute>],
    is_vehicle: bool,
    plate: T::Attribute,
) -> Vec<T> {
    enforce_required_fields_constraints(&mut fields, required_fields);
    remove_adjacent_license_plate_numbers(&mut fields, is_vehicle, plate);
    fields
}

#[cfg(test)]
mod tests {
    use super::*;

    #[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
    enum Attr {
        Number,
        Plate,
        Expiry,
        Make,
        Model,
        Vin,
        Owner,
    }

    #[derive(Clone, Debug, PartialEq)]
    struct Field {
        attribute: Attr,
        rank: usize,
    }

    impl RationalizableField for Field {
        type Attribute = Attr;

        fn attribute_type(&self) -> Attr {
            self.attribute
        }

        fn rank(&self) -> usize {
            self.rank
        }
    }

    fn field(attribute: Attr, rank: usize) -> Field {
        Field { attribute, rank }
    }

    fn set(attrs: &[Attr]) -> BTreeSet<Attr> {
        attrs.iter().copied().collect()
    }

    fn ranks(fields: &[Field]) -> Vec<usize> {
        fields.iter().map(|f| f.rank).collect()
    }

    #[test]
    fn required_fields_satisfied_keeps_fields() {
        let mut fields = vec![field(Attr::Number, 0), field(Attr::Expiry, 1)];
        enforce_required_fields_constraints(&mut fields, &[set(&[Attr::Number, Attr::Expiry])]);
        assert_eq!(fields.len(), 2);
    }

    #[test]
    fn required_fields_not_satisfied_clears_fields() {
        let mut fields = vec![field(Attr::Number, 0)];
        enforce_required_fields_constraints(&mut fields, &[set(&[Attr::Number, Attr::Expiry])]);
        assert!(fields.is_empty());
    }

    #[test]
    fn one_satisfied_alternative_is_enough() {
        let mut fields = vec![field(Attr::Expiry, 0)];
        enforce_required_fields_constraints(
            &mut fields,
            &[set(&[Attr::Number, Attr::Expiry]), set(&[Attr::Expiry])],
        );
        assert_eq!(fields.len(), 1);
    }

    #[test]
    fn no_alternatives_clears_fields() {
        let mut fields = vec![field(Attr::Number, 0)];
        enforce_required_fields_constraints(&mut fields, &[]);
        assert!(fields.is_empty());
    }

    #[test]
    fn empty_required_set_is_always_satisfied() {
        let mut fields: Vec<Field> = Vec::new();
        enforce_required_fields_constraints(&mut fields, &[BTreeSet::new()]);
        assert!(fields.is_empty());
        let mut fields = vec![field(Attr::Number, 0)];
        enforce_required_fields_constraints(&mut fields, &[BTreeSet::new()]);
        assert_eq!(fields.len(), 1);
    }

    #[test]
    fn non_vehicle_keeps_adjacent_plates() {
        let mut fields = vec![field(Attr::Plate, 0), field(Attr::Plate, 1)];
        remove_adjacent_license_plate_numbers(&mut fields, false, Attr::Plate);
        assert_eq!(ranks(&fields), vec![0, 1]);
    }

    #[test]
    fn adjacent_plates_are_removed_for_vehicles() {
        // Two plates at ranks 3 and 4: 2 * 3 / 2 = 3 >= 2.
        let mut fields = vec![field(Attr::Plate, 3), field(Attr::Plate, 4)];
        remove_adjacent_license_plate_numbers(&mut fields, true, Attr::Plate);
        assert!(fields.is_empty());
    }

    #[test]
    fn single_plate_is_kept() {
        let mut fields = vec![field(Attr::Number, 0), field(Attr::Plate, 1)];
        remove_adjacent_license_plate_numbers(&mut fields, true, Attr::Plate);
        assert_eq!(ranks(&fields), vec![0, 1]);
    }

    #[test]
    fn distant_plates_are_kept() {
        // Ranks 0 and 10: 2 * 3 / 2 = 3 < 11.
        let mut fields = vec![field(Attr::Plate, 0), field(Attr::Plate, 10)];
        remove_adjacent_license_plate_numbers(&mut fields, true, Attr::Plate);
        assert_eq!(ranks(&fields), vec![0, 10]);
    }

    #[test]
    fn run_limit_uses_integer_division() {
        // Ranks 0, 2, 4: count 3, 3 * 3 / 2 = 4 < 5. Kept.
        let mut kept = vec![
            field(Attr::Plate, 0),
            field(Attr::Plate, 2),
            field(Attr::Plate, 4),
        ];
        remove_adjacent_license_plate_numbers(&mut kept, true, Attr::Plate);
        assert_eq!(ranks(&kept), vec![0, 2, 4]);

        // Ranks 0, 2, 4, 5: count 4, 4 * 3 / 2 = 6 >= 6. Removed.
        let mut removed = vec![
            field(Attr::Plate, 0),
            field(Attr::Plate, 2),
            field(Attr::Plate, 4),
            field(Attr::Plate, 5),
        ];
        remove_adjacent_license_plate_numbers(&mut removed, true, Attr::Plate);
        assert!(removed.is_empty());
    }

    #[test]
    fn only_the_close_run_is_removed() {
        let mut fields = vec![
            field(Attr::Number, 0),
            field(Attr::Plate, 1),
            field(Attr::Plate, 2),
            field(Attr::Expiry, 3),
            field(Attr::Plate, 4),
            field(Attr::Plate, 30),
        ];
        remove_adjacent_license_plate_numbers(&mut fields, true, Attr::Plate);
        assert_eq!(
            fields.iter().map(|f| f.attribute).collect::<Vec<_>>(),
            vec![Attr::Number, Attr::Expiry, Attr::Plate, Attr::Plate,]
        );
        assert_eq!(ranks(&fields), vec![0, 3, 4, 30]);
    }

    #[test]
    fn rationalize_applies_both_steps() {
        let fields = vec![
            field(Attr::Number, 0),
            field(Attr::Plate, 1),
            field(Attr::Plate, 2),
        ];
        let kept =
            rationalize_attribute_types(fields.clone(), &[set(&[Attr::Number])], true, Attr::Plate);
        assert_eq!(ranks(&kept), vec![0]);
        let cleared =
            rationalize_attribute_types(fields, &[set(&[Attr::Expiry])], true, Attr::Plate);
        assert!(cleared.is_empty());
    }

    // Ports ClearAdjacentVehiclePlateNumbers from
    // autofill_ai_form_rationalization_unittest.cc. The C++ test runs the full
    // pipeline. Here the input is the fields that have a vehicle attribute, in
    // form order. The UNKNOWN_TYPE fields of the C++ test are left out, but
    // their ranks are kept, so the rank distances are the same. The expected
    // output is the C++ expectation, by field index (which is the rank).
    #[test]
    fn clear_adjacent_vehicle_plate_numbers() {
        let input = vec![
            field(Attr::Plate, 0),
            field(Attr::Make, 1),
            field(Attr::Plate, 2),
            field(Attr::Model, 3),
            field(Attr::Plate, 4),
            field(Attr::Plate, 5),
            field(Attr::Vin, 6),
            field(Attr::Plate, 7),
            field(Attr::Plate, 8),
            field(Attr::Plate, 9),
            field(Attr::Owner, 10),
            field(Attr::Plate, 11),
            field(Attr::Plate, 13),
            field(Attr::Owner, 14),
            field(Attr::Plate, 15),
            field(Attr::Plate, 18),
            field(Attr::Owner, 19),
            field(Attr::Plate, 20),
            field(Attr::Plate, 21),
        ];
        let kept = rationalize_attribute_types(input, &[set(&[Attr::Make])], true, Attr::Plate);
        assert_eq!(
            kept.iter().map(|f| f.attribute).collect::<Vec<_>>(),
            vec![
                Attr::Plate,
                Attr::Make,
                Attr::Plate,
                Attr::Model,
                Attr::Vin,
                Attr::Owner,
                Attr::Owner,
                Attr::Plate,
                Attr::Plate,
                Attr::Owner,
            ]
        );
        assert_eq!(ranks(&kept), vec![0, 1, 2, 3, 6, 10, 14, 15, 18, 19]);
    }
}
