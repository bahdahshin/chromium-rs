// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/signin/public/webdata/token_service_table.h` and
//! `components/signin/public/webdata/token_service_table.cc`.
//!
//! The table stores the encrypted tokens of the signed-in services in the
//! `token_service` table of the web database.

use std::any::{Any, TypeId};
use std::collections::{BTreeMap, BTreeSet};

use chromium_base::metrics::Histograms;
use components_services_s1::os_crypt_async::common::encryptor::{DecryptFlags, Encryptor};
use components_sync_device_info_s1::web_database::{Transaction, WebDatabase};
use components_sync_device_info_s1::web_database_table::{
    TypeKey, WebDatabaseTable, WebDatabaseTableBase,
};
use third_party_api::sql::{Database, Value};

const K_REMOVE_OTHER_TOKENS_COUNT: &str = "Signin.TokenTable.RemoveOtherTokensCount";
const K_SET_TOKEN_RESULT: &str = "Signin.TokenTable.SetTokenResult";
const K_GET_ALL_TOKENS_SQL_STATEMENT_VALIDITY: &str =
    "Signin.TokenTable.GetAllTokensSqlStatementValidity";
const K_READ_TOKEN_FROM_DB_RESULT: &str = "Signin.TokenTable.ReadTokenFromDBResult";
const K_GET_ALL_WRAPPED_BINDING_KEYS_RESULT: &str =
    "Signin.TokenTable.GetAllWrappedBindingKeysResult";

/// `GetKey()`: the key that identifies the table type in the web database.
pub fn get_key() -> TypeKey {
    TypeId::of::<TokenServiceTable>()
}

/// `TokenServiceTable::FromWebDatabase`: the table of `db`.
///
/// C++ casts the table to its type without a check. The type key is the
/// `TypeId` of the struct, so the cast here cannot fail for the found table.
///
/// # Panics
/// If `db` has no table of this type, as the C++ `GetTable` does.
pub fn from_web_database(db: &mut WebDatabase) -> &mut TokenServiceTable {
    let table: &mut dyn Any = db.get_table(get_key());
    match table.downcast_mut() {
        Some(table) => table,
        None => panic!("the type key belongs to another table"),
    }
}

/// `TokenServiceTable::Result`: the result of `get_all_tokens`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TokenDbResult {
    /// `TOKEN_DB_RESULT_SQL_INVALID_STATEMENT`.
    SqlInvalidStatement,
    /// `TOKEN_DB_RESULT_BAD_ENTRY`.
    BadEntry,
    /// `TOKEN_DB_RESULT_DECRYPT_ERROR`.
    DecryptError,
    /// `TOKEN_DB_RESULT_SUCCESS`.
    Success,
}

/// `ReadOneTokenResult`: the values of the `ReadTokenFromDBResult` histogram.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum ReadOneTokenResult {
    Success = 0,
    DbSuccessDecryptFailed = 1,
    DbFailedBadEntry = 2,
}

/// `SetTokenResult`: the values of the `SetTokenResult` histogram.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum SetTokenResult {
    Success = 0,
    EncryptionFailure = 1,
    SqlFailure = 2,
}

/// `GetAllWrappedBindingKeysResult`: the values of its histogram.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum GetAllWrappedBindingKeysResult {
    Success = 0,
    SqlInvalidStatement = 1,
    SqlFailure = 2,
}

/// `TokenServiceTable::TokenWithBindingInfo`. The token is bytes, since the
/// C++ `std::string` holds the decrypted bytes unchanged.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct TokenWithBindingInfo {
    /// The decrypted token.
    pub token: Vec<u8>,
    /// The wrapped binding key. Empty when there is none.
    pub wrapped_binding_key: Vec<u8>,
    /// Whether the token is bound with mTLS.
    pub mtls_token_binding: bool,
}

impl TokenWithBindingInfo {
    /// `TokenWithBindingInfo(token, wrapped_binding_key, mtls_token_binding)`.
    pub fn new(
        token: impl Into<Vec<u8>>,
        wrapped_binding_key: Vec<u8>,
        mtls_token_binding: bool,
    ) -> Self {
        Self {
            token: token.into(),
            wrapped_binding_key,
            mtls_token_binding,
        }
    }
}

/// `TokenServiceTable`: the `token_service` table of the web database.
#[derive(Default)]
pub struct TokenServiceTable {
    base: WebDatabaseTableBase,
    /// The UMA histograms that the C++ records. Clones share the samples.
    histograms: Histograms,
}

impl TokenServiceTable {
    /// `TokenServiceTable()`. The table has no connection until it is added
    /// to a web database.
    pub fn new() -> Self {
        Self::default()
    }

    /// The histograms that this table records.
    pub fn histograms(&self) -> &Histograms {
        &self.histograms
    }

