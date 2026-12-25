// Copyright 2012 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `net/proxy_resolution/proxy_config_service.h` and
//! `proxy_config_service.cc`.
//!
//! The platform config services (Linux gsettings and the others) are in other
//! slices. The caller supplies them through [`SystemProxyConfigPlatform`], and
//! [`create_system_proxy_config_service`] is the Linux branch of
//! `CreateSystemProxyConfigService`. The direct service and the ChromeOS unset
//! service are ported.

use std::rc::Rc;

use crate::proxy_config_with_annotation::ProxyConfigWithAnnotation;

/// What the Linux branch of `ProxyConfigService::CreateSystemProxyConfigService`
/// needs from the platform: the task runners, the traffic annotation of the
/// system config, and `ProxyConfigServiceLinux`, which is in
/// `proxy_config_service_linux.h` and is not ported here.
pub trait SystemProxyConfigPlatform {
    /// The task runner of the thread that runs the glib main loop, and of the
    /// main thread. `base::SequencedTaskRunner` and its subclass.
    type TaskRunner: ?Sized;

    /// The traffic annotation type, `NetworkTrafficAnnotationTag`.
    type TrafficAnnotation;

    /// `kSystemProxyConfigTrafficAnnotation`.
    fn system_proxy_config_traffic_annotation(&self) -> Self::TrafficAnnotation;

    /// `base::SingleThreadTaskRunner::GetCurrentDefault()`.
    fn current_single_thread_task_runner(&self) -> Rc<Self::TaskRunner>;

    /// `std::make_unique<ProxyConfigServiceLinux>()`, then
    /// `SetupAndFetchInitialConfig(glib_thread_task_runner, main_task_runner,
    /// annotation)`: fetches the configuration on the glib thread, and keeps it
    /// updated. Returns the service as a `ProxyConfigService`.
    fn create_linux_proxy_config_service(
        &self,
        glib_thread_task_runner: Rc<Self::TaskRunner>,
        main_task_runner: Rc<Self::TaskRunner>,
        annotation: &Self::TrafficAnnotation,
    ) -> Box<dyn ProxyConfigService>;

    /// True when the build is ChromeOS (`BUILDFLAG(IS_CHROMEOS)`). The C++
    /// checks it before the Linux branch, so ChromeOS builds get the unset
    /// service. Linux-only builds return false.
    fn is_chromeos(&self) -> bool {
        false
    }
}

/// `ProxyConfigService::CreateSystemProxyConfigService`, for Linux and
/// ChromeOS. On ChromeOS it returns [`UnsetProxyConfigService`] and makes no
/// other call; the C++ `LOG(ERROR)` on that path is not ported. The gsettings
/// calls run on the current thread, which runs the default glib main loop. The
/// other platforms are other systems and are not in this function.
pub fn create_system_proxy_config_service<P: SystemProxyConfigPlatform>(
    platform: &P,
    main_task_runner: Rc<P::TaskRunner>,
) -> Box<dyn ProxyConfigService> {
    if platform.is_chromeos() {
        return Box::new(UnsetProxyConfigService);
    }
    let glib_thread_task_runner = platform.current_single_thread_task_runner();
    let annotation = platform.system_proxy_config_traffic_annotation();
    platform.create_linux_proxy_config_service(
        glib_thread_task_runner,
        main_task_runner,
        &annotation,
    )
}

/// `ProxyConfigService::ConfigAvailability`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ConfigAvailability {
    /// The configuration is pending. Observers are notified later.
    Pending,
    /// The configuration is present and valid.
    Valid,
    /// No configuration is set.
    Unset,
}

/// `ProxyConfigService::Observer`. Implementors use interior mutability when
/// they need to change state.
pub trait ProxyConfigServiceObserver {
    /// `OnProxyConfigChanged`. `availability` is `Unset` or `Valid`, and
    /// `config` is only meaningful for `Valid`. Implementors must not pass
    /// `Pending`.
    fn on_proxy_config_changed(
        &self,
        config: &ProxyConfigWithAnnotation,
        availability: ConfigAvailability,
    );
}

/// `net::ProxyConfigService`: a source of the system proxy configuration.
pub trait ProxyConfigService {
    /// `AddObserver`: the observer is notified when the config changes.
    fn add_observer(&mut self, observer: Rc<dyn ProxyConfigServiceObserver>);

