// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Tests of the SQLite cookie store, with an in-memory database. The database
//! knows the statements of the store, and nothing else.

use std::cell::{Cell, RefCell};
use std::path::{Path, PathBuf};
use std::rc::Rc;

use super::*;

use net_cookies_s2::cookie_constants::CookieSourceType as Source;

/// The columns of the `cookies` table, in the order of the CREATE statement.
const COLUMNS: [&str; 20] = [
    "creation_utc",
    "host_key",
    "top_frame_site_key",
    "name",
    "value",
    "encrypted_value",
    "path",
    "expires_utc",
    "is_secure",
    "is_httponly",
    "last_access_utc",
    "has_expires",
    "is_persistent",
    "priority",
    "samesite",
    "source_scheme",
    "source_port",
    "last_update_utc",
    "source_type",
    "has_cross_site_ancestor",
];

/// The columns in the order of the SELECT statements of the store.
const SELECT_ORDER: [&str; 20] = [
    "creation_utc",
    "host_key",
    "top_frame_site_key",
    "name",
    "value",
    "path",
    "expires_utc",
    "is_secure",
    "is_httponly",
    "last_access_utc",
    "has_expires",
    "is_persistent",
    "priority",
    "encrypted_value",
    "samesite",
    "source_scheme",
    "source_port",
    "last_update_utc",
    "source_type",
    "has_cross_site_ancestor",
];

fn column_index(name: &str) -> usize {
    COLUMNS
        .iter()
        .position(|column| *column == name)
        .expect("a known column")
}

/// The statements that the store uses.
const KNOWN_STATEMENTS: &[&str] = &[
    SELECT_DISTINCT_HOST_KEYS,
    SELECT_COOKIES_RESTORE,
    SELECT_COOKIES_PERSISTENT_ONLY,
    DELETE_BY_HOST,
    DELETE_BY_TOP_FRAME_SITE_KEY,
    DELETE_COOKIE,
    DELETE_SESSION_COOKIES,
    DELETE_BY_HOST_AND_SECURE,
    SELECT_ROWS_TO_MIGRATE,
    UPDATE_ENCRYPTED_VALUE,
    INSERT_COOKIE,
    UPDATE_ACCESS_TIME,
    CREATE_COOKIES_TABLE,
    CREATE_COOKIES_INDEX,
];

/// The contents of the file: the cookies table and the meta table.
#[derive(Clone, Default)]
struct FileState {
    /// None until the table is created.
    cookies: Option<Vec<Vec<SqlValue>>>,
    /// The version and the compatible version, from the meta table.
    version: Option<(i32, i32)>,
}

type SharedFile = Rc<RefCell<FileState>>;

/// An in-memory `sql::Database` on a shared file. A transaction is a copy of the
/// file that a rollback puts back.
struct FakeDb {
    file: SharedFile,
    open: Cell<bool>,
    depth: Cell<u32>,
    snapshot: RefCell<Option<FileState>>,
}

impl FakeDb {
    fn new(file: SharedFile) -> Self {
        Self {
            file,
            open: Cell::new(true),
            depth: Cell::new(0),
            snapshot: RefCell::new(None),
        }
    }

    fn is_known(sql: &str) -> bool {
        KNOWN_STATEMENTS.contains(&sql)
    }

    /// The cells of `row` that `names` select, in that order.
    fn project(row: &[SqlValue], names: &[&str]) -> Vec<SqlValue> {
        names
            .iter()
            .map(|name| row[column_index(name)].clone())
            .collect()
    }
}

impl Database for FakeDb {
    fn is_open(&self) -> bool {
        self.open.get()
    }

    fn execute(&self, sql: &str) -> bool {
        let mut file = self.file.borrow_mut();
        match sql {
            CREATE_COOKIES_TABLE => {
                if file.cookies.is_some() {
                    return false;
                }
                file.cookies = Some(Vec::new());
                true
            }
            CREATE_COOKIES_INDEX => file.cookies.is_some(),
            DELETE_SESSION_COOKIES => match file.cookies.as_mut() {
                Some(rows) => {
                    rows.retain(|row| row[column_index("is_persistent")].as_i64() == 1);
                    true
                }
                None => false,
            },
            _ => false,
        }
    }

    fn is_valid(&self, sql: &str) -> bool {
        Self::is_known(sql)
    }