    /// The connection, as the C++ `db()`. Before `init` the table has no
    /// connection, so this port gives `None`, and each method returns a
    /// failure.
    fn db(&self) -> Option<&dyn Database> {
        self.base.db()
    }

    /// `RemoveAllTokens()`.
    pub fn remove_all_tokens(&self) -> bool {
        let Some(db) = self.db() else {
            return false;
        };
        db.run("DELETE FROM token_service", &[])
    }

    /// `RemoveTokenForService(service)`.
    pub fn remove_token_for_service(&self, service: &str) -> bool {
        let Some(db) = self.db() else {
            return false;
        };
        db.run(
            "DELETE FROM token_service WHERE service = ?",
            &[Value::Text(service.to_owned())],
        )
    }

    /// `RemoveOtherTokens(services_to_keep)`: removes all tokens except those
    /// whose service is in `services_to_keep`.
    pub fn remove_other_tokens(&self, services_to_keep: &[String]) -> bool {
        let Some(db) = self.db() else {
            return false;
        };
        if services_to_keep.is_empty() {
            let result = self.remove_all_tokens();
            if result {
                self.record_remove_other_tokens_histogram(db);
            }
            return result;
        }

        let placeholders = vec!["?"; services_to_keep.len()].join(",");
        let query = format!("DELETE FROM token_service WHERE service NOT IN ({placeholders})");
        let parameters: Vec<Value> = services_to_keep
            .iter()
            .map(|service| Value::Text(service.clone()))
            .collect();

        let result = db.run(&query, &parameters);
        if result {
            self.record_remove_other_tokens_histogram(db);
        }
        result
    }

    /// `RecordRemoveOtherTokensHistogram`.
    fn record_remove_other_tokens_histogram(&self, db: &dyn Database) {
        self.histograms
            .record(K_REMOVE_OTHER_TOKENS_COUNT, db.last_change_count());
    }

    /// `SetTokenForService(service, token, wrapped_binding_key, mtls)`: stores
    /// the token encrypted. Returns whether it was stored.
    pub fn set_token_for_service(
        &self,
        service: &str,
        token: &[u8],
        wrapped_binding_key: &[u8],
        mtls_token_binding: bool,
    ) -> bool {
        let mut result = SetTokenResult::Success;
        // A table without an encryptor fails the encryption, so nothing is
        // stored.
        let encrypted_token = self.encryptor().and_then(|e| e.encrypt_string(token));
        match (encrypted_token, self.db()) {
            (None, _) => result = SetTokenResult::EncryptionFailure,
            (Some(encrypted_token), Some(db)) => {
                let parameters = [
                    Value::Text(service.to_owned()),
                    Value::Blob(encrypted_token),
                    Value::Blob(wrapped_binding_key.to_vec()),
                    Value::Integer(i64::from(mtls_token_binding)),
                ];
                if !db.run(
                    "INSERT OR REPLACE INTO token_service \
                     (service, encrypted_token, binding_key, mtls_token_binding) \
                     VALUES (?, ?, ?, ?)",
                    &parameters,
                ) {
                    result = SetTokenResult::SqlFailure;
                }
            }
            (Some(_), None) => result = SetTokenResult::SqlFailure,
        }
        self.histograms.record(K_SET_TOKEN_RESULT, result as i64);
        result == SetTokenResult::Success
    }

    /// The encryptor of the table, or `None` before `Init`.
    fn encryptor(&self) -> Option<&Encryptor> {
        self.base.encryptor()
    }

