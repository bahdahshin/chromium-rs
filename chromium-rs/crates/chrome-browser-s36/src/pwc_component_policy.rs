// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! The origin policy of privileged web contents. Port of
//! `chrome/browser/pwc/pwc_component_policy.{h,cc}`.
//!
//! The C++ `CHECK`s and `DCHECK`s of the feature IDs are `assert!` and
//! `debug_assert!` here. The C++ static map of feature IDs is a process-wide
//! `Mutex`, where the C++ says it is not thread-safe and checks the UI thread.

use net_base_s1::url_util::is_localhost;
use std::collections::BTreeMap;
use std::sync::Mutex;
use url_parse_s1::Url;
use url_s3::origin::Origin;

/// `pwc::PrivilegedComponent`. The values are the feature IDs of components
/// without an isolation key, so they must not change.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[repr(i32)]
pub enum PrivilegedComponent {
    /// Test-only component.
    TestComponent = 0,
    /// The glic panel (gemini.google.com).
    Glic = 1,
    /// GEIC (see //chrome/browser/geic).
    Geic = 2,
    /// WebDriver BiDi mapper. Registered to claim a distinct feature_id.
    BidiMapper = 3,
    /// Panes of extension-backed agents. Each one needs an isolation key.
    Agent = 4,
}

impl PrivilegedComponent {
    /// `kMaxValue`.
    pub const MAX_VALUE: Self = Self::Agent;
}

/// Supplies a component's origin allowlists (`PwcPolicyDelegate`).
///
/// The delegate's answers are inside the guardrails of `PwcComponentPolicy`: a
/// non-HTTPS origin is denied before the delegate is asked, and capability also
/// requires navigability.
pub trait PwcPolicyDelegate {
    /// True iff the primary main frame may commit `origin`.
    fn is_navigation_allowed(&self, origin: &Origin) -> bool;

    /// True iff a primary main frame committed to `origin` may receive the
    /// elevated capability bridge.
    fn is_capability_origin(&self, origin: &Origin) -> bool;

    /// True iff the primary main frame may navigate to the insecure HTTP
    /// `origin` for local development. Defaults to never.
    fn allows_insecure_dev_origin(&self, _origin: &Origin) -> bool {
        false
    }
}

/// A `PwcPolicyDelegate` that answers from fixed origin lists.
#[derive(Clone, Debug, Default)]
pub struct FixedPwcPolicyDelegate {
    navigation_allowlist: Vec<Origin>,
    capability_allowlist: Vec<Origin>,
    insecure_localhost_allowlist: Vec<Origin>,
}

impl FixedPwcPolicyDelegate {
    /// `insecure_localhost_allowlist` lists the HTTP origins in
    /// `navigation_allowlist` that may be used for local development. Origins
    /// that are not on localhost are ignored.
    pub fn new(
        navigation_allowlist: Vec<Origin>,
        capability_allowlist: Vec<Origin>,
        insecure_localhost_allowlist: Vec<Origin>,
    ) -> Self {
        Self {
            navigation_allowlist,
            capability_allowlist,
            insecure_localhost_allowlist,
        }
    }
}

impl PwcPolicyDelegate for FixedPwcPolicyDelegate {
    fn is_navigation_allowed(&self, origin: &Origin) -> bool {
        self.navigation_allowlist.contains(origin)
    }

    fn is_capability_origin(&self, origin: &Origin) -> bool {
        self.capability_allowlist.contains(origin)
    }

    fn allows_insecure_dev_origin(&self, origin: &Origin) -> bool {
        is_localhost(&origin.get_url(&Url::default()))
            && self.insecure_localhost_allowlist.contains(origin)
    }
}

/// What the policy does with a window-creation request from the component.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NewWindowPolicy {
    /// Window-creation requests from the PWC are dropped.
    Drop,
    /// The requested URL is re-dispatched as an ordinary, unrelated (noopener)
    /// foreground tab.
    OpenAsUnrelatedTab,
}

