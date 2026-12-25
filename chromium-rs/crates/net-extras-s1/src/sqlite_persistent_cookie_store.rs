// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `net/extras/sqlite/sqlite_persistent_cookie_store.h` and `.cc`.
//!
//! [`SQLitePersistentCookieStore`] keeps cookies in an SQLite database, and
//! [`Backend`] does the work on the database. The C++ runs the database on a
//! background sequence and posts the results back. Here everything runs in the
//! calling thread, in the order the C++ tasks would run. Writes are batched, and
//! the batch is committed when it reaches 512 operations, or when the caller
//! calls [`SQLitePersistentCookieStore::commit_if_due`] after 30 seconds. The
//! callbacks run before the call that completes the load returns, unless the
//! crypto delegate is not ready yet. Then they run from
//! [`SQLitePersistentCookieStore::crypto_init_completed`].
//!
//! Only `sql::Database` is in the trait [`third_party_api::sql::Database`].
//! `CanonicalCookie::FromStorage`, `CookiePartitionKey::FromStorage`,
//! `CookiePartitionKey::Serialize`, `CookieMonster::GetKey`, the cookie origin
//! URL, SHA-256 and the clock come from [`CookieStoreEnvironment`], which the
//! caller supplies.

use std::cell::Cell;
use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};
use std::rc::Rc;

use chromium_base::metrics::Histograms;
use chromium_base::time::{Time, TimeDelta};
use chromium_base::value::{Dict, Value};
use net_base_s3::features::TaskPriority;
use net_cookies_s1::canonical_cookie::CanonicalCookie;
use net_cookies_s2::cookie_constants::{
    CookiePriority, CookieSameSite, CookieSourceScheme, CookieSourceType,
};
use net_cookies_s2::cookie_partition_key::CookiePartitionKey;
use net_log_s1::net_log_capture_mode::{net_log_capture_includes_sensitive, NetLogCaptureMode};
use net_log_s1::net_log_event_type::{NetLogEventPhase, NetLogEventType};
use third_party_api::sql::{Database, Value as SqlValue};

use crate::cookie_crypto_delegate::CookieCryptoDelegate;
use crate::net_log_with_source::NetLogWithSource;

/// The values of one row of the table: the arguments of
/// `CanonicalCookie::FromStorage`.
#[derive(Clone, Debug)]
pub struct CookieData {
    pub name: String,
    /// The bytes of the value, which need not be UTF-8.
    pub value: Vec<u8>,
    pub domain: String,
    pub path: String,
    pub creation: Time,
    pub expiration: Time,
    pub last_access: Time,
    pub last_update: Time,
    pub secure: bool,
    pub http_only: bool,
    pub same_site: CookieSameSite,
    pub priority: CookiePriority,
    pub partition_key: Option<CookiePartitionKey>,
    pub source_scheme: CookieSourceScheme,
    pub source_port: i32,
    pub source_type: CookieSourceType,
}

/// `CookieKeyedLoadNetLogParams`. The key is logged only when the capture mode
/// includes sensitive data.
pub fn cookie_keyed_load_net_log_params(key: &str, capture_mode: NetLogCaptureMode) -> Dict {
    let mut dict = Dict::new();
    if !net_log_capture_includes_sensitive(capture_mode) {
        return dict;
    }
    dict.insert("key".to_string(), Value::String(key.to_string()));
    dict
}

/// The problems when loading cookies, for the `Cookie.LoadProblem` histogram.
/// Their values must not change, and new ones go at the end.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CookieLoadProblem {
    /// Entry decryption failed.
    DecryptFailed = 0,
    // Value 1 was `COOKIE_LOAD_PROBLEM_DECRYPT_TIMEOUT`, deprecated in 03/2021.
    /// Cookie canonical form check failed.
    NotCanonical = 2,
    /// Could not open or initialize the database.
    OpenDb = 3,
    /// Attempt to delete broken (and related) rows failed.
    RecoveryFailed = 4,
    /// Attempt to delete cookies with matching top_frame_site_keys failed.
    DeleteCookiePartitionFailed = 5,
    /// Hash verification of an encrypted value failed.
    HashFailed = 6,
    /// The cookie was encrypted, but no crypto delegate was passed.
    NoCrypto = 7,
    /// The cookie had values in both the plaintext and encrypted fields.
    ValuesExistInBothEncryptedAndPlaintext = 8,
}

impl CookieLoadProblem {
    /// `kMaxValue`.
    pub const MAX_VALUE: Self = Self::ValuesExistInBothEncryptedAndPlaintext;
}

/// The problems when committing cookies, for the `Cookie.CommitProblem`
/// histogram. Their values must not change, and new ones go at the end.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CookieCommitProblem {
    /// Entry encryption failed.
    EncryptFailed = 0,
    /// Adding a cookie to the database failed.
    Add = 1,
    /// Updating the access time of a cookie failed.
    UpdateAccess = 2,
    /// Deleting a cookie failed.
    Delete = 3,
    /// Committing the transaction failed.
    TransactionCommit = 4,
}

impl CookieCommitProblem {
    /// `kMaxValue`.
    pub const MAX_VALUE: Self = Self::TransactionCommit;
}

/// `RecordCookieLoadProblem`: records `event` in `Cookie.LoadProblem`.
pub fn record_cookie_load_problem(histograms: &Histograms, event: CookieLoadProblem) {
    histograms.record("Cookie.LoadProblem", event as i64);
}

/// `RecordCookieCommitProblem`: records `event` in `Cookie.CommitProblem`.
pub fn record_cookie_commit_problem(histograms: &Histograms, event: CookieCommitProblem) {
    histograms.record("Cookie.CommitProblem", event as i64);
}

const HOURS_IN_ONE_WEEK: i64 = 24 * 7;

/// `HistogramCookieAge`. Records the age in hours of a cookie loaded from the
/// store. `now` is `Time::Now()`.
pub fn histogram_cookie_age(cookie: &CanonicalCookie, now: Time, histograms: &Histograms) {
    if cookie.is_persistent() {
        // We are studying the age of script cookies in active use. This record is
        // split into two histograms to improve resolution.
        if !cookie.last_update_date().is_null() && cookie.source_type() == CookieSourceType::Script
        {
            let hours = (now - cookie.last_update_date()).in_hours();
            if hours > HOURS_IN_ONE_WEEK {
                histograms.record("Cookie.ScriptAgeSinceLastUpdateInHoursGTOneWeek", hours);
            } else {
                histograms.record("Cookie.ScriptAgeSinceLastUpdateInHoursLTEOneWeek", hours);
            }
        }
    } else if !cookie.last_update_date().is_null() {
        // Similar to the above, except this metric tracks time since the cookie was
        // last updated and not just initial creation.
        let hours = (now - cookie.last_update_date()).in_hours();
        if hours > HOURS_IN_ONE_WEEK {
            histograms.record("Cookie.SessionAgeSinceLastUpdateInHoursGTOneWeek", hours);
        } else {
            histograms.record("Cookie.SessionAgeSinceLastUpdateInHoursLTEOneWeek", hours);
        }
    }
}

/// `GetCookieStoreBackgroundSequencePriority`.
pub fn get_cookie_store_background_sequence_priority() -> TaskPriority {
    TaskPriority::UserBlocking
}

/// The values of the `priority` column. The numbers must not change.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(i32)]
enum DbCookiePriority {
    Low = 0,
    Medium = 1,
    High = 2,
}

impl DbCookiePriority {
    fn from_i32(value: i32) -> Option<Self> {
        match value {
            0 => Some(Self::Low),
            1 => Some(Self::Medium),
            2 => Some(Self::High),
            _ => None,
        }
    }
}

/// `CookiePriorityToDBCookiePriority`.
fn cookie_priority_to_db_cookie_priority(value: CookiePriority) -> DbCookiePriority {
    match value {
        CookiePriority::Low => DbCookiePriority::Low,
        CookiePriority::Medium => DbCookiePriority::Medium,
        CookiePriority::High => DbCookiePriority::High,
    }
}

/// `DBCookiePriorityToCookiePriority`.
fn db_cookie_priority_to_cookie_priority(value: DbCookiePriority) -> CookiePriority {
    match value {
        DbCookiePriority::Low => CookiePriority::Low,
        DbCookiePriority::Medium => CookiePriority::Medium,
        DbCookiePriority::High => CookiePriority::High,
    }
}

