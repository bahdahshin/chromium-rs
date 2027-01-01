// Copyright 2012 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! The KDE tests of `proxy_config_service_linux_unittest.cc`: they read
//! `kioslaverc` files from a temporary home directory. The file watch is the
//! fake of `proxy_config_service_linux_unittest`, which reports the events that
//! these tests cause.

use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::time::UNIX_EPOCH;

use net_proxy_resolution_s1::proxy_config_service::ConfigAvailability;
use net_proxy_resolution_s1::proxy_config_with_annotation::ProxyConfigWithAnnotation;
use url_s2::gurl::GURL;

use crate::proxy_config_service_common_unittest::ProxyRulesExpectation;
use crate::proxy_config_service_linux::{ProxyConfigServiceLinux, SETTING_GETTER_BUFFER_SIZE};
use crate::proxy_config_service_linux_unittest::{
    assert_rules_match, backends_with_inotify, deps, test_desc, traffic_annotation_for_tests,
    write_file, EnvVarValues, FakeInotify, MockEnvironment, ProxyConfigServiceLinuxTest,
    SyncConfigGetter,
};

/// `base::TouchFile(path, Time(), Time())`: sets the modification time to the
/// start of the epoch, so that the directory is older than the others.
fn touch_to_epoch(path: &Path) {
    let directory = std::fs::File::open(path).expect("open the directory");
    directory
        .set_modified(UNIX_EPOCH)
        .expect("set the modification time");
}

/// `FilePath::AddExtension`: appends `.extension` to the file name.
fn add_extension(path: &Path, extension: &str) -> PathBuf {
    PathBuf::from(format!("{}.{extension}", path.display()))
}

/// Builds the service of a test: the environment, and the KDE getter on the
/// fake file watch.
fn service_for(env: EnvVarValues, inotify: &FakeInotify) -> SyncConfigGetter {
    SyncConfigGetter::new(ProxyConfigServiceLinux::with_environment(
        Rc::new(MockEnvironment { values: env }),
        traffic_annotation_for_tests(),
        deps(),
        &backends_with_inotify(inotify),
    ))
}