/// The fixed content-layer enforcement of a component.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
struct ContentEnforcement {
    feature_id: i32,
    disallow_service_worker_control: bool,
    disallow_shared_workers: bool,
}

/// Feature IDs of the isolation keys, by component and key. The IDs start after
/// the enum values and are given in order of first use.
static ISOLATED_FEATURE_IDS: Mutex<BTreeMap<(PrivilegedComponent, String), i32>> =
    Mutex::new(BTreeMap::new());

fn new_window_policy_for_component(component: PrivilegedComponent) -> NewWindowPolicy {
    match component {
        PrivilegedComponent::TestComponent | PrivilegedComponent::BidiMapper => {
            NewWindowPolicy::Drop
        }
        PrivilegedComponent::Glic | PrivilegedComponent::Geic | PrivilegedComponent::Agent => {
            NewWindowPolicy::OpenAsUnrelatedTab
        }
    }
}

/// The feature ID for `component` and `isolation_key`.
fn get_feature_id(component: PrivilegedComponent, isolation_key: &str) -> i32 {
    // Enforced here so that a caller can't put several agents in the same
    // process by forgetting the key.
    assert_eq!(
        component == PrivilegedComponent::Agent,
        !isolation_key.is_empty(),
        "an isolation key is required for agents, and only for them"
    );
    // Without a key, the ID is the enum value itself: distinct per component.
    if isolation_key.is_empty() {
        return component as i32;
    }
    let mut ids = ISOLATED_FEATURE_IDS
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    let next_id = PrivilegedComponent::MAX_VALUE as i32 + 1 + ids.len() as i32;
    *ids.entry((component, isolation_key.to_owned()))
        .or_insert(next_id)
}

fn content_enforcement_for_component(
    component: PrivilegedComponent,
    isolation_key: &str,
) -> ContentEnforcement {
    let feature_id = get_feature_id(component, isolation_key);
    match component {
        // Asymmetric bits so that tests catch a swapped-field mapping bug.
        PrivilegedComponent::TestComponent => ContentEnforcement {
            feature_id,
            disallow_service_worker_control: true,
            disallow_shared_workers: false,
        },
        // The same conservative defaults for these components.
        PrivilegedComponent::Glic
        | PrivilegedComponent::Geic
        | PrivilegedComponent::BidiMapper
        | PrivilegedComponent::Agent => ContentEnforcement {
            feature_id,
            disallow_service_worker_control: true,
            disallow_shared_workers: true,
        },
    }
}

/// The policy a privileged web contents enforces: the component, its fixed
/// per-component behaviors, and the delegate for the dynamic allowlists inside
/// the structural guardrails.
pub struct PwcComponentPolicy {
    component: PrivilegedComponent,
    delegate: Box<dyn PwcPolicyDelegate>,
    new_window_policy: NewWindowPolicy,
    content: ContentEnforcement,
}

impl PwcComponentPolicy {
    /// `isolation_key` separates instances of a component that must be isolated
    /// from each other. Policies with different keys have different feature IDs.
    /// It is required for `Agent`, and must be empty for all other components.
    ///
    /// # Panics
    ///
    /// Panics if `isolation_key` is empty for `Agent`, or is not empty for
    /// another component.
    pub fn new(
        component: PrivilegedComponent,
        delegate: Box<dyn PwcPolicyDelegate>,
        isolation_key: &str,
    ) -> Self {
        Self {
            component,
            delegate,
            new_window_policy: new_window_policy_for_component(component),
            content: content_enforcement_for_component(component, isolation_key),
        }
    }

    /// The component.
    pub fn component(&self) -> PrivilegedComponent {
        self.component
    }

    /// What the policy does with window-creation requests.
    pub fn new_window_policy(&self) -> NewWindowPolicy {
        self.new_window_policy
    }

    /// The process-grouping ID of the component and its isolation key.
    pub fn content_feature_id(&self) -> i32 {
        self.content.feature_id
    }

    /// True iff service workers may not control the component.
    pub fn disallow_service_worker_control(&self) -> bool {
        self.content.disallow_service_worker_control
    }