    /// `RemoveObserver`. Observers are matched by identity.
    fn remove_observer(&mut self, observer: &Rc<dyn ProxyConfigServiceObserver>);

    /// `GetLatestProxyConfig`. Returns `Valid` and writes `config` if there is
    /// a configuration. Returns `Pending` if it is not available yet.
    fn get_latest_proxy_config(
        &mut self,
        config: &mut ProxyConfigWithAnnotation,
    ) -> ConfigAvailability;

    /// `OnLazyPoll`: called periodically while there is activity. Polling
    /// implementations use it as a signal.
    fn on_lazy_poll(&mut self) {}

    /// `UsesPolling`: true if the implementation needs `on_lazy_poll`.
    fn uses_polling(&self) -> bool {
        false
    }
}

/// `ProxyConfigServiceDirect`: always a direct config.
#[derive(Debug, Default)]
pub struct ProxyConfigServiceDirect;

impl ProxyConfigService for ProxyConfigServiceDirect {
    fn add_observer(&mut self, _observer: Rc<dyn ProxyConfigServiceObserver>) {}

    fn remove_observer(&mut self, _observer: &Rc<dyn ProxyConfigServiceObserver>) {}

    fn get_latest_proxy_config(
        &mut self,
        config: &mut ProxyConfigWithAnnotation,
    ) -> ConfigAvailability {
        *config = ProxyConfigWithAnnotation::create_direct();
        ConfigAvailability::Valid
    }
}

/// `UnsetProxyConfigService`, the ChromeOS service for examples. It never has
/// a configuration.
#[derive(Debug, Default)]
pub struct UnsetProxyConfigService;

impl ProxyConfigService for UnsetProxyConfigService {
    fn add_observer(&mut self, _observer: Rc<dyn ProxyConfigServiceObserver>) {}

    fn remove_observer(&mut self, _observer: &Rc<dyn ProxyConfigServiceObserver>) {}

    fn get_latest_proxy_config(
        &mut self,
        _config: &mut ProxyConfigWithAnnotation,
    ) -> ConfigAvailability {
        ConfigAvailability::Unset
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::RefCell;

    /// A platform whose task runners are names, and which records the call.
    #[derive(Default)]
    struct FakePlatform {
        calls: RefCell<Vec<(String, String, String)>>,
        chromeos: bool,
    }

    impl SystemProxyConfigPlatform for FakePlatform {
        type TaskRunner = str;
        type TrafficAnnotation = &'static str;

        fn is_chromeos(&self) -> bool {
            self.chromeos
        }

        fn system_proxy_config_traffic_annotation(&self) -> &'static str {
            "proxy_config_system"
        }

        fn current_single_thread_task_runner(&self) -> Rc<str> {
            Rc::from("glib")
        }

        fn create_linux_proxy_config_service(
            &self,
            glib_thread_task_runner: Rc<str>,
            main_task_runner: Rc<str>,
            annotation: &&'static str,
        ) -> Box<dyn ProxyConfigService> {
            self.calls.borrow_mut().push((
                glib_thread_task_runner.to_string(),
                main_task_runner.to_string(),
                annotation.to_string(),
            ));
            Box::new(ProxyConfigServiceDirect)
        }
    }

    #[test]
    fn linux_branch_uses_the_current_glib_thread_and_the_annotation() {
        let platform = FakePlatform::default();
        let _service = create_system_proxy_config_service(&platform, Rc::from("main"));
        assert_eq!(
            vec![(
                "glib".to_string(),
                "main".to_string(),
                "proxy_config_system".to_string()
            )],
            *platform.calls.borrow()
        );
    }

    #[test]
    fn chromeos_branch_returns_unset_service_without_linux_calls() {
        let platform = FakePlatform {
            chromeos: true,
            ..FakePlatform::default()
        };
        let mut service = create_system_proxy_config_service(&platform, Rc::from("main"));
        assert!(platform.calls.borrow().is_empty());
        let mut config = ProxyConfigWithAnnotation::create_direct();
        assert_eq!(
            ConfigAvailability::Unset,
            service.get_latest_proxy_config(&mut config)
        );
    }
}