#[test]
fn kde_config_parser() {
    // One of the tests below needs a worst-case long line prefix. We build it
    // programmatically so that it will always be the right size.
    let long_line = "-".repeat(SETTING_GETTER_BUFFER_SIZE - 1);

    // Inspired from proxy_config_service_win_unittest.cc.
    struct Case {
        description: String,
        kioslaverc: String,
        env_values: EnvVarValues,
        availability: ConfigAvailability,
        auto_detect: bool,
        pac_url: GURL,
        proxy_rules: ProxyRulesExpectation,
    }
    let tests = vec![
        Case {
            description: test_desc!("No proxying"),
            kioslaverc: "[Proxy Settings]\nProxyType=0\n".to_string(),
            env_values: EnvVarValues::default(),
            availability: ConfigAvailability::Valid,
            auto_detect: false,
            pac_url: GURL::default(),
            proxy_rules: ProxyRulesExpectation::empty(),
        },
        Case {
            description: test_desc!("Invalid proxy type (ProxyType=-3)"),
            kioslaverc: "[Proxy Settings]\nProxyType=-3\n".to_string(),
            env_values: EnvVarValues::default(),
            availability: ConfigAvailability::Valid,
            auto_detect: false,
            pac_url: GURL::default(),
            proxy_rules: ProxyRulesExpectation::empty(),
        },
        Case {
            description: test_desc!("Invalid proxy type (ProxyType=AB-)"),
            kioslaverc: "[Proxy Settings]\nProxyType=AB-\n".to_string(),
            env_values: EnvVarValues::default(),
            availability: ConfigAvailability::Valid,
            auto_detect: false,
            pac_url: GURL::default(),
            proxy_rules: ProxyRulesExpectation::empty(),
        },
        Case {
            description: test_desc!("Auto detect"),
            kioslaverc: "[Proxy Settings]\nProxyType=3\n".to_string(),
            env_values: EnvVarValues::default(),
            availability: ConfigAvailability::Valid,
            auto_detect: true,
            pac_url: GURL::default(),
            proxy_rules: ProxyRulesExpectation::empty(),
        },
        Case {
            description: test_desc!("Valid PAC URL"),
            kioslaverc: "[Proxy Settings]\nProxyType=2\n\
                         Proxy Config Script=http://wpad/wpad.dat\n"
                .to_string(),
            env_values: EnvVarValues::default(),
            availability: ConfigAvailability::Valid,
            auto_detect: false,
            pac_url: url_parse_s1::gurl("http://wpad/wpad.dat"),
            proxy_rules: ProxyRulesExpectation::empty(),
        },
        Case {
            description: test_desc!("Valid PAC file without file://"),
            kioslaverc: "[Proxy Settings]\nProxyType=2\n\
                         Proxy Config Script=/wpad/wpad.dat\n"
                .to_string(),
            env_values: EnvVarValues::default(),
            availability: ConfigAvailability::Valid,
            auto_detect: false,
            pac_url: url_parse_s1::gurl("file:///wpad/wpad.dat"),
            proxy_rules: ProxyRulesExpectation::empty(),
        },
        Case {
            description: test_desc!("Per-scheme proxy rules"),
            kioslaverc: "[Proxy Settings]\nProxyType=1\nhttpProxy=www.google.com\n\
                         httpsProxy=www.foo.com\nftpProxy=ftp.foo.com\n"
                .to_string(),
            env_values: EnvVarValues::default(),
            availability: ConfigAvailability::Valid,
            auto_detect: false,
            pac_url: GURL::default(),
            proxy_rules: ProxyRulesExpectation::per_scheme(
                "www.google.com:80",
                "www.foo.com:80",
                "ftp.foo.com:80",
                "",
            ),
        },
        Case {
            description: test_desc!("Only HTTP proxy specified"),
            kioslaverc: "[Proxy Settings]\nProxyType=1\n\
                         httpProxy=www.google.com\n"
                .to_string(),
            env_values: EnvVarValues::default(),
            availability: ConfigAvailability::Valid,
            auto_detect: false,
            pac_url: GURL::default(),
            proxy_rules: ProxyRulesExpectation::per_scheme("www.google.com:80", "", "", ""),
        },
        Case {
            description: test_desc!("Only HTTP proxy specified, different port"),
            kioslaverc: "[Proxy Settings]\nProxyType=1\n\
                         httpProxy=www.google.com:88\n"
                .to_string(),
            env_values: EnvVarValues::default(),
            availability: ConfigAvailability::Valid,
            auto_detect: false,
            pac_url: GURL::default(),
            proxy_rules: ProxyRulesExpectation::per_scheme("www.google.com:88", "", "", ""),
        },
        Case {
            description: test_desc!("Only HTTP proxy specified, different port, space-delimited"),
            kioslaverc: "[Proxy Settings]\nProxyType=1\n\
                         httpProxy=www.google.com 88\n"
                .to_string(),
            env_values: EnvVarValues::default(),
            availability: ConfigAvailability::Valid,
            auto_detect: false,
            pac_url: GURL::default(),
            proxy_rules: ProxyRulesExpectation::per_scheme("www.google.com:88", "", "", ""),
        },
        Case {
            description: test_desc!("Bypass *.google.com"),
            kioslaverc: "[Proxy Settings]\nProxyType=1\nhttpProxy=www.google.com\n\
                         NoProxyFor=.google.com\n"
                .to_string(),
            env_values: EnvVarValues::default(),
            availability: ConfigAvailability::Valid,
            auto_detect: false,
            pac_url: GURL::default(),
            proxy_rules: ProxyRulesExpectation::per_scheme(
                "www.google.com:80",
                "",
                "",
                "*.google.com",
            ),
        },
        Case {
            description: test_desc!("Bypass *.google.com and *.kde.org"),
            kioslaverc: "[Proxy Settings]\nProxyType=1\nhttpProxy=www.google.com\n\
                         NoProxyFor=.google.com,.kde.org\n"
                .to_string(),
            env_values: EnvVarValues::default(),
            availability: ConfigAvailability::Valid,
            auto_detect: false,
            pac_url: GURL::default(),
            proxy_rules: ProxyRulesExpectation::per_scheme(
                "www.google.com:80",
                "",
                "",
                "*.google.com,*.kde.org",
            ),
        },
        Case {
            description: test_desc!("Correctly parse bypass list with ReversedException=true"),
            kioslaverc: "[Proxy Settings]\nProxyType=1\nhttpProxy=www.google.com\n\
                         NoProxyFor=.google.com\nReversedException=true\n"
                .to_string(),
            env_values: EnvVarValues::default(),
            availability: ConfigAvailability::Valid,
            auto_detect: false,
            pac_url: GURL::default(),
            proxy_rules: ProxyRulesExpectation::per_scheme_with_bypass_reversed(
                "www.google.com:80",
                "",
                "",
                "*.google.com",
            ),
        },
        Case {
            description: test_desc!("Correctly parse bypass list with ReversedException=false"),
            kioslaverc: "[Proxy Settings]\nProxyType=1\nhttpProxy=www.google.com\n\
                         NoProxyFor=.google.com\nReversedException=false\n"
                .to_string(),
            env_values: EnvVarValues::default(),
            availability: ConfigAvailability::Valid,
            auto_detect: false,
            pac_url: GURL::default(),
            proxy_rules: ProxyRulesExpectation::per_scheme(
                "www.google.com:80",
                "",
                "",
                "*.google.com",
            ),
        },
        Case {
            description: test_desc!("Correctly parse bypass list with ReversedException=1"),
            kioslaverc: "[Proxy Settings]\nProxyType=1\nhttpProxy=www.google.com\n\
                         NoProxyFor=.google.com\nReversedException=1\n"
                .to_string(),
            env_values: EnvVarValues::default(),
            availability: ConfigAvailability::Valid,
            auto_detect: false,
            pac_url: GURL::default(),
            proxy_rules: ProxyRulesExpectation::per_scheme_with_bypass_reversed(
                "www.google.com:80",
                "",
                "",
                "*.google.com",
            ),
        },
        Case {
            description: test_desc!("Overflow: ReversedException=18446744073709551617"),
            kioslaverc: "[Proxy Settings]\nProxyType=1\nhttpProxy=www.google.com\n\
                         NoProxyFor=.google.com\nReversedException=18446744073709551617\n"
                .to_string(),
            env_values: EnvVarValues::default(),
            availability: ConfigAvailability::Valid,
            auto_detect: false,
            pac_url: GURL::default(),
            proxy_rules: ProxyRulesExpectation::per_scheme(
                "www.google.com:80",
                "",
                "",
                "*.google.com",
            ),
        },
        Case {
            description: test_desc!("Not a number: ReversedException=noitpecxE"),
            kioslaverc: "[Proxy Settings]\nProxyType=1\nhttpProxy=www.google.com\n\
                         NoProxyFor=.google.com\nReversedException=noitpecxE\n"
                .to_string(),
            env_values: EnvVarValues::default(),
            availability: ConfigAvailability::Valid,
            auto_detect: false,
            pac_url: GURL::default(),
            proxy_rules: ProxyRulesExpectation::per_scheme(
                "www.google.com:80",
                "",
                "",
                "*.google.com",
            ),
        },
        Case {
            description: test_desc!("socks"),
            kioslaverc: "[Proxy Settings]\nProxyType=1\nsocksProxy=socks.com 888\n".to_string(),
            env_values: EnvVarValues::default(),
            availability: ConfigAvailability::Valid,
            auto_detect: false,
            pac_url: GURL::default(),
            proxy_rules: ProxyRulesExpectation::single("socks5://socks.com:888", ""),
        },
        Case {
            description: test_desc!("socks4"),
            kioslaverc: "[Proxy Settings]\nProxyType=1\nsocksProxy=socks4://socks.com 888\n"
                .to_string(),
            env_values: EnvVarValues::default(),
            availability: ConfigAvailability::Valid,
            auto_detect: false,
            pac_url: GURL::default(),
            proxy_rules: ProxyRulesExpectation::single("socks4://socks.com:888", ""),
        },
        Case {
            description: test_desc!("Treat all hostname patterns as wildcard patterns"),
            kioslaverc: "[Proxy Settings]\nProxyType=1\nhttpProxy=www.google.com\n\
                         NoProxyFor=google.com,kde.org,<local>\n"
                .to_string(),
            env_values: EnvVarValues::default(),
            availability: ConfigAvailability::Valid,
            auto_detect: false,
            pac_url: GURL::default(),
            proxy_rules: ProxyRulesExpectation::per_scheme(
                "www.google.com:80",
                "",
                "",
                "*google.com,*kde.org,<local>",
            ),
        },
        Case {
            description: test_desc!("Allow trailing whitespace after boolean value"),
            kioslaverc: "[Proxy Settings]\nProxyType=1\nhttpProxy=www.google.com\n\
                         NoProxyFor=.google.com\nReversedException=true  \n"
                .to_string(),
            env_values: EnvVarValues::default(),
            availability: ConfigAvailability::Valid,
            auto_detect: false,
            pac_url: GURL::default(),
            proxy_rules: ProxyRulesExpectation::per_scheme_with_bypass_reversed(
                "www.google.com:80",
                "",
                "",
                "*.google.com",
            ),
        },
        Case {
            description: test_desc!("Ignore settings outside [Proxy Settings]"),
            kioslaverc: "httpsProxy=www.foo.com\n[Proxy Settings]\nProxyType=1\n\
                         httpProxy=www.google.com\n[Other Section]\nftpProxy=ftp.foo.com\n"
                .to_string(),
            env_values: EnvVarValues::default(),
            availability: ConfigAvailability::Valid,
            auto_detect: false,
            pac_url: GURL::default(),
            proxy_rules: ProxyRulesExpectation::per_scheme("www.google.com:80", "", "", ""),
        },
        Case {
            description: test_desc!("Handle CRLF line endings"),
            kioslaverc: "[Proxy Settings]\r\nProxyType=1\r\nhttpProxy=www.google.com\r\n"
                .to_string(),
            env_values: EnvVarValues::default(),
            availability: ConfigAvailability::Valid,
            auto_detect: false,
            pac_url: GURL::default(),
            proxy_rules: ProxyRulesExpectation::per_scheme("www.google.com:80", "", "", ""),
        },
        Case {
            description: test_desc!("Handle blank lines and mixed line endings"),
            kioslaverc: "[Proxy Settings]\r\n\nProxyType=1\n\r\nhttpProxy=www.google.com\n\n"
                .to_string(),
            env_values: EnvVarValues::default(),
            availability: ConfigAvailability::Valid,
            auto_detect: false,
            pac_url: GURL::default(),
            proxy_rules: ProxyRulesExpectation::per_scheme("www.google.com:80", "", "", ""),
        },
        Case {
            description: test_desc!("Handle localized settings"),
            kioslaverc: "[Proxy Settings]\nProxyType[$e]=1\nhttpProxy[$e]=www.google.com\n"
                .to_string(),
            env_values: EnvVarValues::default(),
            availability: ConfigAvailability::Valid,
            auto_detect: false,
            pac_url: GURL::default(),
            proxy_rules: ProxyRulesExpectation::per_scheme("www.google.com:80", "", "", ""),
        },
        Case {
            description: test_desc!("Ignore malformed localized settings"),
            kioslaverc: "[Proxy Settings]\nProxyType=1\nhttpProxy=www.google.com\n\
                         httpsProxy$e]=www.foo.com\nftpProxy=ftp.foo.com\n"
                .to_string(),
            env_values: EnvVarValues::default(),
            availability: ConfigAvailability::Valid,
            auto_detect: false,
            pac_url: GURL::default(),
            proxy_rules: ProxyRulesExpectation::per_scheme(
                "www.google.com:80",
                "",
                "ftp.foo.com:80",
                "",
            ),
        },
        Case {
            description: test_desc!("Handle strange whitespace"),
            kioslaverc: "[Proxy Settings]\nProxyType [$e] =2\n\
                         \x20 Proxy Config Script =  http:// foo\n"
                .to_string(),
            env_values: EnvVarValues::default(),
            availability: ConfigAvailability::Valid,
            auto_detect: false,
            pac_url: url_parse_s1::gurl("http:// foo"),
            proxy_rules: ProxyRulesExpectation::empty(),
        },
        Case {
            description: test_desc!("Ignore all of a line which is too long"),
            kioslaverc: format!(
                "[Proxy Settings]\nProxyType=1\nftpProxy=ftp.foo.com\n{long_line}\
                 httpsProxy=www.foo.com\nhttpProxy=www.google.com\n"
            ),
            env_values: EnvVarValues::default(),
            availability: ConfigAvailability::Valid,
            auto_detect: false,
            pac_url: GURL::default(),
            proxy_rules: ProxyRulesExpectation::per_scheme(
                "www.google.com:80",
                "",
                "ftp.foo.com:80",
                "",
            ),
        },
        Case {
            description: test_desc!("Indirect Proxy - no env vars set"),
            kioslaverc: "[Proxy Settings]\nProxyType=4\nhttpProxy=http_proxy\n\
                         httpsProxy=https_proxy\nftpProxy=ftp_proxy\nNoProxyFor=no_proxy\n"
                .to_string(),
            env_values: EnvVarValues::default(),
            availability: ConfigAvailability::Valid,
            auto_detect: false,
            pac_url: GURL::default(),
            proxy_rules: ProxyRulesExpectation::empty(),
        },
        Case {
            description: test_desc!("Indirect Proxy - with env vars set"),
            kioslaverc: "[Proxy Settings]\nProxyType=4\nhttpProxy=http_proxy\n\
                         httpsProxy=https_proxy\nftpProxy=ftp_proxy\nNoProxyFor=no_proxy\n\
                         socksProxy=SOCKS_SERVER\n"
                .to_string(),
            env_values: EnvVarValues::from_array([
                None,                          // DESKTOP_SESSION
                None,                          // HOME
                None,                          // KDEHOME
                None,                          // KDE_SESSION_VERSION
                None,                          // XDG_CURRENT_DESKTOP
                None,                          // auto_proxy
                None,                          // all_proxy
                Some("www.normal.com"),        // http_proxy
                Some("www.secure.com"),        // https_proxy
                Some("ftp.foo.com"),           // ftp_proxy
                Some("socks.comfy.com:1234"),  // SOCKS_SERVER
                None,                          // SOCKS_VERSION
                Some(".google.com, .kde.org"), // no_proxy
                None,                          // XDG_CONFIG_DIRS
            ]),
            availability: ConfigAvailability::Valid,
            auto_detect: false,
            pac_url: GURL::default(),
            proxy_rules: ProxyRulesExpectation::per_scheme_with_socks(
                "www.normal.com:80",
                "www.secure.com:80",
                "ftp.foo.com:80",
                "socks5://socks.comfy.com:1234",
                "*.google.com,*.kde.org",
            ),
        },
    ];

    for case in &tests {
        let inotify = FakeInotify::default();
        let fixture = ProxyConfigServiceLinuxTest::new();
        let mut env = case.env_values.clone();
        // Force the KDE getter to be used and tell it where the test is.
        env.desktop_session = Some("kde4".to_string());
        env.kdehome = Some(fixture.kde_home.display().to_string());
        let mut sync_config_getter = service_for(env, &inotify);
        let mut config = ProxyConfigWithAnnotation::default();
        // Overwrite the kioslaverc file.
        assert!(write_file(&fixture.kioslaverc, &case.kioslaverc));
        sync_config_getter.setup_and_initial_fetch();
        let availability = sync_config_getter.sync_get_latest_proxy_config(&mut config);
        assert_eq!(case.availability, availability, "{}", case.description);

        if availability == ConfigAvailability::Valid {
            assert!(config.value().from_system(), "{}", case.description);
            assert_eq!(
                case.auto_detect,
                config.value().auto_detect(),
                "{}",
                case.description
            );
            assert_eq!(
                &case.pac_url,
                config.value().pac_url(),
                "{}",
                case.description
            );
            assert_rules_match(&case.proxy_rules, config.value().proxy_rules());
        }
    }
}

