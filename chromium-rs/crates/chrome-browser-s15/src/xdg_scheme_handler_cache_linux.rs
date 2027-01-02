// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chrome/browser/external_protocol/xdg_scheme_handler_cache_linux.{h,cc}`.
//!
//! The cache tracks which URL schemes have a desktop application registered
//! through the XDG MIME Applications specification.
//!
//! Scheme names and desktop IDs are bytes, as in the C++ `std::string`, so
//! that they are never changed by a conversion to text.
//!
//! The environment, the home directory and the file watcher are passed in,
//! so that tests do not change the process environment. The C++ runs the scan
//! on a background sequence. Here the caller runs [`Backend::scan`] on the
//! sequence it chooses and then calls [`XdgSchemeHandlerCache::on_scanned`].

use std::cell::{Cell, RefCell};
use std::collections::{BTreeMap, BTreeSet};
use std::ffi::OsStr;
use std::fs;
use std::io::Read;
use std::os::unix::ffi::{OsStrExt, OsStringExt};
use std::path::{Component, Path, PathBuf};
use std::rc::{Rc, Weak};

use chromium_base::time::TimeDelta;

/// `kXdgConfigHomeEnvVar` in `base/nix/xdg_util.h`.
pub const XDG_CONFIG_HOME_ENV_VAR: &str = "XDG_CONFIG_HOME";
/// `kXdgCurrentDesktopEnvVar` in `base/nix/xdg_util.h`.
pub const XDG_CURRENT_DESKTOP_ENV_VAR: &str = "XDG_CURRENT_DESKTOP";

/// `kMaxAssociationFileSize`: mimeinfo.cache files are well under 1 MB.
pub const MAX_ASSOCIATION_FILE_SIZE: usize = 4 * 1024 * 1024;

/// `kRescanDelay`: coalesces bursts of file changes.
pub const RESCAN_DELAY: TimeDelta = TimeDelta::from_millis(500);

/// `kMaxDesktopIdSubdirLevels`: the number of '-' to '/' replacements tried.
pub const MAX_DESKTOP_ID_SUBDIR_LEVELS: usize = 3;

const SCHEME_HANDLER_PREFIX: &[u8] = b"x-scheme-handler/";

/// The environment variables and the home directory that the scan reads.
pub trait Environment {
    /// The value of `name`, as bytes, or `None` if it is not set.
    fn get_var(&self, name: &str) -> Option<Vec<u8>>;

    /// `base::GetHomeDir()`.
    fn home_dir(&self) -> PathBuf;
}

/// The process environment. `home_dir` reads `$HOME`, and gives an empty path
/// when it is not set. `base::GetHomeDir` also falls back to the password
/// database, which this port does not read.
pub struct ProcessEnvironment;

impl Environment for ProcessEnvironment {
    fn get_var(&self, name: &str) -> Option<Vec<u8>> {
        std::env::var_os(name).map(OsStringExt::into_vec)
    }

    fn home_dir(&self) -> PathBuf {
        std::env::var_os("HOME")
            .map(PathBuf::from)
            .unwrap_or_default()
    }
}

/// `XdgDirs`: the directories and desktop names, in decreasing precedence.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct XdgDirs {
    pub config_dirs: Vec<PathBuf>,
    pub applications_dirs: Vec<PathBuf>,
    pub desktops: Vec<Vec<u8>>,
}

/// `FilePathWatcher` with `kNonRecursive`: calls back when the watched file
/// changes. The watcher works for files that do not exist yet.
pub trait FilePathWatcher {
    /// Starts watching `path`. Returns false if watching fails, which only
    /// loses live updates.
    fn watch(&mut self, path: &Path, on_change: Box<dyn FnMut()>) -> bool;
}

fn path_from_bytes(bytes: &[u8]) -> PathBuf {
    PathBuf::from(OsStr::from_bytes(bytes))
}

/// `FilePath::StripTrailingSeparators()`: removes trailing '/' except a lone
/// root.
fn strip_trailing_separators(mut bytes: &[u8]) -> &[u8] {
    while bytes.len() > 1 && bytes.ends_with(b"/") {
        bytes = &bytes[..bytes.len() - 1];
    }
    bytes
}