    fn run(&self, sql: &str, parameters: &[SqlValue]) -> bool {
        let mut file = self.file.borrow_mut();
        let Some(rows) = file.cookies.as_mut() else {
            return false;
        };
        let p = |index: usize| parameters[index].clone();
        // Matches a row by the key of the cookie: name, host, top frame site key,
        // path, source scheme, source port and cross-site ancestor.
        let key_matches = |row: &Vec<SqlValue>, first: usize| {
            row[column_index("name")] == p(first)
                && row[column_index("host_key")] == p(first + 1)
                && row[column_index("top_frame_site_key")] == p(first + 2)
                && row[column_index("path")] == p(first + 3)
                && row[column_index("source_scheme")] == p(first + 4)
                && row[column_index("source_port")] == p(first + 5)
                && row[column_index("has_cross_site_ancestor")] == p(first + 6)
        };
        match sql {
            INSERT_COOKIE => {
                let unique = |row: &Vec<SqlValue>| {
                    row[column_index("host_key")] == p(1)
                        && row[column_index("top_frame_site_key")] == p(2)
                        && row[column_index("has_cross_site_ancestor")] == p(19)
                        && row[column_index("name")] == p(3)
                        && row[column_index("path")] == p(6)
                        && row[column_index("source_scheme")] == p(15)
                        && row[column_index("source_port")] == p(16)
                };
                if rows.iter().any(unique) {
                    return false;
                }
                rows.push(parameters.to_vec());
                true
            }
            UPDATE_ACCESS_TIME => {
                for row in rows.iter_mut() {
                    if key_matches(row, 1) {
                        row[column_index("last_access_utc")] = p(0);
                    }
                }
                true
            }
            DELETE_COOKIE => {
                rows.retain(|row| !key_matches(row, 0));
                true
            }
            DELETE_BY_HOST => {
                rows.retain(|row| row[column_index("host_key")] != p(0));
                true
            }
            DELETE_BY_TOP_FRAME_SITE_KEY => {
                rows.retain(|row| row[column_index("top_frame_site_key")] != p(0));
                true
            }
            DELETE_BY_HOST_AND_SECURE => {
                rows.retain(|row| {
                    row[column_index("host_key")] != p(0) || row[column_index("is_secure")] != p(1)
                });
                true
            }
            UPDATE_ENCRYPTED_VALUE => {
                let rowid = p(2).as_i64();
                for (index, row) in rows.iter_mut().enumerate() {
                    if (index as i64 + 1) == rowid {
                        row[column_index("encrypted_value")] = p(0);
                        row[column_index("value")] = p(1);
                    }
                }
                true
            }
            _ => false,
        }
    }

    fn query(
        &self,
        sql: &str,
        parameters: &[SqlValue],
        row: &mut dyn FnMut(&[SqlValue]) -> bool,
    ) -> bool {
        let file = self.file.borrow();
        let Some(rows) = file.cookies.as_ref() else {
            return false;
        };
        let rows: Vec<Vec<SqlValue>> = match sql {
            SELECT_DISTINCT_HOST_KEYS => {
                let mut hosts: Vec<SqlValue> = Vec::new();
                for stored in rows {
                    let host = stored[column_index("host_key")].clone();
                    if !hosts.contains(&host) {
                        hosts.push(host);
                    }
                }
                hosts.into_iter().map(|host| vec![host]).collect()
            }
            SELECT_COOKIES_RESTORE | SELECT_COOKIES_PERSISTENT_ONLY => {
                let persistent_only = sql == SELECT_COOKIES_PERSISTENT_ONLY;
                rows.iter()
                    .filter(|stored| {
                        stored[column_index("host_key")] == parameters[0]
                            && (!persistent_only
                                || stored[column_index("is_persistent")].as_i64() == 1)
                    })
                    .map(|stored| Self::project(stored, &SELECT_ORDER))
                    .collect()
            }
            SELECT_ROWS_TO_MIGRATE => rows
                .iter()
                .enumerate()
                .map(|(index, stored)| {
                    vec![
                        SqlValue::Integer(index as i64 + 1),
                        stored[column_index("host_key")].clone(),
                        stored[column_index("encrypted_value")].clone(),
                        stored[column_index("value")].clone(),
                    ]
                })
                .collect(),
            _ => return false,
        };
        for result in &rows {
            if !row(result) {
                break;
            }
        }
        true
    }

    fn does_table_exist(&self, name: &str) -> bool {
        name == "cookies" && self.file.borrow().cookies.is_some()
    }

    fn does_column_exist(&self, _table: &str, _column: &str) -> bool {
        false
    }

    fn last_change_count(&self) -> i64 {
        0
    }

    fn begin_transaction(&self) -> bool {
        if self.depth.get() == 0 {
            *self.snapshot.borrow_mut() = Some(self.file.borrow().clone());
        }
        self.depth.set(self.depth.get() + 1);
        true
    }

