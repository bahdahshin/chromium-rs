// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chromeos/printing/ppd_metadata_parser_unittest.cc`.

use std::collections::BTreeMap;

use chromium_base::value::{JsonOptions, Value};

use super::*;
use crate::ppd_metadata_matchers::{
    all_of, eq, field, pair, parsed_index_entry_like, parsed_index_leaf_with_ppd_basename,
    parsed_printer_like, restrictions_with_max_milestone, restrictions_with_min_and_max_milestones,
    restrictions_with_min_milestone, reverse_index_leaf_like, str_eq, unbounded_restrictions,
    unordered, unordered_elements_are, Matcher,
};

const INVALID_JSON: &str = "blah blah invalid JSON";

/// The entries of a map, in key order.
fn entries<K: Clone, V: Clone>(map: &BTreeMap<K, V>) -> Vec<(K, V)> {
    map.iter().map(|(k, v)| (k.clone(), v.clone())).collect()
}

/// `UnorderedElementsAre(matchers...)` of `items`.
fn expect_unordered<T>(items: &[T], matchers: Vec<Matcher<T>>) {
    assert!(unordered_elements_are(items, &matchers));
}

/// `base::JSONReader::Read(json, JSON_PARSE_CHROMIUM_EXTENSIONS)` has a value.
fn reads(json: &str) -> bool {
    Value::from_json_with(json, JsonOptions::CHROMIUM_EXTENSIONS).is_some()
}

#[test]
fn can_parse_locales() {
    let locales_json = r#"
  {
    "locales": [ "de", "en", "es", "jp" ]
  }
  "#;

    let parsed = parse_locales(locales_json).expect("locales");
    assert_eq!(parsed, ["de", "en", "es", "jp"]);
}

#[test]
fn can_partially_parse_locales() {
    // The values "0.0" and "78" are gibberish that ParseLocales() shall
    // ignore; however, these don't structurally foul the JSON, so it can
    // still return the other locales.
    let locales_json = r#"
  {
    "locales": [ 0.0, "de", 78, "en", "es", "jp" ]
  }
  "#;

    let parsed = parse_locales(locales_json).expect("locales");
    assert_eq!(parsed, ["de", "en", "es", "jp"]);
}

#[test]
fn parse_locales_does_not_return_empty_container() {
    // The values "0.0" and "78" are gibberish that ParseLocales() shall
    // ignore; while the JSON is still well-formed, the parsed list of
    // locales contains no values.
    let locales_json = r#"
  {
    "locales": [ 0.0, 78 ]
  }
  "#;

    assert!(parse_locales(locales_json).is_none());
}

#[test]
fn parse_locales_fails_gracefully() {
    assert!(parse_locales(INVALID_JSON).is_none());
}

#[test]
fn can_parse_manufacturers() {
    let manufacturers_json = r#"
  {
    "filesMap": {
      "Andante": "andante-en.json",
      "Sostenuto": "sostenuto-en.json"
    }
  }
  "#;

    let parsed = parse_manufacturers(manufacturers_json).expect("manufacturers");
    expect_unordered(
        &entries(&parsed),
        vec![
            pair(str_eq("Andante"), str_eq("andante-en.json")),
            pair(str_eq("Sostenuto"), str_eq("sostenuto-en.json")),
        ],
    );
}

#[test]
fn can_partially_parse_manufacturers() {
    // Contains an embedded dictionary keyed on "Dearie me."
    // ParseManufacturers() shall ignore this.
    let manufacturers_json = r#"
  {
    "filesMap": {
      "Dearie me": {
        "I didn't": "expect",
        "to go": "deeper"
      },
      "Andante": "andante-en.json",
      "Sostenuto": "sostenuto-en.json"
    }
  }
  "#;

    let parsed = parse_manufacturers(manufacturers_json).expect("manufacturers");
    expect_unordered(
        &entries(&parsed),
        vec![
            pair(str_eq("Andante"), str_eq("andante-en.json")),
            pair(str_eq("Sostenuto"), str_eq("sostenuto-en.json")),
        ],
    );
}

