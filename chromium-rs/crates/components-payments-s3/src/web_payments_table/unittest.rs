// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `components/payments/core/web_payments_table_unittest.cc`: the 26 tests of
//! the table, in the order of the C++ file.
//!
//! The tests run on [`super::sql_fake::FakeConnection`] in place of the SQLite
//! file of the C++ tests. `FromUTCString("24 Oct 2025 10:30")` and
//! `FromUTCString("04 Dec 2025 10:30")` are the Unix times 1761301800 and
//! 1764844200, since `chromium-base` has no text parser for times.

use std::path::Path;
use std::rc::Rc;

use chromium_base::metrics::Histograms;
use components_sync_device_info_s1::web_database::{InitStatus, WebDatabase, WebDatabaseOptions};

use super::sql_fake::FakeConnection;
use super::*;

/// The time of `FromUTCString("24 Oct 2025 10:30")`.
const LAST_USED_24_OCT_2025: i64 = 1_761_301_800;
/// The time of `FromUTCString("04 Dec 2025 10:30")`.
const LAST_USED_04_DEC_2025: i64 = 1_764_844_200;

/// `CreateIdentifier(first_byte)`: four bytes, `first_byte` and the three after it.
fn create_identifier(first_byte: u8) -> Vec<u8> {
    vec![first_byte, first_byte + 1, first_byte + 2, first_byte + 3]
}

/// `CreateCredentialId(first_byte)`.
fn create_credential_id(first_byte: u8) -> Vec<u8> {
    create_identifier(first_byte)
}

/// `CreateCredentialIdList(first_byte)`: a list of one credential identifier.
fn create_credential_id_list(first_byte: u8) -> Vec<Vec<u8>> {
    vec![create_credential_id(first_byte)]
}

/// `CreateUserId(first_byte)`.
fn create_user_id(first_byte: u8) -> Vec<u8> {
    create_identifier(first_byte)
}

/// `ExpectOneValidCredential`: exactly one credential, valid for a new
/// credential, with the given values.
fn expect_one_valid_credential(
    credential_id: &[u8],
    relying_party_id: &str,
    user_id: &[u8],
    credentials: Vec<SecurePaymentConfirmationCredential>,
) {
    assert_eq!(1, credentials.len());
    assert!(credentials.last().is_some());
    let credential = credentials.last().unwrap();
    assert!(credential.is_valid_new_credential());
    assert_eq!(credential_id, credential.credential_id);
    assert_eq!(relying_party_id, credential.relying_party_id);
    assert_eq!(user_id, credential.user_id);
}

/// `WebPaymentsTableTest::SetUp()`: a web database with the table, initialized
/// in a file.
fn set_up() -> WebDatabase {
    let mut db = WebDatabase::new(
        Rc::new(FakeConnection::default()),
        WebDatabaseOptions::default(),
        Histograms::default(),
    );
    db.add_table(Box::new(WebPaymentsTable::new()));
    assert_eq!(db.init(Path::new("TestWebDatabase"), None), InitStatus::Ok);
    db
}

#[test]
fn get_non_exist_manifest() {
    let mut db = set_up();
    let web_payments_table = from_web_database(&mut db);
    let web_app_ids = web_payments_table.get_manifest("https://bobpay.test");
    assert!(web_app_ids.is_empty());
}

#[test]
fn add_and_get_single_manifest() {
    let mut db = set_up();
    let web_payments_table = from_web_database(&mut db);

    let method_name = "https://bobpay.test";
    let mut web_app_ids = vec!["com.bobpay".to_string()];
    assert!(web_payments_table.add_manifest(method_name, &web_app_ids));

    let mut retrieved_web_app_ids = web_payments_table.get_manifest(method_name);
    assert_eq!(web_app_ids.len(), retrieved_web_app_ids.len());
    assert_eq!(web_app_ids[0], retrieved_web_app_ids[0]);

    web_app_ids.push("com.alicepay".to_string());
    assert!(web_payments_table.add_manifest(method_name, &web_app_ids));

    retrieved_web_app_ids = web_payments_table.get_manifest("https://bobpay.test");
    assert_eq!(web_app_ids.len(), retrieved_web_app_ids.len());
    assert!(retrieved_web_app_ids.contains(&web_app_ids[0]));
    assert!(retrieved_web_app_ids.contains(&web_app_ids[1]));
}