/// The values of the `samesite` column. The numbers must not change.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(i32)]
enum DbCookieSameSite {
    Unspecified = -1,
    NoRestriction = 0,
    Lax = 1,
    Strict = 2,
    /// Deprecated, mapped to `Unspecified`.
    Extended = 3,
}

impl DbCookieSameSite {
    fn from_i32(value: i32) -> Option<Self> {
        match value {
            -1 => Some(Self::Unspecified),
            0 => Some(Self::NoRestriction),
            1 => Some(Self::Lax),
            2 => Some(Self::Strict),
            3 => Some(Self::Extended),
            _ => None,
        }
    }
}

/// `CookieSameSiteToDBCookieSameSite`.
fn cookie_same_site_to_db_cookie_same_site(value: CookieSameSite) -> DbCookieSameSite {
    match value {
        CookieSameSite::NoRestriction => DbCookieSameSite::NoRestriction,
        CookieSameSite::LaxMode => DbCookieSameSite::Lax,
        CookieSameSite::StrictMode => DbCookieSameSite::Strict,
        CookieSameSite::Unspecified => DbCookieSameSite::Unspecified,
    }
}

/// `DBCookieSameSiteToCookieSameSite`. Out-of-range values give `Unspecified`.
fn db_cookie_same_site_to_cookie_same_site(value: DbCookieSameSite) -> CookieSameSite {
    match value {
        DbCookieSameSite::NoRestriction => CookieSameSite::NoRestriction,
        DbCookieSameSite::Lax => CookieSameSite::LaxMode,
        DbCookieSameSite::Strict => CookieSameSite::StrictMode,
        // SameSite=Extended is deprecated, so we map to UNSPECIFIED.
        DbCookieSameSite::Extended | DbCookieSameSite::Unspecified => CookieSameSite::Unspecified,
    }
}

/// The values of the `source_type` column. The numbers must not change.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(i32)]
enum DbCookieSourceType {
    Unknown = 0,
    Http = 1,
    Script = 2,
    Other = 3,
}

impl DbCookieSourceType {
    fn from_i32(value: i32) -> Option<Self> {
        match value {
            0 => Some(Self::Unknown),
            1 => Some(Self::Http),
            2 => Some(Self::Script),
            3 => Some(Self::Other),
            _ => None,
        }
    }
}

/// `CookieSourceTypeToDBCookieSourceType`.
fn cookie_source_type_to_db_cookie_source_type(value: CookieSourceType) -> DbCookieSourceType {
    match value {
        CookieSourceType::HTTP => DbCookieSourceType::Http,
        CookieSourceType::Script => DbCookieSourceType::Script,
        CookieSourceType::Other => DbCookieSourceType::Other,
    }
}

/// `DBCookieSourceTypeToCookieSourceType`. Unknown and out-of-range values give
/// `Other`.
fn db_cookie_source_type_to_cookie_source_type(value: DbCookieSourceType) -> CookieSourceType {
    match value {
        // The Unknown value expires from client databases on its own, so it is
        // still read, as C++ does.
        DbCookieSourceType::Unknown => CookieSourceType::Other,
        DbCookieSourceType::Http => CookieSourceType::HTTP,
        DbCookieSourceType::Script => CookieSourceType::Script,
        DbCookieSourceType::Other => CookieSourceType::Other,
    }
}

/// `DBToCookieSourceScheme`. Out-of-range values give `Unset`.
fn db_to_cookie_source_scheme(value: i32) -> CookieSourceScheme {
    match value {
        1 => CookieSourceScheme::NonSecure,
        2 => CookieSourceScheme::Secure,
        _ => CookieSourceScheme::Unset,
    }
}

// The SQL statements. Each one is the C++ text, with the same pieces joined in
// the same way.

const SELECT_DISTINCT_HOST_KEYS: &str = "SELECT DISTINCT host_key FROM cookies";
const SELECT_COOKIES_RESTORE: &str = concat!(
    "SELECT creation_utc, host_key, top_frame_site_key, name, value, path, ",
    "expires_utc, is_secure, is_httponly, last_access_utc, has_expires, ",
    "is_persistent, priority, encrypted_value, samesite, source_scheme, ",
    "source_port, last_update_utc, source_type, has_cross_site_ancestor ",
    "FROM cookies WHERE host_key = ?"
);
const SELECT_COOKIES_PERSISTENT_ONLY: &str = concat!(
    "SELECT creation_utc, host_key, top_frame_site_key, name, value, path, ",
    "expires_utc, is_secure, is_httponly, last_access_utc, has_expires, ",
    "is_persistent, priority, encrypted_value, samesite, source_scheme, ",
    "source_port, last_update_utc, source_type, has_cross_site_ancestor ",
    "FROM cookies WHERE host_key = ? AND is_persistent = 1"
);
const DELETE_BY_HOST: &str = "DELETE FROM cookies WHERE host_key = ?";
const DELETE_BY_TOP_FRAME_SITE_KEY: &str = "DELETE FROM cookies WHERE top_frame_site_key = ?";
/// Used for both the rows of non-canonical cookies and the cookies of a commit.
const DELETE_COOKIE: &str = "DELETE FROM cookies WHERE \
    name=? AND host_key=? AND top_frame_site_key=? AND path=? AND \
    source_scheme=? AND source_port=? AND has_cross_site_ancestor=?";
const DELETE_SESSION_COOKIES: &str = "DELETE FROM cookies WHERE is_persistent != 1";
const DELETE_BY_HOST_AND_SECURE: &str = "DELETE FROM cookies WHERE host_key=? AND is_secure=?";
const SELECT_ROWS_TO_MIGRATE: &str = "SELECT rowid, host_key, encrypted_value, value FROM cookies";
const UPDATE_ENCRYPTED_VALUE: &str = "UPDATE cookies SET encrypted_value=?, value=? WHERE rowid=?";
const INSERT_COOKIE: &str = concat!(
    "INSERT INTO cookies (creation_utc, host_key, top_frame_site_key, name, ",
    "value, encrypted_value, path, expires_utc, is_secure, is_httponly, ",
    "last_access_utc, has_expires, is_persistent, priority, samesite, ",
    "source_scheme, source_port, last_update_utc, source_type, ",
    "has_cross_site_ancestor) ",
    "VALUES (?,?,?,?,?,?,?,?,?,?,?,?,?,?,?,?,?,?,?,?)"
);
const UPDATE_ACCESS_TIME: &str = "UPDATE cookies SET last_access_utc=? WHERE \
    name=? AND host_key=? AND top_frame_site_key=? AND path=? AND \
    source_scheme=? AND source_port=? AND has_cross_site_ancestor=?";
const CREATE_COOKIES_TABLE: &str = "CREATE TABLE cookies(\
    creation_utc INTEGER NOT NULL,\
    host_key TEXT NOT NULL,\
    top_frame_site_key TEXT NOT NULL,\
    name TEXT NOT NULL,\
    value TEXT NOT NULL,\
    encrypted_value BLOB NOT NULL,\
    path TEXT NOT NULL,\
    expires_utc INTEGER NOT NULL,\
    is_secure INTEGER NOT NULL,\
    is_httponly INTEGER NOT NULL,\
    last_access_utc INTEGER NOT NULL,\
    has_expires INTEGER NOT NULL,\
    is_persistent INTEGER NOT NULL,\
    priority INTEGER NOT NULL,\
    samesite INTEGER NOT NULL,\
    source_scheme INTEGER NOT NULL,\
    source_port INTEGER NOT NULL,\
    last_update_utc INTEGER NOT NULL,\
    source_type INTEGER NOT NULL,\
    has_cross_site_ancestor INTEGER NOT NULL);";
const CREATE_COOKIES_INDEX: &str = "CREATE UNIQUE INDEX cookies_unique_index \
    ON cookies(host_key, top_frame_site_key, has_cross_site_ancestor, \
    name, path, source_scheme, source_port)";

/// The name of the meta table, and the table that holds the cookies.
const COOKIES_TABLE: &str = "cookies";

/// Version number of the database. See the C++ for the history of each version.
const CURRENT_VERSION_NUMBER: i32 = 24;
const COMPATIBLE_VERSION_NUMBER: i32 = 24;

/// Commit every 30 seconds.
const COMMIT_INTERVAL: TimeDelta = TimeDelta::from_secs(30);
/// Commit right away if there are more than 512 outstanding operations.
const COMMIT_AFTER_BATCH_SIZE: usize = 512;

static NULL_VALUE: SqlValue = SqlValue::Null;

