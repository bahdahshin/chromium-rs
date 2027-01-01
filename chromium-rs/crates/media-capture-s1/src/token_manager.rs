// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `media/capture/video/chromeos/token_manager.cc`.
//!
//! The token manager creates and checks the tokens of the camera server and of
//! its clients. Group lookup, directory permissions, `chown` and file creation
//! are system calls that the standard library does not offer, so the caller
//! supplies them through [`TokenSystem`].
//!
//! An empty `base::UnguessableToken` is `None` here, since an
//! `UnguessableToken` cannot be empty.

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

use chromium_base::token::{Random, UnguessableToken};

/// `cros::mojom::CameraClientType`, from `cros_camera_service.mojom`. The
/// discriminants are the mojom values, and the order of the variants is the
/// order of the values, as in the map of the C++ code.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum CameraClientType {
    Unknown = 0,
    Testing = 1,
    Chrome = 2,
    Android = 3,
    /// Legacy name for clients registered through the VM permission service.
    PluginVm = 4,
    AshChrome = 5,
}

/// The randomness and the system calls of the token manager. `Random` must be
/// suitable for secrets: tokens are the only protection of the camera
/// clients.
pub trait TokenSystem: Random {
    /// The group id of `arc-camera`, or 0 when the group does not exist
    /// (`getgrnam`).
    fn arc_camera_gid(&self) -> u32;

    /// Creates the directory and its parents, as `base::CreateDirectory`.
    /// Returns false when that fails.
    fn create_directory(&self, dir: &Path) -> bool;

    /// Sets the POSIX permission bits of `dir`, as
    /// `base::SetPosixFilePermissions`. Returns false when that fails.
    fn set_posix_permissions(&self, dir: &Path, mode: u32) -> bool;

    /// Sets the group of `dir` and keeps its owner, as `chown(dir, -1, gid)`.
    /// Returns false when that fails.
    fn chown_group(&self, dir: &Path, gid: u32) -> bool;

    /// Creates `path`, replacing any file there, and writes `contents`. Returns
    /// false when the file cannot be created. Errors of the write are not
    /// reported, as in the C++ code.
    fn create_file(&self, path: &Path, contents: &[u8]) -> bool;
}

/// `TokenManager`.
#[derive(Debug)]
pub struct TokenManager<S: TokenSystem> {
    system: S,
    server_token: Option<UnguessableToken>,
    client_token_map: BTreeMap<CameraClientType, BTreeSet<Option<UnguessableToken>>>,
}

impl<S: TokenSystem> TokenManager<S> {
    /// Where the server token is written.
    pub const SERVER_TOKEN_PATH: &'static str = "/run/camera_tokens/server/token";
    /// Where the token of the test client is written.
    pub const TEST_CLIENT_TOKEN_PATH: &'static str = "/run/camera_tokens/testing/token";
    /// The client types that get a token from [`Self::get_token_for_trusted_client`].
    pub const TRUSTED_CLIENT_TYPES: [CameraClientType; 3] = [
        CameraClientType::Chrome,
        CameraClientType::Android,
        CameraClientType::Testing,
    ];

    /// Creates a token manager with no tokens.
    pub fn new(system: S) -> Self {
        Self {
            system,
            server_token: None,
            client_token_map: BTreeMap::new(),
        }
    }

    /// `GenerateServerToken`: creates the server token and writes it to
    /// [`Self::SERVER_TOKEN_PATH`]. The token is kept even when the write fails.
    pub fn generate_server_token(&mut self) -> bool {
        let token = UnguessableToken::create(&self.system);
        self.server_token = Some(token);
        write_token_to_file(
            &self.system,
            Path::new(Self::SERVER_TOKEN_PATH),
            Some(token),
        )
    }

    /// `GenerateTestClientToken`: writes the token of the testing client to
    /// [`Self::TEST_CLIENT_TOKEN_PATH`].
    pub fn generate_test_client_token(&mut self) -> bool {
        let token = self.get_token_for_trusted_client(CameraClientType::Testing);
        write_token_to_file(&self.system, Path::new(Self::TEST_CLIENT_TOKEN_PATH), token)
    }