    fn commit_transaction(&self) -> bool {
        self.depth.set(self.depth.get().saturating_sub(1));
        if self.depth.get() == 0 {
            *self.snapshot.borrow_mut() = None;
        }
        true
    }

    fn rollback_transaction(&self) {
        if let Some(snapshot) = self.snapshot.borrow_mut().take() {
            *self.file.borrow_mut() = snapshot;
        }
        self.depth.set(0);
    }

    fn raze_and_poison(&self) -> bool {
        *self.file.borrow_mut() = FileState::default();
        self.open.set(false);
        true
    }

    fn close(&self) {
        self.open.set(false);
    }

    fn version_number(&self) -> i32 {
        self.file.borrow().version.map_or(0, |version| version.0)
    }

    fn set_version_number(&self, version: i32) -> bool {
        self.file.borrow_mut().version.get_or_insert((0, 0)).0 = version;
        true
    }

    fn compatible_version_number(&self) -> i32 {
        self.file.borrow().version.map_or(0, |version| version.1)
    }

    fn set_compatible_version_number(&self, version: i32) -> bool {
        self.file.borrow_mut().version.get_or_insert((0, 0)).1 = version;
        true
    }
}

/// The platform: the file, the clock and the key of a domain.
struct FakeEnv {
    file: SharedFile,
    /// The time since [`now`].
    elapsed: Rc<std::cell::Cell<TimeDelta>>,
}

impl CookieStoreEnvironment for FakeEnv {
    fn open_database(&self, _path: &Path, _enable: bool) -> Option<Box<dyn Database>> {
        Some(Box::new(FakeDb::new(Rc::clone(&self.file))))
    }

    fn path_exists(&self, _path: &Path) -> bool {
        let file = self.file.borrow();
        file.cookies.is_some() || file.version.is_some()
    }

    fn create_directory(&self, _path: &Path) -> bool {
        true
    }

    fn delete_database(&self, _path: &Path) -> bool {
        *self.file.borrow_mut() = FileState::default();
        true
    }

    fn now(&self) -> Time {
        now() + self.elapsed.get()
    }

    fn get_key(&self, domain: &str) -> String {
        let labels: Vec<&str> = domain.rsplit('.').take(2).collect();
        labels.iter().rev().copied().collect::<Vec<_>>().join(".")
    }

    fn cookie_origin_is_valid(&self, host: &str, _secure: bool) -> bool {
        !host.is_empty()
    }

    fn canonical_cookie_from_storage(&self, data: CookieData) -> Option<CanonicalCookie> {
        if data.name == "bad" {
            None
        } else {
            Some(from_data(&data))
        }
    }

    fn partition_key_from_storage(
        &self,
        top_frame_site_key: &str,
        _has_cross_site_ancestor: bool,
    ) -> Result<Option<CookiePartitionKey>, String> {
        if top_frame_site_key == "bad-key" {
            Err("bad key".to_string())
        } else {
            Ok(None)
        }
    }

    fn serialize_partition_key(
        &self,
        _key: Option<&CookiePartitionKey>,
    ) -> Result<SerializedPartitionKey, String> {
        Ok(SerializedPartitionKey {
            top_level_site: String::new(),
            has_cross_site_ancestor: false,
        })
    }

    fn sha256(&self, data: &[u8]) -> Vec<u8> {
        // A test digest: four bytes, mixed from the input. The real one is supplied
        // by the caller.
        let mut digest = vec![0u8; 4];
        for (index, byte) in data.iter().enumerate() {
            digest[index % 4] ^= byte;
        }
        digest
    }
}

/// A crypto delegate that prefixes `enc:`. Its init runs at once.
struct FakeCrypto;

impl CookieCryptoDelegate for FakeCrypto {
    fn init(&mut self, callback: Box<dyn FnOnce()>) {
        callback();
    }

    fn encrypt_string(&mut self, plaintext: &[u8], ciphertext: &mut Vec<u8>) -> bool {
        ciphertext.clear();
        ciphertext.extend_from_slice(b"enc:");
        ciphertext.extend_from_slice(plaintext);
        true
    }

    fn decrypt_string(&mut self, ciphertext: &[u8], plaintext: &mut Vec<u8>) -> bool {
        match ciphertext.strip_prefix(b"enc:") {
            Some(rest) => {
                plaintext.clear();
                plaintext.extend_from_slice(rest);
                true
            }
            None => false,
        }
    }
}

/// The init callbacks that a `DeferredCrypto` has been given.
type InitCallbacks = Rc<RefCell<Vec<Box<dyn FnOnce()>>>>;

/// A crypto delegate whose init callback runs only when the test says so.
struct DeferredCrypto {
    callbacks: InitCallbacks,
}