fn sql_time(time: Time) -> SqlValue {
    SqlValue::Integer(time.since_origin().in_micros())
}

fn sql_bool(value: bool) -> SqlValue {
    SqlValue::Integer(i64::from(value))
}

fn sql_int(value: i32) -> SqlValue {
    SqlValue::Integer(i64::from(value))
}

/// The value of column `index`, or NULL if the row is shorter.
fn column(row: &[SqlValue], index: usize) -> &SqlValue {
    row.get(index).unwrap_or(&NULL_VALUE)
}

fn text_column(row: &[SqlValue], index: usize) -> String {
    column(row, index).as_str().to_owned()
}

fn bytes_column(row: &[SqlValue], index: usize) -> Vec<u8> {
    column(row, index).as_bytes().to_vec()
}

/// `ColumnInt`. The 64-bit value is cut to 32 bits, as SQLite does.
fn int_column(row: &[SqlValue], index: usize) -> i32 {
    column(row, index).as_i64() as i32
}

fn bool_column(row: &[SqlValue], index: usize) -> bool {
    column(row, index).as_bool()
}

/// `ColumnTime`.
fn time_column(row: &[SqlValue], index: usize) -> Time {
    Time::from_origin(TimeDelta::from_micros(column(row, index).as_i64()))
}

/// `MetaTable::Init`. The trait has no `Init`. A database with no version yet
/// (version 0) is new, and `Init` creates its table and sets both versions.
fn meta_table_init(db: &dyn Database, version: i32, compatible_version: i32) -> bool {
    if db.version_number() == 0 {
        return db.set_version_number(version)
            && db.set_compatible_version_number(compatible_version);
    }
    true
}

/// `CreateV24Schema`. The C++ `CHECK` that the table does not exist is a failed
/// return here.
fn create_v24_schema(db: &dyn Database) -> bool {
    if db.does_table_exist(COOKIES_TABLE) {
        return false;
    }
    db.execute(CREATE_COOKIES_TABLE) && db.execute(CREATE_COOKIES_INDEX)
}

/// `sql::Transaction`. Rolls back in `Drop` unless it was committed.
struct Transaction<'d> {
    db: &'d dyn Database,
    open: bool,
}

impl<'d> Transaction<'d> {
    /// `Begin`.
    fn begin(db: &'d dyn Database) -> Option<Self> {
        if db.begin_transaction() {
            Some(Self { db, open: true })
        } else {
            None
        }
    }

    /// `Commit`.
    fn commit(mut self) -> bool {
        self.open = false;
        self.db.commit_transaction()
    }
}

impl Drop for Transaction<'_> {
    fn drop(&mut self) {
        if self.open {
            self.db.rollback_transaction();
        }
    }
}

/// An entry of `non_canonical_cookies_to_delete`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct NonCanonicalCookieDeleteInfo {
    pub name: String,
    pub host_key: String,
    pub top_frame_site_key: String,
    pub path: String,
    pub source_scheme: i32,
    pub source_port: i32,
    pub has_cross_site_ancestor: bool,
}

/// What the store needs from the platform, and from the ports that are not
/// written yet. The caller supplies it.
pub trait CookieStoreEnvironment {
    /// `sql::Database::Open` on `path`. Returns None if it cannot be opened.
    /// `enable_exclusive_access` is `set_exclusive_database_file_lock`.
    fn open_database(
        &self,
        path: &Path,
        enable_exclusive_access: bool,
    ) -> Option<Box<dyn Database>>;
    /// `base::PathExists`.
    fn path_exists(&self, path: &Path) -> bool;
    /// `base::CreateDirectory`.
    fn create_directory(&self, path: &Path) -> bool;
    /// `sql::Database::Delete`.
    fn delete_database(&self, path: &Path) -> bool;
    /// `base::Time::Now`.
    fn now(&self) -> Time;
    /// `CookieMonster::GetKey`: the key (eTLD+1) of a domain.
    fn get_key(&self, domain: &str) -> String;
    /// `cookie_util::CookieOriginToURL`, and whether that URL is valid.
    fn cookie_origin_is_valid(&self, host: &str, secure: bool) -> bool;
    /// `CanonicalCookie::FromStorage`. None if the cookie is not canonical.
    fn canonical_cookie_from_storage(&self, data: CookieData) -> Option<CanonicalCookie>;
    /// `CookiePartitionKey::FromStorage`.
    fn partition_key_from_storage(
        &self,
        top_frame_site_key: &str,
        has_cross_site_ancestor: bool,
    ) -> Result<Option<CookiePartitionKey>, String>;
    /// `CookiePartitionKey::Serialize`, which gives the values the store writes.
    fn serialize_partition_key(
        &self,
        key: Option<&CookiePartitionKey>,
    ) -> Result<SerializedPartitionKey, String>;
    /// `crypto::SHA256HashString`: the raw digest of `data`.
    fn sha256(&self, data: &[u8]) -> Vec<u8>;
}

/// The parts of `CookiePartitionKey::SerializedCookiePartitionKey` that the store
/// uses.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SerializedPartitionKey {
    /// `TopLevelSite`, which is stored in `top_frame_site_key`.
    pub top_level_site: String,
    /// `has_cross_site_ancestor`.
    pub has_cross_site_ancestor: bool,
}

/// The options of the store. They are the arguments of the C++ constructor and
/// the two feature flags that the C++ reads.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct SqliteStoreOptions {
    /// If false, session cookies are deleted when the database is opened.
    pub restore_old_session_cookies: bool,
    /// `enable_exclusive_access`.
    pub enable_exclusive_access: bool,
    /// `kSQLitePersistentCookieStoreEarlyInit`: open the database in the
    /// constructor.
    pub early_init: bool,
    /// `kSQLitePersistentCookieStoreEarlyInitCheckDisk`: only open the database
    /// early if the file exists.
    pub early_init_check_disk: bool,
}

/// A cookie origin: the host and whether the origin is secure.
pub type CookieOrigin = (String, bool);

/// The callback of a load. It gets all the cookies that were loaded.
pub type LoadedCallback<'a> = Box<dyn FnOnce(Vec<CanonicalCookie>) + 'a>;

/// The borrowed parts of the backend that loading uses.
struct LoadContext<'c> {
    crypto: Option<&'c mut (dyn CookieCryptoDelegate + 'static)>,
    env: &'c dyn CookieStoreEnvironment,
    histograms: &'c Histograms,
}

/// What loading collects before it puts the cookies in the buffer.
#[derive(Default)]
struct LoadedRows {
    cookies: Vec<CanonicalCookie>,
    top_frame_site_keys_to_delete: BTreeSet<String>,
    non_canonical_cookies_to_delete: Vec<NonCanonicalCookieDeleteInfo>,
}

/// `MakeCookiesFromSQLStatement`, for one statement. Returns whether every row
/// loaded.
fn make_cookies_from_sql_statement(
    db: &dyn Database,
    sql: &str,
    params: &[SqlValue],
    ctx: &mut LoadContext<'_>,
    out: &mut LoadedRows,
) -> bool {
    let mut ok = true;
    db.query(sql, params, &mut |row| {
        if !load_row(row, ctx, out) {
            ok = false;
        }
        true
    });
    ok
}