#[test]
fn add_and_get_multiple_manifest() {
    let mut db = set_up();
    let web_payments_table = from_web_database(&mut db);

    let method_name_1 = "https://bobpay.test";
    let method_name_2 = "https://alicepay.test";
    let mut web_app_ids = vec!["com.bobpay".to_string()];
    assert!(web_payments_table.add_manifest(method_name_1, &web_app_ids));
    assert!(web_payments_table.add_manifest(method_name_2, &web_app_ids));

    let mut bobpay_web_app_ids = web_payments_table.get_manifest(method_name_1);
    assert_eq!(web_app_ids.len(), bobpay_web_app_ids.len());
    assert_eq!(web_app_ids[0], bobpay_web_app_ids[0]);

    let alicepay_web_app_ids = web_payments_table.get_manifest(method_name_2);
    assert_eq!(web_app_ids.len(), alicepay_web_app_ids.len());
    assert_eq!(web_app_ids[0], alicepay_web_app_ids[0]);

    web_app_ids.push("com.alicepay".to_string());
    assert!(web_payments_table.add_manifest(method_name_1, &web_app_ids));
    assert!(web_payments_table.add_manifest(method_name_2, &web_app_ids));

    bobpay_web_app_ids = web_payments_table.get_manifest(method_name_1);
    assert_eq!(web_app_ids.len(), bobpay_web_app_ids.len());
    assert!(bobpay_web_app_ids.contains(&web_app_ids[0]));
    assert!(bobpay_web_app_ids.contains(&web_app_ids[1]));

    // The C++ test reads `method_name_1` here too. It is kept as it is.
    let alicepay_web_app_ids = web_payments_table.get_manifest(method_name_1);
    assert_eq!(web_app_ids.len(), alicepay_web_app_ids.len());
    assert!(alicepay_web_app_ids.contains(&web_app_ids[0]));
    assert!(alicepay_web_app_ids.contains(&web_app_ids[1]));
}

#[test]
fn get_non_existing_credential() {
    let mut db = set_up();
    let table = from_web_database(&mut db);
    let relying_party_id = "relying-party.example";
    assert!(table
        .get_secure_payment_confirmation_credentials(create_credential_id_list(0), relying_party_id)
        .is_empty());

    assert!(table
        .get_secure_payment_confirmation_credentials(Vec::new(), relying_party_id)
        .is_empty());

    assert!(table
        .get_secure_payment_confirmation_credentials(vec![Vec::new()], relying_party_id)
        .is_empty());
}

#[test]
fn add_and_get_one_valid_credential() {
    let mut db = set_up();
    let table = from_web_database(&mut db);

    let relying_party_id = "relying-party.example";
    let credential = SecurePaymentConfirmationCredential::new(
        create_credential_id(0),
        relying_party_id.to_owned(),
        create_user_id(4),
    );
    assert!(table.add_secure_payment_confirmation_credential(&credential));

    let credentials = table.get_secure_payment_confirmation_credentials(
        create_credential_id_list(0),
        relying_party_id,
    );

    expect_one_valid_credential(&[0, 1, 2, 3], relying_party_id, &[4, 5, 6, 7], credentials);

    assert!(table
        .get_secure_payment_confirmation_credentials(Vec::new(), relying_party_id)
        .is_empty());
    assert!(table
        .get_secure_payment_confirmation_credentials(vec![Vec::new()], relying_party_id)
        .is_empty());
    assert!(table
        .get_secure_payment_confirmation_credentials(create_credential_id_list(0), "")
        .is_empty());
}

#[test]
fn adding_invalid_credential_returns_false() {
    let mut db = set_up();
    let table = from_web_database(&mut db);

    // An empty credential.
    assert!(!table.add_secure_payment_confirmation_credential(
        &SecurePaymentConfirmationCredential::new(
            Vec::new(),
            "relying-party.example".to_owned(),
            create_user_id(4),
        )
    ));

    // Empty relying party identifier.
    assert!(!table.add_secure_payment_confirmation_credential(
        &SecurePaymentConfirmationCredential::new(
            create_credential_id(0),
            String::new(),
            create_user_id(4),
        )
    ));

    // Empty user id.
    assert!(!table.add_secure_payment_confirmation_credential(
        &SecurePaymentConfirmationCredential::new(
            create_credential_id(0),
            "relying-party.example".to_owned(),
            Vec::new(),
        )
    ));
}

