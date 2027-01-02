// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of the `TEST_F` cases of `CrossOriginStorageRegistryTest` in
//! `content/browser/cross_origin_storage/cross_origin_storage_registry_unittest.cc`:
//! nine of its ten tests. `WriteStreamCopiesSharedMemoryBeforeHashing` is not
//! ported; see `lib.rs`.
//!
//! The C++ tests wait on `TestFuture` and on `BrowserTaskEnvironment`. Here the
//! tests run on the calling thread: [`Fixture::pump`] runs the backend queue of
//! the registry, the UI queue and the staging queue of the fake environment
//! until none has work left. Each operation is followed by a pump, so its
//! callback has run when the operation returns.
//!
//! The profile directory is a fresh directory under `std::env::temp_dir()`,
//! removed with the fixture. The C++ reads the total disk space of the machine;
//! the tests pass `None`, so the default maximum resource size applies.

use std::cell::{Cell, RefCell};
use std::fs;
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::OnceLock;
use std::time::{SystemTime, UNIX_EPOCH};

use chromium_base::task::TaskQueue;
use chromium_mojom::bindings::DataPipeConsumer;
use content_browser_s1::cross_origin_storage_types::{
    cos_constants, CrossOriginStorageAccessSpec, CrossOriginStorageAlgorithm,
    CrossOriginStorageHash, CrossOriginStorageStatus,
};
use content_public_s6::cross_origin_storage_staging_writer::{
    CrossOriginStorageStagingWriter, OsStagingFile, PipeWatcher, StagingEnvironment,
    StagingWriterResult,
};
use crypto_s1::hash::sha256;
use crypto_s1::primitives::Primitives;
use crypto_s1::reference::ReferencePrimitives;
use net_base_s1::registry_controlled_domain::{RuleList, SuffixSet};
use net_base_s6::is_potentially_trustworthy::TrustworthyDeps;
use third_party_api::icu::Idna;
use url_4::component::Component;
use url_parse_s1::Url;
use url_s1::canon_internal::CanonChar;
use url_s1::canonicalizers::OtherCanonicalizers;
use url_s1::parsed::Parsed;
use url_s1::url_canon::{
    CanonHostInfo, CanonMode, CanonOutput, CharsetConverter, Replacements, SchemeType,
};
use url_s2::url_util::UrlFunctions;
use url_s3::origin::Origin;

use super::registry::{
    CrossOriginStorageBrowserContext, CrossOriginStorageOpenResult, CrossOriginStorageRegistry,
};

/// The profile directory of a test. Removed when the fixture is dropped.
struct ProfileDir(PathBuf);

impl ProfileDir {
    fn new() -> Self {
        static NEXT: AtomicU64 = AtomicU64::new(0);
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0);
        let path = std::env::temp_dir().join(format!(
            "cos-registry-test-{}-{}-{}",
            std::process::id(),
            nanos,
            NEXT.fetch_add(1, Ordering::Relaxed)
        ));
        fs::create_dir_all(&path).expect("profile directory");
        Self(path)
    }
}

impl Drop for ProfileDir {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

/// `TestBrowserContext`: the profile path, the off-the-record flag and the
/// registry slot of the context.
struct FakeBrowserContext {
    path: PathBuf,
    off_the_record: Cell<bool>,
    registry: RefCell<Option<Rc<CrossOriginStorageRegistry>>>,
}

impl FakeBrowserContext {
    fn new(path: PathBuf) -> Self {
        Self {
            path,
            off_the_record: Cell::new(false),
            registry: RefCell::new(None),
        }
    }
}

impl CrossOriginStorageBrowserContext for FakeBrowserContext {
    fn get_path(&self) -> PathBuf {
        self.path.clone()
    }

    fn is_off_the_record(&self) -> bool {
        self.off_the_record.get()
    }

    fn cos_registry_slot(&self) -> &RefCell<Option<Rc<CrossOriginStorageRegistry>>> {
        &self.registry
    }
}

/// The staging environment of the tests: the reference primitives, real files,
/// and a queue on which the deletions that the C++ posts to the thread pool run.
struct FakeEnv {
    primitives: ReferencePrimitives,
    staging: TaskQueue,
}

impl StagingEnvironment for FakeEnv {
    fn primitives(&self) -> &dyn Primitives {
        &self.primitives
    }

    fn thread_pool_running(&self) -> bool {
        true
    }

    fn post_delete_file(&self, path: PathBuf) {
        self.staging.post(move || {
            let _ = fs::remove_file(&path);
        });
    }

    fn delete_file(&self, path: &Path) -> bool {
        fs::remove_file(path).is_ok()
    }

