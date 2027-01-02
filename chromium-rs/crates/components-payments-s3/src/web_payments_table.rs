// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `components/payments/core/web_payments_table.h` and `web_payments_table.cc`.
//!
//! `WebPaymentsTable` is a table of the web database. Its SQL runs through the
//! `sql::Database` trait of `third_party_api`. The C++ `sql::Statement` objects
//! become one `run` or `query` call each, with the parameters as `Value`s.
//!
//! The C++ logs with `LOG(ERROR)` when a statement fails; this port does not
//! log. The results of the calls are the same.

use std::any::{Any, TypeId};
use std::time::SystemTime;

use chromium_base::time::{Time, TimeDelta};
use components_sync_device_info_s1::web_database::{Transaction, WebDatabase};
use components_sync_device_info_s1::web_database_table::{
    TypeKey, WebDatabaseTable, WebDatabaseTableBase,
};
use components_visited_url_ranking_s1::browser_bound_key_metadata::{
    BrowserBoundKeyMetadata, RelyingPartyAndCredentialId,
};
use components_visited_url_ranking_s1::secure_payment_confirmation_credential::SecurePaymentConfirmationCredential;
use third_party_api::sql::{Database, Value};

/// `PAYMENT_METHOD_MANIFEST_VALID_TIME_IN_SECONDS`: 90 days.
const PAYMENT_METHOD_MANIFEST_VALID_TIME_IN_SECONDS: i64 = 90 * 24 * 60 * 60;

/// The key that identifies the table type in the web database.
fn get_web_payments_key() -> TypeKey {
    TypeId::of::<WebPaymentsTable>()
}

/// `base::Time::NowFromSystemTime()`: the current time on the system clock.
fn now_from_system_time() -> Time {
    let since_unix_epoch = SystemTime::now()
        .duration_since(SystemTime::UNIX_EPOCH)
        .map(|duration| i64::try_from(duration.as_micros()).unwrap_or(i64::MAX))
        .unwrap_or(0);
    Time::UNIX_EPOCH + TimeDelta::from_micros(since_unix_epoch)
}

/// `sql::Statement::BindTime`: the internal value of the time, which is the
/// number of microseconds since 1601. The null time binds 0.
fn bind_time(time: Time) -> Value {
    Value::Integer(time.since_origin().in_micros())
}

/// `sql::Statement::ColumnTime`: the time of an internal value.
fn column_time(value: &Value) -> Time {
    Time::from_origin(TimeDelta::from_micros(value.as_i64()))
}

/// `payments::WebPaymentsTable`: the payment method manifests and the
/// secure payment confirmation data of the web database.
#[derive(Default)]
pub struct WebPaymentsTable {
    base: WebDatabaseTableBase,
}

/// `WebPaymentsTable::FromWebDatabase`: the table of `db`.
///
/// # Panics
/// If `db` has no table of this type, as the C++ `static_cast` of a missing
/// table gives a null pointer that is used here.
pub fn from_web_database(db: &mut WebDatabase) -> &mut WebPaymentsTable {
    let table: &mut dyn Any = db.get_table(get_web_payments_key());
    match table.downcast_mut() {
        Some(table) => table,
        None => panic!("the type key belongs to another table"),
    }
}

impl WebPaymentsTable {
    /// `WebPaymentsTable()`: the table has no connection until it is added to
    /// a web database.
    pub fn new() -> Self {
        Self::default()
    }

    /// The connection, as the C++ `db()`. Before the table is initialized,
    /// this is `None`, and each method reports a failure.
    fn db(&self) -> Option<&dyn Database> {
        self.base.db()
    }

    /// `RemoveExpiredData()`: removes the manifests that have expired. The
    /// result of the statement is not used, as in C++.
    pub fn remove_expired_data(&self) {
        let Some(db) = self.db() else {
            return;
        };
        let now_date_in_seconds = now_from_system_time();
        db.run(
            "DELETE FROM payment_method_manifest WHERE expire_date < ?",
            &[bind_time(now_date_in_seconds)],
        );
    }