#[test]
fn updating_credential_returns_true() {
    let mut db = set_up();
    let table = from_web_database(&mut db);
    let relying_party_id = "relying-party.example";
    assert!(table.add_secure_payment_confirmation_credential(
        &SecurePaymentConfirmationCredential::new(
            create_credential_id(0),
            relying_party_id.to_owned(),
            create_user_id(4),
        )
    ));

    assert!(table.add_secure_payment_confirmation_credential(
        &SecurePaymentConfirmationCredential::new(
            create_credential_id(0),
            relying_party_id.to_owned(),
            create_user_id(4),
        )
    ));

    let credentials = table.get_secure_payment_confirmation_credentials(
        create_credential_id_list(0),
        relying_party_id,
    );
    expect_one_valid_credential(&[0, 1, 2, 3], relying_party_id, &[4, 5, 6, 7], credentials);
}

#[test]
fn different_relying_parties_can_use_same_credential_identifier() {
    let mut db = set_up();
    let table = from_web_database(&mut db);
    assert!(table.add_secure_payment_confirmation_credential(
        &SecurePaymentConfirmationCredential::new(
            create_credential_id(0),
            "relying-party-1.example".to_owned(),
            create_user_id(4),
        )
    ));

    assert!(table.add_secure_payment_confirmation_credential(
        &SecurePaymentConfirmationCredential::new(
            create_credential_id(0),
            "relying-party-2.example".to_owned(),
            create_user_id(5),
        )
    ));

    let credentials1 = table.get_secure_payment_confirmation_credentials(
        create_credential_id_list(0),
        "relying-party-1.example",
    );
    expect_one_valid_credential(
        &[0, 1, 2, 3],
        "relying-party-1.example",
        &[4, 5, 6, 7],
        credentials1,
    );

    let credentials2 = table.get_secure_payment_confirmation_credentials(
        create_credential_id_list(0),
        "relying-party-2.example",
    );
    expect_one_valid_credential(
        &[0, 1, 2, 3],
        "relying-party-2.example",
        &[5, 6, 7, 8],
        credentials2,
    );

    // Updating RP 1's credential does not remove RP 2's credential.
    assert!(table.add_secure_payment_confirmation_credential(
        &SecurePaymentConfirmationCredential::new(
            create_credential_id(0),
            "relying-party-1.example".to_owned(),
            create_user_id(8),
        )
    ));

    let credentials1 = table.get_secure_payment_confirmation_credentials(
        create_credential_id_list(0),
        "relying-party-1.example",
    );
    expect_one_valid_credential(
        &[0, 1, 2, 3],
        "relying-party-1.example",
        &[8, 9, 10, 11],
        credentials1,
    );

    let credentials2 = table.get_secure_payment_confirmation_credentials(
        create_credential_id_list(0),
        "relying-party-2.example",
    );
    expect_one_valid_credential(
        &[0, 1, 2, 3],
        "relying-party-2.example",
        &[5, 6, 7, 8],
        credentials2,
    );
}

#[test]
fn relying_party_can_have_multiple_credentials() {
    let mut db = set_up();
    let table = from_web_database(&mut db);
    let relying_party_id = "relying-party.example";

    assert!(table.add_secure_payment_confirmation_credential(
        &SecurePaymentConfirmationCredential::new(
            create_credential_id(0),
            relying_party_id.to_owned(),
            create_user_id(4),
        )
    ));

    assert!(table.add_secure_payment_confirmation_credential(
        &SecurePaymentConfirmationCredential::new(
            create_credential_id(4),
            relying_party_id.to_owned(),
            create_user_id(8),
        )
    ));

    let credentials = table.get_secure_payment_confirmation_credentials(
        create_credential_id_list(0),
        relying_party_id,
    );
    expect_one_valid_credential(&[0, 1, 2, 3], relying_party_id, &[4, 5, 6, 7], credentials);

    let credentials = table.get_secure_payment_confirmation_credentials(
        create_credential_id_list(4),
        relying_party_id,
    );
    expect_one_valid_credential(
        &[4, 5, 6, 7],
        relying_party_id,
        &[8, 9, 10, 11],
        credentials,
    );

    let credential_ids = vec![create_credential_id(0), create_credential_id(4)];
    let credentials =
        table.get_secure_payment_confirmation_credentials(credential_ids, relying_party_id);

    assert_eq!(2, credentials.len());

    assert!(!credentials.is_empty());
    let front = &credentials[0];
    assert!(front.is_valid_new_credential());
    let expected_credential_id: Vec<u8> = vec![0, 1, 2, 3];
    assert_eq!(expected_credential_id, front.credential_id);
    assert_eq!("relying-party.example", front.relying_party_id);
    let expected_user_id: Vec<u8> = vec![4, 5, 6, 7];
    assert_eq!(expected_user_id, front.user_id);

    assert!(credentials.last().is_some());
    let back = &credentials[1];
    assert!(back.is_valid_new_credential());
    let expected_credential_id: Vec<u8> = vec![4, 5, 6, 7];
    assert_eq!(expected_credential_id, back.credential_id);
    assert_eq!("relying-party.example", back.relying_party_id);
    let expected_user_id: Vec<u8> = vec![8, 9, 10, 11];
    assert_eq!(expected_user_id, back.user_id);
}