    /// `GetAllTokens(tokens, should_reencrypt)`: reads and decrypts all tokens,
    /// and adds them to `tokens`. `should_reencrypt` is set when a token should
    /// be written again with `set_token_for_service`.
    pub fn get_all_tokens(
        &self,
        tokens: &mut BTreeMap<String, TokenWithBindingInfo>,
        should_reencrypt: &mut bool,
    ) -> TokenDbResult {
        *should_reencrypt = false;
        let Some(db) = self.db() else {
            return TokenDbResult::SqlInvalidStatement;
        };
        const SQL: &str = "SELECT service, encrypted_token, binding_key, \
                           mtls_token_binding FROM token_service";

        let is_valid = db.is_valid(SQL);
        self.histograms
            .record(K_GET_ALL_TOKENS_SQL_STATEMENT_VALIDITY, i64::from(is_valid));
        if !is_valid {
            return TokenDbResult::SqlInvalidStatement;
        }

        let mut read_all_tokens_result = TokenDbResult::Success;
        let mut row_result = |row: &[Value]| -> bool {
            let read_token_result;
            let service = row.first().map(Value::as_str).unwrap_or_default();
            if service.is_empty() {
                read_token_result = ReadOneTokenResult::DbFailedBadEntry;
                read_all_tokens_result = TokenDbResult::BadEntry;
            } else {
                let encrypted_token = row.get(1).map(Value::as_bytes).unwrap_or_default();
                let wrapped_binding_key = row.get(2).map(Value::as_bytes).unwrap_or_default();
                let mtls_token_binding = row.get(3).is_some_and(Value::as_bool);
                let mut flags = DecryptFlags::default();
                let decrypted = self.encryptor().and_then(|encryptor| {
                    let mut decrypted = Vec::new();
                    encryptor
                        .decrypt_string(encrypted_token, &mut decrypted, Some(&mut flags))
                        .then_some(decrypted)
                });
                match decrypted {
                    Some(decrypted_token) => {
                        if flags.should_reencrypt {
                            *should_reencrypt = true;
                        }
                        tokens.insert(
                            service.to_owned(),
                            TokenWithBindingInfo::new(
                                decrypted_token,
                                wrapped_binding_key.to_vec(),
                                mtls_token_binding,
                            ),
                        );
                        read_token_result = ReadOneTokenResult::Success;
                    }
                    None => {
                        read_token_result = ReadOneTokenResult::DbSuccessDecryptFailed;
                        read_all_tokens_result = TokenDbResult::DecryptError;
                    }
                }
            }
            self.histograms
                .record(K_READ_TOKEN_FROM_DB_RESULT, read_token_result as i64);
            true
        };
        db.query(SQL, &[], &mut row_result);
        read_all_tokens_result
    }

    /// `GetAllWrappedBindingKeys()`: the binding keys of all tokens, or `None`
    /// if the query fails.
    pub fn get_all_wrapped_binding_keys(&self) -> Option<BTreeSet<Vec<u8>>> {
        let mut result = GetAllWrappedBindingKeysResult::Success;
        let keys = self.read_all_wrapped_binding_keys(&mut result);
        self.histograms
            .record(K_GET_ALL_WRAPPED_BINDING_KEYS_RESULT, result as i64);
        keys
    }

    /// The body of `get_all_wrapped_binding_keys`, which sets `result`.
    fn read_all_wrapped_binding_keys(
        &self,
        result: &mut GetAllWrappedBindingKeysResult,
    ) -> Option<BTreeSet<Vec<u8>>> {
        let Some(db) = self.db() else {
            *result = GetAllWrappedBindingKeysResult::SqlInvalidStatement;
            return None;
        };
        const SQL: &str = "SELECT binding_key FROM token_service";
        if !db.is_valid(SQL) {
            *result = GetAllWrappedBindingKeysResult::SqlInvalidStatement;
            return None;
        }

        let mut wrapped_binding_keys = BTreeSet::new();
        let succeeded = db.query(SQL, &[], &mut |row: &[Value]| {
            let key = row.first().map(Value::as_bytes).unwrap_or_default();
            wrapped_binding_keys.insert(key.to_vec());
            true
        });
        if !succeeded {
            *result = GetAllWrappedBindingKeysResult::SqlFailure;
            return None;
        }
        Some(wrapped_binding_keys)
    }

    /// `MigrateToVersion130AddBindingKeyColumn`.
    fn migrate_to_version_130_add_binding_key_column(&self) -> bool {
        self.migrate_add_column("ALTER TABLE token_service ADD COLUMN binding_key BLOB")
    }

    /// `MigrateToVersion150AddMtlsTokenBindingColumn`.
    fn migrate_to_version_150_add_mtls_token_binding_column(&self) -> bool {
        self.migrate_add_column("ALTER TABLE token_service ADD COLUMN mtls_token_binding INTEGER")
    }

    /// Runs one `ALTER TABLE` in a transaction, as the two migrations do.
    fn migrate_add_column(&self, sql: &str) -> bool {
        let Some(db) = self.db() else {
            return false;
        };
        let mut transaction = Transaction::new(db);
        transaction.begin() && db.execute(sql) && transaction.commit()
    }
}

impl WebDatabaseTable for TokenServiceTable {
    /// `GetTypeKey()`.
    fn get_type_key(&self) -> TypeKey {
        get_key()
    }

    fn base(&self) -> &WebDatabaseTableBase {
        &self.base
    }

    fn base_mut(&mut self) -> &mut WebDatabaseTableBase {
        &mut self.base
    }

    /// `CreateTablesIfNecessary()`.
    fn create_tables_if_necessary(&mut self) -> bool {
        let Some(db) = self.db() else {
            return false;
        };
        if !db.does_table_exist("token_service")
            && !db.execute(
                "CREATE TABLE token_service (\
                 service VARCHAR PRIMARY KEY NOT NULL,\
                 encrypted_token BLOB,\
                 binding_key BLOB,\
                 mtls_token_binding INTEGER)",
            )
        {
            return false;
        }
        true
    }