impl CookieCryptoDelegate for DeferredCrypto {
    fn init(&mut self, callback: Box<dyn FnOnce()>) {
        self.callbacks.borrow_mut().push(callback);
    }

    fn encrypt_string(&mut self, plaintext: &[u8], ciphertext: &mut Vec<u8>) -> bool {
        FakeCrypto.encrypt_string(plaintext, ciphertext)
    }

    fn decrypt_string(&mut self, ciphertext: &[u8], plaintext: &mut Vec<u8>) -> bool {
        FakeCrypto.decrypt_string(ciphertext, plaintext)
    }
}

fn now() -> Time {
    Time::from_time_t(1_700_000_000)
}

fn new_file() -> SharedFile {
    Rc::new(RefCell::new(FileState::default()))
}

fn options(restore: bool) -> SqliteStoreOptions {
    SqliteStoreOptions {
        restore_old_session_cookies: restore,
        ..Default::default()
    }
}

fn make_store<'a>(
    file: &SharedFile,
    options: SqliteStoreOptions,
    crypto: Option<Box<dyn CookieCryptoDelegate>>,
    histograms: &Histograms,
) -> SQLitePersistentCookieStore<'a> {
    make_store_with_clock(file, options, crypto, histograms, &Rc::default())
}

fn make_store_with_clock<'a>(
    file: &SharedFile,
    options: SqliteStoreOptions,
    crypto: Option<Box<dyn CookieCryptoDelegate>>,
    histograms: &Histograms,
    elapsed: &Rc<std::cell::Cell<TimeDelta>>,
) -> SQLitePersistentCookieStore<'a> {
    SQLitePersistentCookieStore::new(
        PathBuf::from("/profile/Cookies"),
        options,
        crypto,
        Rc::new(FakeEnv {
            file: Rc::clone(file),
            elapsed: Rc::clone(elapsed),
        }),
        histograms.clone(),
    )
}

fn from_data(d: &CookieData) -> CanonicalCookie {
    CanonicalCookie::create_unsafe_cookie_for_testing(
        &d.name,
        &String::from_utf8_lossy(&d.value),
        &d.domain,
        &d.path,
        d.creation,
        d.expiration,
        d.last_access,
        d.last_update,
        d.secure,
        d.http_only,
        d.same_site,
        d.priority,
        d.source_type,
        d.partition_key.clone(),
        d.source_scheme,
        d.source_port,
    )
}

/// A persistent cookie, or a session cookie if `persistent` is false.
fn cookie(name: &str, domain: &str, value: &str, persistent: bool) -> CanonicalCookie {
    let expiration = if persistent {
        now() + TimeDelta::from_days(1)
    } else {
        Time::from_origin(TimeDelta::from_micros(0))
    };
    from_data(&CookieData {
        name: name.to_string(),
        value: value.as_bytes().to_vec(),
        domain: domain.to_string(),
        path: "/".to_string(),
        creation: now(),
        expiration,
        last_access: now(),
        last_update: now(),
        secure: false,
        http_only: false,
        same_site: CookieSameSite::Unspecified,
        priority: CookiePriority::Medium,
        partition_key: None,
        source_scheme: CookieSourceScheme::Unset,
        source_port: 443,
        source_type: Source::HTTP,
    })
}

/// A row of the table, as SQLite gives it to `INSERT`.
fn raw_row(name: &str, host: &str, top_frame_site_key: &str, persistent: bool) -> Vec<SqlValue> {
    let mut row = vec![SqlValue::Null; COLUMNS.len()];
    let set = |row: &mut Vec<SqlValue>, column: &str, value: SqlValue| {
        row[column_index(column)] = value;
    };
    set(&mut row, "creation_utc", sql_time(now()));
    set(&mut row, "host_key", SqlValue::Text(host.to_string()));
    set(
        &mut row,
        "top_frame_site_key",
        SqlValue::Text(top_frame_site_key.to_string()),
    );
    set(&mut row, "name", SqlValue::Text(name.to_string()));
    set(&mut row, "value", SqlValue::Text("raw".to_string()));
    set(&mut row, "encrypted_value", SqlValue::Blob(Vec::new()));
    set(&mut row, "path", SqlValue::Text("/".to_string()));
    set(&mut row, "expires_utc", sql_time(now()));
    set(&mut row, "is_secure", sql_bool(false));
    set(&mut row, "is_httponly", sql_bool(false));
    set(&mut row, "last_access_utc", sql_time(now()));
    set(&mut row, "has_expires", sql_bool(persistent));
    set(&mut row, "is_persistent", sql_bool(persistent));
    set(&mut row, "priority", sql_int(1));
    set(&mut row, "samesite", sql_int(-1));
    set(&mut row, "source_scheme", sql_int(0));
    set(&mut row, "source_port", sql_int(443));
    set(&mut row, "last_update_utc", sql_time(now()));
    set(&mut row, "source_type", sql_int(3));
    set(&mut row, "has_cross_site_ancestor", sql_bool(false));
    row
}