#[test]
fn same_relying_party_and_user_id_overwrites_credential() {
    let mut db = set_up();
    let table = from_web_database(&mut db);
    let relying_party_id = "relying-party.example";

    assert!(table.add_secure_payment_confirmation_credential(
        &SecurePaymentConfirmationCredential::new(
            create_credential_id(0),
            relying_party_id.to_owned(),
            create_user_id(4),
        )
    ));

    assert!(table.add_secure_payment_confirmation_credential(
        &SecurePaymentConfirmationCredential::new(
            create_credential_id(4),
            relying_party_id.to_owned(),
            create_user_id(4),
        )
    ));

    assert!(table
        .get_secure_payment_confirmation_credentials(create_credential_id_list(0), relying_party_id)
        .is_empty());

    let credentials = table.get_secure_payment_confirmation_credentials(
        create_credential_id_list(4),
        relying_party_id,
    );
    expect_one_valid_credential(&[4, 5, 6, 7], relying_party_id, &[4, 5, 6, 7], credentials);

    let credential_ids = vec![create_credential_id(0), create_credential_id(4)];
    let credentials =
        table.get_secure_payment_confirmation_credentials(credential_ids, relying_party_id);

    assert_eq!(1, credentials.len());

    assert!(!credentials.is_empty());
    let front = &credentials[0];
    assert!(front.is_valid_new_credential());
    let expected_credential_id: Vec<u8> = vec![4, 5, 6, 7];
    assert_eq!(expected_credential_id, front.credential_id);
    assert_eq!(relying_party_id, front.relying_party_id);
    let expected_user_id: Vec<u8> = vec![4, 5, 6, 7];
    assert_eq!(expected_user_id, front.user_id);
}

#[test]
fn clear_credentials() {
    let mut db = set_up();
    let table = from_web_database(&mut db);
    let relying_party_id = "relying-party.example";
    assert!(table.add_secure_payment_confirmation_credential(
        &SecurePaymentConfirmationCredential::new(
            create_credential_id(0),
            relying_party_id.to_owned(),
            create_user_id(4),
        )
    ));

    assert!(table.add_secure_payment_confirmation_credential(
        &SecurePaymentConfirmationCredential::new(
            create_credential_id(1),
            relying_party_id.to_owned(),
            create_user_id(8),
        )
    ));

    table.clear_secure_payment_confirmation_credentials(
        now_from_system_time() - TimeDelta::from_minutes(1),
        now_from_system_time() + TimeDelta::from_minutes(1),
    );

    let credential_ids = vec![create_credential_id(0), create_credential_id(1)];
    assert!(table
        .get_secure_payment_confirmation_credentials(credential_ids, relying_party_id)
        .is_empty());
}

#[test]
fn clear_credentials_not_delete_out_of_time_range() {
    let mut db = set_up();
    let table = from_web_database(&mut db);
    let relying_party_id = "relying-party.example";
    assert!(table.add_secure_payment_confirmation_credential(
        &SecurePaymentConfirmationCredential::new(
            create_credential_id(0),
            relying_party_id.to_owned(),
            create_user_id(4),
        )
    ));

    assert!(table.add_secure_payment_confirmation_credential(
        &SecurePaymentConfirmationCredential::new(
            create_credential_id(1),
            relying_party_id.to_owned(),
            create_user_id(8),
        )
    ));

    table.clear_secure_payment_confirmation_credentials(
        Time::default(),
        now_from_system_time() - TimeDelta::from_minutes(1),
    );

    let credential_ids = vec![create_credential_id(0), create_credential_id(1)];
    assert_eq!(
        2,
        table
            .get_secure_payment_confirmation_credentials(credential_ids, relying_party_id)
            .len()
    );
}