/// `base::TRIM_WHITESPACE` on bytes: the six ASCII whitespace characters.
fn trim_whitespace(bytes: &[u8]) -> &[u8] {
    let is_space = |b: &u8| matches!(*b, b' ' | b'\t' | b'\n' | b'\r' | 0x0B | 0x0C);
    let start = bytes
        .iter()
        .position(|b| !is_space(b))
        .unwrap_or(bytes.len());
    let end = bytes
        .iter()
        .rposition(|b| !is_space(b))
        .map_or(start, |i| i + 1);
    &bytes[start..end]
}

/// `base::SplitStringPiece(text, sep, TRIM_WHITESPACE, SPLIT_WANT_NONEMPTY)`.
fn split_trimmed_nonempty(text: &[u8], sep: u8) -> Vec<&[u8]> {
    text.split(|&b| b == sep)
        .map(trim_whitespace)
        .filter(|piece| !piece.is_empty())
        .collect()
}

/// `AppendUnique`: appends `item` unless it is already there. The first
/// occurrence has the highest precedence.
fn append_unique<T: PartialEq>(items: &mut Vec<T>, item: T) {
    if !items.contains(&item) {
        items.push(item);
    }
}

/// `GetXdgHomeDir`: `$env_var` if it is an absolute path, else
/// `~/fallback_dir`. The XDG Base Directory specification says relative paths
/// are ignored.
fn get_xdg_home_dir(env: &dyn Environment, env_var: &str, fallback_dir: &str) -> PathBuf {
    let value = env.get_var(env_var).unwrap_or_default();
    let dir = path_from_bytes(strip_trailing_separators(&value));
    if dir.is_absolute() {
        return dir;
    }
    env.home_dir().join(fallback_dir)
}

/// `GetXdgSearchDirs`: the absolute paths in the colon-separated `env_var`,
/// or `defaults` if there are none.
fn get_xdg_search_dirs(env: &dyn Environment, env_var: &str, defaults: &[&str]) -> Vec<PathBuf> {
    let value = env.get_var(env_var).unwrap_or_default();
    let mut dirs = Vec::new();
    for piece in split_trimmed_nonempty(&value, b':') {
        let path = path_from_bytes(strip_trailing_separators(piece));
        if path.is_absolute() {
            append_unique(&mut dirs, path);
        }
    }
    if dirs.is_empty() {
        dirs.extend(defaults.iter().map(PathBuf::from));
    }
    dirs
}

/// `GetXdgDirs()`.
pub fn get_xdg_dirs(env: &dyn Environment) -> XdgDirs {
    let mut dirs = XdgDirs::default();

    append_unique(
        &mut dirs.config_dirs,
        get_xdg_home_dir(env, XDG_CONFIG_HOME_ENV_VAR, ".config"),
    );
    for dir in get_xdg_search_dirs(env, "XDG_CONFIG_DIRS", &["/etc/xdg"]) {
        append_unique(&mut dirs.config_dirs, dir);
    }

    append_unique(
        &mut dirs.applications_dirs,
        get_xdg_home_dir(env, "XDG_DATA_HOME", ".local/share").join("applications"),
    );
    for dir in get_xdg_search_dirs(env, "XDG_DATA_DIRS", &["/usr/local/share", "/usr/share"]) {
        append_unique(&mut dirs.applications_dirs, dir.join("applications"));
    }

    let current_desktop = env.get_var(XDG_CURRENT_DESKTOP_ENV_VAR).unwrap_or_default();
    for desktop in split_trimmed_nonempty(&current_desktop, b':') {
        append_unique(&mut dirs.desktops, desktop.to_ascii_lowercase());
    }
    dirs
}

/// `GetAssociationFiles`: the association files in decreasing precedence.
/// Each applications dir's mimeinfo.cache comes right after that dir's
/// mimeapps.list files. Relative dirs and duplicate files are skipped.
pub fn get_association_files(
    config_dirs: &[PathBuf],
    applications_dirs: &[PathBuf],
    desktops: &[Vec<u8>],
) -> Vec<PathBuf> {
    let mut files = Vec::new();
    let add_mimeapps_lists = |files: &mut Vec<PathBuf>, dir: &Path| {
        for desktop in desktops {
            // Desktop names become part of a file name.
            if !desktop.is_empty() && !desktop.contains(&b'/') && !desktop.contains(&0) {
                let mut name = desktop.clone();
                name.extend_from_slice(b"-mimeapps.list");
                append_unique(files, dir.join(OsStr::from_bytes(&name)));
            }
        }
        append_unique(files, dir.join("mimeapps.list"));
    };
    for dir in config_dirs {
        if dir.is_absolute() {
            add_mimeapps_lists(&mut files, dir);
        }
    }
    for dir in applications_dirs {
        if dir.is_absolute() {
            add_mimeapps_lists(&mut files, dir);
            append_unique(&mut files, dir.join("mimeinfo.cache"));
        }
    }
    files
}