/// Loads everything, and returns the cookies that the store gave.
fn load_all(store: &mut SQLitePersistentCookieStore<'_>) -> Vec<CanonicalCookie> {
    let loaded: Rc<RefCell<Option<Vec<CanonicalCookie>>>> = Rc::new(RefCell::new(None));
    let sink = Rc::clone(&loaded);
    store.load(
        Box::new(move |cookies| *sink.borrow_mut() = Some(cookies)),
        NetLogWithSource::default(),
    );
    let result = loaded.borrow_mut().take();
    result.expect("the load completed")
}

fn load_key(store: &mut SQLitePersistentCookieStore<'_>, key: &str) -> Vec<CanonicalCookie> {
    let loaded: Rc<RefCell<Option<Vec<CanonicalCookie>>>> = Rc::new(RefCell::new(None));
    let sink = Rc::clone(&loaded);
    store.load_cookies_for_key(
        key,
        Box::new(move |cookies| *sink.borrow_mut() = Some(cookies)),
    );
    let result = loaded.borrow_mut().take();
    result.expect("the load completed")
}

fn rows(file: &SharedFile) -> Vec<Vec<SqlValue>> {
    file.borrow().cookies.clone().unwrap_or_default()
}

fn names_and_values(cookies: &[CanonicalCookie]) -> Vec<(String, String)> {
    let mut pairs: Vec<(String, String)> = cookies
        .iter()
        .map(|cookie| (cookie.name().to_string(), cookie.value().to_string()))
        .collect();
    pairs.sort();
    pairs
}

#[test]
fn load_of_an_empty_database_gives_no_cookies_and_creates_the_schema() {
    let file = new_file();
    let histograms = Histograms::default();
    let mut store = make_store(&file, options(true), None, &histograms);

    assert!(load_all(&mut store).is_empty());
    assert!(store.is_backend_initialized_for_testing());
    assert_eq!(file.borrow().version, Some((24, 24)));
    assert!(file.borrow().cookies.is_some());
    assert!(histograms.samples("Cookie.LoadProblem").is_empty());
}

#[test]
fn added_cookies_are_written_on_flush_and_loaded_by_a_new_store() {
    let file = new_file();
    let histograms = Histograms::default();
    {
        let mut store = make_store(&file, options(true), None, &histograms);
        assert!(load_all(&mut store).is_empty());
        store.add_cookie(&cookie("a", "example.com", "1", true));
        assert_eq!(store.get_queue_length_for_testing(), 1);
        store.flush(None);
        assert_eq!(store.get_queue_length_for_testing(), 0);
    }
    assert_eq!(rows(&file).len(), 1);

    let mut store = make_store(&file, options(true), None, &histograms);
    let loaded = load_all(&mut store);
    assert_eq!(
        names_and_values(&loaded),
        vec![("a".to_string(), "1".to_string())]
    );
}

#[test]
fn delete_replaces_the_pending_add_of_the_same_cookie() {
    let file = new_file();
    let histograms = Histograms::default();
    let mut store = make_store(&file, options(true), None, &histograms);
    load_all(&mut store);

    let cc = cookie("a", "example.com", "1", true);
    store.add_cookie(&cc);
    store.delete_cookie(&cc);
    // A delete makes the earlier add irrelevant, so only the delete is queued.
    assert_eq!(store.get_queue_length_for_testing(), 1);
    store.flush(None);
    assert!(rows(&file).is_empty());
}

#[test]
fn two_access_time_updates_in_a_row_keep_only_the_last() {
    let file = new_file();
    let histograms = Histograms::default();
    let mut store = make_store(&file, options(true), None, &histograms);
    load_all(&mut store);

    let mut cc = cookie("a", "example.com", "1", true);
    store.add_cookie(&cc);
    cc.set_last_access_date(now() + TimeDelta::from_secs(10));
    store.update_cookie_access_time(&cc);
    cc.set_last_access_date(now() + TimeDelta::from_secs(20));
    store.update_cookie_access_time(&cc);
    assert_eq!(store.get_queue_length_for_testing(), 2);

    store.flush(None);
    let stored = rows(&file);
    assert_eq!(stored.len(), 1);
    assert_eq!(
        stored[0][column_index("last_access_utc")],
        sql_time(now() + TimeDelta::from_secs(20))
    );
}

