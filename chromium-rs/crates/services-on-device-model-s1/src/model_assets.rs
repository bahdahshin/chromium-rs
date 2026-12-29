// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `services/on_device_model/public/cpp/model_assets.h` and `.cc`.
//!
//! `base::File` is `BaseFile`, a `std::fs::File` that may be invalid.
//! `base::FilePath` is `PathBuf`. The C++ fingerprints are byte strings, so they
//! are `&[u8]` here. The OS read-ahead call `base::PreReadFile` is the
//! `FilePrefetch` trait, which the caller supplies. The Dawn version string is
//! passed to `get_program_cache_fingerprint` by the caller, since the Dawn
//! library is not in the tree.

use std::fs::{self, OpenOptions};
use std::path::{Path, PathBuf};

/// The size of the Dawn version string that `dawnProcGetVersion()` returns.
pub const DAWN_VERSION_SIZE: usize = 20;

const CACHE_FINGERPRINT_EXTENSION: &str = ".fingerprint";
const LEGACY_DAWN_VERSION_EXTENSION: &str = ".dawn_version";

/// `base::File`: an open file, or an invalid one.
#[derive(Debug, Default)]
pub struct BaseFile(Option<fs::File>);

impl BaseFile {
    /// An invalid file, `base::File()`.
    pub fn invalid() -> Self {
        Self(None)
    }

    /// Wraps an open file.
    pub fn from_std(file: fs::File) -> Self {
        Self(Some(file))
    }

    /// `base::File::IsValid()`.
    pub fn is_valid(&self) -> bool {
        self.0.is_some()
    }

    /// The open file, if the file is valid.
    pub fn as_std(&self) -> Option<&fs::File> {
        self.0.as_ref()
    }

    /// `base::File::Duplicate()`. The result is invalid if duplicating fails.
    pub fn duplicate(&self) -> Self {
        Self(self.0.as_ref().and_then(|file| file.try_clone().ok()))
    }

    /// `base::File::SetLength()`. Returns whether the length was set.
    pub fn set_length(&self, length: u64) -> bool {
        self.0
            .as_ref()
            .is_some_and(|file| file.set_len(length).is_ok())
    }

    /// `base::File::GetLength()`. `None` when the file is invalid or its length
    /// cannot be read.
    pub fn length(&self) -> Option<u64> {
        self.0
            .as_ref()?
            .metadata()
            .ok()
            .map(|metadata| metadata.len())
    }
}

/// `FilePrefetch`: asks the OS to read a file into its cache, as
/// `base::PreReadFile` does. Implementations call the OS; it is only a hint.
pub trait FilePrefetch {
    fn pre_read_file(&self, path: &Path, is_executable: bool, sequential: bool);
}

/// `PrefetchFile`: the Linux and ChromeOS arguments of `base::PreReadFile`.
pub fn prefetch_file(prefetch: &dyn FilePrefetch, path: &Path) {
    let is_executable = false;
    let sequential = true;
    prefetch.pre_read_file(path, is_executable, sequential);
}

/// `base::FilePath::AddExtension`. The extension is added to the base name of
/// `path`. As in the C++, a path whose base name is empty, `.` or `..` gives an
/// empty path, and an empty extension or `.` gives `path` unchanged. A `.` is
/// added before an extension that does not start with one, unless the path
/// already ends in `.`.
pub fn add_extension(path: &Path, extension: &str) -> PathBuf {
    let bytes = path.as_os_str().as_encoded_bytes();
    let base_start = bytes
        .iter()
        .rposition(|&byte| byte == b'/')
        .map_or(0, |i| i + 1);
    let base = &bytes[base_start..];
    if base.is_empty() || base == &b"."[..] || base == &b".."[..] {
        return PathBuf::new();
    }
    if extension.is_empty() || extension == "." {
        return path.to_path_buf();
    }
    let needs_separator =
        !extension.starts_with('.') && !bytes.is_empty() && bytes.last() != Some(&b'.');
    let mut result = path.as_os_str().to_os_string();
    if needs_separator {
        result.push(".");
    }
    result.push(extension);
    PathBuf::from(result)
}