    /// `MigrateToVersion(version, update_compatible_version)`. Only versions
    /// 130 and 150 change the table, and `update_compatible_version` is not set.
    fn migrate_to_version(&mut self, version: i32, _update_compatible_version: &mut bool) -> bool {
        match version {
            130 => self.migrate_to_version_130_add_binding_key_column(),
            150 => self.migrate_to_version_150_add_mtls_token_binding_column(),
            _ => true,
        }
    }
}

#[cfg(test)]
mod tests {
    use std::cell::{Cell, RefCell};
    use std::rc::Rc;
    use std::sync::Arc;

    use chromium_mojom::components::os_crypt::r#async::common::algorithm::Algorithm;
    use components_services_s1::os_crypt_async::common::encryptor::{Cipher, Key, KeyRing};

    use super::*;
    use components_sync_device_info_s1::web_database::{WebDatabaseOptions, WebSqlConnection};

    /// A stand-in cipher for the tests only. It is NOT cryptography: it hides
    /// nothing, and it only makes a wrong key, nonce or tag fail to open.
    struct TestCipher;

    /// A 64-bit hash over the inputs, used as the keystream and the tag.
    fn mix(parts: &[&[u8]]) -> u64 {
        let mut hash: u64 = 0xcbf2_9ce4_8422_2325;
        for part in parts {
            for &byte in *part {
                hash ^= u64::from(byte);
                hash = hash.wrapping_mul(0x0100_0000_01b3);
            }
            hash ^= 0xff;
            hash = hash.wrapping_mul(0x0100_0000_01b3);
        }
        hash
    }

    fn keystream(key: &[u8], nonce: &[u8], len: usize) -> Vec<u8> {
        (0..len)
            .map(|i| (mix(&[key, nonce, &i.to_le_bytes()]) & 0xff) as u8)
            .collect()
    }

    fn tag(key: &[u8], nonce: &[u8], data: &[u8]) -> [u8; 8] {
        mix(&[key, nonce, data]).to_le_bytes()
    }

    impl Cipher for TestCipher {
        fn aes_256_gcm_seal(&self, key: &[u8], nonce: &[u8], plaintext: &[u8]) -> Vec<u8> {
            let stream = keystream(key, nonce, plaintext.len());
            let mut out: Vec<u8> = plaintext.iter().zip(stream).map(|(p, k)| p ^ k).collect();
            out.extend_from_slice(&tag(key, nonce, plaintext));
            out
        }

        fn aes_256_gcm_open(&self, key: &[u8], nonce: &[u8], ciphertext: &[u8]) -> Option<Vec<u8>> {
            let (body, tag_bytes) = ciphertext.split_at(ciphertext.len().checked_sub(8)?);
            let stream = keystream(key, nonce, body.len());
            let plaintext: Vec<u8> = body.iter().zip(stream).map(|(c, k)| c ^ k).collect();
            (tag(key, nonce, &plaintext) == tag_bytes).then_some(plaintext)
        }

        fn aes_128_cbc_encrypt(&self, _key: &[u8], _iv: &[u8], plaintext: &[u8]) -> Vec<u8> {
            plaintext.to_vec()
        }

        fn aes_128_cbc_decrypt(
            &self,
            _key: &[u8],
            _iv: &[u8],
            ciphertext: &[u8],
        ) -> Option<Vec<u8>> {
            Some(ciphertext.to_vec())
        }

        fn random_bytes(&self, out: &mut [u8]) {
            for (i, byte) in out.iter_mut().enumerate() {
                *byte = i as u8;
            }
        }
    }

    /// The encryptor of the tests: one key, which encrypts new data.
    fn test_encryptor() -> Arc<Encryptor> {
        let mut keys: KeyRing = KeyRing::new();
        keys.insert(
            "v10".to_owned(),
            Some(Key::new(&[7u8; 32], Algorithm::kAES256GCM)),
        );
        Arc::new(Encryptor::new(keys, "v10", Arc::new(TestCipher)))
    }

    /// An in-memory model of the `token_service` table. The SQLite engine is not
    /// in the tree, so the model understands the statements that
    /// `TokenServiceTable` and the tests run, and nothing else. A row holds the
    /// columns service, encrypted_token, binding_key and mtls_token_binding.
    #[derive(Default)]
    struct ModelDatabase {
        table_exists: Cell<bool>,
        rows: RefCell<Vec<[Value; 4]>>,
        last_change_count: Cell<i64>,
    }

    impl ModelDatabase {
        fn service_of(row: &[Value; 4]) -> &str {
            row[0].as_str()
        }
    }

    impl Database for ModelDatabase {
        fn is_open(&self) -> bool {
            true
        }

        fn execute(&self, sql: &str) -> bool {
            if sql.starts_with("CREATE TABLE token_service (") {
                self.table_exists.set(true);
                return true;
            }
            false
        }