#[test]
fn parse_manufacturers_does_not_return_empty_container() {
    // Contains an embedded dictionary keyed on "Dearie me."
    // ParseManufacturers() shall ignore this, but in doing so shall leave
    // its ParsedManufacturers return value empty.
    let manufacturers_json = r#"
  {
    "filesMap": {
      "Dearie me": {
        "I didn't": "expect",
        "to go": "deeper"
      }
    }
  }
  "#;

    assert!(parse_manufacturers(manufacturers_json).is_none());
}

#[test]
fn parse_manufacturers_fails_gracefully() {
    assert!(parse_manufacturers(INVALID_JSON).is_none());
}

#[test]
fn can_parse_printers() {
    let printers_json = r#"
  {
    "printers": [ {
      "emm": "d 547b",
      "name": "An die Musik"
    }, {
      "emm": "d 553",
      "name": "Auf der Donau"
    } ]
  }
  "#;

    let parsed = parse_printers(printers_json).expect("printers");
    expect_unordered(
        &parsed,
        vec![
            parsed_printer_like("An die Musik", "d 547b"),
            parsed_printer_like("Auf der Donau", "d 553"),
        ],
    );
}

#[test]
fn can_partially_parse_printers() {
    // Contains an extra value keyed on "hello" in an otherwise valid leaf
    // value in Printers metadata. ParsePrinters() shall ignore this.
    let printers_json = r#"
  {
    "printers": [ {
      "emm": "d 552",
      "name": "Hänflings Liebeswerbung",
      "hello": "there!"
    }, {
      "emm": "d 553",
      "name": "Auf der Donau"
    } ]
  }
  "#;

    let parsed = parse_printers(printers_json).expect("printers");
    expect_unordered(
        &parsed,
        vec![
            parsed_printer_like("Hänflings Liebeswerbung", "d 552"),
            parsed_printer_like("Auf der Donau", "d 553"),
        ],
    );
}

#[test]
fn can_parse_printers_with_restrictions() {
    // Specifies
    // *  a printer with a minimum milestone,
    // *  a printer with a maximum milestone, and
    // *  a printer with both minimum and maximum milestones.
    let printers_json = r#"
  {
    "printers": [ {
      "emm": "d 121",
      "name": "Schäfers Klagelied",
      "restriction": {
        "minMilestone": 121
      }
    }, {
      "emm": "d 216",
      "name": "Meeres Stille",
      "restriction": {
        "maxMilestone": 216
      }
    }, {
      "emm": "d 257",
      "name": "Heidenröslein",
      "restriction": {
        "minMilestone": 216,
        "maxMilestone": 257
      }
    } ]
  }
  "#;

    let parsed = parse_printers(printers_json).expect("printers");
    expect_unordered(
        &parsed,
        vec![
            all_of(vec![
                parsed_printer_like("Schäfers Klagelied", "d 121"),
                field(
                    |p: &ParsedPrinter| &p.restrictions,
                    restrictions_with_min_milestone(121),
                ),
            ]),
            all_of(vec![
                parsed_printer_like("Meeres Stille", "d 216"),
                field(
                    |p: &ParsedPrinter| &p.restrictions,
                    restrictions_with_max_milestone(216),
                ),
            ]),
            all_of(vec![
                parsed_printer_like("Heidenröslein", "d 257"),
                field(
                    |p: &ParsedPrinter| &p.restrictions,
                    restrictions_with_min_and_max_milestones(216, 257),
                ),
            ]),
        ],
    );
}

#[test]
fn can_parse_printers_with_malformed_restrictions() {
    // Specifies a printer with invalid restrictions.
    let printers_json = r#"
  {
    "printers": [ {
      "emm": "d 368",
      "name": "Jägers Abendlied",
      "restriction": {
        "hello": "there!"
      }
    } ]
  }
  "#;

    let parsed = parse_printers(printers_json).expect("printers");
    expect_unordered(
        &parsed,
        vec![all_of(vec![
            parsed_printer_like("Jägers Abendlied", "d 368"),
            field(
                |p: &ParsedPrinter| &p.restrictions,
                unbounded_restrictions(),
            ),
        ])],
    );
}

#[test]
fn parse_printers_does_not_return_empty_container() {
    // No printers are specified in this otherwise valid JSON dictionary.
    assert!(parse_printers("{}").is_none());
}

#[test]
fn parse_printers_fails_gracefully() {
    assert!(parse_printers(INVALID_JSON).is_none());
}