    /// `GetTokenForTrustedClient`: the token of a trusted client. It is created
    /// on the first call. `None` is the empty token of the C++ code, which is
    /// returned for a client that is not trusted.
    pub fn get_token_for_trusted_client(
        &mut self,
        client_type: CameraClientType,
    ) -> Option<UnguessableToken> {
        if !Self::TRUSTED_CLIENT_TYPES.contains(&client_type) {
            return None;
        }
        if self
            .client_token_map
            .get(&client_type)
            .is_none_or(BTreeSet::is_empty)
        {
            let token = UnguessableToken::create(&self.system);
            self.client_token_map
                .entry(client_type)
                .or_default()
                .insert(Some(token));
        }
        self.client_token_map
            .get(&client_type)
            .and_then(|tokens| tokens.first().copied())
            .flatten()
    }

    /// `RegisterPluginVmToken`.
    pub fn register_plugin_vm_token(&mut self, token: Option<UnguessableToken>) {
        self.client_token_map
            .entry(CameraClientType::PluginVm)
            .or_default()
            .insert(token);
    }

    /// `UnregisterPluginVmToken`.
    pub fn unregister_plugin_vm_token(&mut self, token: Option<UnguessableToken>) {
        if let Some(tokens) = self.client_token_map.get_mut(&CameraClientType::PluginVm) {
            tokens.remove(&token);
        }
    }

    /// `AuthenticateServer`: whether `token` is the server token.
    pub fn authenticate_server(&self, token: Option<UnguessableToken>) -> bool {
        debug_assert!(self.server_token.is_some());
        self.server_token == token
    }

    /// `AuthenticateClient`: the authenticated type of the client with `token`.
    /// When `client_type` is [`CameraClientType::Unknown`], the type is found
    /// from the token. Returns `None` when the authentication fails.
    pub fn authenticate_client(
        &self,
        client_type: CameraClientType,
        token: Option<UnguessableToken>,
    ) -> Option<CameraClientType> {
        if client_type == CameraClientType::Unknown {
            return self
                .client_token_map
                .iter()
                .find(|(_, tokens)| tokens.contains(&token))
                .map(|(client_type, _)| *client_type);
        }
        let authenticated = self
            .client_token_map
            .get(&client_type)
            .is_some_and(|tokens| tokens.contains(&token));
        authenticated.then_some(client_type)
    }

    /// `AssignServerTokenForTesting`.
    pub fn assign_server_token_for_testing(&mut self, token: Option<UnguessableToken>) {
        self.server_token = token;
    }

    /// `AssignClientTokenForTesting`.
    pub fn assign_client_token_for_testing(
        &mut self,
        client_type: CameraClientType,
        token: Option<UnguessableToken>,
    ) {
        self.client_token_map
            .entry(client_type)
            .or_default()
            .insert(token);
    }
}

/// The directory of a token file, as `base::FilePath::DirName`: `.` when the
/// path has no directory part.
fn dir_name_of(token_path: &Path) -> PathBuf {
    match token_path.parent() {
        Some(parent) if !parent.as_os_str().is_empty() => parent.to_path_buf(),
        Some(_) => PathBuf::from("."),
        None => token_path.to_path_buf(),
    }
}

/// `EnsureTokenDirectoryExists`: the directory is created with mode 0770 and
/// the group `arc-camera`.
fn ensure_token_directory_exists<S: TokenSystem>(system: &S, token_path: &Path) -> bool {
    // Group 0 is what the C++ code reads as a failed lookup.
    let gid = system.arc_camera_gid();
    if gid == 0 {
        return false;
    }

    let dir_name = dir_name_of(token_path);
    if !system.create_directory(&dir_name) || !system.set_posix_permissions(&dir_name, 0o770) {
        return false;
    }
    system.chown_group(&dir_name, gid)
}