        fn is_valid(&self, sql: &str) -> bool {
            [
                "SELECT service, encrypted_token, binding_key, mtls_token_binding FROM token_service",
                "SELECT binding_key FROM token_service",
            ]
            .contains(&sql)
                || sql.starts_with("DELETE FROM token_service")
                || sql.starts_with("INSERT OR REPLACE INTO token_service")
        }

        fn run(&self, sql: &str, parameters: &[Value]) -> bool {
            if sql == "DELETE FROM token_service" {
                let removed = self.rows.borrow().len();
                self.rows.borrow_mut().clear();
                self.last_change_count.set(removed as i64);
                return true;
            }
            if sql == "DELETE FROM token_service WHERE service = ?" {
                let service = parameters.first().map(Value::as_str).unwrap_or_default();
                let mut rows = self.rows.borrow_mut();
                let before = rows.len();
                rows.retain(|row| Self::service_of(row) != service);
                self.last_change_count.set((before - rows.len()) as i64);
                return true;
            }
            if sql.starts_with("DELETE FROM token_service WHERE service NOT IN (") {
                let placeholders = sql.matches('?').count();
                if placeholders != parameters.len() {
                    return false;
                }
                let mut rows = self.rows.borrow_mut();
                let before = rows.len();
                rows.retain(|row| {
                    parameters
                        .iter()
                        .any(|p| p.as_str() == Self::service_of(row))
                });
                self.last_change_count.set((before - rows.len()) as i64);
                return true;
            }
            if sql.starts_with("INSERT OR REPLACE INTO token_service (service, encrypted_token, binding_key, mtls_token_binding)") {
                return self.insert(parameters, true);
            }
            if sql.starts_with(
                "INSERT OR REPLACE INTO token_service (service, encrypted_token, binding_key)",
            ) {
                return self.insert(parameters, false);
            }
            false
        }

        fn query(
            &self,
            sql: &str,
            _parameters: &[Value],
            row: &mut dyn FnMut(&[Value]) -> bool,
        ) -> bool {
            if sql == "SELECT service, encrypted_token, binding_key, mtls_token_binding FROM token_service" {
                for stored in self.rows.borrow().iter() {
                    if !row(stored) {
                        break;
                    }
                }
                return true;
            }
            if sql == "SELECT binding_key FROM token_service" {
                for stored in self.rows.borrow().iter() {
                    if !row(&[stored[2].clone()]) {
                        break;
                    }
                }
                return true;
            }
            false
        }

        fn does_table_exist(&self, name: &str) -> bool {
            name == "token_service" && self.table_exists.get()
        }

        fn does_column_exist(&self, _table: &str, _column: &str) -> bool {
            false
        }

        fn last_change_count(&self) -> i64 {
            self.last_change_count.get()
        }

        fn begin_transaction(&self) -> bool {
            true
        }

        fn commit_transaction(&self) -> bool {
            true
        }

        fn rollback_transaction(&self) {}

        fn raze_and_poison(&self) -> bool {
            false
        }

        fn close(&self) {}

        fn version_number(&self) -> i32 {
            0
        }

        fn set_version_number(&self, _version: i32) -> bool {
            true
        }

        fn compatible_version_number(&self) -> i32 {
            0
        }

        fn set_compatible_version_number(&self, _version: i32) -> bool {
            true
        }
    }

    impl ModelDatabase {
        /// `INSERT OR REPLACE`. Without the mtls column, the value is NULL.
        fn insert(&self, parameters: &[Value], has_mtls_column: bool) -> bool {
            let expected = if has_mtls_column { 4 } else { 3 };
            if parameters.len() != expected {
                return false;
            }
            let mut row = [Value::Null, Value::Null, Value::Null, Value::Null];
            for (slot, value) in row.iter_mut().zip(parameters) {
                *slot = value.clone();
            }
            let service = row[0].as_str().to_owned();
            let mut rows = self.rows.borrow_mut();
            rows.retain(|stored| Self::service_of(stored) != service);
            rows.push(row);
            self.last_change_count.set(1);
            true
        }
    }

    /// The fixture: a table with its connection, as `SetUp` does.
    struct Fixture {
        model: Rc<ModelDatabase>,
        table: TokenServiceTable,
    }

    impl Fixture {
        fn new() -> Self {
            let model = Rc::new(ModelDatabase::default());
            let mut table = TokenServiceTable::new();
            table.init(model.clone(), model.clone(), Some(test_encryptor()));
            // As `WebDatabase::Init` does, the table creates its table itself.
            assert!(table.create_tables_if_necessary());
            Self { model, table }
        }

        fn set(&self, service: &str, token: &str, key: &[u8], mtls: bool) -> bool {
            self.table
                .set_token_for_service(service, token.as_bytes(), key, mtls)
        }