#[test]
fn can_parse_forward_index() {
    let forward_index_json = r#"{
  "ppdIndex": {
    "der wanderer": {
      "ppdMetadata": [ {
        "name": "d-489.ppd.gz"
      } ]
    },
    "morgenlied": {
      "ppdMetadata": [ {
        "name": "d-685.ppd.gz"
      } ]
    },
    "wandrers nachtlied": {
      "ppdMetadata": [ {
        "name": "d-224.ppd.gz"
      } ]
    }
  }
}"#;

    let parsed = parse_forward_index(forward_index_json).expect("forward index");
    expect_unordered(
        &entries(&parsed),
        vec![
            parsed_index_entry_like(
                "der wanderer",
                unordered(vec![parsed_index_leaf_with_ppd_basename("d-489.ppd.gz")]),
            ),
            parsed_index_entry_like(
                "morgenlied",
                unordered(vec![parsed_index_leaf_with_ppd_basename("d-685.ppd.gz")]),
            ),
            parsed_index_entry_like(
                "wandrers nachtlied",
                unordered(vec![parsed_index_leaf_with_ppd_basename("d-224.ppd.gz")]),
            ),
        ],
    );
}

#[test]
fn can_partially_parse_forward_index() {
    // Uses the same value as the CanParseForwardIndex test, but
    // with garbage values mixed in.
    let forward_index_json = r#"{
  "ppdIndex": {
    "garbage": "unused value",
    "more garbage": [ "more", "unused", "values" ],
    "der wanderer": {
      "ppdMetadata": [ {
        "name": "d-489.ppd.gz",
        "more garbage still": "unused value"
      }, {
        "also garbage": "unused value"
      } ],
      "unending garbage": "unused value"
    },
    "morgenlied": {
      "ppdMetadata": [ {
        "name": "d-685.ppd.gz"
      } ]
    },
    "wandrers nachtlied": {
      "ppdMetadata": [ {
        "name": "d-224.ppd.gz"
      } ]
    }
  }
}"#;

    let parsed = parse_forward_index(forward_index_json).expect("forward index");
    expect_unordered(
        &entries(&parsed),
        vec![
            parsed_index_entry_like(
                "der wanderer",
                unordered(vec![parsed_index_leaf_with_ppd_basename("d-489.ppd.gz")]),
            ),
            parsed_index_entry_like(
                "morgenlied",
                unordered(vec![parsed_index_leaf_with_ppd_basename("d-685.ppd.gz")]),
            ),
            parsed_index_entry_like(
                "wandrers nachtlied",
                unordered(vec![parsed_index_leaf_with_ppd_basename("d-224.ppd.gz")]),
            ),
        ],
    );
}

#[test]
fn can_parse_forward_index_with_multiple_ppd_metadata_leafs() {
    let forward_index_json = r#"{
  "ppdIndex": {
    "rastlose liebe": {
      "ppdMetadata": [ {
        "name": "d-138.ppd.gz"
      }, {
        "name": "1815.ppd.gz"
      } ]
    }
  }
}"#;

    let parsed = parse_forward_index(forward_index_json).expect("forward index");
    expect_unordered(
        &entries(&parsed),
        vec![parsed_index_entry_like(
            "rastlose liebe",
            unordered(vec![
                parsed_index_leaf_with_ppd_basename("d-138.ppd.gz"),
                parsed_index_leaf_with_ppd_basename("1815.ppd.gz"),
            ]),
        )],
    );
}