/// One row of [`make_cookies_from_sql_statement`]. Returns false if the row
/// could not be loaded. The row is then skipped, and the others still load.
fn load_row(row: &[SqlValue], ctx: &mut LoadContext<'_>, out: &mut LoadedRows) -> bool {
    let domain = text_column(row, 1);
    let mut value = bytes_column(row, 4);
    let encrypted_value = bytes_column(row, 13);
    let encrypted_and_plaintext_values = !value.is_empty() && !encrypted_value.is_empty();
    ctx.histograms.record(
        "Cookie.EncryptedAndPlaintextValues",
        i64::from(encrypted_and_plaintext_values),
    );
    if encrypted_and_plaintext_values {
        record_cookie_load_problem(
            ctx.histograms,
            CookieLoadProblem::ValuesExistInBothEncryptedAndPlaintext,
        );
        return false;
    }

    if !encrypted_value.is_empty() {
        let Some(crypto) = ctx.crypto.as_deref_mut() else {
            record_cookie_load_problem(ctx.histograms, CookieLoadProblem::NoCrypto);
            return false;
        };
        let mut decrypted = Vec::new();
        if !crypto.decrypt_string(&encrypted_value, &mut decrypted) {
            record_cookie_load_problem(ctx.histograms, CookieLoadProblem::DecryptFailed);
            return false;
        }
        let correct_hash = ctx.env.sha256(domain.as_bytes());
        if !decrypted.starts_with(&correct_hash) {
            record_cookie_load_problem(ctx.histograms, CookieLoadProblem::HashFailed);
            return false;
        }
        value = decrypted
            .get(correct_hash.len()..)
            .map(<[u8]>::to_vec)
            .unwrap_or_default();
    }

    // If we can't create a CookiePartitionKey from SQL values, we delete any
    // cookie with the same top_frame_site_key value.
    let top_frame_site_key = text_column(row, 2);
    let partition_key = match ctx
        .env
        .partition_key_from_storage(&top_frame_site_key, bool_column(row, 19))
    {
        Ok(key) => key,
        Err(_) => {
            out.top_frame_site_keys_to_delete.insert(top_frame_site_key);
            return true;
        }
    };

    let name = text_column(row, 3);
    let path = text_column(row, 5);
    let source_scheme = int_column(row, 15);
    let source_port = int_column(row, 16);
    // A value that is not UTF-8 is not canonical, so it is not loaded.
    let cookie = ctx.env.canonical_cookie_from_storage(CookieData {
        name: name.clone(),
        value,
        domain: domain.clone(),
        path: path.clone(),
        creation: time_column(row, 0),
        expiration: time_column(row, 6),
        last_access: time_column(row, 9),
        last_update: time_column(row, 17),
        secure: bool_column(row, 7),
        http_only: bool_column(row, 8),
        same_site: db_cookie_same_site_to_cookie_same_site(
            DbCookieSameSite::from_i32(int_column(row, 14))
                .unwrap_or(DbCookieSameSite::Unspecified),
        ),
        priority: db_cookie_priority_to_cookie_priority(
            DbCookiePriority::from_i32(int_column(row, 12)).unwrap_or(DbCookiePriority::Medium),
        ),
        partition_key,
        source_scheme: db_to_cookie_source_scheme(source_scheme),
        source_port,
        source_type: db_cookie_source_type_to_cookie_source_type(
            DbCookieSourceType::from_i32(int_column(row, 18)).unwrap_or(DbCookieSourceType::Other),
        ),
    });

    match cookie {
        Some(cookie) => {
            let now = ctx.env.now();
            if !cookie.last_update_date().is_null() {
                ctx.histograms.record(
                    "Cookie.DaysSinceRefreshForRetrieval",
                    (now - cookie.last_update_date()).in_days(),
                );
            }
            histogram_cookie_age(&cookie, now, ctx.histograms);
            out.cookies.push(cookie);
        }
        None => {
            record_cookie_load_problem(ctx.histograms, CookieLoadProblem::NotCanonical);
            out.non_canonical_cookies_to_delete
                .push(NonCanonicalCookieDeleteInfo {
                    name,
                    host_key: domain,
                    top_frame_site_key,
                    path,
                    source_scheme,
                    source_port,
                    has_cross_site_ancestor: bool_column(row, 19),
                });
        }
    }
    true
}

/// The key of a cookie in the pending operations: `StrictlyUniqueKey`. Its order
/// is the order of the C++ `UniqueCookieKey`.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
struct UniqueCookieKey {
    partition_key: Option<CookiePartitionKey>,
    name: String,
    domain: String,
    path: String,
    source_scheme: CookieSourceScheme,
    port: i32,
}