#[test]
fn kde_home_picker() {
    let fixture = ProxyConfigServiceLinuxTest::new();
    let inotify = FakeInotify::default();
    let home = fixture.home_text();

    // Auto detect proxy settings.
    let slaverc3 = "[Proxy Settings]\nProxyType=3\n";
    // Valid PAC URL.
    let slaverc4 = "[Proxy Settings]\nProxyType=2\nProxy Config Script=http://wpad/wpad.dat\n";
    let slaverc4_pac_url = url_parse_s1::gurl("http://wpad/wpad.dat");
    // Basic HTTP proxy setting.
    let slaverc5 = "[Proxy Settings]\nProxyType=1\nhttpProxy=www.google.com 80\n";
    let slaverc5_rules = ProxyRulesExpectation::per_scheme("www.google.com:80", "", "", "");

    // Overwrite the .kde kioslaverc file.
    assert!(write_file(&fixture.kioslaverc, slaverc3));

    // If .kde4 exists it will mess up the first test. It should not, as
    // we created the directory for $HOME in the test setup.
    assert!(!fixture.kde4_home.is_dir());

    {
        // KDE4, no .kde4 directory, verify fallback.
        let env = EnvVarValues {
            desktop_session: Some("kde4".to_string()),
            home: Some(home.clone()),
            ..EnvVarValues::default()
        };
        let mut sync_config_getter = service_for(env, &inotify);
        let mut config = ProxyConfigWithAnnotation::default();
        sync_config_getter.setup_and_initial_fetch();
        assert_eq!(
            ConfigAvailability::Valid,
            sync_config_getter.sync_get_latest_proxy_config(&mut config),
            "KDE4, no .kde4 directory, verify fallback"
        );
        assert!(config.value().auto_detect(), "KDE4, no .kde4 directory");
        assert_eq!(&GURL::default(), config.value().pac_url());
    }

    // Now create .kde4 and put a kioslaverc in the config directory.
    // Note that its timestamp will be at least as new as the .kde one.
    std::fs::create_dir_all(&fixture.kde4_config).expect("create the .kde4 config directory");
    assert!(write_file(&fixture.kioslaverc4, slaverc4));
    assert!(fixture.kioslaverc4.exists());

    {
        // KDE4, .kde4 directory present, use it.
        let env = EnvVarValues {
            desktop_session: Some("kde4".to_string()),
            home: Some(home.clone()),
            ..EnvVarValues::default()
        };
        let mut sync_config_getter = service_for(env, &inotify);
        let mut config = ProxyConfigWithAnnotation::default();
        sync_config_getter.setup_and_initial_fetch();
        assert_eq!(
            ConfigAvailability::Valid,
            sync_config_getter.sync_get_latest_proxy_config(&mut config),
            "KDE4, .kde4 directory present, use it"
        );
        assert!(
            !config.value().auto_detect(),
            "KDE4, .kde4 directory present"
        );
        assert_eq!(&slaverc4_pac_url, config.value().pac_url());
    }

    {
        // KDE3, .kde4 directory present, ignore it.
        let env = EnvVarValues {
            desktop_session: Some("kde".to_string()),
            home: Some(home.clone()),
            ..EnvVarValues::default()
        };
        let mut sync_config_getter = service_for(env, &inotify);
        let mut config = ProxyConfigWithAnnotation::default();
        sync_config_getter.setup_and_initial_fetch();
        assert_eq!(
            ConfigAvailability::Valid,
            sync_config_getter.sync_get_latest_proxy_config(&mut config),
            "KDE3, .kde4 directory present, ignore it"
        );
        assert!(
            config.value().auto_detect(),
            "KDE3, .kde4 directory present"
        );
        assert_eq!(&GURL::default(), config.value().pac_url());
    }

    {
        // KDE4, .kde4 directory present, KDEHOME set to .kde.
        let env = EnvVarValues {
            desktop_session: Some("kde4".to_string()),
            home: Some(home.clone()),
            kdehome: Some(fixture.kde_home.display().to_string()),
            ..EnvVarValues::default()
        };
        let mut sync_config_getter = service_for(env, &inotify);
        let mut config = ProxyConfigWithAnnotation::default();
        sync_config_getter.setup_and_initial_fetch();
        assert_eq!(
            ConfigAvailability::Valid,
            sync_config_getter.sync_get_latest_proxy_config(&mut config),
            "KDE4, .kde4 directory present, KDEHOME set to .kde"
        );
        assert!(config.value().auto_detect(), "KDEHOME set to .kde");
        assert_eq!(&GURL::default(), config.value().pac_url());
    }

    // Finally, make the .kde4 config directory older than the .kde directory
    // and make sure we then use .kde instead of .kde4 since it's newer.
    touch_to_epoch(&fixture.kde4_config);

    {
        // KDE4, very old .kde4 directory present, use .kde.
        let env = EnvVarValues {
            desktop_session: Some("kde4".to_string()),
            home: Some(home.clone()),
            ..EnvVarValues::default()
        };
        let mut sync_config_getter = service_for(env, &inotify);
        let mut config = ProxyConfigWithAnnotation::default();
        sync_config_getter.setup_and_initial_fetch();
        assert_eq!(
            ConfigAvailability::Valid,
            sync_config_getter.sync_get_latest_proxy_config(&mut config),
            "KDE4, very old .kde4 directory present, use .kde"
        );
        assert!(config.value().auto_detect(), "very old .kde4 directory");
        assert_eq!(&GURL::default(), config.value().pac_url());
    }

    // For KDE 5 create ${HOME}/.config and put a kioslaverc in the directory.
    std::fs::create_dir_all(&fixture.config_home).expect("create the .config directory");
    assert!(write_file(&fixture.kioslaverc5, slaverc5));
    assert!(fixture.kioslaverc5.exists());

    {
        // KDE5, .kde and .kde4 present, use .config.
        let env = EnvVarValues {
            xdg_current_desktop: Some("KDE".to_string()),
            kde_session_version: Some("5".to_string()),
            home: Some(home),
            ..EnvVarValues::default()
        };
        let mut sync_config_getter = service_for(env, &inotify);
        let mut config = ProxyConfigWithAnnotation::default();
        sync_config_getter.setup_and_initial_fetch();
        assert_eq!(
            ConfigAvailability::Valid,
            sync_config_getter.sync_get_latest_proxy_config(&mut config),
            "KDE5, .kde and .kde4 present, use .config"
        );
        assert!(!config.value().auto_detect(), "KDE5, use .config");
        assert_rules_match(&slaverc5_rules, config.value().proxy_rules());
    }
}