#[test]
fn the_batch_is_written_when_it_reaches_512_operations() {
    let file = new_file();
    let histograms = Histograms::default();
    let mut store = make_store(&file, options(true), None, &histograms);
    load_all(&mut store);

    for index in 0..511 {
        store.add_cookie(&cookie(&format!("c{index}"), "example.com", "v", true));
    }
    assert_eq!(store.get_queue_length_for_testing(), 511);
    assert!(rows(&file).is_empty());

    store.add_cookie(&cookie("c511", "example.com", "v", true));
    assert_eq!(store.get_queue_length_for_testing(), 0);
    assert_eq!(rows(&file).len(), 512);
}

#[test]
fn commit_if_due_waits_for_the_thirty_second_timer() {
    let file = new_file();
    let histograms = Histograms::default();
    let clock = Rc::new(std::cell::Cell::new(TimeDelta::from_secs(0)));
    let mut store = make_store_with_clock(&file, options(true), None, &histograms, &clock);
    load_all(&mut store);

    // The timer of the batch starts at the first operation.
    store.add_cookie(&cookie("a", "example.com", "1", true));
    clock.set(TimeDelta::from_secs(29));
    store.commit_if_due();
    assert_eq!(store.get_queue_length_for_testing(), 1);
    clock.set(TimeDelta::from_secs(30));
    store.commit_if_due();
    assert_eq!(store.get_queue_length_for_testing(), 0);
    assert_eq!(rows(&file).len(), 1);
}

#[test]
fn an_early_commit_does_not_stop_the_timer_that_runs() {
    let file = new_file();
    let histograms = Histograms::default();
    let clock = Rc::new(std::cell::Cell::new(TimeDelta::from_secs(0)));
    let mut store = make_store_with_clock(&file, options(true), None, &histograms, &clock);
    load_all(&mut store);

    store.add_cookie(&cookie("a", "example.com", "1", true));
    store.flush(None);
    clock.set(TimeDelta::from_secs(20));
    store.add_cookie(&cookie("b", "example.com", "1", true));
    assert_eq!(rows(&file).len(), 1);
    // The timer of the first batch is due, and commits the second one.
    clock.set(TimeDelta::from_secs(30));
    store.commit_if_due();
    assert_eq!(store.get_queue_length_for_testing(), 0);
    assert_eq!(rows(&file).len(), 2);
}

#[test]
fn a_non_canonical_row_is_deleted_when_it_is_loaded() {
    let file = new_file();
    let histograms = Histograms::default();
    {
        let mut store = make_store(&file, options(true), None, &histograms);
        load_all(&mut store);
        store.add_cookie(&cookie("bad", "example.com", "1", true));
        store.add_cookie(&cookie("good", "example.com", "2", true));
        store.flush(None);
    }
    let mut store = make_store(&file, options(true), None, &histograms);
    let loaded = load_all(&mut store);

    assert_eq!(
        names_and_values(&loaded),
        vec![("good".to_string(), "2".to_string())]
    );
    assert_eq!(rows(&file).len(), 1);
    assert_eq!(
        histograms.samples("Cookie.LoadProblem"),
        vec![CookieLoadProblem::NotCanonical as i64]
    );
}

#[test]
fn a_row_with_a_bad_partition_key_deletes_its_top_frame_site_key() {
    let file = new_file();
    file.borrow_mut().cookies = Some(vec![
        raw_row("a", "example.com", "bad-key", true),
        raw_row("b", "example.com", "", true),
    ]);
    file.borrow_mut().version = Some((24, 24));
    let histograms = Histograms::default();
    let mut store = make_store(&file, options(true), None, &histograms);

    let loaded = load_all(&mut store);
    assert_eq!(
        names_and_values(&loaded),
        vec![("b".to_string(), "raw".to_string())]
    );
    assert_eq!(rows(&file).len(), 1);
    assert!(histograms.samples("Cookie.LoadProblem").is_empty());
}

#[test]
fn session_cookies_are_deleted_on_startup_unless_they_are_restored() {
    let file = new_file();
    file.borrow_mut().cookies = Some(vec![
        raw_row("session", "example.com", "", false),
        raw_row("kept", "example.com", "", true),
    ]);
    file.borrow_mut().version = Some((24, 24));
    let histograms = Histograms::default();

    let mut restoring = make_store(&file, options(true), None, &histograms);
    assert_eq!(load_all(&mut restoring).len(), 2);

    let mut not_restoring = make_store(&file, options(false), None, &histograms);
    let loaded = load_all(&mut not_restoring);
    assert_eq!(
        names_and_values(&loaded),
        vec![("kept".to_string(), "raw".to_string())]
    );
}