fn strictly_unique_key(cc: &CanonicalCookie) -> UniqueCookieKey {
    UniqueCookieKey {
        partition_key: cc.partition_key().cloned(),
        name: cc.name().to_owned(),
        domain: cc.domain().to_owned(),
        path: cc.path().to_owned(),
        source_scheme: cc.source_scheme(),
        port: cc.source_port(),
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum OperationType {
    Add,
    UpdateLastAccessTime,
    Delete,
}

/// `SQLitePersistentCookieStore::Backend::PendingOperation`.
#[derive(Clone, Debug)]
struct PendingOperation {
    op: OperationType,
    cc: CanonicalCookie,
}

impl PendingOperation {
    /// `PendingOperation(op, cc)`. It keeps a full copy of the cookie.
    fn new(op: OperationType, cc: &CanonicalCookie) -> Self {
        Self { op, cc: cc.clone() }
    }

    fn op(&self) -> OperationType {
        self.op
    }

    fn cc(&self) -> &CanonicalCookie {
        &self.cc
    }
}

/// A load that waits for the crypto delegate to be ready.
enum ParkedTask<'a> {
    Load {
        key: Option<String>,
        callback: LoadedCallback<'a>,
    },
    EarlyInit,
}

/// `SQLitePersistentCookieStore::Backend`, and the base class
/// `SQLitePersistentStoreBackendBase` that it derives from. Only the parts that
/// the store uses are here.
struct Backend<'a> {
    path: PathBuf,
    env: Rc<dyn CookieStoreEnvironment>,
    histograms: Histograms,
    enable_exclusive_access: bool,
    /// The database, or None if it is not open.
    db: Option<Box<dyn Database>>,
    initialized: bool,
    corruption_detected: bool,
    closed: bool,
    before_commit_callback: Option<Box<dyn FnMut()>>,
    /// The pending operations, by cookie key, in the order of the C++ map.
    /// The key is never changed once it is in the map.
    #[allow(clippy::mutable_key_type)]
    pending: BTreeMap<UniqueCookieKey, Vec<PendingOperation>>,
    /// The number of `batch_operation` calls since the last commit.
    num_pending: usize,
    /// When the timer of the batch fires.
    commits_due: Vec<Time>,
    /// Cookies that are loaded and not yet handed to the caller.
    cookies: Vec<CanonicalCookie>,
    /// The domains that are loaded for each key (eTLD+1).
    keys_to_load: BTreeMap<String, Vec<String>>,
    restore_old_session_cookies: bool,
    /// Crypto instance, or None if encryption is disabled.
    crypto: Option<Box<dyn CookieCryptoDelegate>>,
    /// Loads and early opens that wait for the crypto delegate. Each has a flag
    /// that is set when its init callback runs.
    parked: Vec<(Rc<Cell<bool>>, ParkedTask<'a>)>,
    /// If true, `load_and_notify_in_background` has not run yet.
    first_load_and_notify_in_background: bool,
}

impl<'a> Backend<'a> {
    fn new(
        path: PathBuf,
        options: SqliteStoreOptions,
        crypto: Option<Box<dyn CookieCryptoDelegate>>,
        env: Rc<dyn CookieStoreEnvironment>,
        histograms: Histograms,
    ) -> Self {
        Self {
            path,
            env,
            histograms,
            enable_exclusive_access: options.enable_exclusive_access,
            db: None,
            initialized: false,
            corruption_detected: false,
            closed: false,
            before_commit_callback: None,
            pending: BTreeMap::new(),
            num_pending: 0,
            commits_due: Vec::new(),
            cookies: Vec::new(),
            keys_to_load: BTreeMap::new(),
            restore_old_session_cookies: options.restore_old_session_cookies,
            crypto,
            parked: Vec::new(),
            first_load_and_notify_in_background: true,
        }
    }

    /// `MaybeInitializeDatabaseEarly`.
    fn maybe_initialize_database_early(&mut self, check_disk: bool) {
        if check_disk && !self.env.path_exists(&self.path) {
            // Avoid unnecessary disk access.
            self.histograms.record("Cookie.CreateDatabaseEarly", 0);
            return;
        }
        if self.crypto.is_some() {
            self.init_crypto_then(ParkedTask::EarlyInit);
        } else {
            self.initialize_database_early();
        }
    }

    /// `InitializeDatabaseEarly`.
    fn initialize_database_early(&mut self) {
        let is_initialized = self.initialize_database();
        self.histograms
            .record("Cookie.CreateDatabaseEarly", i64::from(is_initialized));
    }

    /// `Load`.
    fn load(&mut self, loaded_callback: LoadedCallback<'a>) {
        self.load_cookies_for_key(None, loaded_callback);
    }

    /// `LoadCookiesForKey`. `key` is None to load everything.
    fn load_cookies_for_key(&mut self, key: Option<&str>, loaded_callback: LoadedCallback<'a>) {
        let key = key.map(str::to_owned);
        if self.crypto.is_some() {
            self.init_crypto_then(ParkedTask::Load {
                key,
                callback: loaded_callback,
            });
        } else {
            self.crypto_has_init_from_load(key.as_deref(), loaded_callback);
        }
    }

    /// Calls `CookieCryptoDelegate::Init` and runs `task` when its callback has
    /// run. If the callback has not run yet, the task waits in `parked`.
    fn init_crypto_then(&mut self, task: ParkedTask<'a>) {
        let ready = Rc::new(Cell::new(false));
        let flag = Rc::clone(&ready);
        if let Some(crypto) = self.crypto.as_deref_mut() {
            crypto.init(Box::new(move || flag.set(true)));
        }
        if ready.get() {
            self.run_parked_task(task);
        } else {
            self.parked.push((ready, task));
        }
    }

    /// Runs the parked tasks whose crypto callback has run.
    fn run_ready_parked_tasks(&mut self) {
        let parked = std::mem::take(&mut self.parked);
        for (ready, task) in parked {
            if ready.get() {
                self.run_parked_task(task);
            } else {
                self.parked.push((ready, task));
            }
        }
    }

    fn run_parked_task(&mut self, task: ParkedTask<'a>) {
        match task {
            ParkedTask::Load { key, callback } => {
                self.crypto_has_init_from_load(key.as_deref(), callback);
            }
            ParkedTask::EarlyInit => self.initialize_database_early(),
        }
    }

    /// `CryptoHasInitFromLoad`.
    fn crypto_has_init_from_load(
        &mut self,
        key: Option<&str>,
        loaded_callback: LoadedCallback<'a>,
    ) {
        self.load_and_notify_in_background(key, loaded_callback);
    }

    /// `LoadAndNotifyInBackground`.
    fn load_and_notify_in_background(
        &mut self,
        key: Option<&str>,
        loaded_callback: LoadedCallback<'a>,
    ) {
        let start = self.env.now();
        let mut success = false;

        if self.initialize_database() {
            match key {
                None => {
                    self.chain_load_cookies(loaded_callback);
                    let elapsed = self.env.now() - start;
                    self.record_load_and_notify_in_background_metrics(elapsed);
                    return;
                }
                Some(key) => {
                    if let Some(domains) = self.keys_to_load.remove(key) {
                        success = self.load_cookies_for_domains(&domains);
                    } else {
                        success = true;
                    }
                }
            }
        }

        self.finished_loading_cookies(loaded_callback, success);
        let elapsed = self.env.now() - start;
        self.record_load_and_notify_in_background_metrics(elapsed);
    }

    /// `RecordLoadAndNotifyInBackgroundMetrics`.
    fn record_load_and_notify_in_background_metrics(&mut self, elapsed: TimeDelta) {
        self.histograms.record(
            "Cookie.SQLitePersistentCookieStore.Backend.LoadAndNotifyInBackground2",
            elapsed.in_millis(),
        );
        if self.first_load_and_notify_in_background {
            self.histograms.record(
                "Cookie.SQLitePersistentCookieStore.Backend.LoadAndNotifyInBackground.First",
                elapsed.in_millis(),
            );
            self.first_load_and_notify_in_background = false;
        }
    }

    /// `NotifyLoadCompleteInForeground`. The buffer is handed over to the caller.
    fn notify_load_complete_in_foreground(
        &mut self,
        loaded_callback: LoadedCallback<'a>,
        _load_success: bool,
    ) {
        let cookies = std::mem::take(&mut self.cookies);
        loaded_callback(cookies);
    }

    /// `CreateDatabaseSchema`.
    fn create_database_schema(&self) -> bool {
        match self.db.as_deref() {
            Some(db) => db.does_table_exist(COOKIES_TABLE) || create_v24_schema(db),
            None => false,
        }
    }

    /// `DoInitializeDatabase`.
    fn do_initialize_database(&mut self) -> bool {
        let Some(db) = self.db.as_deref() else {
            return false;
        };
        // Retrieve all the domains.
        if !db.is_valid(SELECT_DISTINCT_HOST_KEYS) {
            self.reset();
            return false;
        }

        // Build a map of domain keys (always eTLD+1) to domains.
        let keys_to_load = &mut self.keys_to_load;
        let env = &self.env;
        db.query(SELECT_DISTINCT_HOST_KEYS, &[], &mut |row| {
            let domain = text_column(row, 0);
            let key = env.get_key(&domain);
            keys_to_load.entry(key).or_default().push(domain);
            true
        });

        if !self.restore_old_session_cookies {
            self.delete_session_cookies_on_startup();
        }
        true
    }

    /// `ChainLoadCookies`. C++ posts itself once per key. Here the loop does the
    /// same steps in the same order.
    fn chain_load_cookies(&mut self, loaded_callback: LoadedCallback<'a>) {
        loop {
            let mut load_success = true;
            if self.db.is_none() {
                // Close() has been called on this store.
                load_success = false;
            } else if let Some((_key, domains)) = self.keys_to_load.pop_first() {
                // Load cookies for the first domain key.
                load_success = self.load_cookies_for_domains(&domains);
            }

            // If load is successful and there are more domain keys to be loaded,
            // load the next one. Otherwise notify.
            if load_success && !self.keys_to_load.is_empty() {
                continue;
            }
            self.finished_loading_cookies(loaded_callback, load_success);
            return;
        }
    }

    /// `LoadCookiesForDomains`. Returns false if the statements could not be
    /// prepared. Each domain loads separately, and the domains of a key that
    /// did not load are deleted.
    fn load_cookies_for_domains(&mut self, domains: &[String]) -> bool {
        let select_sql = if self.restore_old_session_cookies {
            SELECT_COOKIES_RESTORE
        } else {
            SELECT_COOKIES_PERSISTENT_ONLY
        };
        let Some(db) = self.db.as_deref() else {
            return false;
        };
        if !db.is_valid(select_sql) || !db.is_valid(DELETE_BY_HOST) {
            self.reset();
            return false;
        }

        let mut out = LoadedRows::default();
        let mut ok = true;
        {
            let mut ctx = LoadContext {
                crypto: self.crypto.as_deref_mut(),
                env: &*self.env,
                histograms: &self.histograms,
            };
            for domain in domains {
                if !ok {
                    break;
                }
                ok = make_cookies_from_sql_statement(
                    db,
                    select_sql,
                    &[SqlValue::Text(domain.clone())],
                    &mut ctx,
                    &mut out,
                );
            }
        }

        Self::delete_top_frame_site_keys(db, &self.histograms, &out.top_frame_site_keys_to_delete);
        Self::delete_non_canonical_cookies(
            db,
            &self.histograms,
            &out.non_canonical_cookies_to_delete,
        );

        if ok {
            self.cookies.append(&mut out.cookies);
        } else {
            // There were some cookies that were in database but could not be loaded
            // and handed over to CookieMonster. This is trouble since it means that
            // if some website tries to send them again, CookieMonster won't know to
            // issue a delete, and then the addition would violate the uniqueness
            // constraints and not go through.
            //
            // For data consistency, we drop the entire eTLD group.
            for domain in domains {
                if !db.run(DELETE_BY_HOST, &[SqlValue::Text(domain.clone())]) {
                    record_cookie_load_problem(&self.histograms, CookieLoadProblem::RecoveryFailed);
                }
            }
        }
        true
    }

    /// `DeleteTopFrameSiteKeys`.
    fn delete_top_frame_site_keys(
        db: &dyn Database,
        histograms: &Histograms,
        top_frame_site_keys: &BTreeSet<String>,
    ) {
        if top_frame_site_keys.is_empty() {
            return;
        }
        if !db.is_valid(DELETE_BY_TOP_FRAME_SITE_KEY) {
            return;
        }
        for key in top_frame_site_keys {
            if !db.run(DELETE_BY_TOP_FRAME_SITE_KEY, &[SqlValue::Text(key.clone())]) {
                record_cookie_load_problem(
                    histograms,
                    CookieLoadProblem::DeleteCookiePartitionFailed,
                );
            }
        }
    }

    /// `DeleteNonCanonicalCookies`.
    fn delete_non_canonical_cookies(
        db: &dyn Database,
        histograms: &Histograms,
        cookies_to_delete: &[NonCanonicalCookieDeleteInfo],
    ) {
        if cookies_to_delete.is_empty() {
            return;
        }
        if !db.is_valid(DELETE_COOKIE) {
            return;
        }
        for info in cookies_to_delete {
            let params = [
                SqlValue::Text(info.name.clone()),
                SqlValue::Text(info.host_key.clone()),
                SqlValue::Text(info.top_frame_site_key.clone()),
                SqlValue::Text(info.path.clone()),
                sql_int(info.source_scheme),
                sql_int(info.source_port),
                sql_bool(info.has_cross_site_ancestor),
            ];
            if !db.run(DELETE_COOKIE, &params) {
                record_cookie_load_problem(histograms, CookieLoadProblem::RecoveryFailed);
            }
        }
    }

    /// `DeleteSessionCookiesOnStartup`.
    fn delete_session_cookies_on_startup(&self) {
        if let Some(db) = self.db.as_deref() {
            // A failure is only logged in C++.
            db.execute(DELETE_SESSION_COOKIES);
        }
    }

    /// `FinishedLoadingCookies`.
    fn finished_loading_cookies(&mut self, loaded_callback: LoadedCallback<'a>, success: bool) {
        // Only clear on failure: this is also called after single-key loads when
        // other keys remain in `keys_to_load`.
        if !success {
            self.keys_to_load.clear();
        }
        self.notify_load_complete_in_foreground(loaded_callback, success);
    }

    /// `InitializeDatabase` of the base class. Opens the database, migrates it
    /// and creates the schema. Returns whether the database is ready.
    fn initialize_database(&mut self) -> bool {
        if self.closed {
            return false;
        }
        if self.initialized || self.corruption_detected {
            // Return false if we were previously initialized but the DB has since been
            // closed, or if corruption caused a database reset during initialization.
            return self.db.is_some();
        }

        let start = self.env.now();
        let dir = match self.path.parent() {
            Some(parent) if !parent.as_os_str().is_empty() => parent.to_path_buf(),
            _ => PathBuf::from("."),
        };
        if !self.env.path_exists(&dir) && !self.env.create_directory(&dir) {
            return false;
        }

        let Some(db) = self
            .env
            .open_database(&self.path, self.enable_exclusive_access)
        else {
            record_cookie_load_problem(&self.histograms, CookieLoadProblem::OpenDb);
            self.reset();
            return false;
        };
        self.db = Some(db);

        if !self.migrate_database_schema() || !self.create_database_schema() {
            self.record_db_migration_problem();
            self.reset();
            return false;
        }

        let elapsed = self.env.now() - start;
        self.histograms
            .record("Cookie.TimeInitializeDB", elapsed.in_millis());

        self.initialized = self.do_initialize_database();
        if !self.initialized {
            self.record_open_db_problem();
            self.reset();
            return false;
        }
        true
    }

    /// `RecordOpenDBProblem`.
    fn record_open_db_problem(&self) {
        record_cookie_load_problem(&self.histograms, CookieLoadProblem::OpenDb);
    }

    /// `RecordDBMigrationProblem`. The C++ records `kOpenDb` here too, and so
    /// does this. See the crate documentation.
    fn record_db_migration_problem(&self) {
        record_cookie_load_problem(&self.histograms, CookieLoadProblem::OpenDb);
    }

    /// `MigrateDatabaseSchema` of the base class.
    fn migrate_database_schema(&mut self) -> bool {
        let Some(db) = self.db.as_deref() else {
            return false;
        };
        // Version check.
        if !meta_table_init(db, CURRENT_VERSION_NUMBER, COMPATIBLE_VERSION_NUMBER) {
            return false;
        }
        if db.compatible_version_number() > CURRENT_VERSION_NUMBER {
            // The database is too new.
            return false;
        }

        // `cur_version` is the version that the database ends up at, after all the
        // database upgrade statements.
        let Some(cur_version) = self.do_migrate_database_schema() else {
            return false;
        };

        // The metatable is corrupted. Try to recover.
        if cur_version < CURRENT_VERSION_NUMBER {
            self.db = None;
            let mut recovered = self.env.delete_database(&self.path);
            if recovered {
                self.db = self.env.open_database(&self.path, false);
                recovered = self.db.is_some();
            }
            if recovered {
                recovered = self.db.as_deref().is_some_and(|db| {
                    meta_table_init(db, CURRENT_VERSION_NUMBER, COMPATIBLE_VERSION_NUMBER)
                });
            }
            self.histograms
                .record("Cookie.CorruptMetaTableRecovered", i64::from(recovered));
            if !recovered {
                self.db = None;
                return false;
            }
        }
        true
    }

    /// `DoMigrateDatabaseSchema`. Returns the version the database is at, or None
    /// if a migration failed.
    fn do_migrate_database_schema(&mut self) -> Option<i32> {
        let db = self.db.as_deref()?;
        let mut cur_version = db.version_number();

        if cur_version == 23 {
            let start = self.env.now();
            let migrated =
                migrate_v23_to_v24(db, self.crypto.as_deref_mut(), &*self.env, &self.histograms);
            let elapsed = self.env.now() - start;
            self.histograms
                .record("Cookie.TimeDatabaseMigrationToV24", elapsed.in_millis());
            if !migrated {
                return None;
            }
            cur_version += 1;
        }

        // Put future migration cases here.
        Some(cur_version)
    }

    /// `Commit`: runs the before-commit callback, then writes the batch.
    fn commit(&mut self) {
        if let Some(callback) = self.before_commit_callback.as_mut() {
            callback();
        }
        self.do_commit();
    }

    /// `DoCommit`.
    #[allow(clippy::mutable_key_type)]
    fn do_commit(&mut self) {
        let ops = std::mem::take(&mut self.pending);
        self.num_pending = 0;

        // Maybe an old timer fired or we are already Close()'ed.
        let env = &self.env;
        let histograms = &self.histograms;
        let Some(db) = self.db.as_deref() else {
            return;
        };
        if ops.is_empty() {
            return;
        }
        if !db.is_valid(INSERT_COOKIE)
            || !db.is_valid(UPDATE_ACCESS_TIME)
            || !db.is_valid(DELETE_COOKIE)
        {
            return;
        }
        let Some(transaction) = Transaction::begin(db) else {
            return;
        };
        let mut crypto = self.crypto.as_deref_mut();

        for ops_for_key in ops.into_values() {
            for po in ops_for_key {
                let cc = po.cc();
                let serialized = match env.serialize_partition_key(cc.partition_key()) {
                    Ok(serialized) => serialized,
                    Err(_) => continue,
                };
                let top_level_site = serialized.top_level_site.clone();
                let has_cross_site_ancestor = serialized.has_cross_site_ancestor;

                match po.op() {
                    OperationType::Add => {
                        let (value, encrypted_value) = match crypto.as_deref_mut() {
                            Some(crypto) => {
                                let mut plaintext = env.sha256(cc.domain().as_bytes());
                                plaintext.extend_from_slice(cc.value().as_bytes());
                                let mut encrypted = Vec::new();
                                if !crypto.encrypt_string(&plaintext, &mut encrypted) {
                                    // Could not encrypt a cookie, so the add is skipped.
                                    record_cookie_commit_problem(
                                        histograms,
                                        CookieCommitProblem::EncryptFailed,
                                    );
                                    continue;
                                }
                                (SqlValue::Text(String::new()), SqlValue::Blob(encrypted))
                            }
                            None => (
                                SqlValue::Text(cc.value().to_owned()),
                                SqlValue::Blob(Vec::new()),
                            ),
                        };
                        let params = [
                            sql_time(cc.creation_date()),
                            SqlValue::Text(cc.domain().to_owned()),
                            SqlValue::Text(top_level_site),
                            SqlValue::Text(cc.name().to_owned()),
                            value,
                            encrypted_value,
                            SqlValue::Text(cc.path().to_owned()),
                            sql_time(cc.expiry_date()),
                            sql_bool(cc.secure_attribute()),
                            sql_bool(cc.is_http_only()),
                            sql_time(cc.last_access_date()),
                            // has_expires and is_persistent both take IsPersistent(), as in C++.
                            sql_bool(cc.is_persistent()),
                            sql_bool(cc.is_persistent()),
                            sql_int(cookie_priority_to_db_cookie_priority(cc.priority()) as i32),
                            sql_int(cookie_same_site_to_db_cookie_same_site(cc.same_site()) as i32),
                            sql_int(cc.source_scheme() as i32),
                            sql_int(cc.source_port()),
                            sql_time(cc.last_update_date()),
                            sql_int(
                                cookie_source_type_to_db_cookie_source_type(cc.source_type())
                                    as i32,
                            ),
                            sql_bool(has_cross_site_ancestor),
                        ];
                        if !db.run(INSERT_COOKIE, &params) {
                            record_cookie_commit_problem(histograms, CookieCommitProblem::Add);
                        }
                    }
                    OperationType::UpdateLastAccessTime => {
                        let params = [
                            sql_time(cc.last_access_date()),
                            SqlValue::Text(cc.name().to_owned()),
                            SqlValue::Text(cc.domain().to_owned()),
                            SqlValue::Text(top_level_site),
                            SqlValue::Text(cc.path().to_owned()),
                            sql_int(cc.source_scheme() as i32),
                            sql_int(cc.source_port()),
                            sql_bool(has_cross_site_ancestor),
                        ];
                        if !db.run(UPDATE_ACCESS_TIME, &params) {
                            record_cookie_commit_problem(
                                histograms,
                                CookieCommitProblem::UpdateAccess,
                            );
                        }
                    }
                    OperationType::Delete => {
                        let params = [
                            SqlValue::Text(cc.name().to_owned()),
                            SqlValue::Text(cc.domain().to_owned()),
                            SqlValue::Text(top_level_site),
                            SqlValue::Text(cc.path().to_owned()),
                            sql_int(cc.source_scheme() as i32),
                            sql_int(cc.source_port()),
                            sql_bool(has_cross_site_ancestor),
                        ];
                        if !db.run(DELETE_COOKIE, &params) {
                            record_cookie_commit_problem(histograms, CookieCommitProblem::Delete);
                        }
                    }
                }
            }
        }

        if !transaction.commit() {
            record_cookie_commit_problem(histograms, CookieCommitProblem::TransactionCommit);
        }
    }

    /// `BatchOperation`: queues an operation, and commits when the batch is full.
    fn batch_operation(&mut self, op: OperationType, cc: &CanonicalCookie) {
        // We do a full copy of the cookie here, and hopefully just here.
        let po = PendingOperation::new(op, cc);

        // When queueing the operation, see if it overwrites any already pending
        // ones for the same row.
        let key = strictly_unique_key(cc);
        let existed = self.pending.contains_key(&key);
        let ops_for_key = self.pending.entry(key).or_default();
        if existed {
            // Insert failed -> already have ops.
            match op {
                OperationType::Delete => {
                    // A delete op makes all the previous ones irrelevant.
                    ops_for_key.clear();
                }
                OperationType::UpdateLastAccessTime => {
                    if ops_for_key
                        .last()
                        .is_some_and(|last| last.op() == OperationType::UpdateLastAccessTime)
                    {
                        // If access timestamp is updated twice in a row, can dump the earlier
                        // one.
                        ops_for_key.pop();
                    }
                    // At most delete + add before (and no access time updates after above
                    // conditional).
                    debug_assert!(ops_for_key.len() <= 2);
                }
                OperationType::Add => {
                    // Nothing special is done for adds, since if they're overwriting,
                    // they'll be preceded by deletes anyway.
                    debug_assert!(ops_for_key.len() <= 1);
                }
            }
        }
        ops_for_key.push(po);
        // The count is of calls to `batch_operation`, not of the queue, so that the
        // batch always makes progress. This is as in C++.
        self.num_pending += 1;

        if self.num_pending == 1 {
            // We've gotten our first entry for this batch, so the timer starts.
            self.commits_due.push(self.env.now() + COMMIT_INTERVAL);
        } else if self.num_pending == COMMIT_AFTER_BATCH_SIZE {
            // We've reached a big enough batch, so commit now.
            self.commit();
        }
    }

    /// `AddCookie`.
    fn add_cookie(&mut self, cc: &CanonicalCookie) {
        self.batch_operation(OperationType::Add, cc);
    }

    /// `UpdateCookieAccessTime`.
    fn update_cookie_access_time(&mut self, cc: &CanonicalCookie) {
        self.batch_operation(OperationType::UpdateLastAccessTime, cc);
    }

    /// `DeleteCookie`.
    fn delete_cookie(&mut self, cc: &CanonicalCookie) {
        self.batch_operation(OperationType::Delete, cc);
    }

    /// `GetQueueLengthForTesting`.
    fn get_queue_length_for_testing(&self) -> usize {
        self.pending.values().map(Vec::len).sum()
    }

    /// `DeleteAllInList`. The C++ runs the deletion on the background sequence,
    /// which is this thread here.
    fn delete_all_in_list(&mut self, cookies: &[CookieOrigin], top_frame_site_keys: &[String]) {
        if cookies.is_empty() && top_frame_site_keys.is_empty() {
            return;
        }
        self.background_delete_all_in_list(cookies, top_frame_site_keys);
    }

    /// `BackgroundDeleteAllInList`.
    fn background_delete_all_in_list(
        &mut self,
        cookies: &[CookieOrigin],
        top_frame_site_keys: &[String],
    ) {
        if self.db.is_none() {
            return;
        }

        // Force a commit of any pending writes before issuing deletes.
        self.commit();

        let Some(db) = self.db.as_deref() else {
            return;
        };
        if !db.is_valid(DELETE_BY_HOST_AND_SECURE) || !db.is_valid(DELETE_BY_TOP_FRAME_SITE_KEY) {
            // Unable to delete cookies on shutdown.
            return;
        }
        let Some(transaction) = Transaction::begin(db) else {
            return;
        };

        for (host, secure) in cookies {
            if !self.env.cookie_origin_is_valid(host, *secure) {
                continue;
            }
            // A failed delete is only logged in C++.
            db.run(
                DELETE_BY_HOST_AND_SECURE,
                &[SqlValue::Text(host.clone()), sql_bool(*secure)],
            );
        }

        for top_frame_site_key in top_frame_site_keys {
            // Unpartitioned cookies are stored with an empty top_frame_site_key, so an
            // empty key must never be used here.
            if top_frame_site_key.is_empty() {
                continue;
            }
            db.run(
                DELETE_BY_TOP_FRAME_SITE_KEY,
                &[SqlValue::Text(top_frame_site_key.clone())],
            );
        }

        // A failed commit is only logged in C++.
        transaction.commit();
    }

    /// `Flush` of the base class: commits, then runs the callback.
    fn flush(&mut self, callback: Option<Box<dyn FnOnce() + 'a>>) {
        self.commit();
        if let Some(callback) = callback {
            callback();
        }
    }

    /// `SetBeforeCommitCallback`.
    fn set_before_commit_callback(&mut self, callback: Box<dyn FnMut()>) {
        self.before_commit_callback = Some(callback);
    }

    /// `Close` of the base class, `DoCloseInBackground`.
    fn close(&mut self) {
        // Commit any pending operations.
        self.commit();
        self.db = None;
        self.closed = true;
    }

    /// `Reset` of the base class. The C++ razes the database, which is what
    /// `raze_and_poison` does in the trait.
    fn reset(&mut self) {
        if let Some(db) = self.db.as_deref() {
            if db.is_open() {
                db.raze_and_poison();
            }
        }
        self.db = None;
    }

    /// `DatabaseErrorCallback` of the base class. The caller calls it when the
    /// database reports an error, with `catastrophic` from `IsErrorCatastrophic`.
    /// The C++ posts the kill, and here it runs at once.
    fn database_error_callback(&mut self, error: i32, catastrophic: bool) {
        if !catastrophic || self.corruption_detected {
            return;
        }
        self.corruption_detected = true;
        if !self.initialized {
            self.histograms
                .record("Cookie.ErrorInitializeDB", i64::from(error));
        }
        // `KillDatabase`.
        if let Some(db) = self.db.take() {
            db.raze_and_poison();
        }
    }

    /// `IsInitializedForTesting`.
    fn is_initialized_for_testing(&self) -> bool {
        self.initialized
    }

    /// Commits the batch if its timer has fired.
    fn commit_if_due(&mut self) {
        // A commit for another reason does not stop a timer that already runs, so
        // more than one can be due.
        let now = self.env.now();
        let timers = self.commits_due.len();
        self.commits_due.retain(|due| now < *due);
        for _ in self.commits_due.len()..timers {
            self.commit();
        }
    }
}

impl Drop for Backend<'_> {
    fn drop(&mut self) {
        debug_assert_eq!(self.num_pending, 0);
        debug_assert!(self.pending.is_empty());
        debug_assert!(self.db.is_none(), "close should already have been called");
    }
}