// Tests that the KDE proxy config service watches for file and directory
// changes.
#[test]
fn kde_file_changed() {
    let fixture = ProxyConfigServiceLinuxTest::new();
    let inotify = FakeInotify::default();

    // Set up the initial .kde kioslaverc file.
    assert!(write_file(
        &fixture.kioslaverc,
        "[Proxy Settings]\nProxyType=2\nProxy Config Script=http://version1/wpad.dat\n",
    ));

    // Initialize the config service using kioslaverc.
    let env = EnvVarValues {
        desktop_session: Some("kde4".to_string()),
        home: Some(fixture.home_text()),
        ..EnvVarValues::default()
    };
    let mut sync_config_getter = service_for(env, &inotify);
    let mut config = ProxyConfigWithAnnotation::default();
    sync_config_getter.setup_and_initial_fetch();
    assert_eq!(
        ConfigAvailability::Valid,
        sync_config_getter.sync_get_latest_proxy_config(&mut config)
    );
    assert!(config.value().has_pac_url());
    assert_eq!(
        &url_parse_s1::gurl("http://version1/wpad.dat"),
        config.value().pac_url()
    );

    //-----------------------------------------------------

    // Change the kioslaverc file by overwriting it. Verify that the change was
    // observed. The inotify event of the write is IN_MODIFY for kioslaverc.
    sync_config_getter.set_expected_pac_url("http://version2/wpad.dat");
    assert!(write_file(
        &fixture.kioslaverc,
        "[Proxy Settings]\nProxyType=2\nProxy Config Script=http://version2/wpad.dat\n",
    ));
    inotify.report("kioslaverc");

    // Wait for change to be noticed.
    sync_config_getter.wait_until_pac_url_matches_expectation();

    //-----------------------------------------------------

    // Change the kioslaverc file by renaming it. If only the file's inode
    // were being watched (rather than directory) this will not result in
    // an observable change. Note that KDE when re-writing proxy settings does
    // so by renaming a new file, so the inode will change.
    sync_config_getter.set_expected_pac_url("http://version3/wpad.dat");

    // Create a new file, and rename it into place. Writing the new file reports
    // IN_MODIFY for its own name, which is not kioslaverc. Moving the old file
    // away reports nothing the watch asks for. Moving the new file into place
    // reports IN_MOVED_TO for kioslaverc.
    let kioslaverc_new = add_extension(&fixture.kioslaverc, "new");
    let kioslaverc_old = add_extension(&fixture.kioslaverc, "old");
    assert!(write_file(
        &kioslaverc_new,
        "[Proxy Settings]\nProxyType=2\nProxy Config Script=http://version3/wpad.dat\n",
    ));
    inotify.report("kioslaverc.new");
    std::fs::rename(&fixture.kioslaverc, &kioslaverc_old).expect("move the old file away");
    std::fs::rename(&kioslaverc_new, &fixture.kioslaverc).expect("move the new file into place");
    inotify.report("kioslaverc");

    // Wait for change to be noticed.
    sync_config_getter.wait_until_pac_url_matches_expectation();

    //-----------------------------------------------------

    // Change the kioslaverc file once more by ovewriting it. This is really
    // just another test to make sure things still work after the directory
    // change was observed (this final test probably isn't very useful).
    sync_config_getter.set_expected_pac_url("http://version4/wpad.dat");

    assert!(write_file(
        &fixture.kioslaverc,
        "[Proxy Settings]\nProxyType=2\nProxy Config Script=http://version4/wpad.dat\n",
    ));
    inotify.report("kioslaverc");

    // Wait for change to be noticed.
    sync_config_getter.wait_until_pac_url_matches_expectation();

    //-----------------------------------------------------

    // Deleting kioslaverc is not tested: neither the C++ test nor this one
    // removes the file.
}