    /// True iff shared workers are not allowed for the component.
    pub fn disallow_shared_workers(&self) -> bool {
        self.content.disallow_shared_workers
    }

    /// True iff `origin` is a plain-HTTP origin that the delegate has opted in to
    /// navigation for local development. Navigation only.
    pub fn allows_insecure_dev_origin(&self, origin: &Origin) -> bool {
        // Only plain HTTP is ever eligible. Every other non-HTTPS scheme, and an
        // opaque origin, is denied before the delegate is asked.
        !origin.opaque()
            && origin.scheme() == b"http"
            && self.delegate.allows_insecure_dev_origin(origin)
    }

    /// True iff the primary main frame may commit `origin`: `origin` is HTTPS
    /// (or an HTTP dev origin) and the delegate allows it.
    pub fn is_navigation_allowed(&self, origin: &Origin) -> bool {
        if origin.opaque() {
            return false;
        }
        // Structural guardrail: only HTTPS origins may be blessed, unless the
        // delegate explicitly opts an HTTP origin in for local development.
        if origin.scheme() != b"https" && !self.allows_insecure_dev_origin(origin) {
            return false;
        }
        self.delegate.is_navigation_allowed(origin)
    }

    /// True iff a primary main frame committed to `origin` may receive the
    /// elevated capability bridge. Implies `is_navigation_allowed(origin)`.
    pub fn is_capability_origin(&self, origin: &Origin) -> bool {
        // Structural guardrail: capability is a refinement of navigation.
        self.is_navigation_allowed(origin) && self.delegate.is_capability_origin(origin)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use url_parse_s1::gurl;

    /// `url::Origin::Create(GURL(spec))`.
    fn origin(spec: &str) -> Origin {
        Origin::create(&Url::default(), &gurl(spec))
    }

    fn test_origin() -> Origin {
        origin("https://pwc-test.example.com")
    }

    fn navigation_only_origin() -> Origin {
        origin("https://navigation-only.example.com")
    }

    fn make_test_delegate() -> Box<dyn PwcPolicyDelegate> {
        Box::new(FixedPwcPolicyDelegate::new(
            vec![test_origin(), navigation_only_origin()],
            vec![test_origin()],
            Vec::new(),
        ))
    }

    /// A delegate that (incorrectly) allows everything. Shows that the structural
    /// guardrails hold whatever the delegate answers.
    struct AllowEverythingDelegate;

    impl PwcPolicyDelegate for AllowEverythingDelegate {
        fn is_navigation_allowed(&self, _origin: &Origin) -> bool {
            true
        }
        fn is_capability_origin(&self, _origin: &Origin) -> bool {
            true
        }
    }

    /// A delegate that grants capability without granting navigation.
    struct CapabilityWithoutNavigationDelegate;

    impl PwcPolicyDelegate for CapabilityWithoutNavigationDelegate {
        fn is_navigation_allowed(&self, _origin: &Origin) -> bool {
            false
        }
        fn is_capability_origin(&self, _origin: &Origin) -> bool {
            true
        }
    }

    /// A delegate that allows everything and opts HTTP origins in to navigation.
    struct InsecureDevDelegate;

    impl PwcPolicyDelegate for InsecureDevDelegate {
        fn is_navigation_allowed(&self, _origin: &Origin) -> bool {
            true
        }
        fn is_capability_origin(&self, _origin: &Origin) -> bool {
            true
        }
        fn allows_insecure_dev_origin(&self, _origin: &Origin) -> bool {
            true
        }
    }

    /// Opts HTTP origins in, and grants navigation to the HTTP origin only.
    struct NavigationOnlyDevDelegate(FixedPwcPolicyDelegate);

    impl PwcPolicyDelegate for NavigationOnlyDevDelegate {
        fn is_navigation_allowed(&self, origin: &Origin) -> bool {
            self.0.is_navigation_allowed(origin)
        }
        fn is_capability_origin(&self, origin: &Origin) -> bool {
            self.0.is_capability_origin(origin)
        }
        fn allows_insecure_dev_origin(&self, _origin: &Origin) -> bool {
            true
        }
    }

    fn http_origin() -> Origin {
        origin("http://dev.example.com")
    }

    fn https_origin() -> Origin {
        origin("https://dev.example.com")
    }

    /// All three predicates must agree with `expected` for `origin`.
    fn origin_decision_is(
        policy: &PwcComponentPolicy,
        origin: &Origin,
        expected: bool,
    ) -> Result<(), String> {
        let checks = [
            (
                "allows_insecure_dev_origin",
                policy.allows_insecure_dev_origin(origin),
            ),
            (
                "is_navigation_allowed",
                policy.is_navigation_allowed(origin),
            ),
            ("is_capability_origin", policy.is_capability_origin(origin)),
        ];
        for (name, actual) in checks {
            if actual != expected {
                return Err(format!("{name} was {actual}, expected {expected}"));
            }
        }
        Ok(())
    }

    fn is_allowed(policy: &PwcComponentPolicy, origin: &Origin) -> bool {
        origin_decision_is(policy, origin, true).is_ok()
    }

    fn is_denied(policy: &PwcComponentPolicy, origin: &Origin) -> bool {
        origin_decision_is(policy, origin, false).is_ok()
    }

    const ALL_COMPONENTS: [PrivilegedComponent; 4] = [
        PrivilegedComponent::Glic,
        PrivilegedComponent::Geic,
        PrivilegedComponent::BidiMapper,
        PrivilegedComponent::TestComponent,
    ];

    #[test]
    fn fixed_delegate_answers_from_its_lists() {
        let policy =
            PwcComponentPolicy::new(PrivilegedComponent::TestComponent, make_test_delegate(), "");
        assert_eq!(policy.component(), PrivilegedComponent::TestComponent);
        assert!(policy.is_navigation_allowed(&test_origin()));
        assert!(policy.is_capability_origin(&test_origin()));
        let unlisted = origin("https://unlisted.example.com");
        assert!(!policy.is_navigation_allowed(&unlisted));
        assert!(!policy.is_capability_origin(&unlisted));
    }

    #[test]
    fn navigation_only_origin_gets_no_capability() {
        let policy =
            PwcComponentPolicy::new(PrivilegedComponent::TestComponent, make_test_delegate(), "");
        assert!(policy.is_navigation_allowed(&navigation_only_origin()));
        assert!(!policy.is_capability_origin(&navigation_only_origin()));
    }

    /// The HTTPS guardrail is enforced before the delegate is asked: even a
    /// delegate that allows everything cannot bless insecure or opaque origins.
    #[test]
    fn non_https_denied_regardless_of_delegate() {
        let policy = PwcComponentPolicy::new(
            PrivilegedComponent::TestComponent,
            Box::new(AllowEverythingDelegate),
            "",
        );
        assert!(!policy.is_navigation_allowed(&origin("http://pwc-test.example.com")));
        assert!(!policy.is_capability_origin(&origin("http://pwc-test.example.com")));
        assert!(!policy.is_navigation_allowed(&Origin::default()));
        assert!(!policy.is_capability_origin(&Origin::default()));
        // An HTTPS origin is passed through to the delegate.
        assert!(policy.is_navigation_allowed(&test_origin()));
        assert!(policy.is_capability_origin(&test_origin()));
    }

    #[test]
    fn denied_by_default() {
        for component in ALL_COMPONENTS {
            let policy = PwcComponentPolicy::new(component, Box::new(AllowEverythingDelegate), "");
            assert!(is_denied(&policy, &http_origin()), "{component:?}");
        }
    }

    #[test]
    fn allowed_when_delegate_opts_in() {
        for component in ALL_COMPONENTS {
            let policy = PwcComponentPolicy::new(component, Box::new(InsecureDevDelegate), "");
            assert!(is_allowed(&policy, &http_origin()), "{component:?}");
            assert!(
                is_allowed(&policy, &origin("http://localhost:8080")),
                "{component:?}"
            );
        }
    }

    /// Only plain HTTP is eligible. The opt-in cannot bless other insecure
    /// schemes or opaque origins, and HTTPS is unaffected by it.
    #[test]
    fn opt_in_is_limited_to_http() {
        let policy = PwcComponentPolicy::new(
            PrivilegedComponent::TestComponent,
            Box::new(InsecureDevDelegate),
            "",
        );
        assert!(is_denied(&policy, &Origin::default()));
        assert!(is_denied(&policy, &origin("file:///tmp/index.html")));
        assert!(is_denied(&policy, &origin("ftp://dev.example.com")));
        // HTTPS never consults the opt-in.
        assert!(!policy.allows_insecure_dev_origin(&https_origin()));
        assert!(policy.is_navigation_allowed(&https_origin()));
        assert!(policy.is_capability_origin(&https_origin()));
    }

    /// The opt-in only lifts the HTTPS guardrail. The delegate's answers still
    /// apply on top of it.
    #[test]
    fn delegate_still_narrows() {
        let delegate = NavigationOnlyDevDelegate(FixedPwcPolicyDelegate::new(
            vec![http_origin()],
            Vec::new(),
            Vec::new(),
        ));
        let policy =
            PwcComponentPolicy::new(PrivilegedComponent::TestComponent, Box::new(delegate), "");
        assert!(policy.allows_insecure_dev_origin(&http_origin()));
        assert!(policy.is_navigation_allowed(&http_origin()));
        assert!(!policy.is_capability_origin(&http_origin()));
        // An HTTP origin outside the navigation list is opted in to the guardrail
        // exemption, but still denied navigation and capability.
        let other = origin("http://other.example.com");
        assert!(policy.allows_insecure_dev_origin(&other));
        assert!(!policy.is_navigation_allowed(&other));
        assert!(!policy.is_capability_origin(&other));
    }

    /// `FixedPwcPolicyDelegate` opts in only the localhost origins it is told to.
    #[test]
    fn fixed_delegate_opts_in_listed_localhost_origins() {
        let localhost = origin("http://localhost:8080");
        let loopback = origin("http://127.0.0.1:8080");
        let unlisted = origin("http://localhost:9090");
        let policy = PwcComponentPolicy::new(
            PrivilegedComponent::TestComponent,
            Box::new(FixedPwcPolicyDelegate::new(
                vec![
                    localhost.clone(),
                    loopback.clone(),
                    unlisted.clone(),
                    http_origin(),
                ],
                Vec::new(),
                vec![localhost.clone(), loopback.clone(), http_origin()],
            )),
            "",
        );
        assert!(policy.is_navigation_allowed(&localhost));
        assert!(!policy.is_capability_origin(&localhost));
        assert!(policy.is_navigation_allowed(&loopback));
        assert!(!policy.is_navigation_allowed(&unlisted));
        // Listed, but not on localhost.
        assert!(!policy.is_navigation_allowed(&http_origin()));
    }

    /// The two-tier guardrail is structural: capability requires navigability.
    #[test]
    fn capability_requires_navigation() {
        let policy = PwcComponentPolicy::new(
            PrivilegedComponent::TestComponent,
            Box::new(CapabilityWithoutNavigationDelegate),
            "",
        );
        assert!(!policy.is_navigation_allowed(&test_origin()));
        assert!(!policy.is_capability_origin(&test_origin()));
    }

    #[test]
    fn new_window_policy_is_fixed_per_component() {
        let test_policy =
            PwcComponentPolicy::new(PrivilegedComponent::TestComponent, make_test_delegate(), "");
        assert_eq!(test_policy.new_window_policy(), NewWindowPolicy::Drop);
        let glic_policy =
            PwcComponentPolicy::new(PrivilegedComponent::Glic, make_test_delegate(), "");
        assert_eq!(
            glic_policy.new_window_policy(),
            NewWindowPolicy::OpenAsUnrelatedTab
        );
        let bidi_policy =
            PwcComponentPolicy::new(PrivilegedComponent::BidiMapper, make_test_delegate(), "");
        assert_eq!(bidi_policy.new_window_policy(), NewWindowPolicy::Drop);
        let agent_policy =
            PwcComponentPolicy::new(PrivilegedComponent::Agent, make_test_delegate(), "agent");
        assert_eq!(
            agent_policy.new_window_policy(),
            NewWindowPolicy::OpenAsUnrelatedTab
        );
    }

    #[test]
    fn content_enforcement_bits_are_fixed_per_component() {
        let test_policy =
            PwcComponentPolicy::new(PrivilegedComponent::TestComponent, make_test_delegate(), "");
        assert!(test_policy.disallow_service_worker_control());
        assert!(!test_policy.disallow_shared_workers());
        for component in [PrivilegedComponent::Glic, PrivilegedComponent::BidiMapper] {
            let policy = PwcComponentPolicy::new(component, make_test_delegate(), "");
            assert!(policy.disallow_service_worker_control(), "{component:?}");
            assert!(policy.disallow_shared_workers(), "{component:?}");
        }
        let agent_policy =
            PwcComponentPolicy::new(PrivilegedComponent::Agent, make_test_delegate(), "agent");
        assert!(agent_policy.disallow_service_worker_control());
        assert!(agent_policy.disallow_shared_workers());
    }

    #[test]
    fn content_feature_id_is_derived_from_component() {
        let test_policy =
            PwcComponentPolicy::new(PrivilegedComponent::TestComponent, make_test_delegate(), "");
        let glic_policy =
            PwcComponentPolicy::new(PrivilegedComponent::Glic, make_test_delegate(), "");
        let bidi_policy =
            PwcComponentPolicy::new(PrivilegedComponent::BidiMapper, make_test_delegate(), "");
        assert_eq!(
            test_policy.content_feature_id(),
            PrivilegedComponent::TestComponent as i32
        );
        assert_eq!(
            glic_policy.content_feature_id(),
            PrivilegedComponent::Glic as i32
        );
        assert_eq!(
            bidi_policy.content_feature_id(),
            PrivilegedComponent::BidiMapper as i32
        );
        assert_ne!(
            test_policy.content_feature_id(),
            glic_policy.content_feature_id()
        );
        assert_ne!(
            bidi_policy.content_feature_id(),
            test_policy.content_feature_id()
        );
        assert_ne!(
            bidi_policy.content_feature_id(),
            glic_policy.content_feature_id()
        );
    }

    #[test]
    fn content_feature_id_is_distinct_per_isolation_key() {
        let agent_a =
            PwcComponentPolicy::new(PrivilegedComponent::Agent, make_test_delegate(), "a");
        let agent_b =
            PwcComponentPolicy::new(PrivilegedComponent::Agent, make_test_delegate(), "b");
        let agent_a_again =
            PwcComponentPolicy::new(PrivilegedComponent::Agent, make_test_delegate(), "a");
        assert_ne!(agent_a.content_feature_id(), agent_b.content_feature_id());
        assert_eq!(
            agent_a.content_feature_id(),
            agent_a_again.content_feature_id()
        );
        // The IDs of other components are enum values, so none can match these.
        assert!(agent_a.content_feature_id() > PrivilegedComponent::MAX_VALUE as i32);
        assert!(agent_b.content_feature_id() > PrivilegedComponent::MAX_VALUE as i32);
    }

    /// `EXPECT_CHECK_DEATH`: the key is required for agents, and only for them.
    #[test]
    fn isolation_key_is_required_only_for_agents() {
        let agent_without_key = std::panic::catch_unwind(|| {
            PwcComponentPolicy::new(PrivilegedComponent::Agent, make_test_delegate(), "")
        });
        assert!(agent_without_key.is_err());
        let glic_with_key = std::panic::catch_unwind(|| {
            PwcComponentPolicy::new(PrivilegedComponent::Glic, make_test_delegate(), "key")
        });
        assert!(glic_with_key.is_err());
    }
}