/// The step from version 23 to 24, which encrypts the values, and the version
/// update. It runs in one transaction. Returns false if it failed.
fn migrate_v23_to_v24(
    db: &dyn Database,
    crypto: Option<&mut (dyn CookieCryptoDelegate + 'static)>,
    env: &dyn CookieStoreEnvironment,
    histograms: &Histograms,
) -> bool {
    let Some(transaction) = Transaction::begin(db) else {
        return false;
    };

    if let Some(crypto) = crypto {
        if !db.is_valid(SELECT_ROWS_TO_MIGRATE) || !db.is_valid(UPDATE_ENCRYPTED_VALUE) {
            return false;
        }

        let mut rows = Vec::new();
        db.query(SELECT_ROWS_TO_MIGRATE, &[], &mut |row| {
            rows.push((
                column(row, 0).as_i64(),
                text_column(row, 1),
                bytes_column(row, 2),
                bytes_column(row, 3),
            ));
            true
        });

        let mut encrypted_values: BTreeMap<i64, Vec<u8>> = BTreeMap::new();
        for (rowid, domain, encrypted_value, value) in rows {
            // If the encrypted value is empty but the value is not, the cookie was
            // stored without crypto. The encrypted value always takes precedence.
            let decrypted_value = if encrypted_value.is_empty() && !value.is_empty() {
                value
            } else {
                let mut decrypted = Vec::new();
                if !crypto.decrypt_string(&encrypted_value, &mut decrypted) {
                    record_cookie_load_problem(histograms, CookieLoadProblem::DecryptFailed);
                    continue;
                }
                decrypted
            };

            let mut plaintext = env.sha256(domain.as_bytes());
            plaintext.extend_from_slice(&decrypted_value);
            let mut new_encrypted_value = Vec::new();
            if !crypto.encrypt_string(&plaintext, &mut new_encrypted_value) {
                record_cookie_commit_problem(histograms, CookieCommitProblem::EncryptFailed);
                continue;
            }
            encrypted_values.insert(rowid, new_encrypted_value);
        }

        for (rowid, encrypted_value) in encrypted_values {
            let params = [
                SqlValue::Blob(encrypted_value),
                // Clear the value, since it is now encrypted.
                SqlValue::Text(String::new()),
                SqlValue::Integer(rowid),
            ];
            if !db.run(UPDATE_ENCRYPTED_VALUE, &params) {
                return false;
            }
        }
    }

    // The version is 23 here, and this step makes it 24.
    if !db.set_version_number(CURRENT_VERSION_NUMBER)
        || !db.set_compatible_version_number(COMPATIBLE_VERSION_NUMBER.min(CURRENT_VERSION_NUMBER))
    {
        return false;
    }
    transaction.commit()
}

/// `net::SQLitePersistentCookieStore`. The cookies of a profile, kept in SQLite.
///
/// The store is single-threaded. `Drop` closes the database, as C++ does.
pub struct SQLitePersistentCookieStore<'a> {
    backend: Backend<'a>,
    net_log: NetLogWithSource<'a>,
}