#[test]
fn kde_multiple_kioslaverc() {
    let fixture = ProxyConfigServiceLinuxTest::new();
    let inotify = FakeInotify::default();
    let xdg_config_dirs = format!(
        "{}:{}",
        fixture.config_kdedefaults_home.display(),
        fixture.config_xdg_home.display()
    );

    struct Case {
        description: String,
        kioslaverc: &'static str,
        kioslaverc_path: PathBuf,
        auto_detect: bool,
        pac_url: GURL,
        proxy_rules: ProxyRulesExpectation,
    }
    let tests = vec![
        Case {
            description: test_desc!("Use xdg/kioslaverc"),
            kioslaverc: "[Proxy Settings]\nProxyType=3\n\
                         Proxy Config Script=http://wpad/wpad.dat\n\
                         httpsProxy=www.foo.com\n",
            kioslaverc_path: fixture.kioslaverc5_xdg.clone(),
            auto_detect: true,
            pac_url: GURL::default(),
            proxy_rules: ProxyRulesExpectation::empty(),
        },
        Case {
            description: test_desc!(".config/kdedefaults/kioslaverc overrides xdg/kioslaverc"),
            kioslaverc: "[Proxy Settings]\nProxyType=2\n\
                         NoProxyFor=.google.com,.kde.org\n",
            kioslaverc_path: fixture.kioslaverc5_kdedefaults.clone(),
            auto_detect: false,
            pac_url: url_parse_s1::gurl("http://wpad/wpad.dat"),
            proxy_rules: ProxyRulesExpectation::empty(),
        },
        Case {
            description: test_desc!(".config/kioslaverc overrides others"),
            kioslaverc: "[Proxy Settings]\nProxyType=1\nhttpProxy=www.google.com 80\n\
                         ReversedException=true\n",
            kioslaverc_path: fixture.kioslaverc5.clone(),
            auto_detect: false,
            pac_url: GURL::default(),
            proxy_rules: ProxyRulesExpectation::per_scheme_with_bypass_reversed(
                "www.google.com:80",
                "www.foo.com:80",
                "",
                "*.google.com,*.kde.org",
            ),
        },
    ];

    // Create directories for all configs.
    std::fs::create_dir_all(&fixture.config_home).expect("create the .config directory");
    std::fs::create_dir_all(&fixture.config_xdg_home).expect("create the xdg directory");
    std::fs::create_dir_all(&fixture.config_kdedefaults_home)
        .expect("create the kdedefaults directory");

    for case in &tests {
        let env = EnvVarValues {
            xdg_current_desktop: Some("KDE".to_string()),
            kde_session_version: Some("5".to_string()),
            home: Some(fixture.home_text()),
            xdg_config_dirs: Some(xdg_config_dirs.clone()),
            ..EnvVarValues::default()
        };
        let mut sync_config_getter = service_for(env, &inotify);
        let mut config = ProxyConfigWithAnnotation::default();
        // Write the kioslaverc file to specified location.
        assert!(write_file(&case.kioslaverc_path, case.kioslaverc));
        assert!(case.kioslaverc_path.exists());
        sync_config_getter.setup_and_initial_fetch();
        let availability = sync_config_getter.sync_get_latest_proxy_config(&mut config);
        assert_eq!(
            ConfigAvailability::Valid,
            availability,
            "{}",
            case.description
        );

        if availability == ConfigAvailability::Valid {
            assert!(config.value().from_system(), "{}", case.description);
            assert_eq!(
                case.auto_detect,
                config.value().auto_detect(),
                "{}",
                case.description
            );
            assert_eq!(
                &case.pac_url,
                config.value().pac_url(),
                "{}",
                case.description
            );
            assert_rules_match(&case.proxy_rules, config.value().proxy_rules());
        }
    }
}