        fn get_all(&self) -> (BTreeMap<String, TokenWithBindingInfo>, TokenDbResult, bool) {
            let mut out = BTreeMap::new();
            let mut should_reencrypt = false;
            let result = self.table.get_all_tokens(&mut out, &mut should_reencrypt);
            (out, result, should_reencrypt)
        }
    }

    /// `ExpectUniqueSample`: one sample of `sample`, and nothing else.
    fn expect_unique_sample(histograms: &Histograms, name: &str, sample: i64) {
        assert_eq!(histograms.samples(name), vec![sample], "histogram {name}");
    }

    fn token(text: &str) -> TokenWithBindingInfo {
        TokenWithBindingInfo::new(text, Vec::new(), false)
    }

    #[test]
    fn token_service_get_all_remove_all() {
        let f = Fixture::new();
        let (out, result, _) = f.get_all();
        assert_eq!(result, TokenDbResult::Success);
        assert!(out.is_empty());

        assert!(f.set("testservice", "pepperoni", &[], false));
        assert!(f.set("othertestservice", "steak", &[], false));
        let (out, result, _) = f.get_all();
        assert_eq!(result, TokenDbResult::Success);
        assert_eq!(out.get("testservice"), Some(&token("pepperoni")));
        assert_eq!(out.get("othertestservice"), Some(&token("steak")));

        assert!(f.table.remove_all_tokens());
        let (out, result, _) = f.get_all();
        assert_eq!(result, TokenDbResult::Success);
        assert!(out.is_empty());

        assert!(f.set("testservice", "cheese", &[], false));
        let (out, result, _) = f.get_all();
        assert_eq!(result, TokenDbResult::Success);
        assert_eq!(out.get("testservice"), Some(&token("cheese")));
    }

    #[test]
    fn token_service_get_all_wrapped_binding_keys() {
        let f = Fixture::new();
        assert_eq!(
            f.table.get_all_wrapped_binding_keys(),
            Some(BTreeSet::new())
        );

        assert!(f
            .table
            .set_token_for_service("service1", b"token1", &[1, 2, 3], false));
        assert!(f
            .table
            .set_token_for_service("service2", b"token2", &[4, 5, 6], false));
        assert!(f
            .table
            .set_token_for_service("service3", b"token3", &[7, 8, 9], false));
        let expected: BTreeSet<Vec<u8>> = [vec![1, 2, 3], vec![4, 5, 6], vec![7, 8, 9]]
            .into_iter()
            .collect();
        assert_eq!(f.table.get_all_wrapped_binding_keys(), Some(expected));

        assert!(f.table.remove_token_for_service("service1"));
        let expected: BTreeSet<Vec<u8>> = [vec![4, 5, 6], vec![7, 8, 9]].into_iter().collect();
        assert_eq!(f.table.get_all_wrapped_binding_keys(), Some(expected));
    }

    #[test]
    fn token_service_get_set() {
        let f = Fixture::new();
        let (out, result, _) = f.get_all();
        assert_eq!(result, TokenDbResult::Success);
        assert!(out.is_empty());

        assert!(f.set("testservice", "pepperoni", &[], false));
        let (out, result, _) = f.get_all();
        assert_eq!(result, TokenDbResult::Success);
        assert_eq!(out.get("testservice"), Some(&token("pepperoni")));

        // Blanking the token does not remove it from the database.
        assert!(f.set("testservice", "", &[], false));
        let (out, result, _) = f.get_all();
        assert_eq!(result, TokenDbResult::Success);
        assert_eq!(out.get("testservice"), Some(&token("")));

        assert!(f.set("testservice", "ham", &[], false));
        let (out, result, _) = f.get_all();
        assert_eq!(result, TokenDbResult::Success);
        assert_eq!(out.get("testservice"), Some(&token("ham")));
    }

    #[test]
    fn token_service_remove() {
        let f = Fixture::new();
        assert!(f.set("testservice", "pepperoni", &[], false));
        assert!(f.set("othertestservice", "steak", &[], false));
        assert!(f.table.remove_token_for_service("testservice"));

        let (out, result, _) = f.get_all();
        assert_eq!(result, TokenDbResult::Success);
        assert!(!out.contains_key("testservice"));
        assert_eq!(out.get("othertestservice"), Some(&token("steak")));
    }