/// `base::DeleteFile` without recursion: removes a file, or an empty directory.
fn delete_file(path: &Path) -> bool {
    if path.is_dir() {
        fs::remove_dir(path).is_ok()
    } else {
        fs::remove_file(path).is_ok()
    }
}

/// `base::File(path, FLAG_OPEN | FLAG_READ)`: opens an existing file to read.
fn open_read_only(path: &Path) -> BaseFile {
    match OpenOptions::new().read(true).open(path) {
        Ok(file) => BaseFile::from_std(file),
        Err(_) => BaseFile::invalid(),
    }
}

/// `base::File(path, FLAG_OPEN_ALWAYS | FLAG_READ | FLAG_WRITE)`: opens a
/// cache file for reading and writing, creating it if it is missing.
fn open_cache(path: &Path) -> BaseFile {
    match OpenOptions::new()
        .read(true)
        .write(true)
        .create(true)
        .truncate(false)
        .open(path)
    {
        Ok(file) => BaseFile::from_std(file),
        Err(_) => BaseFile::invalid(),
    }
}

/// `GetCacheFingerprintPath`: the file that holds the fingerprint of a cache.
pub fn get_cache_fingerprint_path(cache_path: &Path) -> PathBuf {
    add_extension(cache_path, CACHE_FINGERPRINT_EXTENSION)
}

/// `GetProgramCacheFingerprint`: the Chrome version number and the Dawn version,
/// which identify the program caches that may be reused.
pub fn get_program_cache_fingerprint(
    dawn_version: &[u8; DAWN_VERSION_SIZE],
    version_number: &str,
) -> Vec<u8> {
    let mut fingerprint = Vec::with_capacity(version_number.len() + 1 + DAWN_VERSION_SIZE);
    fingerprint.extend_from_slice(version_number.as_bytes());
    fingerprint.push(b'_');
    fingerprint.extend_from_slice(dawn_version);
    fingerprint
}

/// `OpenAndValidateCache`: opens a cache whose fingerprint file must match
/// `fingerprint`. A cache with a different fingerprint is truncated and given
/// the new fingerprint. If that fails, the fingerprint is removed and no cache
/// is returned, so a stale cache is never marked valid.
fn open_and_validate_cache(
    prefetch: &dyn FilePrefetch,
    path: &Path,
    fingerprint: &[u8],
) -> BaseFile {
    debug_assert!(!path.as_os_str().is_empty());
    let cache_file = open_cache(path);
    if !cache_file.is_valid() {
        return cache_file;
    }
    let fingerprint_path = get_cache_fingerprint_path(path);
    let fingerprint_match = fs::read(&fingerprint_path).is_ok_and(|cached| cached == fingerprint);
    if fingerprint_match {
        prefetch_file(prefetch, path);
        return cache_file;
    }
    // First run or the cache was written by a different configuration.
    // Invalidate by truncating the file to 0. If either step fails, drop the
    // fingerprint and skip the cache so a stale cache is never marked valid.
    if !cache_file.set_length(0) || fs::write(&fingerprint_path, fingerprint).is_err() {
        delete_file(&fingerprint_path);
        return BaseFile::invalid();
    }
    cache_file
}

/// `OpenWeightCache`: a weight cache. It is validated when it has a
/// fingerprint, and otherwise opened as it is.
fn open_weight_cache(prefetch: &dyn FilePrefetch, path: &Path, fingerprint: &[u8]) -> BaseFile {
    if path.as_os_str().is_empty() {
        return BaseFile::invalid();
    }
    if !fingerprint.is_empty() {
        return open_and_validate_cache(prefetch, path, fingerprint);
    }
    prefetch_file(prefetch, path);
    open_cache(path)
}