/// A scheme and the desktop IDs listed for it.
pub type SchemeAssociations = Vec<(Vec<u8>, Vec<Vec<u8>>)>;

/// `AssociationFile`.
#[derive(Debug, Default, PartialEq, Eq)]
pub struct AssociationFile {
    /// From [Default Applications], [Added Associations] and [MIME Cache].
    pub added: SchemeAssociations,
    /// From [Removed Associations].
    pub removed: SchemeAssociations,
}

/// `ReadFileToStringWithMaxSize`: the whole file, or `None` if it cannot be
/// read or is larger than `max_size`.
fn read_file_with_max_size(path: &Path, max_size: usize) -> Option<Vec<u8>> {
    if path.components().any(|c| matches!(c, Component::ParentDir)) {
        return None;
    }
    let file = fs::File::open(path).ok()?;
    let mut contents = Vec::new();
    // Reads one byte past the limit, which tells a too large file apart.
    file.take(max_size as u64 + 1)
        .read_to_end(&mut contents)
        .ok()?;
    (contents.len() <= max_size).then_some(contents)
}

/// `ReadAssociationFile`. A file that cannot be read gives no associations.
pub fn read_association_file(path: &Path) -> AssociationFile {
    let mut result = AssociationFile::default();
    let Some(contents) = read_file_with_max_size(path, MAX_ASSOCIATION_FILE_SIZE) else {
        return result;
    };

    // `None` while no group is open; `Some(false)` for the added group and
    // `Some(true)` for the removed group.
    let mut group: Option<bool> = None;
    for line in split_trimmed_nonempty(&contents, b'\n') {
        if line.starts_with(b"#") {
            continue;
        }
        if line.starts_with(b"[") {
            group = match line {
                b"[Default Applications]" | b"[Added Associations]" | b"[MIME Cache]" => {
                    Some(false)
                }
                b"[Removed Associations]" => Some(true),
                _ => None,
            };
            continue;
        }
        let Some(is_removed) = group else {
            continue;
        };
        let Some(equals) = line.iter().position(|&b| b == b'=') else {
            continue;
        };
        let key = trim_whitespace(&line[..equals]).to_ascii_lowercase();
        if !key.starts_with(SCHEME_HANDLER_PREFIX) || key.len() == SCHEME_HANDLER_PREFIX.len() {
            continue;
        }
        let scheme = key[SCHEME_HANDLER_PREFIX.len()..].to_vec();
        let ids = split_trimmed_nonempty(&line[equals + 1..], b';')
            .into_iter()
            .map(<[u8]>::to_vec)
            .collect();
        let target = if is_removed {
            &mut result.removed
        } else {
            &mut result.added
        };
        target.push((scheme, ids));
    }
    result
}

/// `IsContainedRelativePath`: whether `relative_path` names a path inside a
/// directory.
fn is_contained_relative_path(relative_path: &[u8]) -> bool {
    let path = path_from_bytes(relative_path);
    !relative_path.is_empty()
        && !path.is_absolute()
        && !path.components().any(|c| matches!(c, Component::ParentDir))
}

/// `DesktopFileExists`: whether a desktop file with `desktop_id` exists in one
/// of the applications dirs. The '-' in the ID may stand for a '/', as in
/// "kde4-foo.desktop" for "kde4/foo.desktop".
pub fn desktop_file_exists(desktop_id: &[u8], applications_dirs: &[PathBuf]) -> bool {
    if !desktop_id.ends_with(b".desktop") || desktop_id.contains(&b'/') || desktop_id.contains(&0) {
        return false;
    }
    for dir in applications_dirs {
        if !dir.is_absolute() {
            continue;
        }
        let mut relative_path = desktop_id.to_vec();
        for _ in 0..=MAX_DESKTOP_ID_SUBDIR_LEVELS {
            // Checked after every '-' to '/' replacement, since "..-foo" becomes
            // "../foo".
            if !is_contained_relative_path(&relative_path) {
                break;
            }
            let path = dir.join(OsStr::from_bytes(&relative_path));
            // `base::GetFileInfo` follows symbolic links, so a broken link
            // gives no info.
            if let Ok(metadata) = fs::metadata(&path) {
                if !metadata.is_dir() {
                    return true;
                }
            }
            let Some(dash) = relative_path.iter().position(|&b| b == b'-') else {
                break;
            };
            relative_path[dash] = b'/';
        }
    }
    false
}