    #[test]
    fn token_service_remove_other() {
        let f = Fixture::new();
        assert!(f.set("a", "1", &[], false));
        assert!(f.set("b", "2", &[], false));
        assert!(f.set("c", "3", &[], false));

        assert!(f
            .table
            .remove_other_tokens(&["a".into(), "c".into(), "zzz".into()]));

        let (out, result, _) = f.get_all();
        assert_eq!(result, TokenDbResult::Success);
        let expected: BTreeMap<String, TokenWithBindingInfo> =
            [("a".to_owned(), token("1")), ("c".to_owned(), token("3"))]
                .into_iter()
                .collect();
        assert_eq!(out, expected);
        expect_unique_sample(f.table.histograms(), K_REMOVE_OTHER_TOKENS_COUNT, 1);
    }

    #[test]
    fn token_service_remove_other_keep_none() {
        let f = Fixture::new();
        assert!(f.set("a", "1", &[], false));
        assert!(f.set("b", "2", &[], false));
        assert!(f.set("c", "3", &[], false));

        assert!(f.table.remove_other_tokens(&[]));

        let (out, result, _) = f.get_all();
        assert_eq!(result, TokenDbResult::Success);
        assert!(out.is_empty());
        expect_unique_sample(f.table.histograms(), K_REMOVE_OTHER_TOKENS_COUNT, 3);
    }

    /// `TokenServiceRemoveOtherStress`: one test for each size of the list.
    fn remove_other_stress(test_size: usize) {
        let f = Fixture::new();
        let mut services_to_keep = Vec::new();
        for i in 0..test_size {
            services_to_keep.push(format!("keep_{i}"));
            assert!(f.set(&format!("keep_{i}"), "keep_token", &[], false));
            assert!(f.set(&format!("remove_{i}"), "remove_token", &[], false));
        }

        assert!(f.table.remove_other_tokens(&services_to_keep));

        let (out, result, _) = f.get_all();
        assert_eq!(result, TokenDbResult::Success);
        let expected: BTreeMap<String, TokenWithBindingInfo> = services_to_keep
            .iter()
            .map(|service| (service.clone(), token("keep_token")))
            .collect();
        assert_eq!(out, expected);
        expect_unique_sample(
            f.table.histograms(),
            K_REMOVE_OTHER_TOKENS_COUNT,
            test_size as i64,
        );
    }

    #[test]
    fn token_service_remove_other_stress_0() {
        remove_other_stress(0);
    }

    #[test]
    fn token_service_remove_other_stress_1() {
        remove_other_stress(1);
    }

    #[test]
    fn token_service_remove_other_stress_10() {
        remove_other_stress(10);
    }

    #[test]
    fn token_service_remove_other_stress_42() {
        remove_other_stress(42);
    }

    #[test]
    fn token_service_remove_other_stress_100() {
        remove_other_stress(100);
    }

    #[test]
    fn get_set_with_binding_key() {
        let f = Fixture::new();
        let service = "testservice";
        let binding_key = vec![1, 4, 2];
        assert!(f.set(service, "pepperoni", &binding_key, false));
        let (out, result, _) = f.get_all();
        assert_eq!(result, TokenDbResult::Success);
        assert_eq!(
            out.get(service),
            Some(&TokenWithBindingInfo::new("pepperoni", binding_key, false))
        );

        // Override with a new token with a new binding key.
        let new_binding_key = vec![4, 8, 15, 23];
        assert!(f.set(service, "ham", &new_binding_key, false));
        let (out, result, _) = f.get_all();
        assert_eq!(result, TokenDbResult::Success);
        assert_eq!(
            out.get(service),
            Some(&TokenWithBindingInfo::new("ham", new_binding_key, false))
        );

        // Override with a new token without a binding key.
        assert!(f.set(service, "steak", &[], false));
        let (out, result, _) = f.get_all();
        assert_eq!(result, TokenDbResult::Success);
        assert_eq!(out.get(service), Some(&token("steak")));
    }

    #[test]
    fn get_null_mtls_token_binding() {
        let f = Fixture::new();
        let service = "testservice";
        let (out, result, _) = f.get_all();
        assert_eq!(result, TokenDbResult::Success);
        assert!(!out.contains_key(service));

        // Test reading null values.
        let encrypted_token = test_encryptor()
            .encrypt_string(b"pepperoni")
            .expect("encryption works");

        // Insert an entry without the mtls column, so that its value is NULL.
        // It is read back as false.
        assert!(f.model.run(
            "INSERT OR REPLACE INTO token_service (service, encrypted_token, binding_key) VALUES (?, ?, ?)",
            &[
                Value::Text(service.to_owned()),
                Value::Blob(encrypted_token),
                Value::Blob(Vec::new()),
            ],
        ));

        let (out, result, _) = f.get_all();
        assert_eq!(result, TokenDbResult::Success);
        assert_eq!(
            out.get(service),
            Some(&TokenWithBindingInfo::new("pepperoni", Vec::new(), false))
        );
    }