    /// No test of this file streams a data pipe: the only one is
    /// `WriteStreamCopiesSharedMemoryBeforeHashing`, which is not ported. A
    /// call here fails the test instead of watching nothing.
    fn watch_data_pipe(&self, _pipe: &DataPipeConsumer) -> Box<dyn PipeWatcher> {
        panic!("no test of this file streams a data pipe");
    }
}

/// The IDNA mapping of the tests: none, as in the default `Url`.
struct NoIdna;

impl Idna for NoIdna {
    fn to_ascii(&self, _host: &[u16]) -> Option<Vec<u16>> {
        None
    }
}

static NO_IDNA: NoIdna = NoIdna;

/// The public suffix list of the tests: none. With no rules, a host's
/// registrable domain is its last two labels.
fn no_suffixes() -> &'static RuleList {
    static RULES: OnceLock<RuleList> = OnceLock::new();
    RULES.get_or_init(|| RuleList::new(&[], &[]))
}

/// The URL functions of `url_parse_s1::Url`, as a type of this crate: the
/// traits and `Url` are both foreign here, so `Url` cannot implement
/// `TrustworthyDeps` directly. Every call goes to `Url::default()`.
struct UrlDeps;

impl TrustworthyDeps for UrlDeps {
    fn idna(&self) -> &dyn Idna {
        &NO_IDNA
    }

    fn suffix_set(&self) -> &dyn SuffixSet {
        no_suffixes()
    }
}

/// The `UrlFunctions` and `OtherCanonicalizers` of [`UrlDeps`]: each call is
/// the call of `Url::default()`.
impl OtherCanonicalizers for UrlDeps {
    fn canonicalize_path<T: CanonChar>(
        &self,
        path: Option<&[T]>,
        canon_mode: CanonMode,
        output: &mut CanonOutput,
        out_path: &mut Component,
    ) -> bool {
        Url::default().canonicalize_path(path, canon_mode, output, out_path)
    }

    fn canonicalize_file_host<T: CanonChar>(
        &self,
        spec: &[T],
        host: &Component,
        output: &mut CanonOutput,
        out_host: &mut Component,
    ) -> bool {
        Url::default().canonicalize_file_host(spec, host, output, out_host)
    }

    fn canonicalize_non_special_host<T: CanonChar>(
        &self,
        spec: &[T],
        host: &Component,
        output: &mut CanonOutput,
        out_host: &mut Component,
    ) -> bool {
        Url::default().canonicalize_non_special_host(spec, host, output, out_host)
    }

    fn canonicalize_standard_url<T: CanonChar>(
        &self,
        spec: &[T],
        parsed: &Parsed,
        scheme_type: SchemeType,
        query_converter: Option<&mut dyn CharsetConverter>,
        output: &mut CanonOutput,
        new_parsed: &mut Parsed,
    ) -> bool {
        Url::default().canonicalize_standard_url(
            spec,
            parsed,
            scheme_type,
            query_converter,
            output,
            new_parsed,
        )
    }
}

impl UrlFunctions for UrlDeps {
    fn extract_scheme<T: CanonChar>(&self, spec: &[T], scheme: &mut Component) -> bool {
        UrlFunctions::extract_scheme(&Url::default(), spec, scheme)
    }

    fn parse_file_url<T: CanonChar>(&self, spec: &[T]) -> Parsed {
        Url::default().parse_file_url(spec)
    }

    fn parse_file_system_url<T: CanonChar>(&self, spec: &[T]) -> Parsed {
        Url::default().parse_file_system_url(spec)
    }

    fn parse_standard_url<T: CanonChar>(&self, spec: &[T]) -> Parsed {
        Url::default().parse_standard_url(spec)
    }

    fn parse_non_special_url_internal<T: CanonChar>(
        &self,
        spec: &[T],
        trim_path_end: bool,
    ) -> Parsed {
        Url::default().parse_non_special_url_internal(spec, trim_path_end)
    }

    fn parse_path_url<T: CanonChar>(&self, spec: &[T], trim_path_end: bool) -> Parsed {
        Url::default().parse_path_url(spec, trim_path_end)
    }

    fn is_relative_url<T: CanonChar>(
        &self,
        base_spec: &[u8],
        base_parsed: &Parsed,
        relative: &[T],
        is_base_hierarchical: bool,
        is_relative: &mut bool,
        relative_component: &mut Component,
    ) -> bool {
        UrlFunctions::is_relative_url(
            &Url::default(),
            base_spec,
            base_parsed,
            relative,
            is_base_hierarchical,
            is_relative,
            relative_component,
        )
    }
    #[allow(clippy::too_many_arguments)]
    fn resolve_relative_url<T: CanonChar>(
        &self,
        base_spec: &[u8],
        base_parsed: &Parsed,
        is_base_file: bool,
        relative: &[T],
        relative_component: Component,
        charset_converter: Option<&mut dyn CharsetConverter>,
        output: &mut CanonOutput,
        output_parsed: &mut Parsed,
    ) -> bool {
        UrlFunctions::resolve_relative_url(
            &Url::default(),
            base_spec,
            base_parsed,
            is_base_file,
            relative,
            relative_component,
            charset_converter,
            output,
            output_parsed,
        )
    }