#[test]
fn can_parse_forward_index_with_restrictions() {
    // Specifies
    // *  a PPD metadata leaf with a minimum milestone,
    // *  a PPD metadata leaf with a maximum milestone, and
    // *  a PPD metadata leaf with both minimum and maximum milestones.
    let forward_index_json = r#"{
  "ppdIndex": {
    "nähe des geliebten": {
      "ppdMetadata": [ {
        "name": "d-162.ppd.gz",
        "restriction": {
          "minMilestone": 25
        }
      } ]
    },
    "der fischer": {
      "ppdMetadata": [ {
        "name": "d-225.ppd.gz",
        "restriction": {
          "maxMilestone": 35
        }
      } ]
    },
    "erster verlust": {
      "ppdMetadata": [ {
        "name": "d-226.ppd.gz",
        "restriction": {
          "minMilestone": 45,
          "maxMilestone": 46
        }
      } ]
    }
  }
}"#;

    let parsed = parse_forward_index(forward_index_json).expect("forward index");
    expect_unordered(
        &entries(&parsed),
        vec![
            parsed_index_entry_like(
                "nähe des geliebten",
                unordered(vec![all_of(vec![
                    parsed_index_leaf_with_ppd_basename("d-162.ppd.gz"),
                    field(
                        |l: &ParsedIndexLeaf| &l.restrictions,
                        restrictions_with_min_milestone(25),
                    ),
                ])]),
            ),
            parsed_index_entry_like(
                "der fischer",
                unordered(vec![all_of(vec![
                    parsed_index_leaf_with_ppd_basename("d-225.ppd.gz"),
                    field(
                        |l: &ParsedIndexLeaf| &l.restrictions,
                        restrictions_with_max_milestone(35),
                    ),
                ])]),
            ),
            parsed_index_entry_like(
                "erster verlust",
                unordered(vec![all_of(vec![
                    parsed_index_leaf_with_ppd_basename("d-226.ppd.gz"),
                    field(
                        |l: &ParsedIndexLeaf| &l.restrictions,
                        restrictions_with_min_and_max_milestones(45, 46),
                    ),
                ])]),
            ),
        ],
    );
}

#[test]
fn can_parse_forward_index_with_malformed_restrictions() {
    // Same test data as the CanParseForwardIndexWithRestrictions test
    // above, but defines
    // *  a PPD metadata leaf with a malformed minimum milestone,
    // *  a PPD metadata leaf with a malformed maximum milestone, and
    // *  a PPD metadata leaf with malformed minimum and maximum
    //    milestones.
    let forward_index_json = r#"{
  "ppdIndex": {
    "nähe des geliebten": {
      "ppdMetadata": [ {
        "name": "d-162.ppd.gz",
        "restriction": {
          "minMilestone": "garbage value",
          "maxMilestone": 25
        }
      } ]
    },
    "der fischer": {
      "ppdMetadata": [ {
        "name": "d-225.ppd.gz",
        "restriction": {
          "minMilestone": 35,
          "maxMilestone": "garbage value"
        }
      } ]
    },
    "erster verlust": {
      "ppdMetadata": [ {
        "name": "d-226.ppd.gz",
        "restriction": {
          "minMilestone": "garbage value",
          "maxMilestone": "garbage value"
        }
      } ]
    }
  }
}"#;

    let parsed = parse_forward_index(forward_index_json).expect("forward index");
    expect_unordered(
        &entries(&parsed),
        vec![
            parsed_index_entry_like(
                "nähe des geliebten",
                unordered(vec![all_of(vec![
                    parsed_index_leaf_with_ppd_basename("d-162.ppd.gz"),
                    field(
                        |l: &ParsedIndexLeaf| &l.restrictions,
                        restrictions_with_max_milestone(25),
                    ),
                ])]),
            ),
            parsed_index_entry_like(
                "der fischer",
                unordered(vec![all_of(vec![
                    parsed_index_leaf_with_ppd_basename("d-225.ppd.gz"),
                    field(
                        |l: &ParsedIndexLeaf| &l.restrictions,
                        restrictions_with_min_milestone(35),
                    ),
                ])]),
            ),
            parsed_index_entry_like(
                "erster verlust",
                unordered(vec![all_of(vec![
                    parsed_index_leaf_with_ppd_basename("d-226.ppd.gz"),
                    field(
                        |l: &ParsedIndexLeaf| &l.restrictions,
                        unbounded_restrictions(),
                    ),
                ])]),
            ),
        ],
    );
}

