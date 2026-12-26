// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/optimization_guide/content/browser/autofill_annotations_provider.h`
//! and `autofill_annotations_provider.cc`.
//!
//! `content::RenderFrameHost` and `ConvertAIPageContentToProtoSession` have no
//! port here, so the provider is generic over them. The `WebContents` user data
//! is the [`WebContentsUserDataHost`] of `content-public-s3`. The provider is
//! kept as the `Box` that C++ passes with `std::unique_ptr`, and shared after
//! that.

use std::any::{Any, TypeId};
use std::fmt;
use std::rc::Rc;

use chromium_proto::components::optimization_guide::proto::features::common_quality_data::CoarseAutofillFieldType;
use content_public_s3::web_contents_user_data::WebContentsUserDataHost;

/// `AutofillFieldRedactionReason`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum AutofillFieldRedactionReason {
    /// This field does not need to be redacted according to Autofill.
    #[default]
    NoRedactionNeeded = 0,
    /// This field should be redacted as it could contain sensitive payments
    /// information.
    ShouldRedactForPayments = 1,
    /// This field should be redacted as it could contain one-time passcode data.
    ShouldRedactForOtp = 2,
}

impl AutofillFieldRedactionReason {
    /// The name of the reason, as `operator<<` writes it.
    pub fn name(self) -> &'static str {
        match self {
            Self::NoRedactionNeeded => "kNoRedactionNeeded",
            Self::ShouldRedactForPayments => "kShouldRedactForPayments",
            Self::ShouldRedactForOtp => "kShouldRedactForOtp",
        }
    }
}

impl fmt::Display for AutofillFieldRedactionReason {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.name())
    }
}

/// `AutofillFieldMetadata`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct AutofillFieldMetadata {
    /// The coarse type of the form that the field belongs to.
    pub coarse_field_type: CoarseAutofillFieldType,
    /// An identifier of a section of a form that this field belongs to. Form
    /// controls with the same `section_id` are filled together by autofill.
    pub section_id: u32,
    /// The redaction reason that Autofill suggests for the field. It is based
    /// only on the detected type of the field, not on the content.
    pub redaction_reason: AutofillFieldRedactionReason,
}

/// `AutofillAvailability`: what data is available to fill now.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct AutofillAvailability {
    /// Whether or not there is an address profile available to fill. The
    /// profile may or may not be complete.
    pub has_fillable_address: bool,
    /// Whether or not there is a credit card available to fill. The credit card
    /// data may or may not be complete.
    pub has_fillable_credit_card: bool,
}

/// `AutofillAnnotationsProvider`.
pub trait AutofillAnnotationsProvider<RenderFrameHost: ?Sized, Session: ?Sized> {
    /// Returns Autofill-derived data, if any, for the Autofill field corresponding
    /// to the form control node represented by `dom_node_id`. `render_frame_host`
    /// is the frame that contains the form control.
    fn get_autofill_field_data(
        &self,
        render_frame_host: &RenderFrameHost,
        dom_node_id: i32,
        session: &mut Session,
    ) -> Option<AutofillFieldMetadata>;

    /// Returns data from Autofill as to what data is available to fill at the
    /// current time. The frame is only a way to reach the profile's data.
    fn get_autofill_availability(
        &self,
        render_frame_host: &RenderFrameHost,
    ) -> AutofillAvailability;
}

/// The value stored in the user data of a `WebContents`. Its type is the key.
struct UserData<RenderFrameHost: ?Sized + 'static, Session: ?Sized + 'static>(
    Rc<dyn AutofillAnnotationsProvider<RenderFrameHost, Session>>,
);

/// `UserDataKey()`: the key of the provider in the user data.
fn user_data_key<RenderFrameHost: ?Sized + 'static, Session: ?Sized + 'static>() -> TypeId {
    TypeId::of::<UserData<RenderFrameHost, Session>>()
}