#[test]
fn credential_table_add_date_created_and_user_id_column() {
    let mut db = set_up();
    let web_payments_table = from_web_database(&mut db);
    assert!(web_payments_table.raze_for_test());
    assert!(web_payments_table.execute_for_test(
        "CREATE TABLE IF NOT EXISTS secure_payment_confirmation_instrument ( \
         credential_id BLOB NOT NULL PRIMARY KEY, \
         relying_party_id VARCHAR NOT NULL, \
         label VARCHAR NOT NULL, \
         icon BLOB NOT NULL)"
    ));
    assert!(!web_payments_table
        .does_column_exist_for_test("secure_payment_confirmation_instrument", "date_created"));
    assert!(!web_payments_table
        .does_column_exist_for_test("secure_payment_confirmation_instrument", "user_id"));
    assert!(web_payments_table.create_tables_if_necessary());
    assert!(web_payments_table
        .does_column_exist_for_test("secure_payment_confirmation_instrument", "date_created"));
    assert!(web_payments_table
        .does_column_exist_for_test("secure_payment_confirmation_instrument", "user_id"));
}

// Test migrating an existing credential table that didn't have the user ID.
#[test]
fn credential_table_user_id_migration() {
    let valid_legacy_credential = SecurePaymentConfirmationCredential::new(
        create_credential_id(0),
        "relying-party.example".to_owned(),
        Vec::new(),
    );
    assert!(valid_legacy_credential.is_valid());
    assert!(!valid_legacy_credential.is_valid_new_credential());
    let valid_new_credential = SecurePaymentConfirmationCredential::new(
        create_credential_id(1),
        "relying-party.example".to_owned(),
        create_user_id(4),
    );
    assert!(valid_new_credential.is_valid());
    assert!(valid_new_credential.is_valid_new_credential());

    let mut db = set_up();
    let web_payments_table = from_web_database(&mut db);
    assert!(web_payments_table.raze_for_test());
    // Create the SPC table as it would have been prior to storing the user ID.
    assert!(web_payments_table.execute_for_test(
        "CREATE TABLE IF NOT EXISTS secure_payment_confirmation_instrument ( \
         credential_id BLOB NOT NULL PRIMARY KEY, \
         relying_party_id VARCHAR NOT NULL, \
         label VARCHAR NOT NULL, \
         icon BLOB NOT NULL, \
         date_created INTEGER NOT NULL DEFAULT 0)"
    ));

    // Insert the legacy credential.
    let now_micros = now_from_system_time().since_origin().in_micros();
    assert!(web_payments_table.execute_for_test(&format!(
        "INSERT INTO secure_payment_confirmation_instrument \
         (credential_id, relying_party_id, label, icon, date_created) \
         VALUES ( x'00010203', 'relying-party.example', '', x'', {now_micros})"
    )));

    assert!(!web_payments_table
        .does_column_exist_for_test("secure_payment_confirmation_instrument", "user_id"));
    assert!(web_payments_table.create_tables_if_necessary());
    assert!(web_payments_table
        .does_column_exist_for_test("secure_payment_confirmation_instrument", "user_id"));

    assert!(web_payments_table.add_secure_payment_confirmation_credential(&valid_new_credential));

    let credential_ids = vec![create_credential_id(0), create_credential_id(1)];
    assert_eq!(
        2,
        web_payments_table
            .get_secure_payment_confirmation_credentials(credential_ids, "relying-party.example")
            .len()
    );
}

// Test migrating an existing browser bound key table that didn't have the
// `last_used` column.
#[test]
fn browser_bound_key_table_last_used_migration() {
    let mut db = set_up();
    let web_payments_table = from_web_database(&mut db);
    assert!(web_payments_table.raze_for_test());
    // Create the BBK table as it would have been prior to storing the last used.
    assert!(web_payments_table.execute_for_test(
        "CREATE TABLE IF NOT EXISTS \
         secure_payment_confirmation_browser_bound_key ( \
         credential_id BLOB NOT NULL, \
         relying_party_id TEXT NOT NULL, \
         browser_bound_key_id BLOB, \
         PRIMARY KEY (credential_id, relying_party_id))"
    ));

    // Insert a legacy BBK.
    assert!(web_payments_table.execute_for_test(
        "INSERT INTO secure_payment_confirmation_browser_bound_key \
         (credential_id, relying_party_id, browser_bound_key_id) \
         VALUES ( x'00012345', 'relying-party.example', x'00054321')"
    ));

    assert!(!web_payments_table
        .does_column_exist_for_test("secure_payment_confirmation_browser_bound_key", "last_used"));
    assert!(web_payments_table.create_tables_if_necessary());
    assert!(web_payments_table
        .does_column_exist_for_test("secure_payment_confirmation_browser_bound_key", "last_used"));
}