    /// `ClearSecurePaymentConfirmationCredentials(begin, end)`: removes the
    /// credentials created in the range, and those with no creation date.
    pub fn clear_secure_payment_confirmation_credentials(&self, begin: Time, end: Time) -> bool {
        let Some(db) = self.db() else {
            return false;
        };
        db.run(
            "DELETE FROM secure_payment_confirmation_instrument WHERE (date_created \
             >= ? AND date_created < ?) OR (date_created = 0)",
            &[bind_time(begin), bind_time(end)],
        )
    }

    /// `AddManifest(payment_method, web_app_ids)`: replaces the manifest of
    /// `payment_method` with the given web app ids, in one transaction.
    pub fn add_manifest(&self, payment_method: &str, web_app_ids: &[String]) -> bool {
        let Some(db) = self.db() else {
            return false;
        };
        let mut transaction = Transaction::new(db);
        if !transaction.begin() {
            return false;
        }
        if !db.run(
            "DELETE FROM payment_method_manifest WHERE method_name=?",
            &[Value::Text(payment_method.to_owned())],
        ) {
            return false;
        }
        let expire_date = Time::from_time_t(
            now_from_system_time().to_time_t() + PAYMENT_METHOD_MANIFEST_VALID_TIME_IN_SECONDS,
        );
        for id in web_app_ids {
            if !db.run(
                "INSERT INTO payment_method_manifest (expire_date, method_name, web_app_id) \
                 VALUES (?, ?, ?)",
                &[
                    bind_time(expire_date),
                    Value::Text(payment_method.to_owned()),
                    Value::Text(id.clone()),
                ],
            ) {
                return false;
            }
        }
        transaction.commit()
    }

    /// `GetManifest(payment_method)`: the web app ids of the manifest, or an
    /// empty vector when there is none.
    pub fn get_manifest(&self, payment_method: &str) -> Vec<String> {
        let mut web_app_ids = Vec::new();
        let Some(db) = self.db() else {
            return web_app_ids;
        };
        db.query(
            "SELECT web_app_id FROM payment_method_manifest WHERE method_name=?",
            &[Value::Text(payment_method.to_owned())],
            &mut |row| {
                web_app_ids.push(
                    row.first()
                        .map_or_else(String::new, |v| v.as_str().to_owned()),
                );
                true
            },
        );
        web_app_ids
    }

    /// `AddSecurePaymentConfirmationCredential(credential)`: replaces the data
    /// of the credential's (relying party, credential id) tuple, and of the
    /// user of the relying party, in one transaction.
    pub fn add_secure_payment_confirmation_credential(
        &self,
        credential: &SecurePaymentConfirmationCredential,
    ) -> bool {
        if !credential.is_valid_new_credential() {
            return false;
        }
        let Some(db) = self.db() else {
            return false;
        };
        let mut transaction = Transaction::new(db);
        if !transaction.begin() {
            return false;
        }
        if !db.run(
            "DELETE FROM secure_payment_confirmation_instrument WHERE credential_id=? \
             AND relying_party_id=?",
            &[
                Value::Blob(credential.credential_id.clone()),
                Value::Text(credential.relying_party_id.clone()),
            ],
        ) {
            return false;
        }
        if !db.run(
            "DELETE FROM secure_payment_confirmation_instrument WHERE relying_party_id=? \
             AND user_id=?",
            &[
                Value::Text(credential.relying_party_id.clone()),
                Value::Blob(credential.user_id.clone()),
            ],
        ) {
            return false;
        }
        if !db.run(
            "INSERT INTO secure_payment_confirmation_instrument (credential_id, \
             relying_party_id, user_id, label, icon, date_created) VALUES (?, ?, ?, ?, ?, ?)",
            &[
                Value::Blob(credential.credential_id.clone()),
                Value::Text(credential.relying_party_id.clone()),
                Value::Blob(credential.user_id.clone()),
                Value::Text(String::new()),
                Value::Blob(Vec::new()),
                bind_time(now_from_system_time()),
            ],
        ) {
            return false;
        }
        transaction.commit()
    }