    fn canonicalize_ip_address<T: CanonChar>(
        &self,
        host_view: &[T],
        output: &mut CanonOutput,
        host_info: &mut CanonHostInfo,
    ) {
        Url::default().canonicalize_ip_address(host_view, output, host_info)
    }

    fn parsed_length(&self, parsed: &Parsed) -> i32 {
        Url::default().parsed_length(parsed)
    }

    fn parsed_count_characters_before_ref(&self, parsed: &Parsed) -> i32 {
        Url::default().parsed_count_characters_before_ref(parsed)
    }

    fn parsed_get_content(&self, parsed: &Parsed) -> Component {
        Url::default().parsed_get_content(parsed)
    }

    fn default_port_for_scheme<T: CanonChar>(&self, scheme: &[T]) -> i32 {
        Url::default().default_port_for_scheme(scheme)
    }

    fn extract_file_name<T: CanonChar>(
        &self,
        spec: &[T],
        path: &Component,
        file_component: &mut Component,
    ) {
        Url::default().extract_file_name(spec, path, file_component)
    }
    #[allow(clippy::too_many_arguments)]
    fn replace_standard_url<T: CanonChar>(
        &self,
        base: &[u8],
        base_parsed: &Parsed,
        replacements: &Replacements<'_, T>,
        scheme_type: SchemeType,
        charset_converter: Option<&mut dyn CharsetConverter>,
        output: &mut CanonOutput,
        new_parsed: &mut Parsed,
    ) -> bool {
        Url::default().replace_standard_url(
            base,
            base_parsed,
            replacements,
            scheme_type,
            charset_converter,
            output,
            new_parsed,
        )
    }
}

/// `ComputeHashForString`: the declared hash of `payload`, which is its SHA-256.
fn compute_hash_for_string(payload: &[u8]) -> CrossOriginStorageHash {
    let digest = sha256(&ReferencePrimitives, payload);
    let hex: String = digest.iter().map(|byte| format!("{byte:02x}")).collect();
    CrossOriginStorageHash::create(CrossOriginStorageAlgorithm::Sha256, hex.as_bytes())
        .expect("a SHA-256 digest in lowercase hex is a valid hash")
}

/// An origin made from a URL, as `url::Origin::Create(GURL(text))`.
fn origin(text: &str) -> Origin {
    Origin::create(&UrlDeps, &url_parse_s1::gurl(text))
}

/// `CrossOriginStorageRegistryTest`: the profile, the browser context, and the
/// queues that a `TestFuture` would otherwise wait on.
struct Fixture {
    profile: ProfileDir,
    context: FakeBrowserContext,
    env: Rc<FakeEnv>,
    ui: Rc<TaskQueue>,
}

impl Fixture {
    fn new() -> Self {
        let profile = ProfileDir::new();
        let context = FakeBrowserContext::new(profile.0.clone());
        Self {
            profile,
            context,
            env: Rc::new(FakeEnv {
                primitives: ReferencePrimitives,
                staging: TaskQueue::default(),
            }),
            ui: Rc::new(TaskQueue::default()),
        }
    }

    /// `registry()`: the registry of the context, created on first use. `None`
    /// for an off-the-record context.
    fn registry(&self) -> Option<Rc<CrossOriginStorageRegistry>> {
        let env: Rc<dyn StagingEnvironment> = self.env.clone();
        CrossOriginStorageRegistry::get_or_create_for_browser_context(
            &self.context,
            Rc::new(UrlDeps),
            env,
            Rc::clone(&self.ui),
            None,
        )
    }

    fn registry_or_panic(&self) -> Rc<CrossOriginStorageRegistry> {
        self.registry().expect("the registry of a regular profile")
    }

    /// The registry of the context, if one exists. Unlike [`Self::registry`],
    /// this never creates one.
    fn existing_registry(&self) -> Option<Rc<CrossOriginStorageRegistry>> {
        self.context.registry.borrow().clone()
    }

    /// Runs the backend queue, the UI queue and the staging queue until none of
    /// them has work left. This takes the place of the waits on `TestFuture`.
    fn pump(&self) {
        loop {
            if let Some(registry) = self.existing_registry() {
                registry.backend_queue().run_until_idle();
            }
            self.ui.run_until_idle();
            self.env.staging.run_until_idle();
            let backend_pending = self
                .existing_registry()
                .map_or(0, |registry| registry.backend_queue().pending_count());
            if backend_pending + self.ui.pending_count() + self.env.staging.pending_count() == 0 {
                break;
            }
        }
    }