impl<'a> SQLitePersistentCookieStore<'a> {
    /// `kDefaultUnknownPort`: the port of cookies whose source port is not known
    /// when the database is migrated to version 13. `url::PORT_UNSPECIFIED`.
    pub const DEFAULT_UNKNOWN_PORT: i32 = -1;

    /// The constructor. `path` is the database file.
    pub fn new(
        path: PathBuf,
        options: SqliteStoreOptions,
        crypto_delegate: Option<Box<dyn CookieCryptoDelegate>>,
        env: Rc<dyn CookieStoreEnvironment>,
        histograms: Histograms,
    ) -> Self {
        let mut backend = Backend::new(path, options, crypto_delegate, env, histograms);
        if options.early_init {
            backend.maybe_initialize_database_early(options.early_init_check_disk);
        }
        Self {
            backend,
            net_log: NetLogWithSource::default(),
        }
    }

    /// `DeleteAllInList`: deletes the cookies whose origins match `cookies`, and
    /// the partitioned cookies whose top-level site is in `top_frame_site_keys`.
    /// Empty keys are ignored.
    pub fn delete_all_in_list(&mut self, cookies: &[CookieOrigin], top_frame_site_keys: &[String]) {
        self.backend
            .delete_all_in_list(cookies, top_frame_site_keys);
    }