    /// `GetSecurePaymentConfirmationCredentials(credential_ids,
    /// relying_party_id)`: one credential for each id that is found and valid.
    /// An empty id is skipped. The C++ `unique_ptr`s are plain values here.
    pub fn get_secure_payment_confirmation_credentials(
        &self,
        credential_ids: Vec<Vec<u8>>,
        relying_party_id: &str,
    ) -> Vec<SecurePaymentConfirmationCredential> {
        let mut credentials = Vec::new();
        let Some(db) = self.db() else {
            return credentials;
        };
        for credential_id in credential_ids {
            if credential_id.is_empty() {
                continue;
            }
            // `Step()` reads the first row only.
            let mut first_row: Option<(String, Vec<u8>)> = None;
            db.query(
                "SELECT relying_party_id, user_id FROM secure_payment_confirmation_instrument \
                 WHERE credential_id=? AND relying_party_id=?",
                &[
                    Value::Blob(credential_id.clone()),
                    Value::Text(relying_party_id.to_owned()),
                ],
                &mut |row| {
                    let rp = row
                        .first()
                        .map_or_else(String::new, |v| v.as_str().to_owned());
                    let user_id = row.get(1).map_or_else(Vec::new, |v| v.as_bytes().to_vec());
                    first_row = Some((rp, user_id));
                    false
                },
            );
            let Some((rp, user_id)) = first_row else {
                continue;
            };
            let credential = SecurePaymentConfirmationCredential {
                credential_id,
                relying_party_id: rp,
                user_id,
            };
            if !credential.is_valid() {
                continue;
            }
            credentials.push(credential);
        }
        credentials
    }

    /// `SetBrowserBoundKey(credential_id, relying_party_id,
    /// browser_bound_key_id, last_used)`: inserts the key. Returns false for
    /// empty input, or when the insert fails, for example when the entry
    /// exists already.
    pub fn set_browser_bound_key(
        &self,
        credential_id: Vec<u8>,
        relying_party_id: &str,
        browser_bound_key_id: Vec<u8>,
        last_used: Option<Time>,
    ) -> bool {
        if credential_id.is_empty()
            || relying_party_id.is_empty()
            || browser_bound_key_id.is_empty()
        {
            return false;
        }
        let Some(db) = self.db() else {
            return false;
        };
        db.run(
            "INSERT INTO secure_payment_confirmation_browser_bound_key ( credential_id, \
             relying_party_id, browser_bound_key_id, last_used) VALUES (?, ?, ?, ?)",
            &[
                Value::Blob(credential_id),
                Value::Text(relying_party_id.to_owned()),
                Value::Blob(browser_bound_key_id),
                last_used.map_or(Value::Null, bind_time),
            ],
        )
    }

    /// `GetBrowserBoundKey(credential_id, relying_party_id)`: the key id, or
    /// `None` when it is not found, the column is not a blob, or a read fails.
    pub fn get_browser_bound_key(
        &self,
        credential_id: Vec<u8>,
        relying_party_id: &str,
    ) -> Option<Vec<u8>> {
        let db = self.db()?;
        let mut first_row: Option<Value> = None;
        db.query(
            "SELECT browser_bound_key_id FROM secure_payment_confirmation_browser_bound_key \
             WHERE credential_id = ? AND relying_party_id = ?",
            &[
                Value::Blob(credential_id),
                Value::Text(relying_party_id.to_owned()),
            ],
            &mut |row| {
                first_row = Some(row.first().cloned().unwrap_or_default());
                false
            },
        );
        match first_row? {
            Value::Blob(key_id) => Some(key_id),
            _ => None,
        }
    }

    /// `GetAllBrowserBoundKeys()`: every entry, or an empty vector.
    pub fn get_all_browser_bound_keys(&self) -> Vec<BrowserBoundKeyMetadata> {
        let mut browser_bound_keys = Vec::new();
        let Some(db) = self.db() else {
            return browser_bound_keys;
        };
        db.query(
            "SELECT relying_party_id, credential_id, browser_bound_key_id, last_used \
             FROM secure_payment_confirmation_browser_bound_key",
            &[],
            &mut |row| {
                let value = |index: usize| row.get(index).cloned().unwrap_or_default();
                browser_bound_keys.push(BrowserBoundKeyMetadata {
                    passkey: RelyingPartyAndCredentialId {
                        relying_party_id: value(0).as_str().to_owned(),
                        credential_id: value(1).as_bytes().to_vec(),
                    },
                    browser_bound_key_id: value(2).as_bytes().to_vec(),
                    last_used: column_time(&value(3)),
                });
                true
            },
        );
        browser_bound_keys
    }