    fn root_dir(&self) -> PathBuf {
        self.context.get_path().join("CrossOriginStorage")
    }

    fn staging_dir(&self) -> PathBuf {
        self.root_dir().join("staging")
    }

    fn blob_path(&self, hash: &CrossOriginStorageHash) -> PathBuf {
        self.root_dir()
            .join("blobs")
            .join("sha256")
            .join(hash.value())
    }

    fn staging_file_count(&self) -> usize {
        fs::read_dir(self.staging_dir())
            .map(|entries| entries.flatten().count())
            .unwrap_or(0)
    }

    fn staging_dir_is_empty(&self) -> bool {
        fs::read_dir(self.staging_dir())
            .map(|mut entries| entries.next().is_none())
            .unwrap_or(false)
    }

    /// `CreateStagingWriter(algorithm, callback)`, run to completion. `None` if
    /// the callback gets no writer.
    fn create_staging_writer(
        &self,
        algorithm: CrossOriginStorageAlgorithm,
    ) -> Option<CrossOriginStorageStagingWriter<OsStagingFile>> {
        let slot: Rc<RefCell<Option<Option<CrossOriginStorageStagingWriter<OsStagingFile>>>>> =
            Rc::new(RefCell::new(None));
        let sink = Rc::clone(&slot);
        self.registry_or_panic().create_staging_writer(
            algorithm,
            Box::new(move |writer| *sink.borrow_mut() = Some(writer)),
        );
        self.pump();
        let delivered = slot.borrow_mut().take();
        delivered.expect("CreateStagingWriter calls back")
    }

    /// `Commit(hash, caller, access_spec, staging_result)`, run to completion.
    fn commit(
        &self,
        hash: &CrossOriginStorageHash,
        caller: &Origin,
        access_spec: CrossOriginStorageAccessSpec,
        staging_result: StagingWriterResult,
    ) -> CrossOriginStorageStatus {
        let slot: Rc<Cell<Option<CrossOriginStorageStatus>>> = Rc::new(Cell::new(None));
        let sink = Rc::clone(&slot);
        self.registry_or_panic().commit(
            hash.clone(),
            caller.clone(),
            access_spec,
            staging_result,
            Box::new(move |status| sink.set(Some(status))),
        );
        self.pump();
        slot.get().expect("Commit calls back")
    }

    /// `OpenForRead(hash, caller, update_access_time = true)`, run to completion.
    fn open_for_read(
        &self,
        caller: &Origin,
        hash: &CrossOriginStorageHash,
    ) -> CrossOriginStorageOpenResult {
        let slot: Rc<RefCell<Option<CrossOriginStorageOpenResult>>> = Rc::new(RefCell::new(None));
        let sink = Rc::clone(&slot);
        self.registry_or_panic().open_for_read(
            hash.clone(),
            caller.clone(),
            true,
            Box::new(move |result| *sink.borrow_mut() = Some(result)),
        );
        self.pump();
        let delivered = slot.borrow_mut().take();
        delivered.expect("OpenForRead calls back")
    }

    /// `StageAndCommit`: writes `payload` into a staging file with a writer,
    /// then commits it under `claimed_hash`.
    fn stage_and_commit(
        &self,
        caller: &Origin,
        claimed_hash: &CrossOriginStorageHash,
        payload: &[u8],
        spec: CrossOriginStorageAccessSpec,
    ) -> CrossOriginStorageStatus {
        let mut writer = self
            .create_staging_writer(claimed_hash.algorithm())
            .expect("a staging writer");
        assert_eq!(writer.append(payload), CrossOriginStorageStatus::Success);
        let write_result = writer.finish(None);
        assert_eq!(write_result.status, CrossOriginStorageStatus::Success);
        self.commit(claimed_hash, caller, spec, write_result)
    }

    /// `SynchronouslyResetBackendForTesting()`, then the browser context and its
    /// registry go away. The profile directory stays.
    fn shut_down(&mut self) {
        if let Some(registry) = self.existing_registry() {
            registry.synchronously_reset_backend_for_testing();
        }
        let registry = self.context.registry.borrow_mut().take();
        drop(registry);
    }

    /// A new browser context on the same profile directory.
    fn start_up(&mut self) {
        self.context = FakeBrowserContext::new(self.profile.0.clone());
    }
}

#[test]
fn off_the_record_browser_context_returns_null() {
    let fixture = Fixture::new();
    fixture.context.off_the_record.set(true);
    assert!(!fixture.context.get_path().as_os_str().is_empty());
    assert!(fixture.registry().is_none());
}