/// `WriteTokenToFile`: the token, as text, in the token file. The empty token
/// is written as 32 zeros, which is its text in the C++ code.
fn write_token_to_file<S: TokenSystem>(
    system: &S,
    token_path: &Path,
    token: Option<UnguessableToken>,
) -> bool {
    if !ensure_token_directory_exists(system, token_path) {
        return false;
    }
    let text = match token {
        Some(token) => token.to_string(),
        None => "0".repeat(32),
    };
    system.create_file(token_path, text.as_bytes())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::{Cell, RefCell};

    /// A fake system: the group, the directories and files that are made. Its
    /// random source counts, so that the tokens differ.
    #[derive(Debug, Default)]
    struct FakeSystem {
        counter: Cell<u64>,
        gid: u32,
        fail_create_file: bool,
        dirs: RefCell<Vec<PathBuf>>,
        modes: RefCell<Vec<(PathBuf, u32)>>,
        owners: RefCell<Vec<(PathBuf, u32)>>,
        files: RefCell<Vec<(PathBuf, Vec<u8>)>>,
    }

    impl Random for FakeSystem {
        fn next_u64(&self) -> u64 {
            let value = self.counter.get() + 1;
            self.counter.set(value);
            value.wrapping_mul(0x9E37_79B9_7F4A_7C15)
        }
    }

    impl TokenSystem for FakeSystem {
        fn arc_camera_gid(&self) -> u32 {
            self.gid
        }
        fn create_directory(&self, dir: &Path) -> bool {
            self.dirs.borrow_mut().push(dir.to_path_buf());
            true
        }
        fn set_posix_permissions(&self, dir: &Path, mode: u32) -> bool {
            self.modes.borrow_mut().push((dir.to_path_buf(), mode));
            true
        }
        fn chown_group(&self, dir: &Path, gid: u32) -> bool {
            self.owners.borrow_mut().push((dir.to_path_buf(), gid));
            true
        }
        fn create_file(&self, path: &Path, contents: &[u8]) -> bool {
            if self.fail_create_file {
                return false;
            }
            self.files
                .borrow_mut()
                .push((path.to_path_buf(), contents.to_vec()));
            true
        }
    }

    struct Fixture {
        manager: TokenManager<FakeSystem>,
        server_token: UnguessableToken,
        client_tokens: BTreeMap<CameraClientType, UnguessableToken>,
    }

    fn fixture() -> Fixture {
        let system = FakeSystem {
            gid: 42,
            ..FakeSystem::default()
        };
        let server_token = UnguessableToken::create(&system);
        let mut manager = TokenManager::new(system);
        manager.assign_server_token_for_testing(Some(server_token));

        // Tokens from trusted clients.
        let mut client_tokens = BTreeMap::new();
        for client_type in TokenManager::<FakeSystem>::TRUSTED_CLIENT_TYPES {
            let token = UnguessableToken::create(&manager.system);
            client_tokens.insert(client_type, token);
            manager.assign_client_token_for_testing(client_type, Some(token));
        }
        Fixture {
            manager,
            server_token,
            client_tokens,
        }
    }

    #[test]
    fn authenticate_server() {
        let fixture = fixture();
        assert!(fixture
            .manager
            .authenticate_server(Some(fixture.server_token)));
    }

    #[test]
    fn authenticate_client() {
        let fixture = fixture();
        for client_type in TokenManager::<FakeSystem>::TRUSTED_CLIENT_TYPES {
            let token = fixture.client_tokens[&client_type];
            assert_eq!(
                fixture
                    .manager
                    .authenticate_client(client_type, Some(token)),
                Some(client_type)
            );
            // An empty token fails authentication.
            assert_eq!(fixture.manager.authenticate_client(client_type, None), None);
        }
    }

    #[test]
    fn authenticate_pluginvm() {
        let mut fixture = fixture();
        // A fake token for pluginvm.
        let token = UnguessableToken::create(&fixture.manager.system);

        fixture.manager.register_plugin_vm_token(Some(token));
        assert_eq!(
            fixture
                .manager
                .authenticate_client(CameraClientType::Unknown, Some(token)),
            Some(CameraClientType::PluginVm)
        );

        fixture.manager.unregister_plugin_vm_token(Some(token));
        assert_eq!(
            fixture
                .manager
                .authenticate_client(CameraClientType::Unknown, Some(token)),
            None
        );
    }

    #[test]
    fn authenticate_unknown() {
        let fixture = fixture();
        let token = UnguessableToken::create(&fixture.manager.system);
        assert_eq!(
            fixture
                .manager
                .authenticate_client(CameraClientType::Unknown, Some(token)),
            None
        );
    }

    #[test]
    fn get_token_for_trusted_client_fails_for_untrusted_clients() {
        let mut fixture = fixture();
        assert_eq!(
            fixture
                .manager
                .get_token_for_trusted_client(CameraClientType::Unknown),
            None
        );
        assert_eq!(
            fixture
                .manager
                .get_token_for_trusted_client(CameraClientType::PluginVm),
            None
        );
    }

    #[test]
    fn get_token_for_trusted_client_returns_the_assigned_token() {
        let mut fixture = fixture();
        for client_type in TokenManager::<FakeSystem>::TRUSTED_CLIENT_TYPES {
            assert_eq!(
                fixture.manager.get_token_for_trusted_client(client_type),
                Some(fixture.client_tokens[&client_type])
            );
        }
    }

    #[test]
    fn get_token_for_trusted_client_creates_a_token_once() {
        let mut manager = TokenManager::new(FakeSystem::default());
        let first = manager.get_token_for_trusted_client(CameraClientType::Android);
        assert!(first.is_some());
        assert_eq!(
            manager.get_token_for_trusted_client(CameraClientType::Android),
            first
        );
        assert_eq!(
            manager.authenticate_client(CameraClientType::Android, first),
            Some(CameraClientType::Android)
        );
    }

    #[test]
    fn generate_server_token_writes_the_token() {
        let mut manager = TokenManager::new(FakeSystem {
            gid: 42,
            ..FakeSystem::default()
        });
        assert!(manager.generate_server_token());

        let token = manager.server_token.expect("the token is kept");
        assert!(manager.authenticate_server(Some(token)));

        let system = &manager.system;
        let dir = PathBuf::from("/run/camera_tokens/server");
        assert_eq!(*system.dirs.borrow(), vec![dir.clone()]);
        assert_eq!(*system.modes.borrow(), vec![(dir.clone(), 0o770)]);
        assert_eq!(*system.owners.borrow(), vec![(dir, 42)]);
        assert_eq!(
            *system.files.borrow(),
            vec![(
                PathBuf::from(TokenManager::<FakeSystem>::SERVER_TOKEN_PATH),
                token.to_string().into_bytes()
            )]
        );
    }

    #[test]
    fn generate_server_token_fails_without_the_group() {
        let mut manager = TokenManager::new(FakeSystem::default());
        assert!(!manager.generate_server_token());
        assert!(manager.system.files.borrow().is_empty());
        assert!(manager.system.dirs.borrow().is_empty());
    }

    #[test]
    fn generate_server_token_keeps_the_token_when_the_write_fails() {
        let mut manager = TokenManager::new(FakeSystem {
            gid: 42,
            fail_create_file: true,
            ..FakeSystem::default()
        });
        assert!(!manager.generate_server_token());
        let token = manager.server_token.expect("the token is kept");
        assert!(manager.authenticate_server(Some(token)));
    }

    #[test]
    fn generate_test_client_token_writes_the_testing_token() {
        let mut manager = TokenManager::new(FakeSystem {
            gid: 42,
            ..FakeSystem::default()
        });
        assert!(manager.generate_test_client_token());
        let token = manager
            .get_token_for_trusted_client(CameraClientType::Testing)
            .expect("testing clients are trusted");
        assert_eq!(
            *manager.system.files.borrow(),
            vec![(
                PathBuf::from(TokenManager::<FakeSystem>::TEST_CLIENT_TOKEN_PATH),
                token.to_string().into_bytes()
            )]
        );
    }

    #[test]
    fn dir_name_of_a_bare_file_is_the_current_directory() {
        assert_eq!(dir_name_of(Path::new("token")), PathBuf::from("."));
        assert_eq!(
            dir_name_of(Path::new("/run/camera_tokens/server/token")),
            PathBuf::from("/run/camera_tokens/server")
        );
    }
}