/// `OpenAndValidateProgramCache`: a program cache, validated against the Chrome
/// and Dawn versions. A legacy `.dawn_version` file is removed first.
fn open_and_validate_program_cache(
    prefetch: &dyn FilePrefetch,
    path: &Path,
    program_fingerprint: &[u8],
) -> BaseFile {
    if path.as_os_str().is_empty() {
        return BaseFile::invalid();
    }
    // Remove any legacy .dawn_version sidecar file so caches written before
    // Chrome version keying are rebuilt once and no stale file remains.
    delete_file(&add_extension(path, LEGACY_DAWN_VERSION_EXTENSION));
    open_and_validate_cache(prefetch, path, program_fingerprint)
}

/// `ModelAssetPaths`: where the files of a model are.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ModelAssetPaths {
    pub weights: PathBuf,
    pub sp_model: PathBuf,
    pub cache: PathBuf,
    pub encoder_cache: PathBuf,
    pub adapter_cache: PathBuf,
    pub program_cache: PathBuf,
    pub encoder_program_cache: PathBuf,
    pub adapter_program_cache: PathBuf,
    pub mtp_drafter_cache: PathBuf,
    pub mtp_drafter_program_cache: PathBuf,
    /// Identifies the configuration (e.g. backend type) that reads and writes
    /// the weight caches. If non-empty, each weight cache is truncated when its
    /// stored fingerprint differs. If empty, weight caches are opened as they
    /// are.
    pub weight_cache_fingerprint: Vec<u8>,
}

/// `ModelFile`: the weights of a model, as an open file or a path.
#[derive(Debug)]
pub enum ModelFile {
    File(BaseFile),
    Path(PathBuf),
}

impl ModelFile {
    pub fn from_file(file: BaseFile) -> Self {
        Self::File(file)
    }

    pub fn from_path(path: PathBuf) -> Self {
        Self::Path(path)
    }

    /// `ModelFile::file()`: the file, when the weights are a file. The C++
    /// CHECKs for this, and this port returns `None` instead.
    pub fn file(&self) -> Option<&BaseFile> {
        match self {
            Self::File(file) => Some(file),
            Self::Path(_) => None,
        }
    }

    /// `ModelFile::path()`: the path, when the weights are a path. `None` when
    /// they are a file.
    pub fn path(&self) -> Option<&Path> {
        match self {
            Self::Path(path) => Some(path),
            Self::File(_) => None,
        }
    }

    /// Whether the weights are a file.
    pub fn is_file(&self) -> bool {
        matches!(self, Self::File(_))
    }
}

impl Default for ModelFile {
    /// `ModelFile(mojo::DefaultConstruct::Tag)`: an invalid file.
    fn default() -> Self {
        Self::File(BaseFile::invalid())
    }
}

impl Clone for ModelFile {
    /// Duplicates the file, as the C++ copy does.
    fn clone(&self) -> Self {
        match self {
            Self::File(file) => Self::File(file.duplicate()),
            Self::Path(path) => Self::Path(path.clone()),
        }
    }
}

/// `ModelAssets`: the opened files of a model.
#[derive(Debug, Default)]
pub struct ModelAssets {
    pub weights: ModelFile,
    pub sp_model_path: PathBuf,
    pub cache: BaseFile,
    pub encoder_cache: BaseFile,
    pub adapter_cache: BaseFile,
    pub program_cache: BaseFile,
    pub encoder_program_cache: BaseFile,
    pub adapter_program_cache: BaseFile,
    pub mtp_drafter_cache: BaseFile,
    pub mtp_drafter_program_cache: BaseFile,
}

impl ModelAssets {
    /// `ModelAssets(ModelFile weights)`.
    pub fn new(weights: ModelFile) -> Self {
        Self {
            weights,
            ..Self::default()
        }
    }

    /// Convenience constructor which sets `weights` from a file.
    pub fn from_file(file: BaseFile) -> Self {
        Self::new(ModelFile::from_file(file))
    }

    /// Convenience constructor which sets `weights` from a path.
    pub fn from_path(path: PathBuf) -> Self {
        Self::new(ModelFile::from_path(path))
    }
}