#[test]
fn commit_matching_and_mismatched_digest() {
    let fixture = Fixture::new();
    let origin_a = origin("https://a.example.com");
    let payload: &[u8] = b"shared wasm module payload";
    let correct_hash = compute_hash_for_string(payload);
    let wrong_hash = compute_hash_for_string(b"different payload");
    let spec = CrossOriginStorageAccessSpec::default();

    // Mismatched digest is rejected with kDataError and not stored.
    assert_eq!(
        fixture.stage_and_commit(&origin_a, &wrong_hash, payload, spec.clone()),
        CrossOriginStorageStatus::DataError
    );
    assert_eq!(
        fixture.open_for_read(&origin_a, &correct_hash).status,
        CrossOriginStorageStatus::NotFound
    );

    // Opaque, non-trustworthy HTTP, and non-HTTP(S) origins are rejected with
    // kInvalidArgument.
    assert_eq!(
        fixture.stage_and_commit(&Origin::new(), &correct_hash, payload, spec.clone()),
        CrossOriginStorageStatus::InvalidArgument
    );
    assert_eq!(
        fixture.stage_and_commit(
            &origin("http://insecure.example.com"),
            &correct_hash,
            payload,
            spec.clone()
        ),
        CrossOriginStorageStatus::InvalidArgument
    );
    assert_eq!(
        fixture.stage_and_commit(
            &origin("chrome-extension://abcdefghijklmnopqrstuvwxyz"),
            &correct_hash,
            payload,
            spec.clone()
        ),
        CrossOriginStorageStatus::InvalidArgument
    );

    // Committing a path outside `staging/` fails without deleting the external
    // file, and committing a non-existent path inside `staging/` fails cleanly.
    let valid_digest = sha256(&ReferencePrimitives, payload);
    let external_path = fixture.context.get_path().join("external_file.dat");
    fs::write(&external_path, payload).expect("external file");

    let mut outside_result = StagingWriterResult::default();
    outside_result.status = CrossOriginStorageStatus::Success;
    outside_result.path = external_path.clone();
    outside_result.digest = valid_digest.to_vec();
    assert_eq!(
        fixture.commit(&correct_hash, &origin_a, spec.clone(), outside_result),
        CrossOriginStorageStatus::OperationFailed
    );
    assert!(external_path.exists());

    let mut missing_result = StagingWriterResult::default();
    missing_result.status = CrossOriginStorageStatus::Success;
    missing_result.path = fixture.staging_dir().join("missing.tmp");
    missing_result.digest = valid_digest.to_vec();
    assert_eq!(
        fixture.commit(&correct_hash, &origin_a, spec.clone(), missing_result),
        CrossOriginStorageStatus::OperationFailed
    );

    // A failed staging result status (kQuotaExceeded) is kept by Commit, rather
    // than becoming a generic kOperationFailed.
    let mut failed_staging_result = StagingWriterResult::default();
    failed_staging_result.status = CrossOriginStorageStatus::QuotaExceeded;
    assert_eq!(
        fixture.commit(
            &correct_hash,
            &origin_a,
            spec.clone(),
            failed_staging_result
        ),
        CrossOriginStorageStatus::QuotaExceeded
    );

    // A matching digest commits, and can be read back by the storing origin.
    assert_eq!(
        fixture.stage_and_commit(&origin_a, &correct_hash, payload, spec),
        CrossOriginStorageStatus::Success
    );
    let read_res = fixture.open_for_read(&origin_a, &correct_hash);
    assert_eq!(read_res.status, CrossOriginStorageStatus::Success);
    assert_eq!(read_res.size, payload.len() as i64);
    assert_eq!(
        fs::read(&read_res.path).expect("the committed blob"),
        payload
    );
}