    /// `Load`. Calls `loaded_callback` with every cookie when the load is done.
    pub fn load(&mut self, loaded_callback: LoadedCallback<'a>, net_log: NetLogWithSource<'a>) {
        self.net_log = net_log;
        self.net_log
            .begin_event(NetLogEventType::CookiePersistentStoreLoad);
        let net_log = self.net_log;
        self.backend.load(Box::new(move |cookies| {
            Self::complete_load(net_log, loaded_callback, cookies);
        }));
    }

    /// `LoadCookiesForKey`: loads the cookies of one key (eTLD+1).
    pub fn load_cookies_for_key(&mut self, key: &str, loaded_callback: LoadedCallback<'a>) {
        self.net_log.add_entry_with_capture_mode(
            NetLogEventType::CookiePersistentStoreKeyLoadStarted,
            NetLogEventPhase::None,
            |capture_mode| cookie_keyed_load_net_log_params(key, capture_mode),
        );
        let net_log = self.net_log;
        let key_owned = key.to_owned();
        self.backend.load_cookies_for_key(
            Some(key),
            Box::new(move |cookies| {
                Self::complete_keyed_load(net_log, &key_owned, loaded_callback, cookies);
            }),
        );
    }

    /// `AddCookie`.
    pub fn add_cookie(&mut self, cc: &CanonicalCookie) {
        self.backend.add_cookie(cc);
    }

    /// `UpdateCookieAccessTime`.
    pub fn update_cookie_access_time(&mut self, cc: &CanonicalCookie) {
        self.backend.update_cookie_access_time(cc);
    }

    /// `DeleteCookie`.
    pub fn delete_cookie(&mut self, cc: &CanonicalCookie) {
        self.backend.delete_cookie(cc);
    }

    /// `SetForceKeepSessionState`. This store never discards session-only cookies,
    /// so this has no effect.
    pub fn set_force_keep_session_state(&mut self) {}

    /// `SetBeforeCommitCallback`.
    pub fn set_before_commit_callback(&mut self, callback: Box<dyn FnMut()>) {
        self.backend.set_before_commit_callback(callback);
    }

    /// `Flush`: writes all pending operations, then calls `callback` if given.
    pub fn flush(&mut self, callback: Option<Box<dyn FnOnce() + 'a>>) {
        self.backend.flush(callback);
    }

    /// `GetQueueLengthForTesting`.
    pub fn get_queue_length_for_testing(&self) -> usize {
        self.backend.get_queue_length_for_testing()
    }

    /// `IsBackendInitializedForTesting`.
    pub fn is_backend_initialized_for_testing(&self) -> bool {
        self.backend.is_initialized_for_testing()
    }

    /// Writes the pending operations if the 30 second timer of the batch has
    /// fired. The caller calls this, since there is no timer in the port.
    pub fn commit_if_due(&mut self) {
        self.backend.commit_if_due();
    }

    /// Starts the loads that waited for the crypto delegate. The caller calls this
    /// when the callback of `CookieCryptoDelegate::init` has run and the load did
    /// not run at once.
    pub fn crypto_init_completed(&mut self) {
        self.backend.run_ready_parked_tasks();
    }

    /// `DatabaseErrorCallback`. See [`Backend::database_error_callback`].
    pub fn database_error_callback(&mut self, error: i32, catastrophic: bool) {
        self.backend.database_error_callback(error, catastrophic);
    }

    /// `CompleteLoad`.
    fn complete_load(
        net_log: NetLogWithSource<'a>,
        callback: LoadedCallback<'a>,
        cookie_list: Vec<CanonicalCookie>,
    ) {
        net_log.end_event(NetLogEventType::CookiePersistentStoreLoad);
        callback(cookie_list);
    }

    /// `CompleteKeyedLoad`.
    fn complete_keyed_load(
        net_log: NetLogWithSource<'a>,
        key: &str,
        callback: LoadedCallback<'a>,
        cookie_list: Vec<CanonicalCookie>,
    ) {
        net_log.add_event_with_string_params(
            NetLogEventType::CookiePersistentStoreKeyLoadCompleted,
            "domain",
            key,
        );
        callback(cookie_list);
    }
}

impl Drop for SQLitePersistentCookieStore<'_> {
    fn drop(&mut self) {
        self.net_log.add_event_with_string_params(
            NetLogEventType::CookiePersistentStoreClosed,
            "type",
            "SQLitePersistentCookieStore",
        );
        self.backend.close();
    }
}

#[cfg(test)]
mod tests;