impl Clone for ModelAssets {
    /// Duplicates every file, as the C++ copy does.
    fn clone(&self) -> Self {
        Self {
            weights: self.weights.clone(),
            sp_model_path: self.sp_model_path.clone(),
            cache: self.cache.duplicate(),
            encoder_cache: self.encoder_cache.duplicate(),
            adapter_cache: self.adapter_cache.duplicate(),
            program_cache: self.program_cache.duplicate(),
            encoder_program_cache: self.encoder_program_cache.duplicate(),
            adapter_program_cache: self.adapter_program_cache.duplicate(),
            mtp_drafter_cache: self.mtp_drafter_cache.duplicate(),
            mtp_drafter_program_cache: self.mtp_drafter_program_cache.duplicate(),
        }
    }
}

/// `LoadModelAssets`: opens the files of a model. `program_fingerprint` is
/// `get_program_cache_fingerprint` of the running Chrome and Dawn versions.
pub fn load_model_assets(
    paths: &ModelAssetPaths,
    prefetch: &dyn FilePrefetch,
    program_fingerprint: &[u8],
) -> ModelAssets {
    if !paths.weights.as_os_str().is_empty() {
        prefetch_file(prefetch, &paths.weights);
    }
    let weights = if paths.weights.as_os_str().is_empty() {
        ModelFile::from_path(paths.weights.clone())
    } else {
        ModelFile::from_file(open_read_only(&paths.weights))
    };
    let mut assets = ModelAssets::new(weights);
    // Weight caches are validated against the configuration that uses them,
    // and program caches against the Chrome and Dawn versions.
    let weight_fingerprint = paths.weight_cache_fingerprint.as_slice();
    assets.cache = open_weight_cache(prefetch, &paths.cache, weight_fingerprint);
    assets.encoder_cache = open_weight_cache(prefetch, &paths.encoder_cache, weight_fingerprint);
    assets.adapter_cache = open_weight_cache(prefetch, &paths.adapter_cache, weight_fingerprint);
    assets.mtp_drafter_cache =
        open_weight_cache(prefetch, &paths.mtp_drafter_cache, weight_fingerprint);
    assets.program_cache =
        open_and_validate_program_cache(prefetch, &paths.program_cache, program_fingerprint);
    assets.encoder_program_cache = open_and_validate_program_cache(
        prefetch,
        &paths.encoder_program_cache,
        program_fingerprint,
    );
    assets.adapter_program_cache = open_and_validate_program_cache(
        prefetch,
        &paths.adapter_program_cache,
        program_fingerprint,
    );
    assets.mtp_drafter_program_cache = open_and_validate_program_cache(
        prefetch,
        &paths.mtp_drafter_program_cache,
        program_fingerprint,
    );
    assets
}

/// `AdaptationAssetPaths`: where the files of an adaptation are.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct AdaptationAssetPaths {
    pub weights: PathBuf,
}

/// `AdaptationAssets`: the opened files of an adaptation.
#[derive(Debug, Default)]
pub struct AdaptationAssets {
    // The C++ notes that these two members should be a ModelFile.
    pub weights: BaseFile,
    pub weights_path: PathBuf,
}

impl Clone for AdaptationAssets {
    fn clone(&self) -> Self {
        Self {
            weights: self.weights.duplicate(),
            weights_path: self.weights_path.clone(),
        }
    }
}