#[test]
fn access_control_same_site_allowed_origins_and_wildcard() {
    let fixture = Fixture::new();
    let storing_origin = origin("https://app.example.com");
    let same_site_origin = origin("https://sub.example.com");
    let allowed_cross_origin = origin("https://partner.other.test");
    let same_site_allowed_cross_origin = origin("https://sub.other.test");
    let disallowed_cross_origin = origin("https://stranger.evil.test");

    let payload: &[u8] = b"cross-origin asset";
    let hash = compute_hash_for_string(payload);

    // 1. Commit with default visibility (same-site only).
    let default_spec = CrossOriginStorageAccessSpec::default();
    assert_eq!(
        fixture.stage_and_commit(&storing_origin, &hash, payload, default_spec),
        CrossOriginStorageStatus::Success
    );

    // The storing origin and a same-site origin can read.
    assert_eq!(
        fixture.open_for_read(&storing_origin, &hash).status,
        CrossOriginStorageStatus::Success
    );
    assert_eq!(
        fixture.open_for_read(&same_site_origin, &hash).status,
        CrossOriginStorageStatus::Success
    );

    // Cross-site origins and opaque origins get kNotFound, which is the same
    // answer as for a missing entry.
    assert_eq!(
        fixture.open_for_read(&allowed_cross_origin, &hash).status,
        CrossOriginStorageStatus::NotFound
    );
    assert_eq!(
        fixture
            .open_for_read(&same_site_allowed_cross_origin, &hash)
            .status,
        CrossOriginStorageStatus::NotFound
    );
    assert_eq!(
        fixture.open_for_read(&Origin::new(), &hash).status,
        CrossOriginStorageStatus::NotFound
    );

    // 2. An additive upgrade: a deduplicated Commit grants access to
    // allowed_cross_origin, which extends to its same-site subdomains.
    let grant_partner_spec =
        CrossOriginStorageAccessSpec::new_allowed_origins(vec![allowed_cross_origin.clone()]);
    assert_eq!(
        fixture.stage_and_commit(&storing_origin, &hash, payload, grant_partner_spec),
        CrossOriginStorageStatus::Success
    );

    assert_eq!(
        fixture.open_for_read(&allowed_cross_origin, &hash).status,
        CrossOriginStorageStatus::Success
    );
    assert_eq!(
        fixture
            .open_for_read(&same_site_allowed_cross_origin, &hash)
            .status,
        CrossOriginStorageStatus::Success
    );
    assert_eq!(
        fixture
            .open_for_read(&disallowed_cross_origin, &hash)
            .status,
        CrossOriginStorageStatus::NotFound
    );

    // 3. A deduplicated Commit by another origin with any origin upgrades the
    // visibility to every origin that is not opaque.
    let wildcard_spec = CrossOriginStorageAccessSpec::new_any_origin();
    assert_eq!(
        fixture.stage_and_commit(&allowed_cross_origin, &hash, payload, wildcard_spec),
        CrossOriginStorageStatus::Success
    );
    assert_eq!(
        fixture
            .open_for_read(&disallowed_cross_origin, &hash)
            .status,
        CrossOriginStorageStatus::Success
    );
}

#[test]
fn stale_metadata_not_inherited_when_blob_is_missing_on_disk() {
    let fixture = Fixture::new();
    let origin_a = origin("https://a.example.com");
    let origin_b = origin("https://b.other.test");
    let payload: &[u8] = b"transient blob";
    let hash = compute_hash_for_string(payload);

    // Commit with any-origin visibility.
    assert_eq!(
        fixture.stage_and_commit(
            &origin_a,
            &hash,
            payload,
            CrossOriginStorageAccessSpec::new_any_origin()
        ),
        CrossOriginStorageStatus::Success
    );

    // The blob file is deleted from disk while its metadata is still in memory
    // and in metadata.json.
    fs::remove_file(fixture.blob_path(&hash)).expect("the committed blob");

    // A new commit with restricted (same-site only) visibility must not inherit
    // the stale any-origin grant.
    assert_eq!(
        fixture.stage_and_commit(
            &origin_a,
            &hash,
            payload,
            CrossOriginStorageAccessSpec::default()
        ),
        CrossOriginStorageStatus::Success
    );

    assert_eq!(
        fixture.open_for_read(&origin_b, &hash).status,
        CrossOriginStorageStatus::NotFound
    );
    assert_eq!(
        fixture.open_for_read(&origin_a, &hash).status,
        CrossOriginStorageStatus::Success
    );
}