/// `XdgSchemeHandlerCache::ScanForSchemeHandlers`: the lowercase schemes that
/// have at least one installed handler. Relative dirs are ignored.
pub fn scan_for_scheme_handlers(
    config_dirs: &[PathBuf],
    applications_dirs: &[PathBuf],
    desktops: &[Vec<u8>],
) -> BTreeSet<Vec<u8>> {
    let mut schemes = BTreeSet::new();
    // Desktop IDs removed for a scheme by the files read so far. A removal
    // hides the association in the same file and in less important files.
    let mut removed: BTreeMap<Vec<u8>, BTreeSet<Vec<u8>>> = BTreeMap::new();
    for file in get_association_files(config_dirs, applications_dirs, desktops) {
        let associations = read_association_file(&file);
        for (scheme, ids) in associations.removed {
            removed.entry(scheme).or_default().extend(ids);
        }
        for (scheme, ids) in associations.added {
            if schemes.contains(&scheme) {
                continue;
            }
            for id in ids {
                if removed.get(&scheme).is_some_and(|set| set.contains(&id)) {
                    continue;
                }
                if desktop_file_exists(&id, applications_dirs) {
                    schemes.insert(scheme.clone());
                    break;
                }
            }
        }
    }
    schemes
}

/// `XdgSchemeHandlerCache::Backend`: the directories, the watched association
/// files, and the pending rescan. The watchers set the pending flag, and the
/// caller runs [`Backend::scan`] after [`RESCAN_DELAY`] when it is set.
pub struct Backend {
    dirs: XdgDirs,
    watchers: Vec<Box<dyn FilePathWatcher>>,
    rescan_pending: Rc<Cell<bool>>,
}

impl Backend {
    /// Reads the directories from `env`, and watches each association file
    /// with a watcher from `make_watcher`.
    pub fn new(
        env: &dyn Environment,
        make_watcher: &mut dyn FnMut() -> Box<dyn FilePathWatcher>,
    ) -> Self {
        let dirs = get_xdg_dirs(env);
        let rescan_pending = Rc::new(Cell::new(false));
        let mut watchers = Vec::new();
        for file in
            get_association_files(&dirs.config_dirs, &dirs.applications_dirs, &dirs.desktops)
        {
            let mut watcher = make_watcher();
            let pending = Rc::clone(&rescan_pending);
            if watcher.watch(&file, Box::new(move || pending.set(true))) {
                watchers.push(watcher);
            }
        }
        Self {
            dirs,
            watchers,
            rescan_pending,
        }
    }

    /// Whether a watched file changed since the last call. Clears the flag.
    pub fn take_rescan_pending(&self) -> bool {
        self.rescan_pending.replace(false)
    }

    /// The number of association files that are being watched.
    pub fn watcher_count(&self) -> usize {
        self.watchers.len()
    }

    /// `Scan()`: the schemes that have a handler now.
    pub fn scan(&self) -> BTreeSet<Vec<u8>> {
        scan_for_scheme_handlers(
            &self.dirs.config_dirs,
            &self.dirs.applications_dirs,
            &self.dirs.desktops,
        )
    }
}

thread_local! {
    /// `g_instance`: the live cache of this thread, if there is one.
    static LIVE_INSTANCE: RefCell<Weak<RefCell<XdgSchemeHandlerCache>>> =
        const { RefCell::new(Weak::new()) };
}

/// `XdgSchemeHandlerCache`. Must be used on one thread, as the C++ uses the UI
/// thread.
pub struct XdgSchemeHandlerCache {
    schemes: BTreeSet<Vec<u8>>,
    on_updated_for_testing: Option<Box<dyn FnMut()>>,
}

impl XdgSchemeHandlerCache {
    /// `GetOrCreate()`: returns the live cache of this thread, or creates one.
    /// The new cache has no schemes until [`Self::on_scanned`] is called with
    /// the result of a scan.
    pub fn get_or_create() -> Rc<RefCell<Self>> {
        if let Some(live) = LIVE_INSTANCE.with(|slot| slot.borrow().upgrade()) {
            return live;
        }
        let cache = Rc::new(RefCell::new(Self {
            schemes: BTreeSet::new(),
            on_updated_for_testing: None,
        }));
        // The C++ constructor starts the scan. Here the caller starts it, with
        // a `Backend` and `on_scanned`.
        LIVE_INSTANCE.with(|slot| *slot.borrow_mut() = Rc::downgrade(&cache));
        cache
    }