#[test]
fn keyed_load_gives_only_the_cookies_of_that_key() {
    let file = new_file();
    let histograms = Histograms::default();
    {
        let mut store = make_store(&file, options(true), None, &histograms);
        load_all(&mut store);
        store.add_cookie(&cookie("a", "a.example.com", "1", true));
        store.add_cookie(&cookie("b", "b.other.org", "2", true));
        store.flush(None);
    }
    let mut store = make_store(&file, options(true), None, &histograms);
    let loaded = load_key(&mut store, "example.com");
    assert_eq!(
        names_and_values(&loaded),
        vec![("a".to_string(), "1".to_string())]
    );
}

#[test]
fn delete_all_in_list_removes_the_cookies_of_an_origin() {
    let file = new_file();
    let histograms = Histograms::default();
    let mut store = make_store(&file, options(true), None, &histograms);
    load_all(&mut store);
    store.add_cookie(&cookie("a", "a.test", "1", true));
    store.add_cookie(&cookie("b", "b.test", "2", true));
    store.flush(None);

    store.delete_all_in_list(&[("a.test".to_string(), false)], &[]);
    let remaining: Vec<String> = rows(&file)
        .iter()
        .map(|row| row[column_index("host_key")].as_str().to_string())
        .collect();
    assert_eq!(remaining, vec!["b.test".to_string()]);
}

#[test]
fn encrypted_values_round_trip_and_are_not_stored_in_plain_text() {
    let file = new_file();
    let histograms = Histograms::default();
    {
        let mut store = make_store(
            &file,
            options(true),
            Some(Box::new(FakeCrypto)),
            &histograms,
        );
        load_all(&mut store);
        store.add_cookie(&cookie("a", "example.com", "secret", true));
        store.flush(None);
    }
    let stored = rows(&file);
    assert_eq!(
        stored[0][column_index("value")],
        SqlValue::Text(String::new())
    );
    assert!(matches!(
        &stored[0][column_index("encrypted_value")],
        SqlValue::Blob(bytes) if bytes.starts_with(b"enc:")
    ));

    let mut store = make_store(
        &file,
        options(true),
        Some(Box::new(FakeCrypto)),
        &histograms,
    );
    let loaded = load_all(&mut store);
    assert_eq!(
        names_and_values(&loaded),
        vec![("a".to_string(), "secret".to_string())]
    );
    // Only the second load found a row.
    assert_eq!(
        histograms.samples("Cookie.EncryptedAndPlaintextValues"),
        vec![0]
    );
}

#[test]
fn a_version_23_database_is_encrypted_when_crypto_is_available() {
    let file = new_file();
    file.borrow_mut().cookies = Some(vec![raw_row("a", "example.com", "", true)]);
    file.borrow_mut().version = Some((23, 23));
    let histograms = Histograms::default();
    let mut store = make_store(
        &file,
        options(true),
        Some(Box::new(FakeCrypto)),
        &histograms,
    );

    let loaded = load_all(&mut store);
    assert_eq!(
        names_and_values(&loaded),
        vec![("a".to_string(), "raw".to_string())]
    );
    assert_eq!(file.borrow().version, Some((24, 24)));
    let stored = rows(&file);
    assert_eq!(
        stored[0][column_index("value")],
        SqlValue::Text(String::new())
    );
    assert!(matches!(
        &stored[0][column_index("encrypted_value")],
        SqlValue::Blob(bytes) if bytes.starts_with(b"enc:")
    ));
    assert_eq!(
        histograms
            .samples("Cookie.TimeDatabaseMigrationToV24")
            .len(),
        1
    );
}

#[test]
fn a_database_that_is_too_new_is_not_opened() {
    let file = new_file();
    file.borrow_mut().version = Some((25, 25));
    let histograms = Histograms::default();
    let mut store = make_store(&file, options(true), None, &histograms);

    assert!(load_all(&mut store).is_empty());
    assert!(!store.is_backend_initialized_for_testing());
    assert_eq!(
        histograms.samples("Cookie.LoadProblem"),
        vec![CookieLoadProblem::OpenDb as i64]
    );
}

#[test]
fn early_init_with_check_disk_does_not_create_a_missing_database() {
    let file = new_file();
    let histograms = Histograms::default();
    let early = SqliteStoreOptions {
        early_init: true,
        early_init_check_disk: true,
        ..options(true)
    };
    let store = make_store(&file, early, None, &histograms);

    assert!(!store.is_backend_initialized_for_testing());
    assert_eq!(histograms.samples("Cookie.CreateDatabaseEarly"), vec![0]);
    assert!(file.borrow().cookies.is_none());
}