#[test]
fn persistence_across_restarts_and_startup_staging_sweep() {
    let mut fixture = Fixture::new();
    let origin_b = origin("https://b.other.test");
    let origin_c = origin("https://c.unrelated.test");
    let localhost_origin = origin("http://localhost:8080");
    let payload: &[u8] = b"persisted payload";
    let hash = compute_hash_for_string(payload);
    let wildcard_payload: &[u8] = b"wildcard persisted payload";
    let wildcard_hash = compute_hash_for_string(wildcard_payload);

    assert_eq!(
        fixture.stage_and_commit(
            &localhost_origin,
            &hash,
            payload,
            CrossOriginStorageAccessSpec::new_allowed_origins(vec![origin_b.clone()])
        ),
        CrossOriginStorageStatus::Success
    );
    assert_eq!(
        fixture.stage_and_commit(
            &origin_b,
            &wildcard_hash,
            wildcard_payload,
            CrossOriginStorageAccessSpec::new_any_origin()
        ),
        CrossOriginStorageStatus::Success
    );

    // An orphaned file in the staging directory and an unindexed file in the
    // blobs directory stand for an interrupted write before the restart.
    let orphan_staging_file = fixture.staging_dir().join("orphan.tmp");
    fs::write(&orphan_staging_file, b"interrupted write").expect("orphaned staging file");
    assert!(orphan_staging_file.exists());
    let orphan_blob_file = fixture
        .root_dir()
        .join("blobs")
        .join("sha256")
        .join("f".repeat(64));
    fs::write(&orphan_blob_file, b"unindexed blob").expect("unindexed blob");
    assert!(orphan_blob_file.exists());

    // Shut the registry down, keep the profile directory, and start a new
    // browser context on it.
    fixture.shut_down();
    fixture.start_up();

    // The loopback http origin, the allowed origins and the any-origin grant
    // all survive the reload, and both orphaned files are swept.
    assert_eq!(
        fixture.open_for_read(&localhost_origin, &hash).status,
        CrossOriginStorageStatus::Success
    );
    assert_eq!(
        fixture.open_for_read(&origin_c, &wildcard_hash).status,
        CrossOriginStorageStatus::Success
    );
    let read_res = fixture.open_for_read(&origin_b, &hash);
    assert_eq!(read_res.status, CrossOriginStorageStatus::Success);
    assert_eq!(fs::read(&read_res.path).expect("the blob"), payload);
    assert!(!orphan_staging_file.exists());
    assert!(!orphan_blob_file.exists());
}