// Test migrating an existing credential table with single-column primary key
// to composite primary key (credential_id, relying_party_id).
#[test]
fn credential_table_composite_primary_key_migration() {
    let mut db = set_up();
    let web_payments_table = from_web_database(&mut db);
    assert!(web_payments_table.raze_for_test());

    // Credential ID {0, 1, 2, 3} and its SQLite hex blob literal representation.
    let credential_id_hex = "x'00010203'";

    // Create the SPC instrument table as it existed with only `credential_id`
    // as the primary key.
    assert!(web_payments_table.execute_for_test(
        "CREATE TABLE IF NOT EXISTS secure_payment_confirmation_instrument ( \
         credential_id BLOB NOT NULL PRIMARY KEY, \
         relying_party_id VARCHAR NOT NULL, \
         label VARCHAR NOT NULL, \
         icon BLOB NOT NULL, \
         date_created INTEGER NOT NULL DEFAULT 0, \
         user_id BLOB)"
    ));

    // Insert a credential for RP 1.
    let now_micros = now_from_system_time().since_origin().in_micros();
    assert!(web_payments_table.execute_for_test(&format!(
        "INSERT INTO secure_payment_confirmation_instrument \
         (credential_id, relying_party_id, label, icon, \
         date_created, user_id) \
         VALUES ({credential_id_hex}, 'relying-party-1.example', 'Label 1', x'', \
         {now_micros}, x'04050607')"
    )));

    // In the legacy schema, inserting another RP with the same credential ID
    // fails due to PRIMARY KEY constraint violation.
    assert!(!web_payments_table.execute_for_test(&format!(
        "INSERT INTO secure_payment_confirmation_instrument \
         (credential_id, relying_party_id, label, icon, \
         date_created, user_id) \
         VALUES ({credential_id_hex}, 'relying-party-2.example', 'Label 2', x'', \
         {now_micros}, x'04050607')"
    )));

    // Run table initialization which performs the composite PK migration.
    assert!(web_payments_table.create_tables_if_necessary());

    // Verify the existing RP 1 credential is preserved.
    let credential_ids = vec![create_credential_id(0)];
    assert_eq!(
        1,
        web_payments_table
            .get_secure_payment_confirmation_credentials(credential_ids, "relying-party-1.example")
            .len()
    );

    // Now, adding a credential for RP 2 with the same credential ID succeeds.
    let rp2_credential = SecurePaymentConfirmationCredential::new(
        create_credential_id(0),
        "relying-party-2.example".to_owned(),
        create_user_id(4),
    );
    assert!(web_payments_table.add_secure_payment_confirmation_credential(&rp2_credential));

    // Both credentials exist independently.
    let query_ids_1 = vec![create_credential_id(0)];
    assert_eq!(
        1,
        web_payments_table
            .get_secure_payment_confirmation_credentials(query_ids_1, "relying-party-1.example")
            .len()
    );

    let query_ids_2 = vec![create_credential_id(0)];
    assert_eq!(
        1,
        web_payments_table
            .get_secure_payment_confirmation_credentials(query_ids_2, "relying-party-2.example")
            .len()
    );
}

// Tests that a browser bound key can be added and retrieved using the
// credential id and relying party id.
#[test]
fn set_browser_bound_key() {
    let mut db = set_up();
    let table = from_web_database(&mut db);
    let relying_party_id = "relying-party.example";
    let credential_id: Vec<u8> = vec![0x01, 0x02, 0x03, 0x04];
    let browser_bound_key_id: Vec<u8> = vec![0x11, 0x12, 0x13, 0x14];

    assert!(table.set_browser_bound_key(
        credential_id.clone(),
        relying_party_id,
        browser_bound_key_id.clone(),
        None,
    ));
    let actual_browser_bound_key_id = table.get_browser_bound_key(credential_id, relying_party_id);

    assert_eq!(Some(browser_bound_key_id), actual_browser_bound_key_id);
}

// Tests that no result is returned for a credential id and relying party id
// that do not exist in the table.
#[test]
fn get_browser_bound_key_when_not_found() {
    let mut db = set_up();
    let table = from_web_database(&mut db);
    let relying_party_id = "relying-party.example";
    let credential_id: Vec<u8> = vec![0x01, 0x02, 0x03, 0x04];

    let actual_browser_bound_key_id = table.get_browser_bound_key(credential_id, relying_party_id);

    assert_eq!(None, actual_browser_bound_key_id);
}

// Tests that no result is returned when either the credential id or relying
// party id arguments were empty.
#[test]
fn get_browser_bound_key_when_empty_arguments() {
    let mut db = set_up();
    let table = from_web_database(&mut db);
    let relying_party_id = "relying-party.example";
    let credential_id: Vec<u8> = vec![0x01, 0x02, 0x03, 0x04];

    assert_eq!(
        None,
        table.get_browser_bound_key(Vec::new(), relying_party_id)
    );
    assert_eq!(None, table.get_browser_bound_key(credential_id, ""));
}