#[test]
fn a_load_waits_for_the_crypto_delegate_to_be_ready() {
    let file = new_file();
    let histograms = Histograms::default();
    let callbacks = Rc::new(RefCell::new(Vec::new()));
    let crypto = DeferredCrypto {
        callbacks: Rc::clone(&callbacks),
    };
    let mut store = make_store(&file, options(true), Some(Box::new(crypto)), &histograms);

    let loaded: Rc<RefCell<Option<Vec<CanonicalCookie>>>> = Rc::new(RefCell::new(None));
    let sink = Rc::clone(&loaded);
    store.load(
        Box::new(move |cookies| *sink.borrow_mut() = Some(cookies)),
        NetLogWithSource::default(),
    );
    assert!(loaded.borrow().is_none());

    let init_callbacks: Vec<Box<dyn FnOnce()>> = callbacks.borrow_mut().drain(..).collect();
    for callback in init_callbacks {
        callback();
    }
    store.crypto_init_completed();
    assert_eq!(loaded.borrow().as_ref().map(Vec::len), Some(0));
}

#[test]
fn a_flush_callback_runs_after_the_batch_is_written() {
    let file = new_file();
    let histograms = Histograms::default();
    let mut store = make_store(&file, options(true), None, &histograms);
    load_all(&mut store);
    store.add_cookie(&cookie("a", "example.com", "1", true));

    let file_for_callback = Rc::clone(&file);
    let seen = Rc::new(Cell::new(0usize));
    let seen_in_callback = Rc::clone(&seen);
    store.flush(Some(Box::new(move || {
        seen_in_callback.set(
            file_for_callback
                .borrow()
                .cookies
                .as_ref()
                .map_or(0, Vec::len),
        );
    })));
    assert_eq!(seen.get(), 1);
}

#[test]
fn histogram_cookie_age_records_session_and_persistent_ages() {
    let histograms = Histograms::default();
    // A session cookie, last updated 30 hours ago: within one week.
    let session = cookie("s", "example.com", "1", false);
    histogram_cookie_age(&session, now() + TimeDelta::from_hours(30), &histograms);
    assert_eq!(
        histograms.samples("Cookie.SessionAgeSinceLastUpdateInHoursLTEOneWeek"),
        vec![30]
    );
}

#[test]
fn problem_values_are_the_histogram_values() {
    assert_eq!(CookieLoadProblem::DecryptFailed as i64, 0);
    assert_eq!(CookieLoadProblem::NotCanonical as i64, 2);
    assert_eq!(CookieLoadProblem::MAX_VALUE as i64, 8);
    assert_eq!(CookieCommitProblem::EncryptFailed as i64, 0);
    assert_eq!(CookieCommitProblem::MAX_VALUE as i64, 4);
}

#[test]
fn the_database_mappings_keep_the_stored_numbers() {
    assert_eq!(
        cookie_priority_to_db_cookie_priority(CookiePriority::High) as i32,
        2
    );
    assert_eq!(
        cookie_same_site_to_db_cookie_same_site(CookieSameSite::Unspecified) as i32,
        -1
    );
    assert_eq!(
        db_cookie_same_site_to_cookie_same_site(DbCookieSameSite::Extended),
        CookieSameSite::Unspecified
    );
    assert_eq!(
        db_cookie_source_type_to_cookie_source_type(DbCookieSourceType::Unknown),
        Source::Other
    );
    assert_eq!(db_to_cookie_source_scheme(7), CookieSourceScheme::Unset);
    assert_eq!(db_to_cookie_source_scheme(2), CookieSourceScheme::Secure);
    assert_eq!(
        get_cookie_store_background_sequence_priority(),
        TaskPriority::UserBlocking
    );
}

#[test]
fn keyed_load_params_hide_the_key_without_sensitive_capture() {
    assert!(cookie_keyed_load_net_log_params("a.test", NetLogCaptureMode::Default).is_empty());
    assert!(
        cookie_keyed_load_net_log_params("a.test", NetLogCaptureMode::HeavilyRedacted).is_empty()
    );
    let params = cookie_keyed_load_net_log_params("a.test", NetLogCaptureMode::IncludeSensitive);
    assert_eq!(
        params.get("key"),
        Some(&Value::String("a.test".to_string()))
    );
}

#[test]
fn problems_are_recorded_in_their_histograms() {
    let histograms = Histograms::default();
    record_cookie_load_problem(&histograms, CookieLoadProblem::HashFailed);
    record_cookie_commit_problem(&histograms, CookieCommitProblem::Delete);
    assert_eq!(histograms.samples("Cookie.LoadProblem"), vec![6]);
    assert_eq!(histograms.samples("Cookie.CommitProblem"), vec![3]);
}