#[test]
fn can_parse_forward_index_with_licenses() {
    // Specifies two PPDs, each with a license associated.
    let forward_index_json = r#"{
  "ppdIndex": {
    "der fischer": {
      "ppdMetadata": [ {
        "name": "d-225.ppd.gz",
        "license": "two two five license"
      } ]
    },
    "erster verlust": {
      "ppdMetadata": [ {
        "name": "d-226.ppd.gz",
        "license": "two two six license"
      } ]
    }
  }
}"#;
    let parsed = parse_forward_index(forward_index_json).expect("forward index");
    expect_unordered(
        &entries(&parsed),
        vec![
            parsed_index_entry_like(
                "der fischer",
                unordered(vec![all_of(vec![
                    parsed_index_leaf_with_ppd_basename("d-225.ppd.gz"),
                    field(
                        |l: &ParsedIndexLeaf| &l.license,
                        str_eq("two two five license"),
                    ),
                ])]),
            ),
            parsed_index_entry_like(
                "erster verlust",
                unordered(vec![all_of(vec![
                    parsed_index_leaf_with_ppd_basename("d-226.ppd.gz"),
                    field(
                        |l: &ParsedIndexLeaf| &l.license,
                        str_eq("two two six license"),
                    ),
                ])]),
            ),
        ],
    );
}

#[test]
fn parse_forward_index_does_not_return_empty_container() {
    // Specifies a forward index that is valid JSON but which has
    // no PPDs whose leaf values are non-empty.
    let forward_index_json = r#"{
  "ppdIndex": {
    "der könig in thule": {
      "ppdMetadata": [ {
        "garbage": "unused value"
      } ]
    }
  }
}"#;

    assert!(parse_forward_index(forward_index_json).is_none());
}

#[test]
fn parse_forward_index_fails_gracefully() {
    assert!(parse_forward_index(INVALID_JSON).is_none());
}

#[test]
fn can_parse_usb_index() {
    let usb_index_json = r#"{
  "usbIndex": {
    "1": {
      "effectiveMakeAndModel": "d 541"
    },
    "10": {
      "effectiveMakeAndModel": "d 504"
    }
  }
}"#;

    let parsed = parse_usb_index(usb_index_json).expect("usb index");
    expect_unordered(
        &entries(&parsed),
        vec![pair(eq(1), str_eq("d 541")), pair(eq(10), str_eq("d 504"))],
    );
}

#[test]
fn can_partially_parse_usb_index() {
    let usb_index_json = r#"{
  "usbIndex": {
    "garbage key": {
      "effectiveMakeAndModel": "garbage value"
    },
    "1": {
      "effectiveMakeAndModel": "d 541"
    },
    "10": {
      "effectiveMakeAndModel": "d 504"
    }
  }
}"#;

    let parsed = parse_usb_index(usb_index_json).expect("usb index");
    expect_unordered(
        &entries(&parsed),
        vec![pair(eq(1), str_eq("d 541")), pair(eq(10), str_eq("d 504"))],
    );
}

#[test]
fn parse_usb_index_does_not_return_empty_container() {
    let empty_json_usb_index = r#"{
  "usbIndex": { }
}"#;
    assert!(reads(empty_json_usb_index));
    assert!(parse_usb_index(empty_json_usb_index).is_none());

    let json_usb_index_with_bad_string_keys = r#"{
  "usbIndex": {
    "non-integral key": { }
  }
}"#;
    assert!(reads(json_usb_index_with_bad_string_keys));
    assert!(parse_usb_index(json_usb_index_with_bad_string_keys).is_none());

    let json_usb_index_without_emm_at_leaf = r#"{
  "usbIndex": {
    "1": {
      "some key that is not ``effectiveMakeAndModel''": "d 504"
    }
  }
}"#;
    assert!(reads(json_usb_index_without_emm_at_leaf));
    assert!(parse_usb_index(json_usb_index_without_emm_at_leaf).is_none());

    let json_usb_index_with_empty_emm_at_leaf = r#"{
  "usbIndex": {
    "1": {
      "effectiveMakeAndModel": ""
    }
  }
}"#;
    assert!(reads(json_usb_index_with_empty_emm_at_leaf));
    assert!(parse_usb_index(json_usb_index_with_empty_emm_at_leaf).is_none());
}

#[test]
fn parse_usb_index_fails_gracefully() {
    assert!(parse_usb_index(INVALID_JSON).is_none());
}

#[test]
fn can_parse_usb_vendor_id_map() {
    let usb_vendor_id_map_json = r#"{
  "entries": [ {
    "vendorId": 1111,
    "vendorName": "One One One One"
  }, {
    "vendorId": 2222,
    "vendorName": "Two Two Two Two"
  }, {
    "vendorId": 3333,
    "vendorName": "Three Three Three Three"
  } ]
}"#;

    let parsed = parse_usb_vendor_id_map(usb_vendor_id_map_json).expect("vendor id map");
    expect_unordered(
        &entries(&parsed),
        vec![
            pair(eq(1111), str_eq("One One One One")),
            pair(eq(2222), str_eq("Two Two Two Two")),
            pair(eq(3333), str_eq("Three Three Three Three")),
        ],
    );
}