/// The C++ keeps the bytes of `kioslaverc` as they are. This port reads the
/// keys and values as UTF-8 text, so an invalid byte becomes U+FFFD. The
/// documented difference is checked here: the host with the replacement
/// character is not a valid proxy, so the HTTP proxy is dropped, while the
/// HTTPS proxy of the same file is kept.
#[test]
fn kde_non_utf8_bytes_become_replacement_characters() {
    let inotify = FakeInotify::default();
    let fixture = ProxyConfigServiceLinuxTest::new();
    let env = EnvVarValues {
        desktop_session: Some("kde4".to_string()),
        kdehome: Some(fixture.kde_home.display().to_string()),
        ..Default::default()
    };
    let mut sync_config_getter = service_for(env, &inotify);

    // 0xff is not valid UTF-8 anywhere in a string.
    let contents: &[u8] =
        b"[Proxy Settings]\nProxyType=1\nhttpProxy=www.g\xffoogle.com\nhttpsProxy=www.foo.com\n";
    std::fs::write(&fixture.kioslaverc, contents).expect("write kioslaverc");

    let mut config = ProxyConfigWithAnnotation::default();
    sync_config_getter.setup_and_initial_fetch();
    let availability = sync_config_getter.sync_get_latest_proxy_config(&mut config);
    assert_eq!(ConfigAvailability::Valid, availability);
    assert_rules_match(
        &ProxyRulesExpectation::per_scheme("", "www.foo.com:80", "", ""),
        config.value().proxy_rules(),
    );
}