    /// `UpdateBrowserBoundKeyLastUsedColumn(credential_id, relying_party_id,
    /// last_used)`: returns whether the statement ran.
    pub fn update_browser_bound_key_last_used_column(
        &self,
        credential_id: Vec<u8>,
        relying_party_id: &str,
        last_used: Time,
    ) -> bool {
        let Some(db) = self.db() else {
            return false;
        };
        db.run(
            "UPDATE secure_payment_confirmation_browser_bound_key SET last_used = ? \
             WHERE credential_id = ? AND relying_party_id = ?",
            &[
                bind_time(last_used),
                Value::Blob(credential_id),
                Value::Text(relying_party_id.to_owned()),
            ],
        )
    }

    /// `DeleteBrowserBoundKeys(passkeys)`: deletes each entry. Stops and
    /// returns false at the first delete that fails.
    pub fn delete_browser_bound_keys(&self, passkeys: Vec<RelyingPartyAndCredentialId>) -> bool {
        let Some(db) = self.db() else {
            return false;
        };
        for passkey in passkeys {
            if !db.run(
                "DELETE FROM secure_payment_confirmation_browser_bound_key WHERE \
                 relying_party_id = ? AND credential_id = ?",
                &[
                    Value::Text(passkey.relying_party_id),
                    Value::Blob(passkey.credential_id),
                ],
            ) {
                return false;
            }
        }
        true
    }

    /// `ExecuteForTest(sql)`: runs the statements, and stops at the first that
    /// fails.
    pub fn execute_for_test(&self, sql: &str) -> bool {
        match self.db() {
            Some(db) => db.execute(sql),
            None => false,
        }
    }

    /// `RazeForTest()`: drops every table. `sql::Database::Raze` is not in the
    /// `sql` trait, so the tables are listed from `sqlite_master` and dropped
    /// one by one. Returns false when the listing or a drop fails.
    pub fn raze_for_test(&self) -> bool {
        let Some(db) = self.db() else {
            return false;
        };
        let mut names: Vec<String> = Vec::new();
        let listed = db.query(
            "SELECT name FROM sqlite_master WHERE type = 'table'",
            &[],
            &mut |row| {
                names.push(
                    row.first()
                        .map_or_else(String::new, |v| v.as_str().to_owned()),
                );
                true
            },
        );
        listed
            && names
                .iter()
                .all(|name| db.execute(&format!("DROP TABLE {name}")))
    }

    /// `DoesColumnExistForTest(table_name, column_name)`.
    pub fn does_column_exist_for_test(&self, table_name: &str, column_name: &str) -> bool {
        match self.db() {
            Some(db) => db.does_column_exist(table_name, column_name),
            None => false,
        }
    }
}

impl WebDatabaseTable for WebPaymentsTable {
    fn get_type_key(&self) -> TypeKey {
        get_web_payments_key()
    }

    fn base(&self) -> &WebDatabaseTableBase {
        &self.base
    }

    fn base_mut(&mut self) -> &mut WebDatabaseTableBase {
        &mut self.base
    }