#[test]
fn can_partially_parse_usb_vendor_id_map() {
    // This USB vendor ID map has garbage values in it.
    // ParseUsbVendorIdMap() shall ignore these.
    let usb_vendor_id_map_json = r#"{
  "garbage key": "garbage value",
  "entries": [
    "garbage value",
  {
    "vendorId": 1111,
    "garbage key": "garbage value",
    "vendorName": "One One One One"
  }, {
    "vendorId": 2222,
    "vendorName": "Two Two Two Two"
  }, {
    "vendorId": 3333,
    "vendorName": "Three Three Three Three"
  } ]
}"#;

    let parsed = parse_usb_vendor_id_map(usb_vendor_id_map_json).expect("vendor id map");
    expect_unordered(
        &entries(&parsed),
        vec![
            pair(eq(1111), str_eq("One One One One")),
            pair(eq(2222), str_eq("Two Two Two Two")),
            pair(eq(3333), str_eq("Three Three Three Three")),
        ],
    );
}

#[test]
fn parse_usb_vendor_id_map_does_not_return_empty_container() {
    // Defines a USB vendor ID map that is empty; it's valid JSON, but
    // has no values worth returning.
    assert!(parse_usb_vendor_id_map("{}").is_none());
}

#[test]
fn parse_usb_vendor_id_map_fails_gracefully() {
    assert!(parse_usb_vendor_id_map(INVALID_JSON).is_none());
}

#[test]
fn can_parse_reverse_index() {
    let reverse_index_json = r#"
  {
    "reverseIndex": {
      "Die Forelle D 550d": {
        "manufacturer": "metsukabi",
        "model": "kimebe"
      },
      "Gruppe aus dem Tartarus D 583": {
        "manufacturer": "teiga",
        "model": "dahuho"
      }
    }
  }
  "#;

    let parsed = parse_reverse_index(reverse_index_json).expect("reverse index");
    expect_unordered(
        &entries(&parsed),
        vec![
            pair(
                str_eq("Die Forelle D 550d"),
                reverse_index_leaf_like("metsukabi", "kimebe"),
            ),
            pair(
                str_eq("Gruppe aus dem Tartarus D 583"),
                reverse_index_leaf_like("teiga", "dahuho"),
            ),
        ],
    );
}

#[test]
fn can_partially_parse_reverse_index() {
    // Contains two unexpected values (keyed on "Dearie me" and "to go").
    // ParseReverseIndex() shall ignore these.
    let reverse_index_json = r#"
  {
    "reverseIndex": {
      "Dearie me": "one doesn't expect",
      "to go": "any deeper",
      "Elysium D 584": {
        "manufacturer": "nahopenu",
        "model": "sapudo"
      },
      "An den Tod D 518": {
        "manufacturer": "suwaka",
        "model": "zogegi"
      }
    }
  }
  "#;

    let parsed = parse_reverse_index(reverse_index_json).expect("reverse index");
    expect_unordered(
        &entries(&parsed),
        vec![
            pair(
                str_eq("Elysium D 584"),
                reverse_index_leaf_like("nahopenu", "sapudo"),
            ),
            pair(
                str_eq("An den Tod D 518"),
                reverse_index_leaf_like("suwaka", "zogegi"),
            ),
        ],
    );
}

#[test]
fn parse_reverse_index_does_not_return_empty_container() {
    // Contains two unexpected values (keyed on "Dearie me" and "to go").
    // ParseReverseIndex() shall ignore this, but in doing so shall make the
    // returned ParsedReverseIndex empty.
    let reverse_index_json = r#"
  {
    "reverseIndex": {
      "Dearie me": "one doesn't expect",
      "to go": "any deeper"
    }
  }
  "#;

    assert!(parse_reverse_index(reverse_index_json).is_none());
}

#[test]
fn parse_reverse_index_fails_gracefully() {
    assert!(parse_reverse_index(INVALID_JSON).is_none());
}