/// `AutofillAnnotationsProvider::GetFor`: the provider of `web_contents`, if it
/// has one. `None` for no contents.
pub fn get_for<RenderFrameHost: ?Sized + 'static, Session: ?Sized + 'static, W>(
    web_contents: Option<&W>,
) -> Option<Rc<dyn AutofillAnnotationsProvider<RenderFrameHost, Session>>>
where
    W: WebContentsUserDataHost + ?Sized,
{
    let web_contents = web_contents?;
    let data = web_contents.get_user_data(user_data_key::<RenderFrameHost, Session>())?;
    let holder = data.downcast::<UserData<RenderFrameHost, Session>>().ok()?;
    Some(holder.0.clone())
}

/// `AutofillAnnotationsProvider::SetFor`: stores `provider` in `web_contents`,
/// which replaces any provider there.
pub fn set_for<RenderFrameHost: ?Sized + 'static, Session: ?Sized + 'static, W>(
    web_contents: &W,
    provider: Box<dyn AutofillAnnotationsProvider<RenderFrameHost, Session>>,
) where
    W: WebContentsUserDataHost + ?Sized,
{
    let holder: Rc<dyn Any> = Rc::new(UserData(Rc::from(provider)));
    web_contents.set_user_data(user_data_key::<RenderFrameHost, Session>(), holder);
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::RefCell;
    use std::collections::HashMap;

    /// Stores the user data in a map, as a `WebContents` does.
    #[derive(Default)]
    struct FakeWebContents {
        user_data: RefCell<HashMap<TypeId, Rc<dyn Any>>>,
    }

    impl WebContentsUserDataHost for FakeWebContents {
        fn set_user_data(&self, key: TypeId, data: Rc<dyn Any>) {
            self.user_data.borrow_mut().insert(key, data);
        }

        fn get_user_data(&self, key: TypeId) -> Option<Rc<dyn Any>> {
            self.user_data.borrow().get(&key).cloned()
        }
    }

    /// A provider that reports the id it is asked about, and a fixed availability.
    struct FakeProvider;

    impl AutofillAnnotationsProvider<(), ()> for FakeProvider {
        fn get_autofill_field_data(
            &self,
            _render_frame_host: &(),
            dom_node_id: i32,
            _session: &mut (),
        ) -> Option<AutofillFieldMetadata> {
            (dom_node_id == 7).then_some(AutofillFieldMetadata {
                coarse_field_type: CoarseAutofillFieldType::COARSE_AUTOFILL_FIELD_TYPE_ADDRESS,
                section_id: 3,
                redaction_reason: AutofillFieldRedactionReason::ShouldRedactForOtp,
            })
        }

        fn get_autofill_availability(&self, _render_frame_host: &()) -> AutofillAvailability {
            AutofillAvailability {
                has_fillable_address: true,
                has_fillable_credit_card: false,
            }
        }
    }

    #[test]
    fn no_contents_has_no_provider() {
        assert!(get_for::<(), (), FakeWebContents>(None).is_none());
    }

    #[test]
    fn set_for_then_get_for_returns_the_provider() {
        let contents = FakeWebContents::default();
        assert!(get_for::<(), (), _>(Some(&contents)).is_none());
        set_for::<(), (), _>(&contents, Box::new(FakeProvider));
        let provider = get_for::<(), (), _>(Some(&contents)).expect("provider was set");
        let metadata = provider.get_autofill_field_data(&(), 7, &mut ());
        assert_eq!(
            metadata.map(|m| (m.section_id, m.redaction_reason)),
            Some((3, AutofillFieldRedactionReason::ShouldRedactForOtp))
        );
        assert!(provider.get_autofill_field_data(&(), 8, &mut ()).is_none());
        assert_eq!(
            provider.get_autofill_availability(&()),
            AutofillAvailability {
                has_fillable_address: true,
                has_fillable_credit_card: false,
            }
        );
    }

    #[test]
    fn redaction_reason_names() {
        assert_eq!(
            AutofillFieldRedactionReason::default().to_string(),
            "kNoRedactionNeeded"
        );
        assert_eq!(
            AutofillFieldRedactionReason::ShouldRedactForPayments.name(),
            "kShouldRedactForPayments"
        );
    }
}