    /// `CreateTablesIfNecessary()`: creates the tables and adds the columns
    /// and keys of the current version. A table whose `relying_party_id` is
    /// not part of the primary key is rebuilt with the composite key.
    fn create_tables_if_necessary(&mut self) -> bool {
        let Some(db) = self.db() else {
            return false;
        };
        if !db.execute(
            "CREATE TABLE IF NOT EXISTS payment_method_manifest ( expire_date INTEGER NOT NULL \
             DEFAULT 0, method_name VARCHAR, web_app_id VARCHAR)",
        ) {
            return false;
        }
        if !db.execute(
            "CREATE TABLE IF NOT EXISTS secure_payment_confirmation_instrument ( credential_id \
             BLOB NOT NULL PRIMARY KEY, relying_party_id VARCHAR NOT NULL, label VARCHAR NOT \
             NULL, icon BLOB NOT NULL)",
        ) {
            return false;
        }
        if !db.does_column_exist(
            "secure_payment_confirmation_instrument",
            "date_created",
        ) && !db.execute(
            "ALTER TABLE secure_payment_confirmation_instrument ADD COLUMN date_created INTEGER \
             NOT NULL DEFAULT 0",
        ) {
            return false;
        }
        if !db.does_column_exist("secure_payment_confirmation_instrument", "user_id")
            && !db.execute(
                "ALTER TABLE secure_payment_confirmation_instrument ADD COLUMN user_id BLOB",
            )
        {
            return false;
        }

        // The primary key is the pair of credential_id and relying_party_id
        // when relying_party_id has pk 0 in the table info; that table is
        // rebuilt below.
        let mut spc_instrument_needs_key_migration = false;
        db.query(
            "PRAGMA table_info(secure_payment_confirmation_instrument)",
            &[],
            &mut |row| {
                let name = row.get(1).map_or("", |v| v.as_str());
                let pk = row.get(5).map_or(0, |v| v.as_i64());
                if name == "relying_party_id" && pk == 0 {
                    spc_instrument_needs_key_migration = true;
                    return false;
                }
                true
            },
        );

        if spc_instrument_needs_key_migration {
            if !db.execute(
                "CREATE TABLE secure_payment_confirmation_instrument_temp ( credential_id BLOB NOT \
                 NULL, relying_party_id VARCHAR NOT NULL, label VARCHAR NOT NULL, icon BLOB NOT \
                 NULL, date_created INTEGER NOT NULL DEFAULT 0, user_id BLOB, PRIMARY KEY \
                 (credential_id, relying_party_id))",
            ) {
                return false;
            }
            if !db.execute(
                "INSERT INTO secure_payment_confirmation_instrument_temp SELECT credential_id, \
                 relying_party_id, label, icon, date_created, user_id FROM \
                 secure_payment_confirmation_instrument",
            ) {
                return false;
            }
            if !db.execute("DROP TABLE secure_payment_confirmation_instrument") {
                return false;
            }
            if !db.execute(
                "ALTER TABLE secure_payment_confirmation_instrument_temp RENAME TO \
                 secure_payment_confirmation_instrument",
            ) {
                return false;
            }
        }

        if !db.execute(
            "CREATE TABLE IF NOT EXISTS secure_payment_confirmation_browser_bound_key ( \
             credential_id BLOB NOT NULL, relying_party_id TEXT NOT NULL, \
             browser_bound_key_id BLOB, PRIMARY KEY (credential_id, relying_party_id))",
        ) {
            return false;
        }
        if !db.does_column_exist("secure_payment_confirmation_browser_bound_key", "last_used")
            && !db.execute(
                "ALTER TABLE secure_payment_confirmation_browser_bound_key ADD COLUMN last_used \
             TIMESTAMP",
            )
        {
            return false;
        }
        true
    }

    /// `MigrateToVersion(version, update_compatible_version)`: there are no
    /// older versions, so this does nothing and succeeds.
    fn migrate_to_version(&mut self, _version: i32, _update_compatible_version: &mut bool) -> bool {
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn times_bind_as_microseconds_since_1601() {
        // The Unix epoch is 11644473600 seconds after 1601-01-01 UTC.
        let unix_epoch = Time::from_time_t(0);
        assert!(unix_epoch.is_null());
        let time = Time::from_time_t(1);
        assert_eq!(bind_time(time), Value::Integer(11_644_473_601_000_000));
        assert_eq!(column_time(&bind_time(time)), time);
        assert_eq!(bind_time(Time::default()), Value::Integer(0));
    }

    #[test]
    fn type_key_is_the_table_type() {
        let table = WebPaymentsTable::new();
        assert_eq!(table.get_type_key(), TypeId::of::<WebPaymentsTable>());
    }

    #[test]
    fn methods_without_a_connection_report_failure() {
        let table = WebPaymentsTable::new();
        assert!(!table.add_manifest("https://pay.example", &["app".to_string()]));
        assert!(table.get_manifest("https://pay.example").is_empty());
        assert!(!table.execute_for_test("SELECT 1"));
        assert!(table.get_all_browser_bound_keys().is_empty());
        assert_eq!(table.get_browser_bound_key(vec![1], "example.test"), None);
    }
}

#[cfg(test)]
mod sql_fake;

#[cfg(test)]
mod unittest;