    /// `HasHandler(scheme)`: whether `scheme`, compared without case, has a
    /// handler in the last completed scan.
    pub fn has_handler(&self, scheme: &[u8]) -> bool {
        self.schemes.contains(&scheme.to_ascii_lowercase())
    }

    /// `SetOnUpdatedCallbackForTesting(callback)`.
    pub fn set_on_updated_callback_for_testing(&mut self, callback: Option<Box<dyn FnMut()>>) {
        self.on_updated_for_testing = callback;
    }

    /// `OnScanned(schemes)`: stores the result of a scan, and runs the test
    /// callback.
    pub fn on_scanned(&mut self, schemes: BTreeSet<Vec<u8>>) {
        self.schemes = schemes;
        if let Some(callback) = self.on_updated_for_testing.as_mut() {
            callback();
        }
    }
}

/// `~XdgSchemeHandlerCache()`: clears the live instance of this thread.
impl Drop for XdgSchemeHandlerCache {
    fn drop(&mut self) {
        LIVE_INSTANCE.with(|slot| {
            let mut slot = slot.borrow_mut();
            if slot.upgrade().is_none() {
                *slot = Weak::new();
            }
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashMap;
    use std::sync::atomic::{AtomicU64, Ordering};

    /// A directory under the system temp dir, removed when dropped.
    struct TempDir(PathBuf);

    impl TempDir {
        fn new() -> Self {
            static NEXT: AtomicU64 = AtomicU64::new(0);
            let name = format!(
                "xdg-scheme-cache-test-{}-{}",
                std::process::id(),
                NEXT.fetch_add(1, Ordering::Relaxed)
            );
            let path = std::env::temp_dir().join(name);
            fs::create_dir_all(&path).expect("create temp dir");
            Self(path)
        }

        fn path(&self) -> &Path {
            &self.0
        }
    }

    impl Drop for TempDir {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    fn write(path: &Path, contents: &[u8]) {
        fs::create_dir_all(path.parent().expect("parent")).expect("create dir");
        fs::write(path, contents).expect("write file");
    }

    fn add_desktop_file(dir: &Path, name: &str) {
        write(&dir.join(name), b"[Desktop Entry]\nType=Application\n");
    }

    fn ids(names: &[&str]) -> BTreeSet<Vec<u8>> {
        names.iter().map(|n| n.as_bytes().to_vec()).collect()
    }

    /// The directories of a scan test. The user and system trees are
    /// separate, as in the C++ fixture.
    struct ScanFixture {
        root: TempDir,
        user_config: PathBuf,
        system_config: PathBuf,
        user_apps: PathBuf,
        system_apps: PathBuf,
    }

    impl ScanFixture {
        fn new() -> Self {
            let root = TempDir::new();
            let base = root.path().to_path_buf();
            let fixture = Self {
                user_config: base.join("config"),
                system_config: base.join("xdg"),
                user_apps: base.join("local/applications"),
                system_apps: base.join("usr/applications"),
                root,
            };
            for dir in [
                &fixture.user_config,
                &fixture.system_config,
                &fixture.user_apps,
                &fixture.system_apps,
            ] {
                fs::create_dir_all(dir).expect("create dir");
            }
            fixture
        }

        fn write(&self, path: &Path, contents: &[u8]) {
            write(path, contents);
        }

        fn scan(&self, desktops: &[&str]) -> BTreeSet<Vec<u8>> {
            let desktops: Vec<Vec<u8>> = desktops.iter().map(|d| d.as_bytes().to_vec()).collect();
            scan_for_scheme_handlers(
                &[self.user_config.clone(), self.system_config.clone()],
                &[self.user_apps.clone(), self.system_apps.clone()],
                &desktops,
            )
        }
    }

    #[test]
    fn no_files() {
        let f = ScanFixture::new();
        assert!(f.scan(&[]).is_empty());
    }

    #[test]
    fn default_application() {
        let f = ScanFixture::new();
        add_desktop_file(&f.user_apps, "foo.desktop");
        f.write(
            &f.user_config.join("mimeapps.list"),
            b"[Default Applications]\nx-scheme-handler/foo=foo.desktop\ntext/html=foo.desktop\n",
        );
        assert_eq!(f.scan(&[]), ids(&["foo"]));
    }

    #[test]
    fn added_association_and_mime_cache() {
        let f = ScanFixture::new();
        add_desktop_file(&f.system_apps, "bar.desktop");
        add_desktop_file(&f.system_apps, "baz.desktop");
        f.write(
            &f.system_config.join("mimeapps.list"),
            b"# comment\n[Added Associations]\nX-Scheme-Handler/Bar = bar.desktop;\n",
        );
        f.write(
            &f.system_apps.join("mimeinfo.cache"),
            b"[MIME Cache]\nx-scheme-handler/baz=other.desktop;baz.desktop;\n",
        );
        assert_eq!(f.scan(&[]), ids(&["bar", "baz"]));
    }

    #[test]
    fn ignores_missing_desktop_files() {
        let f = ScanFixture::new();
        f.write(
            &f.user_config.join("mimeapps.list"),
            b"[Default Applications]\nx-scheme-handler/foo=uninstalled.desktop\n",
        );
        assert!(f.scan(&[]).is_empty());
    }

    #[test]
    fn ignores_other_groups_and_bad_ids() {
        let f = ScanFixture::new();
        add_desktop_file(&f.user_apps, "foo.desktop");
        f.write(
            &f.user_config.join("mimeapps.list"),
            b"[Desktop Entry]\nx-scheme-handler/foo=foo.desktop\n[Added Associations]\n\
              x-scheme-handler/=foo.desktop\n\
              x-scheme-handler/bar=../applications/foo.desktop\n\
              x-scheme-handler/baz=/abs/foo.desktop\n",
        );
        assert!(f.scan(&[]).is_empty());
    }

    #[test]
    fn desktop_file_in_subdirectory() {
        let f = ScanFixture::new();
        add_desktop_file(&f.system_apps.join("kde4"), "foo.desktop");
        f.write(
            &f.system_apps.join("mimeinfo.cache"),
            b"[MIME Cache]\nx-scheme-handler/foo=kde4-foo.desktop;\n",
        );
        assert_eq!(f.scan(&[]), ids(&["foo"]));
    }

    #[test]
    fn ids_must_not_leave_the_applications_dir() {
        let f = ScanFixture::new();
        add_desktop_file(f.system_apps.parent().expect("parent"), "foo.desktop");
        f.write(
            &f.system_apps.join("mimeinfo.cache"),
            b"[MIME Cache]\nx-scheme-handler/foo=..-foo.desktop;\n\
              x-scheme-handler/bar=-foo.desktop;\n\
              x-scheme-handler/baz=a-..-..-foo.desktop;\n",
        );
        assert!(f.scan(&[]).is_empty());
    }

    #[test]
    fn ignores_non_desktop_ids_and_directories() {
        let f = ScanFixture::new();
        fs::create_dir_all(f.system_apps.join("kde4")).expect("dir");
        fs::create_dir_all(f.system_apps.join("a")).expect("dir");
        fs::create_dir_all(f.system_apps.join("dir.desktop")).expect("dir");
        f.write(&f.system_apps.join("plain"), b"not a desktop file\n");
        std::os::unix::fs::symlink(
            f.system_apps.join("kde4"),
            f.system_apps.join("dirlink.desktop"),
        )
        .expect("symlink");
        std::os::unix::fs::symlink(
            f.root.path().join("missing"),
            f.system_apps.join("broken.desktop"),
        )
        .expect("symlink");
        let mut contents = b"[MIME Cache]\n\
            x-scheme-handler/dot=.;\n\
            x-scheme-handler/subdir=kde4;\n\
            x-scheme-handler/subdot=a-.;\n\
            x-scheme-handler/plain=plain;\n\
            x-scheme-handler/dir=dir.desktop;\n\
            x-scheme-handler/dirlink=dirlink.desktop;\n\
            x-scheme-handler/broken=broken.desktop;\n\
            x-scheme-handler/nul=plain"
            .to_vec();
        contents.push(0);
        contents.extend_from_slice(b".desktop;\n");
        f.write(&f.system_apps.join("mimeinfo.cache"), &contents);
        assert!(f.scan(&[]).is_empty());
    }

    #[test]
    fn follows_symlink_to_desktop_file() {
        let f = ScanFixture::new();
        let target = f.root.path().join("target.desktop");
        write(&target, b"[Desktop Entry]\nType=Application\n");
        std::os::unix::fs::symlink(&target, f.system_apps.join("linked.desktop")).expect("symlink");
        f.write(
            &f.system_apps.join("mimeinfo.cache"),
            b"[MIME Cache]\nx-scheme-handler/linked=linked.desktop;\n",
        );
        assert_eq!(f.scan(&[]), ids(&["linked"]));
    }

    #[test]
    fn ignores_relative_dirs_and_bad_desktops() {
        let f = ScanFixture::new();
        add_desktop_file(&f.user_apps, "foo.desktop");
        f.write(
            &f.user_config.join("mimeapps.list"),
            b"[Default Applications]\nx-scheme-handler/foo=foo.desktop\n",
        );
        f.write(
            &f.user_config.join("bar"),
            b"[Default Applications]\nx-scheme-handler/bar=foo.desktop\n",
        );
        let desktops = vec![
            b"../kde".to_vec(),
            b"/kde".to_vec(),
            Vec::new(),
            b"bar\0x".to_vec(),
        ];
        let schemes = scan_for_scheme_handlers(
            &[PathBuf::from("config"), f.user_config.clone()],
            &[PathBuf::from("applications"), f.user_apps.clone()],
            &desktops,
        );
        assert_eq!(schemes, ids(&["foo"]));
    }

    #[test]
    fn removed_association_hides_lower_precedence() {
        let f = ScanFixture::new();
        add_desktop_file(&f.system_apps, "foo.desktop");
        f.write(
            &f.system_apps.join("mimeinfo.cache"),
            b"[MIME Cache]\nx-scheme-handler/foo=foo.desktop;\n",
        );
        f.write(
            &f.user_config.join("mimeapps.list"),
            b"[Removed Associations]\nx-scheme-handler/foo=foo.desktop;\n",
        );
        assert!(f.scan(&[]).is_empty());
    }

    #[test]
    fn removed_association_does_not_hide_higher_precedence() {
        let f = ScanFixture::new();
        add_desktop_file(&f.user_apps, "foo.desktop");
        f.write(
            &f.user_config.join("mimeapps.list"),
            b"[Added Associations]\nx-scheme-handler/foo=foo.desktop;\n",
        );
        f.write(
            &f.system_config.join("mimeapps.list"),
            b"[Removed Associations]\nx-scheme-handler/foo=foo.desktop;\n",
        );
        assert_eq!(f.scan(&[]), ids(&["foo"]));
    }

    #[test]
    fn desktop_specific_list() {
        let f = ScanFixture::new();
        add_desktop_file(&f.user_apps, "foo.desktop");
        f.write(
            &f.user_config.join("kde-mimeapps.list"),
            b"[Default Applications]\nx-scheme-handler/foo=foo.desktop\n",
        );
        assert!(f.scan(&[]).is_empty());
        assert!(f.scan(&["gnome"]).is_empty());
        assert_eq!(f.scan(&["kde"]), ids(&["foo"]));
    }

    /// A watcher that keeps its callback, so that a test can report a change.
    type Callbacks = Rc<RefCell<Vec<Box<dyn FnMut()>>>>;

    #[derive(Clone, Default)]
    struct FakeWatcher {
        callbacks: Callbacks,
        accept: bool,
    }

    impl FilePathWatcher for FakeWatcher {
        fn watch(&mut self, _path: &Path, on_change: Box<dyn FnMut()>) -> bool {
            self.callbacks.borrow_mut().push(on_change);
            self.accept
        }
    }

    /// The environment of the cache tests.
    struct FakeEnvironment {
        vars: HashMap<String, Vec<u8>>,
        home: PathBuf,
    }

    impl Environment for FakeEnvironment {
        fn get_var(&self, name: &str) -> Option<Vec<u8>> {
            self.vars.get(name).cloned()
        }

        fn home_dir(&self) -> PathBuf {
            self.home.clone()
        }
    }

    fn cache_environment(root: &Path, extra: &str) -> FakeEnvironment {
        let mut vars = HashMap::new();
        vars.insert(
            XDG_CONFIG_HOME_ENV_VAR.to_owned(),
            root.join("config").as_os_str().as_bytes().to_vec(),
        );
        vars.insert(
            "XDG_CONFIG_DIRS".to_owned(),
            format!("{extra}{}", root.join("no-config").display()).into_bytes(),
        );
        vars.insert(
            "XDG_DATA_HOME".to_owned(),
            root.join("data").as_os_str().as_bytes().to_vec(),
        );
        vars.insert(
            "XDG_DATA_DIRS".to_owned(),
            format!("{extra}{}", root.join("no-data").display()).into_bytes(),
        );
        vars.insert(
            XDG_CURRENT_DESKTOP_ENV_VAR.to_owned(),
            extra.as_bytes().to_vec(),
        );
        FakeEnvironment {
            vars,
            home: root.join("home"),
        }
    }

    #[test]
    fn cache_loads_and_updates() {
        let root = TempDir::new();
        let apps = root.path().join("data/applications");
        add_desktop_file(&apps, "foo.desktop");
        write(
            &root.path().join("config/mimeapps.list"),
            b"[Default Applications]\nx-scheme-handler/foo=foo.desktop\n",
        );
        let env = cache_environment(root.path(), "");
        let watcher = FakeWatcher {
            accept: true,
            ..FakeWatcher::default()
        };
        let backend = Backend::new(&env, &mut || Box::new(watcher.clone()));
        // Two config dirs give two mimeapps.list files. Two applications dirs
        // give a mimeapps.list and a mimeinfo.cache each.
        assert_eq!(backend.watcher_count(), 6);

        let cache = XdgSchemeHandlerCache::get_or_create();
        assert!(Rc::ptr_eq(&cache, &XdgSchemeHandlerCache::get_or_create()));
        assert!(!cache.borrow().has_handler(b"foo"));
        cache.borrow_mut().on_scanned(backend.scan());
        assert!(cache.borrow().has_handler(b"foo"));
        assert!(cache.borrow().has_handler(b"FOO"));
        assert!(!cache.borrow().has_handler(b"bar"));

        // A newly registered handler is picked up without restarting.
        write(
            &apps.join("mimeinfo.cache"),
            b"[MIME Cache]\nx-scheme-handler/bar=foo.desktop;\n",
        );
        for callback in watcher.callbacks.borrow_mut().iter_mut() {
            callback();
        }
        assert!(backend.take_rescan_pending());
        cache.borrow_mut().on_scanned(backend.scan());
        assert!(cache.borrow().has_handler(b"foo"));
        assert!(cache.borrow().has_handler(b"bar"));
    }

    #[test]
    fn cache_ignores_relative_dirs() {
        let root = TempDir::new();
        add_desktop_file(&root.path().join("data/applications"), "foo.desktop");
        write(
            &root.path().join("config/mimeapps.list"),
            b"[Default Applications]\nx-scheme-handler/foo=foo.desktop\n",
        );
        let env = cache_environment(root.path(), "relative:../up:/nonexistent:");
        let watcher = FakeWatcher {
            accept: false,
            ..FakeWatcher::default()
        };
        let backend = Backend::new(&env, &mut || Box::new(watcher.clone()));
        assert_eq!(backend.watcher_count(), 0);
        let cache = XdgSchemeHandlerCache::get_or_create();
        cache.borrow_mut().on_scanned(backend.scan());
        assert!(cache.borrow().has_handler(b"foo"));
    }

    #[test]
    fn xdg_dirs_follow_the_specification() {
        let env = FakeEnvironment {
            vars: HashMap::from([
                (XDG_CONFIG_HOME_ENV_VAR.to_owned(), b"relative".to_vec()),
                ("XDG_DATA_DIRS".to_owned(), b"/a/:/b:/a".to_vec()),
                (
                    XDG_CURRENT_DESKTOP_ENV_VAR.to_owned(),
                    b"GNOME:KDE".to_vec(),
                ),
            ]),
            home: PathBuf::from("/home/u"),
        };
        let dirs = get_xdg_dirs(&env);
        assert_eq!(
            dirs.config_dirs,
            vec![PathBuf::from("/home/u/.config"), PathBuf::from("/etc/xdg")]
        );
        assert_eq!(
            dirs.applications_dirs,
            vec![
                PathBuf::from("/home/u/.local/share/applications"),
                PathBuf::from("/a/applications"),
                PathBuf::from("/b/applications"),
            ]
        );
        assert_eq!(dirs.desktops, vec![b"gnome".to_vec(), b"kde".to_vec()]);
    }

    #[test]
    fn association_file_reading_is_bounded() {
        let root = TempDir::new();
        let path = root.path().join("big.cache");
        let big = vec![b'#'; MAX_ASSOCIATION_FILE_SIZE + 1];
        write(&path, &big);
        assert_eq!(read_association_file(&path), AssociationFile::default());
        assert_eq!(
            read_association_file(&root.path().join("absent")),
            AssociationFile::default()
        );
    }
}