/// `LoadAdaptationAssets`. The C++ leaves `weights_path` empty, and so does this.
pub fn load_adaptation_assets(
    paths: &AdaptationAssetPaths,
    prefetch: &dyn FilePrefetch,
) -> AdaptationAssets {
    let mut assets = AdaptationAssets::default();
    if !paths.weights.as_os_str().is_empty() {
        prefetch_file(prefetch, &paths.weights);
        assets.weights = open_read_only(&paths.weights);
    }
    assets
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicUsize, Ordering};

    const CACHE_DATA: &[u8] = b"cache data";
    const VERSION_NUMBER: &str = "150.0.7000.1";
    const DAWN_VERSION: [u8; DAWN_VERSION_SIZE] = *b"0123456789abcdefghij";

    /// A prefetcher that does nothing. Read-ahead is only a hint.
    struct NoPrefetch;

    impl FilePrefetch for NoPrefetch {
        fn pre_read_file(&self, _path: &Path, _is_executable: bool, _sequential: bool) {}
    }

    /// A test directory, removed when the test ends.
    struct TempDir(PathBuf);

    impl TempDir {
        fn new() -> Self {
            static NEXT: AtomicUsize = AtomicUsize::new(0);
            let name = format!(
                "on-device-model-assets-{}-{}",
                std::process::id(),
                NEXT.fetch_add(1, Ordering::Relaxed)
            );
            let dir = std::env::temp_dir().join(name);
            let _ = fs::remove_dir_all(&dir);
            assert!(fs::create_dir_all(&dir).is_ok());
            Self(dir)
        }

        fn path(&self, name: &str) -> PathBuf {
            self.0.join(name)
        }
    }

    impl Drop for TempDir {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    fn program_fingerprint() -> Vec<u8> {
        get_program_cache_fingerprint(&DAWN_VERSION, VERSION_NUMBER)
    }

    /// Writes a cache file, and its fingerprint if one is given.
    fn write_cache(path: &Path, fingerprint: Option<&[u8]>) {
        assert!(fs::write(path, CACHE_DATA).is_ok());
        if let Some(fingerprint) = fingerprint {
            assert!(fs::write(get_cache_fingerprint_path(path), fingerprint).is_ok());
        }
    }

    fn read_file(path: &Path) -> Vec<u8> {
        fs::read(path).unwrap_or_default()
    }

    /// The paths of a model whose weights file exists in `dir`.
    fn setup(dir: &TempDir) -> ModelAssetPaths {
        let weights = dir.path("weights.bin");
        assert!(fs::write(&weights, b"weights").is_ok());
        ModelAssetPaths {
            weights,
            ..ModelAssetPaths::default()
        }
    }

    fn load(paths: &ModelAssetPaths) -> ModelAssets {
        load_model_assets(paths, &NoPrefetch, &program_fingerprint())
    }

    #[test]
    fn keeps_weight_caches_with_matching_fingerprint() {
        let dir = TempDir::new();
        let mut paths = setup(&dir);
        paths.cache = dir.path("cache.bin");
        paths.encoder_cache = dir.path("encoder_cache.bin");
        paths.adapter_cache = dir.path("adapter_cache.bin");
        paths.mtp_drafter_cache = dir.path("mtp_drafter_cache.bin");
        paths.weight_cache_fingerprint = b"gpu".to_vec();
        for path in [
            &paths.cache,
            &paths.encoder_cache,
            &paths.adapter_cache,
            &paths.mtp_drafter_cache,
        ] {
            write_cache(path, Some(b"gpu"));
        }
        let assets = load(&paths);
        for file in [
            &assets.cache,
            &assets.encoder_cache,
            &assets.adapter_cache,
            &assets.mtp_drafter_cache,
        ] {
            assert!(file.is_valid());
            assert_eq!(file.length(), Some(CACHE_DATA.len() as u64));
        }
    }

    #[test]
    fn truncates_weight_caches_with_different_fingerprint() {
        let dir = TempDir::new();
        let mut paths = setup(&dir);
        paths.cache = dir.path("cache.bin");
        paths.encoder_cache = dir.path("encoder_cache.bin");
        paths.adapter_cache = dir.path("adapter_cache.bin");
        paths.mtp_drafter_cache = dir.path("mtp_drafter_cache.bin");
        paths.weight_cache_fingerprint = b"gpu".to_vec();
        for path in [
            &paths.cache,
            &paths.encoder_cache,
            &paths.adapter_cache,
            &paths.mtp_drafter_cache,
        ] {
            write_cache(path, Some(b"cpu"));
        }
        let assets = load(&paths);
        for file in [
            &assets.cache,
            &assets.encoder_cache,
            &assets.adapter_cache,
            &assets.mtp_drafter_cache,
        ] {
            assert!(file.is_valid());
            assert_eq!(file.length(), Some(0));
        }
        for path in [
            &paths.cache,
            &paths.encoder_cache,
            &paths.adapter_cache,
            &paths.mtp_drafter_cache,
        ] {
            assert_eq!(read_file(&get_cache_fingerprint_path(path)), b"gpu");
        }
    }

    #[test]
    fn truncates_weight_cache_without_fingerprint() {
        let dir = TempDir::new();
        let mut paths = setup(&dir);
        paths.cache = dir.path("cache.bin");
        paths.weight_cache_fingerprint = b"cpu".to_vec();
        write_cache(&paths.cache, None);
        let assets = load(&paths);
        assert!(assets.cache.is_valid());
        assert_eq!(assets.cache.length(), Some(0));
        assert_eq!(read_file(&get_cache_fingerprint_path(&paths.cache)), b"cpu");
    }

    #[test]
    fn creates_missing_weight_cache_with_fingerprint() {
        let dir = TempDir::new();
        let mut paths = setup(&dir);
        paths.cache = dir.path("cache.bin");
        paths.weight_cache_fingerprint = b"gpu".to_vec();
        let assets = load(&paths);
        assert!(assets.cache.is_valid());
        assert_eq!(assets.cache.length(), Some(0));
        assert!(paths.cache.exists());
        assert_eq!(read_file(&get_cache_fingerprint_path(&paths.cache)), b"gpu");
    }

    #[test]
    fn skips_weight_cache_if_fingerprint_cannot_be_written() {
        let dir = TempDir::new();
        let mut paths = setup(&dir);
        paths.cache = dir.path("cache.bin");
        paths.weight_cache_fingerprint = b"gpu".to_vec();
        write_cache(&paths.cache, None);
        // A directory at the fingerprint path makes writing the fingerprint fail.
        let fingerprint_path = get_cache_fingerprint_path(&paths.cache);
        assert!(fs::create_dir_all(&fingerprint_path).is_ok());
        let assets = load(&paths);
        assert!(!assets.cache.is_valid());
        assert!(!fingerprint_path.exists());
    }

    #[test]
    fn keeps_weight_cache_without_expected_fingerprint() {
        let dir = TempDir::new();
        let mut paths = setup(&dir);
        paths.cache = dir.path("cache.bin");
        write_cache(&paths.cache, None);
        let assets = load(&paths);
        assert!(assets.cache.is_valid());
        assert_eq!(assets.cache.length(), Some(CACHE_DATA.len() as u64));
        assert!(!get_cache_fingerprint_path(&paths.cache).exists());
    }

    #[test]
    fn program_cache_fingerprint_includes_chrome_and_dawn_version() {
        let mut expected = VERSION_NUMBER.as_bytes().to_vec();
        expected.push(b'_');
        expected.extend_from_slice(&DAWN_VERSION);
        assert_eq!(program_fingerprint(), expected);
    }

    #[test]
    fn program_cache_ignores_weight_cache_fingerprint() {
        let dir = TempDir::new();
        let mut paths = setup(&dir);
        paths.program_cache = dir.path("program_cache.bin");
        paths.weight_cache_fingerprint = b"gpu".to_vec();
        write_cache(&paths.program_cache, Some(&program_fingerprint()));
        let assets = load(&paths);
        assert!(assets.program_cache.is_valid());
        assert_eq!(assets.program_cache.length(), Some(CACHE_DATA.len() as u64));
    }

    #[test]
    fn truncates_program_cache_with_different_fingerprint() {
        let dir = TempDir::new();
        let mut paths = setup(&dir);
        paths.program_cache = dir.path("program_cache.bin");
        let other_chrome_version = format!("{VERSION_NUMBER}.1");
        let mut other_chrome = other_chrome_version.as_bytes().to_vec();
        other_chrome.push(b'_');
        other_chrome.extend_from_slice(&DAWN_VERSION);
        let mut other_dawn = VERSION_NUMBER.as_bytes().to_vec();
        other_dawn.extend_from_slice(b"_old dawn version");
        let cases: [(&str, Vec<u8>); 3] = [
            ("different_chrome_version", other_chrome),
            ("different_dawn_version", other_dawn),
            ("dawn_only_fingerprint", DAWN_VERSION.to_vec()),
        ];
        for (label, fingerprint) in cases {
            write_cache(&paths.program_cache, Some(&fingerprint));
            let assets = load(&paths);
            assert!(assets.program_cache.is_valid(), "{label}");
            assert_eq!(assets.program_cache.length(), Some(0), "{label}");
            assert_eq!(
                read_file(&get_cache_fingerprint_path(&paths.program_cache)),
                program_fingerprint(),
                "{label}"
            );
        }
    }

    #[test]
    fn deletes_legacy_dawn_version_file_and_truncates_cache() {
        let dir = TempDir::new();
        let mut paths = setup(&dir);
        paths.program_cache = dir.path("program_cache.bin");
        write_cache(&paths.program_cache, None);
        let legacy_path = add_extension(&paths.program_cache, ".dawn_version");
        assert!(fs::write(&legacy_path, DAWN_VERSION).is_ok());
        let assets = load(&paths);
        assert!(assets.program_cache.is_valid());
        assert_eq!(assets.program_cache.length(), Some(0));
        assert!(!legacy_path.exists());
        assert_eq!(
            read_file(&get_cache_fingerprint_path(&paths.program_cache)),
            program_fingerprint()
        );
    }

    #[test]
    fn deletes_legacy_dawn_version_file_without_truncating_valid() {
        let dir = TempDir::new();
        let mut paths = setup(&dir);
        paths.program_cache = dir.path("program_cache.bin");
        write_cache(&paths.program_cache, Some(&program_fingerprint()));
        let legacy_path = add_extension(&paths.program_cache, ".dawn_version");
        assert!(fs::write(&legacy_path, DAWN_VERSION).is_ok());
        let assets = load(&paths);
        assert!(assets.program_cache.is_valid());
        assert_eq!(assets.program_cache.length(), Some(CACHE_DATA.len() as u64));
        assert!(!legacy_path.exists());
        assert_eq!(
            read_file(&get_cache_fingerprint_path(&paths.program_cache)),
            program_fingerprint()
        );
    }

    #[test]
    fn add_extension_follows_file_path_rules() {
        assert_eq!(
            add_extension(Path::new("a/b.bin"), ".x"),
            PathBuf::from("a/b.bin.x")
        );
        // A path that ends in `.` gets no second dot, but an extension that
        // starts with `.` is added as it is.
        assert_eq!(
            add_extension(Path::new("a/b."), "x"),
            PathBuf::from("a/b.x")
        );
        assert_eq!(
            add_extension(Path::new("a/b."), ".x"),
            PathBuf::from("a/b..x")
        );
        // An extension without its dot gets one.
        assert_eq!(add_extension(Path::new("b"), "x"), PathBuf::from("b.x"));
        // An empty extension, or `.`, leaves the path as it is.
        assert_eq!(add_extension(Path::new("b"), ""), PathBuf::from("b"));
        assert_eq!(add_extension(Path::new("b"), "."), PathBuf::from("b"));
        // A base name that is empty, `.` or `..` gives an empty path.
        assert_eq!(add_extension(Path::new("a/"), ".x"), PathBuf::new());
        assert_eq!(add_extension(Path::new("a/."), ".x"), PathBuf::new());
        assert_eq!(add_extension(Path::new("a/.."), ".x"), PathBuf::new());
        assert_eq!(add_extension(Path::new(""), ".x"), PathBuf::new());
    }
}
