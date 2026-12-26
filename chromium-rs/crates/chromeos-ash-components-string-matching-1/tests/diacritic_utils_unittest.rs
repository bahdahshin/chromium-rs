// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `diacritic_utils_unittest.cc`.

use chromeos_ash_components_string_matching_1::diacritic_utils::remove_diacritics;

fn strip(text: &str) -> String {
    let units: Vec<u16> = text.encode_utf16().collect();
    String::from_utf16(&remove_diacritics(&units)).unwrap_or_default()
}

#[test]
fn test_equal() {
    assert_eq!(strip("français"), "francais");
    assert_eq!(strip("déjà"), "deja");
    assert_eq!(strip("Español"), "Espanol");
    assert_eq!(strip("École"), "Ecole");
    assert_eq!(strip("còēur"), "coeur");
    assert_eq!(strip("København"), "Kobenhavn");
    assert_eq!(strip("ångström"), "angstrom");
    assert_eq!(strip("Neuchâtel"), "Neuchatel");
    assert_eq!(strip("jamón"), "jamon");
    assert_eq!(strip("NOËL"), "NOEL");
}

#[test]
fn test_not_equal() {
    assert_ne!(strip("français"), "français");
    assert_ne!(strip("Déjà"), "deja");
    assert_ne!(strip("español"), "français");
    assert_ne!(strip("École"), "ecole");
    assert_ne!(strip("çufs"), "coeur");
    assert_ne!(strip("København"), "Copenhagen");
    assert_ne!(strip("ångström"), "angstroms");
    assert_ne!(strip("Neuchâtel"), "Newcastle");
    assert_ne!(strip("jamón"), "jambon");
    assert_ne!(strip("NOËL"), "Christmas");
}