    #[test]
    fn set_mtls_token_binding() {
        let f = Fixture::new();
        let service = "testservice";
        let (out, result, _) = f.get_all();
        assert_eq!(result, TokenDbResult::Success);
        assert!(!out.contains_key(service));

        // Setting to true.
        assert!(f.set(service, "pepperoni", &[], true));
        let (out, result, _) = f.get_all();
        assert_eq!(result, TokenDbResult::Success);
        assert_eq!(
            out.get(service),
            Some(&TokenWithBindingInfo::new("pepperoni", Vec::new(), true))
        );

        // Setting to false.
        assert!(f.set(service, "pepperoni", &[], false));
        let (out, result, _) = f.get_all();
        assert_eq!(result, TokenDbResult::Success);
        assert_eq!(
            out.get(service),
            Some(&TokenWithBindingInfo::new("pepperoni", Vec::new(), false))
        );
    }

    #[test]
    fn token_metrics() {
        let f = Fixture::new();
        let service = "testservice";
        let histograms = f.table.histograms().clone();
        {
            assert!(f.set(service, "pepperoni", &[], false));
            assert_eq!(
                histograms.samples(K_SET_TOKEN_RESULT),
                vec![SetTokenResult::Success as i64]
            );
        }
        {
            let (_, result, _) = f.get_all();
            assert_eq!(result, TokenDbResult::Success);
            assert_eq!(
                histograms.samples(K_READ_TOKEN_FROM_DB_RESULT),
                vec![ReadOneTokenResult::Success as i64]
            );
        }
        {
            // The stored token has an empty binding key.
            assert_eq!(
                f.table.get_all_wrapped_binding_keys(),
                Some([Vec::new()].into_iter().collect())
            );
            assert_eq!(
                histograms.samples(K_GET_ALL_WRAPPED_BINDING_KEYS_RESULT),
                vec![GetAllWrappedBindingKeysResult::Success as i64]
            );
        }
    }

    /// Not a C++ test. The connection is only opened by `Init`, which this test
    /// does not call.
    #[test]
    fn from_web_database_gives_the_added_table() {
        struct Connection(ModelDatabase);
        impl Database for Connection {
            fn is_open(&self) -> bool {
                self.0.is_open()
            }
            fn execute(&self, sql: &str) -> bool {
                self.0.execute(sql)
            }
            fn is_valid(&self, sql: &str) -> bool {
                self.0.is_valid(sql)
            }
            fn run(&self, sql: &str, parameters: &[Value]) -> bool {
                self.0.run(sql, parameters)
            }
            fn query(
                &self,
                sql: &str,
                parameters: &[Value],
                row: &mut dyn FnMut(&[Value]) -> bool,
            ) -> bool {
                self.0.query(sql, parameters, row)
            }
            fn does_table_exist(&self, name: &str) -> bool {
                self.0.does_table_exist(name)
            }
            fn does_column_exist(&self, table: &str, column: &str) -> bool {
                self.0.does_column_exist(table, column)
            }
            fn last_change_count(&self) -> i64 {
                self.0.last_change_count()
            }
            fn begin_transaction(&self) -> bool {
                self.0.begin_transaction()
            }
            fn commit_transaction(&self) -> bool {
                self.0.commit_transaction()
            }
            fn rollback_transaction(&self) {
                self.0.rollback_transaction()
            }
            fn raze_and_poison(&self) -> bool {
                self.0.raze_and_poison()
            }
            fn close(&self) {
                self.0.close()
            }
            fn version_number(&self) -> i32 {
                self.0.version_number()
            }
            fn set_version_number(&self, version: i32) -> bool {
                self.0.set_version_number(version)
            }
            fn compatible_version_number(&self) -> i32 {
                self.0.compatible_version_number()
            }
            fn set_compatible_version_number(&self, version: i32) -> bool {
                self.0.set_compatible_version_number(version)
            }
        }
        impl WebSqlConnection for Connection {
            fn set_error_callback(&self, _callback: Rc<dyn Fn(i32)>) {}
            fn open(&self, _path: &std::path::Path) -> bool {
                true
            }
            fn open_in_memory(&self) -> bool {
                true
            }
            fn raze_if_incompatible(&self, _lowest: i32, _current: i32) -> bool {
                true
            }
            fn meta_table_init(&self, _version: i32, _compatible: i32) -> bool {
                true
            }
            fn get_diagnostic_info(&self, _error: i32, _statement: Option<&str>) -> String {
                String::new()
            }
            fn has_active_transactions(&self) -> bool {
                false
            }
        }
        let mut db = WebDatabase::new(
            Rc::new(Connection(ModelDatabase::default())),
            WebDatabaseOptions::default(),
            Histograms::default(),
        );
        let added = Box::new(TokenServiceTable::new());
        let address: *const TokenServiceTable = &*added;
        db.add_table(added);
        assert!(std::ptr::eq(address, from_web_database(&mut db)));
    }
}