#[test]
fn corrupt_or_incompatible_metadata_recovers_cleanly() {
    let mut fixture = Fixture::new();
    let origin_a = origin("https://a.example.com");
    let payload: &[u8] = b"payload before corruption";
    let hash = compute_hash_for_string(payload);

    assert_eq!(
        fixture.stage_and_commit(
            &origin_a,
            &hash,
            payload,
            CrossOriginStorageAccessSpec::default()
        ),
        CrossOriginStorageStatus::Success
    );

    let metadata_path = fixture.root_dir().join("metadata.json");
    let blob_path = fixture.blob_path(&hash);

    // 1. Corrupt JSON in metadata.json sweeps the existing blobs that are not
    // indexed, and later commits succeed.
    fixture.shut_down();
    fs::write(&metadata_path, b"{corrupt json").expect("corrupt metadata");
    assert!(blob_path.exists());

    fixture.start_up();
    assert_eq!(
        fixture.open_for_read(&origin_a, &hash).status,
        CrossOriginStorageStatus::NotFound
    );
    assert!(!blob_path.exists());
    assert_eq!(
        fixture.stage_and_commit(
            &origin_a,
            &hash,
            payload,
            CrossOriginStorageAccessSpec::default()
        ),
        CrossOriginStorageStatus::Success
    );

    // 2. An incompatible version in metadata.json starts clean as well, and
    // sweeps the unindexed blobs.
    fixture.shut_down();
    fs::write(&metadata_path, br#"{"version": 999, "entries": {}}"#)
        .expect("incompatible metadata");
    assert!(blob_path.exists());

    fixture.start_up();
    assert_eq!(
        fixture.open_for_read(&origin_a, &hash).status,
        CrossOriginStorageStatus::NotFound
    );
    assert!(!blob_path.exists());
}

#[test]
fn concurrent_staging_writers_and_aborted_writes_leave_no_stale_entries() {
    let fixture = Fixture::new();
    let origin_a = origin("https://a.example.com");
    let origin_b = origin("https://b.other.test");
    let origin_c = origin("https://c.partner.test");
    let payload: &[u8] = b"concurrent payload";
    let hash = compute_hash_for_string(payload);

    // Two staging writers for the same hash.
    let mut writer_1 = fixture
        .create_staging_writer(hash.algorithm())
        .expect("writer 1");
    let mut writer_2 = fixture
        .create_staging_writer(hash.algorithm())
        .expect("writer 2");

    // Writer 1 writes partial data and aborts. Writer 2 writes the full data
    // and commits for origin_b, with restricted visibility.
    assert_eq!(
        writer_1.append(b"partial"),
        CrossOriginStorageStatus::Success
    );
    writer_1.discard();
    fixture.pump();
    // The file of writer 1 is gone, and the file of writer 2 is still there.
    assert_eq!(fixture.staging_file_count(), 1);

    assert_eq!(writer_2.append(payload), CrossOriginStorageStatus::Success);
    let res_2 = writer_2.finish(None);
    assert_eq!(res_2.status, CrossOriginStorageStatus::Success);

    let restricted_spec = CrossOriginStorageAccessSpec::default();
    assert_eq!(
        fixture.commit(&hash, &origin_b, restricted_spec.clone(), res_2),
        CrossOriginStorageStatus::Success
    );

    // The aborted writer's origin has no read access, and the staging directory
    // is empty.
    assert_eq!(
        fixture.open_for_read(&origin_a, &hash).status,
        CrossOriginStorageStatus::NotFound
    );
    assert_eq!(
        fixture.open_for_read(&origin_b, &hash).status,
        CrossOriginStorageStatus::Success
    );
    assert!(fixture.staging_dir_is_empty());

    // Two more staging writers, which both commit on the same hash with
    // different origin grants.
    let mut writer_3 = fixture
        .create_staging_writer(hash.algorithm())
        .expect("writer 3");
    let mut writer_4 = fixture
        .create_staging_writer(hash.algorithm())
        .expect("writer 4");
    assert_eq!(writer_3.append(payload), CrossOriginStorageStatus::Success);
    assert_eq!(writer_4.append(payload), CrossOriginStorageStatus::Success);

    let res_3 = writer_3.finish(None);
    let res_4 = writer_4.finish(None);
    assert_ne!(res_3.path, res_4.path);

    let grant_c_spec = CrossOriginStorageAccessSpec::new_allowed_origins(vec![origin_c.clone()]);
    assert_eq!(
        fixture.commit(&hash, &origin_a, restricted_spec, res_3),
        CrossOriginStorageStatus::Success
    );
    assert_eq!(
        fixture.commit(&hash, &origin_b, grant_c_spec, res_4),
        CrossOriginStorageStatus::Success
    );
    assert_eq!(
        fixture.open_for_read(&origin_a, &hash).status,
        CrossOriginStorageStatus::Success
    );
    assert_eq!(
        fixture.open_for_read(&origin_c, &hash).status,
        CrossOriginStorageStatus::Success
    );
    assert!(fixture.staging_dir_is_empty());
}

#[test]
fn cancelled_create_staging_writer_cleans_up_off_ui_thread() {
    let fixture = Fixture::new();

    // 1. The receiver of the callback goes away before the writer is created.
    // The callback then receives the writer with no receiver, and the writer
    // must remove its staging file when it is dropped.
    let receiver: Rc<RefCell<Option<CrossOriginStorageStagingWriter<OsStagingFile>>>> =
        Rc::new(RefCell::new(None));
    let weak_receiver = Rc::downgrade(&receiver);
    drop(receiver);
    fixture.registry_or_panic().create_staging_writer(
        CrossOriginStorageAlgorithm::Sha256,
        Box::new(move |writer| {
            if let Some(receiver) = weak_receiver.upgrade() {
                *receiver.borrow_mut() = writer;
            }
        }),
    );
    fixture.pump();
    assert!(fixture.staging_dir_is_empty());

    // 2. A valid writer is received, and its wrapper is reset without
    // finishing the write.
    let writer = fixture
        .create_staging_writer(CrossOriginStorageAlgorithm::Sha256)
        .expect("a staging writer");
    drop(writer);
    fixture.pump();

    // Both cancelled staging files are closed and removed, and no .tmp file is
    // left behind.
    assert!(fixture.staging_dir_is_empty());
}

#[test]
fn allowed_origins_capacity_capped() {
    let fixture = Fixture::new();
    let storing_origin = origin("https://store.example.com");
    let payload: &[u8] = b"capacity test payload";
    let hash = compute_hash_for_string(payload);

    let first_batch: Vec<Origin> = (0..cos_constants::MAX_TARGET_ORIGINS_LENGTH)
        .map(|i| origin(&format!("https://site-{i}.test")))
        .collect();

    assert_eq!(
        fixture.stage_and_commit(
            &storing_origin,
            &hash,
            payload,
            CrossOriginStorageAccessSpec::new_allowed_origins(first_batch.clone())
        ),
        CrossOriginStorageStatus::Success
    );

    // Re-committing origins that are already present succeeds.
    assert_eq!(
        fixture.stage_and_commit(
            &storing_origin,
            &hash,
            payload,
            CrossOriginStorageAccessSpec::new_allowed_origins(vec![first_batch[0].clone()])
        ),
        CrossOriginStorageStatus::Success
    );

    // New origins past the limit still succeed, and the excess origins are
    // dropped.
    let excess_origin_1 = origin("https://excess-1.test");
    let excess_origin_2 = origin("https://excess-2.test");
    assert_eq!(
        fixture.stage_and_commit(
            &storing_origin,
            &hash,
            payload,
            CrossOriginStorageAccessSpec::new_allowed_origins(vec![
                excess_origin_1.clone(),
                excess_origin_2,
            ])
        ),
        CrossOriginStorageStatus::Success
    );
    assert_eq!(
        fixture.open_for_read(&first_batch[99], &hash).status,
        CrossOriginStorageStatus::Success
    );
    assert_eq!(
        fixture.open_for_read(&excess_origin_1, &hash).status,
        CrossOriginStorageStatus::NotFound
    );
}