// Tests that no entry is stored when empty credential id, relying party id, or
// browser bound key id are provided.
#[test]
fn set_browser_bound_key_when_empty_arguments() {
    let mut db = set_up();
    let table = from_web_database(&mut db);
    let relying_party_id = "relying-party.example";
    let credential_id: Vec<u8> = vec![0x01, 0x02, 0x03, 0x04];
    let browser_bound_key_id: Vec<u8> = vec![0x11, 0x12, 0x13, 0x14];

    assert!(!table.set_browser_bound_key(
        Vec::new(),
        relying_party_id,
        browser_bound_key_id.clone(),
        None,
    ));
    assert_eq!(
        None,
        table.get_browser_bound_key(Vec::new(), relying_party_id)
    );
    assert!(!table.set_browser_bound_key(
        credential_id.clone(),
        "",
        browser_bound_key_id.clone(),
        None,
    ));
    assert_eq!(None, table.get_browser_bound_key(credential_id.clone(), ""));
    assert!(!table.set_browser_bound_key(
        credential_id.clone(),
        relying_party_id,
        Vec::new(),
        None,
    ));
    assert_eq!(
        None,
        table.get_browser_bound_key(credential_id, relying_party_id)
    );
}

// Tests that two browser bound key ids can be set for two different relying
// party ids and the same credential id.
#[test]
fn set_browser_bound_key_when_same_credential_id() {
    let mut db = set_up();
    let table = from_web_database(&mut db);
    let relying_party_id_1 = "relying-party-1.example";
    let relying_party_id_2 = "relying-party-2.example";
    let credential_id: Vec<u8> = vec![0x01, 0x02, 0x03, 0x04];
    let browser_bound_key_id_1: Vec<u8> = vec![0x11, 0x12, 0x13, 0x14];
    let browser_bound_key_id_2: Vec<u8> = vec![0x21, 0x22, 0x23, 0x24];

    assert!(table.set_browser_bound_key(
        credential_id.clone(),
        relying_party_id_1,
        browser_bound_key_id_1.clone(),
        None,
    ));
    assert!(table.set_browser_bound_key(
        credential_id.clone(),
        relying_party_id_2,
        browser_bound_key_id_2.clone(),
        None,
    ));
    let actual_browser_bound_key_id_1 =
        table.get_browser_bound_key(credential_id.clone(), relying_party_id_1);
    let actual_browser_bound_key_id_2 =
        table.get_browser_bound_key(credential_id, relying_party_id_2);

    assert_eq!(Some(browser_bound_key_id_1), actual_browser_bound_key_id_1);
    assert_eq!(Some(browser_bound_key_id_2), actual_browser_bound_key_id_2);
}

// Test that two browser bound key ids can be set for two different credential
// ids and the same relying party.
#[test]
fn set_browser_bound_key_when_same_relying_party() {
    let mut db = set_up();
    let table = from_web_database(&mut db);
    let relying_party_id = "relying-party.example";
    let credential_id_1: Vec<u8> = vec![0x01, 0x02, 0x03, 0x04];
    let credential_id_2: Vec<u8> = vec![0x11, 0x12, 0x13, 0x14];
    let browser_bound_key_id_1: Vec<u8> = vec![0x21, 0x22, 0x23, 0x24];
    let browser_bound_key_id_2: Vec<u8> = vec![0x31, 0x32, 0x33, 0x34];

    assert!(table.set_browser_bound_key(
        credential_id_1.clone(),
        relying_party_id,
        browser_bound_key_id_1.clone(),
        None,
    ));
    assert!(table.set_browser_bound_key(
        credential_id_2.clone(),
        relying_party_id,
        browser_bound_key_id_2.clone(),
        None,
    ));
    let actual_browser_bound_key_id_1 =
        table.get_browser_bound_key(credential_id_1, relying_party_id);
    let actual_browser_bound_key_id_2 =
        table.get_browser_bound_key(credential_id_2, relying_party_id);

    assert_eq!(Some(browser_bound_key_id_1), actual_browser_bound_key_id_1);
    assert_eq!(Some(browser_bound_key_id_2), actual_browser_bound_key_id_2);
}

// Tests that setting another browser bound key id for the same credential id
// and relying party id does not replace the first browser bound key id.
#[test]
fn set_browser_bound_key_when_duplicate_entry() {
    let mut db = set_up();
    let table = from_web_database(&mut db);
    let relying_party_id = "relying-party.example";
    let credential_id: Vec<u8> = vec![0x01, 0x02, 0x03, 0x04];
    let browser_bound_key_id_1: Vec<u8> = vec![0x11, 0x12, 0x13, 0x14];
    let browser_bound_key_id_2: Vec<u8> = vec![0x21, 0x22, 0x23, 0x24];

    assert!(table.set_browser_bound_key(
        credential_id.clone(),
        relying_party_id,
        browser_bound_key_id_1.clone(),
        None,
    ));
    // Expect a false return value since the primary key already exists.
    assert!(!table.set_browser_bound_key(
        credential_id.clone(),
        relying_party_id,
        browser_bound_key_id_2,
        None,
    ));
    let actual_browser_bound_key_id = table.get_browser_bound_key(credential_id, relying_party_id);

    // Expect the first browser bound key id stored to be unaffected.
    assert_eq!(Some(browser_bound_key_id_1), actual_browser_bound_key_id);
}

// Tests that setting a browser bound key with the last used timestamp will be
// returned when getting all browser bound keys.
#[test]
fn get_all_browser_bound_keys_with_last_used_timestamp() {
    let mut db = set_up();
    let table = from_web_database(&mut db);
    let relying_party_id = "relying-party.example";
    let credential_id: Vec<u8> = vec![0x01, 0x02, 0x03, 0x04];
    let browser_bound_key_id: Vec<u8> = vec![0x11, 0x12, 0x13, 0x14];
    let last_used = Time::from_time_t(LAST_USED_24_OCT_2025);

    assert!(table.set_browser_bound_key(
        credential_id.clone(),
        relying_party_id,
        browser_bound_key_id.clone(),
        Some(last_used),
    ));
    let browser_bound_keys = table.get_all_browser_bound_keys();

    assert_eq!(browser_bound_keys.len(), 1);
    assert_eq!(browser_bound_keys[0].passkey.credential_id, credential_id);
    assert_eq!(
        browser_bound_keys[0].passkey.relying_party_id,
        relying_party_id
    );
    assert_eq!(
        browser_bound_keys[0].browser_bound_key_id,
        browser_bound_key_id
    );
    assert_eq!(browser_bound_keys[0].last_used, last_used);
}

// Tests that setting a browser bound key without the last used timestamp will
// be returned when getting all browser bound keys.
#[test]
fn get_all_browser_bound_keys_without_last_used_timestamp() {
    let mut db = set_up();
    let table = from_web_database(&mut db);
    let relying_party_id = "relying-party.example";
    let credential_id: Vec<u8> = vec![0x01, 0x02, 0x03, 0x04];
    let browser_bound_key_id: Vec<u8> = vec![0x11, 0x12, 0x13, 0x14];

    assert!(table.set_browser_bound_key(
        credential_id.clone(),
        relying_party_id,
        browser_bound_key_id.clone(),
        None,
    ));
    let browser_bound_keys = table.get_all_browser_bound_keys();

    assert_eq!(browser_bound_keys.len(), 1);
    assert_eq!(browser_bound_keys[0].passkey.credential_id, credential_id);
    assert_eq!(
        browser_bound_keys[0].passkey.relying_party_id,
        relying_party_id
    );
    assert_eq!(
        browser_bound_keys[0].browser_bound_key_id,
        browser_bound_key_id
    );
    // If no last used timestamp was provided, the value should be null.
    assert!(browser_bound_keys[0].last_used.is_null());
}

// Tests that the `last_used` column on the browser bound key can be updated.
#[test]
fn update_browser_bound_key_last_used_column() {
    let mut db = set_up();
    let table = from_web_database(&mut db);
    let relying_party_id = "relying-party.example";
    let credential_id: Vec<u8> = vec![0x01, 0x02, 0x03, 0x04];
    let browser_bound_key_id: Vec<u8> = vec![0x11, 0x12, 0x13, 0x14];
    let initial_last_used = Time::from_time_t(LAST_USED_24_OCT_2025);
    assert!(table.set_browser_bound_key(
        credential_id.clone(),
        relying_party_id,
        browser_bound_key_id,
        Some(initial_last_used),
    ));

    let updated_last_used = Time::from_time_t(LAST_USED_04_DEC_2025);
    assert!(table.update_browser_bound_key_last_used_column(
        credential_id,
        relying_party_id,
        updated_last_used,
    ));

    let browser_bound_keys = table.get_all_browser_bound_keys();

    assert_eq!(browser_bound_keys.len(), 1);
    assert_eq!(browser_bound_keys[0].last_used, updated_last_used);
}
