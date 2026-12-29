// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chromeos/ash/components/phonehub/notification_processor.{h,cc}`.
//!
//! The image decoding is asynchronous, so the requests are queued. A request
//! stays at the front of the queue while it runs. Each callback of an image
//! decode holds the epoch of its request: [`NotificationProcessor::clear_notifications_and_pending_updates`]
//! starts a new epoch, and the callbacks of the earlier epoch do nothing, as the
//! C++ weak pointers do.

use std::cell::{Cell, RefCell};
use std::collections::{BTreeMap, BTreeSet, VecDeque};
use std::rc::Rc;

use ash_constants_s1::ash_features::is_phone_hub_monochrome_notification_icons_enabled;
use chromeos_ash_s1::pa_log;
use chromeos_ash_s11::phonehub::notification_manager::NotificationManager;
use chromeos_ash_s7::notification::{
    ActionType, AppMetadata, Category, Importance, InteractionBehavior, Notification,
};
use chromium_base::feature::FeatureList;
use chromium_base::task::TaskQueue;
use chromium_base::time::{Time, TimeDelta};
use chromium_mojom::services::data_decoder::public::mojom::image_decoder::ImageCodec;
use chromium_mojom::skia::public::mojom::bitmap::BitmapN32;
use chromium_mojom::ui::gfx::geometry::mojom::geometry::Size as MojomSize;
use chromium_proto::chromeos::ash::components::phonehub::proto::phonehub_api as proto;
use services_device_s3::data_decoder::DataDecoder;
use services_device_s6::decode_image::{
    decode_image, DecodeImageCallback, DecodeImageRequest, DEFAULT_MAX_SIZE_IN_BYTES,
};
use third_party_api::skia::{color_set_rgb, AlphaType, Bitmap, Color, ImageInfo, N32};
use ui_gfx_s1::image::Image;
use ui_gfx_s1::image_skia::ImageSkia;
use ui_gfx_s2::color_palette::GOOGLE_BLUE_600;

/// The package name of the Messages app, whose icon colour is overridden.
const MESSAGES_PACKAGE_NAME: &str = "com.google.android.apps.messaging";

/// The field of a notification that an image is for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum NotificationImageField {
    ColorIcon,
    MonochromeIcon,
    SharedImage,
    ContactImage,
}

/// The images of one notification. Each one is empty until it is decoded.
#[derive(Clone, Default)]
struct NotificationImages {
    color_icon: Image,
    monochrome_icon_mask: Image,
    shared_image: Image,
    contact_image: Image,
}

/// One image to decode, with the notification and field it is for.
struct DecodeImageRequestMetadata {
    notification_id: i64,
    image_field: NotificationImageField,
    data: Vec<u8>,
}

/// `BarrierClosure`: runs its callback after it has been called `remaining`
/// times. Further calls do nothing.
struct Barrier {
    remaining: Cell<usize>,
    callback: RefCell<Option<Box<dyn FnOnce()>>>,
}

impl Barrier {
    fn new(num_callbacks: usize, callback: Box<dyn FnOnce()>) -> Self {
        Self {
            remaining: Cell::new(num_callbacks),
            callback: RefCell::new(Some(callback)),
        }
    }

    /// One of the calls. The callback runs with no borrow held.
    fn call(&self) {
        let remaining = self.remaining.get();
        if remaining == 0 {
            return;
        }
        self.remaining.set(remaining - 1);
        if remaining == 1 {
            let callback = self.callback.borrow_mut().take();
            if let Some(callback) = callback {
                callback();
            }
        }
    }
}

/// A queued request. A request is `None` while it runs, as the C++ closure is
/// null once it has been run.
enum PendingRequest {
    /// `StartDecodingImages` with its barrier.
    Add {
        decode_requests: Vec<DecodeImageRequestMetadata>,
        done: Rc<Barrier>,
    },
    /// `RemoveNotificationsAndProcessNextRequest`.
    Remove { ids: BTreeSet<i64> },
}

/// The image decoder: `NotificationProcessor::ImageDecoderDelegate`. A test
/// replaces it with a fake.
pub trait ImageDecoderDelegate {
    /// Decodes `data`. `single_image_decoded_closure` gets the bitmap, or
    /// `None` when the decoder failed.
    fn perform_image_decode(&self, data: &[u8], single_image_decoded_closure: DecodeImageCallback);
}

/// `ImageDecoderDelegate`, with the Data Decoder service. The service is
/// started when it is first needed.
pub struct DataDecoderImageDecoder {
    queue: TaskQueue,
    data_decoder: DataDecoder,
}

impl DataDecoderImageDecoder {
    /// The constructor: `queue` runs the replies of the service.
    pub fn new(queue: TaskQueue) -> Self {
        Self {
            data_decoder: DataDecoder::new(queue.clone()),
            queue,
        }
    }
}

impl ImageDecoderDelegate for DataDecoderImageDecoder {
    /// `PerformImageDecode`: default codec, shrunk to fit, the default size
    /// limit, and no desired frame size.
    fn perform_image_decode(&self, data: &[u8], single_image_decoded_closure: DecodeImageCallback) {
        decode_image(
            &self.data_decoder,
            &self.queue,
            DecodeImageRequest {
                encoded_bytes: data.to_vec(),
                codec: ImageCodec::kDefault,
                shrink_to_fit: true,
                max_size_in_bytes: DEFAULT_MAX_SIZE_IN_BYTES,
                desired_image_frame_size: MojomSize::default(),
            },
            single_image_decoded_closure,
        );
    }
}

/// The state that changes while requests run.
#[derive(Default)]
struct State {
    /// The requests, the one that runs first. Its slot is `None` while it runs.
    pending_notification_requests: VecDeque<Option<PendingRequest>>,
    /// `id_to_images_map_`, in ID order.
    id_to_images_map: BTreeMap<i64, NotificationImages>,
    /// Starts at 0. Clearing the pending updates starts a new epoch, so that
    /// the callbacks of the earlier requests do nothing.
    epoch: u64,
}

/// What the processor and its callbacks share.
struct Inner {
    notification_manager: Rc<dyn NotificationManager>,
    features: FeatureList,
    delegate: Box<dyn ImageDecoderDelegate>,
    state: RefCell<State>,
}

/// `ash::phonehub::NotificationProcessor`: adds the notifications of the phone
/// with their images, and removes them. Requests run one at a time, in order.
pub struct NotificationProcessor {
    inner: Rc<Inner>,
}

impl NotificationProcessor {
    /// The constructor. `features` is the feature state that the notifications
    /// are made with; the C++ reads the global one. `delegate` decodes the
    /// images.
    pub fn new(
        notification_manager: Rc<dyn NotificationManager>,
        features: FeatureList,
        delegate: Box<dyn ImageDecoderDelegate>,
    ) -> Self {
        Self {
            inner: Rc::new(Inner {
                notification_manager,
                features,
                delegate,
                state: RefCell::new(State::default()),
            }),
        }
    }

    /// Removes all notifications and clears the pending requests.
    pub fn clear_notifications_and_pending_updates(&self) {
        self.inner
            .notification_manager
            .clear_notifications_internal();
        // Clear pending updates that may occur.
        let mut state = self.inner.state.borrow_mut();
        state.epoch += 1;
        state.pending_notification_requests.clear();
        state.id_to_images_map.clear();
    }

    /// Adds the notifications that can be replied to inline, or that have
    /// call actions. Their images are decoded first.
    pub fn add_notifications(&self, notification_protos: &[proto::Notification]) {
        if notification_protos.is_empty() {
            return;
        }
        let mut processed_notification_protos = Vec::new();
        let mut decode_image_requests = Vec::new();
        for notification_proto in notification_protos {
            // Only process notifications that are messaging apps with inline-replies
            // or dialer apps with call-style actions.
            if !has_supported_action_id_in_proto(notification_proto) {
                continue;
            }
            processed_notification_protos.push(notification_proto.clone());
            let origin_app = notification_proto.origin_app();
            decode_image_requests.push(DecodeImageRequestMetadata {
                notification_id: notification_proto.id,
                image_field: NotificationImageField::ColorIcon,
                data: origin_app.icon.clone(),
            });
            if is_monochrome_icon_enabled(&self.inner.features, notification_proto) {
                decode_image_requests.push(DecodeImageRequestMetadata {
                    notification_id: notification_proto.id,
                    image_field: NotificationImageField::MonochromeIcon,
                    data: origin_app.monochrome_icon_mask().to_vec(),
                });
            } else {
                decode_image_requests.push(DecodeImageRequestMetadata {
                    notification_id: notification_proto.id,
                    image_field: NotificationImageField::MonochromeIcon,
                    data: origin_app.icon.clone(),
                });
            }
            if !notification_proto.shared_image.is_empty() {
                decode_image_requests.push(DecodeImageRequestMetadata {
                    notification_id: notification_proto.id,
                    image_field: NotificationImageField::SharedImage,
                    data: notification_proto.shared_image.clone(),
                });
            }
            if !notification_proto.contact_image.is_empty() {
                decode_image_requests.push(DecodeImageRequestMetadata {
                    notification_id: notification_proto.id,
                    image_field: NotificationImageField::ContactImage,
                    data: notification_proto.contact_image.clone(),
                });
            }
        }
        if decode_image_requests.is_empty() {
            pa_log!(
                Info,
                "Cannot find any image to decode for the notifications"
            );
            return;
        }

        let epoch = self.inner.state.borrow().epoch;
        let weak = Rc::downgrade(&self.inner);
        let barrier = Rc::new(Barrier::new(
            decode_image_requests.len(),
            Box::new(move || {
                if let Some(inner) = weak.upgrade() {
                    let current = inner.state.borrow().epoch;
                    if current == epoch {
                        on_all_images_decoded(&inner, processed_notification_protos);
                    }
                }
            }),
        ));
        self.inner
            .state
            .borrow_mut()
            .pending_notification_requests
            .push_back(Some(PendingRequest::Add {
                decode_requests: decode_image_requests,
                done: barrier,
            }));
        process_request_queue(&self.inner);
    }

    /// Removes the notifications with `notification_ids`.
    pub fn remove_notifications(&self, notification_ids: &BTreeSet<i64>) {
        if notification_ids.is_empty() {
            return;
        }
        self.inner
            .state
            .borrow_mut()
            .pending_notification_requests
            .push_back(Some(PendingRequest::Remove {
                ids: notification_ids.clone(),
            }));
        process_request_queue(&self.inner);
    }

    /// The number of requests that are queued, including the one that runs.
    #[cfg(test)]
    fn num_pending_requests(&self) -> usize {
        self.inner
            .state
            .borrow()
            .pending_notification_requests
            .len()
    }
}

/// `HasSupportedActionIdInProto`.
fn has_supported_action_id_in_proto(notification_proto: &proto::Notification) -> bool {
    notification_proto.actions.iter().any(|action| {
        action.r#type == proto::Action_InputType::TEXT
            || action.call_action == proto::Action_CallAction::ANSWER
            || action.call_action == proto::Action_CallAction::DECLINE
            || action.call_action == proto::Action_CallAction::HANGUP
    })
}

/// `IsMonochromeIconEnabled`.
fn is_monochrome_icon_enabled(
    features: &FeatureList,
    notification_proto: &proto::Notification,
) -> bool {
    is_phone_hub_monochrome_notification_icons_enabled(features)
        && notification_proto.origin_app().has_monochrome_icon_mask()
}

/// `getMonochromeIconColor`: the colour of a monochrome icon, or `None` when
/// the icon is empty or the app gives no colour.
fn get_monochrome_icon_color(
    notification_proto: &proto::Notification,
    icon: &Image,
) -> Option<Color> {
    let origin_app = notification_proto.origin_app();
    if icon.is_empty() || !origin_app.has_monochrome_icon_color() {
        return None;
    }
    if origin_app.package_name == MESSAGES_PACKAGE_NAME {
        // The notification color supplied by the Messages app (Bugle) is based
        // on light/dark mode of the phone, not the Chromebook, with no way to
        // query for both at runtime. These constants are used to override with
        // a fixed color. See conversation at b/207089786 for more details.
        return Some(GOOGLE_BLUE_600);
    }
    let color = origin_app.monochrome_icon_color();
    // `SkColorSetRGB` takes 8-bit components, so the values are cut to 8 bits
    // as the C++ implicit conversion does.
    Some(color_set_rgb(
        color.red as u8,
        color.green as u8,
        color.blue as u8,
    ))
}

/// `GetNotificationImportanceFromProto`. Unknown values are unspecified.
fn get_notification_importance_from_proto(importance: proto::NotificationImportance) -> Importance {
    if importance == proto::NotificationImportance::UNSPECIFIED {
        Importance::Unspecified
    } else if importance == proto::NotificationImportance::NONE {
        Importance::None
    } else if importance == proto::NotificationImportance::MIN {
        Importance::Min
    } else if importance == proto::NotificationImportance::LOW {
        Importance::Low
    } else if importance == proto::NotificationImportance::DEFAULT {
        Importance::Default
    } else if importance == proto::NotificationImportance::HIGH {
        Importance::High
    } else {
        Importance::Unspecified
    }
}

/// `CreateInternalNotification`: the notification for `proto`, with its
/// images.
fn create_internal_notification(
    notification_proto: &proto::Notification,
    images: &NotificationImages,
    features: &FeatureList,
) -> Notification {
    let mut action_id_map: BTreeMap<ActionType, i64> = BTreeMap::new();
    let mut behavior = InteractionBehavior::None;
    for action in &notification_proto.actions {
        if action.r#type == proto::Action_InputType::TEXT {
            action_id_map.insert(ActionType::InlineReply, action.id);
        } else if action.r#type == proto::Action_InputType::OPEN {
            behavior = InteractionBehavior::Openable;
        } else if action.call_action == proto::Action_CallAction::ANSWER {
            action_id_map.insert(ActionType::Answer, action.id);
        } else if action.call_action == proto::Action_CallAction::DECLINE {
            action_id_map.insert(ActionType::Decline, action.id);
        } else if action.call_action == proto::Action_CallAction::HANGUP {
            action_id_map.insert(ActionType::Hangup, action.id);
        }
    }

    // A category that is not known is `kNone`, as the C++ switch leaves it.
    let category = match notification_proto.category {
        c if c == proto::Notification_Category::UNSPECIFIED => Category::None,
        c if c == proto::Notification_Category::CONVERSATION => Category::Conversation,
        c if c == proto::Notification_Category::INCOMING_CALL => Category::IncomingCall,
        c if c == proto::Notification_Category::ONGOING_CALL => Category::OngoingCall,
        c if c == proto::Notification_Category::SCREEN_CALL => Category::ScreenCall,
        _ => Category::None,
    };

    let title = (!notification_proto.title.is_empty()).then(|| notification_proto.title.clone());
    let text_content = (!notification_proto.text_content.is_empty())
        .then(|| notification_proto.text_content.clone());
    let shared_image = (!images.shared_image.is_empty()).then(|| images.shared_image.clone());
    let contact_image = (!images.contact_image.is_empty()).then(|| images.contact_image.clone());

    let origin_app = notification_proto.origin_app();
    let icon_is_monochrome = is_monochrome_icon_enabled(features, notification_proto);
    let icon_color = if icon_is_monochrome {
        get_monochrome_icon_color(notification_proto, &images.monochrome_icon_mask)
    } else {
        None
    };
    let timestamp = Time::UNIX_EPOCH + TimeDelta::from_millis(notification_proto.epoch_time_millis);

    Notification::new(
        notification_proto.id,
        AppMetadata::new(
            &origin_app.visible_name,
            &origin_app.package_name,
            images.color_icon.clone(),
            // The C++ `AppMetadata` always holds the mask, even an empty one.
            Some(images.monochrome_icon_mask.clone()),
            icon_color,
            icon_is_monochrome,
            origin_app.user_id,
            origin_app.app_streamability_status,
        ),
        timestamp,
        get_notification_importance_from_proto(notification_proto.importance),
        category,
        action_id_map,
        behavior,
        title,
        text_content,
        shared_image,
        contact_image,
    )
}

/// Converts a decoded mojom bitmap to an N32 bitmap. The colour space is not
/// kept. A bitmap that is not valid gives `None`.
fn bitmap_from_mojom(bitmap: BitmapN32) -> Option<Bitmap> {
    let image_info = &bitmap.image_info;
    let alpha_type = match image_info.alpha_type {
        chromium_mojom::skia::public::mojom::image_info::AlphaType::UNKNOWN => AlphaType::Unknown,
        chromium_mojom::skia::public::mojom::image_info::AlphaType::ALPHA_TYPE_OPAQUE => {
            AlphaType::Opaque
        }
        chromium_mojom::skia::public::mojom::image_info::AlphaType::PREMUL => AlphaType::Premul,
        chromium_mojom::skia::public::mojom::image_info::AlphaType::UNPREMUL => AlphaType::Unpremul,
    };
    let info = ImageInfo {
        width: i32::try_from(image_info.width).ok()?,
        height: i32::try_from(image_info.height).ok()?,
        color_type: N32,
        alpha_type,
        color_space: None,
    };
    let row_bytes = info.min_row_bytes()?;
    Bitmap::from_pixels(info, row_bytes, bitmap.pixel_data)
}

/// `OnDecodedBitmapReady`'s image: the decoded bitmap as an image. A failed
/// decode gives an empty image. The image is made thread safe, as in C++.
fn image_from_decoded_bitmap(bitmap: Option<BitmapN32>) -> Image {
    let Some(bitmap) = bitmap.and_then(bitmap_from_mojom) else {
        return Image::default();
    };
    let Some(mut image_skia) = ImageSkia::create_from_1x_bitmap(bitmap) else {
        return Image::default();
    };
    if !image_skia.is_null() {
        image_skia.make_thread_safe();
    }
    Image::from_image_skia(image_skia)
}

/// `OnDecodedBitmapReady`: keeps the decoded image of `request`, then calls the
/// barrier.
fn on_decoded_bitmap_ready(
    inner: &Rc<Inner>,
    notification_id: i64,
    image_field: NotificationImageField,
    bitmap: Option<BitmapN32>,
    done: &Barrier,
) {
    let image = image_from_decoded_bitmap(bitmap);
    {
        let mut state = inner.state.borrow_mut();
        let images = state.id_to_images_map.entry(notification_id).or_default();
        match image_field {
            NotificationImageField::ColorIcon => images.color_icon = image,
            NotificationImageField::MonochromeIcon => images.monochrome_icon_mask = image,
            NotificationImageField::SharedImage => images.shared_image = image,
            NotificationImageField::ContactImage => images.contact_image = image,
        }
    }
    done.call();
}

/// `StartDecodingImages`: starts the decode of each image of the request.
fn start_decoding_images(
    inner: &Rc<Inner>,
    decode_image_requests: Vec<DecodeImageRequestMetadata>,
    done: Rc<Barrier>,
) {
    debug_assert!(!decode_image_requests.is_empty());
    inner.state.borrow_mut().id_to_images_map.clear();
    let epoch = inner.state.borrow().epoch;
    for request in decode_image_requests {
        let weak = Rc::downgrade(inner);
        let done = done.clone();
        let notification_id = request.notification_id;
        let image_field = request.image_field;
        let callback: DecodeImageCallback = Box::new(move |bitmap| {
            if let Some(inner) = weak.upgrade() {
                let current = inner.state.borrow().epoch;
                if current == epoch {
                    on_decoded_bitmap_ready(&inner, notification_id, image_field, bitmap, &done);
                }
            }
        });
        inner.delegate.perform_image_decode(&request.data, callback);
    }
}

/// `OnAllImagesDecoded`: creates the notifications that have their images,
/// and sets them in the manager.
fn on_all_images_decoded(inner: &Rc<Inner>, notification_protos: Vec<proto::Notification>) {
    let notifications: Vec<Notification> = {
        let state = inner.state.borrow();
        notification_protos
            .iter()
            .filter_map(|notification_proto| {
                let images = state.id_to_images_map.get(&notification_proto.id)?;
                Some(create_internal_notification(
                    notification_proto,
                    images,
                    &inner.features,
                ))
            })
            .collect()
    };
    add_notifications_and_process_next_request(inner, &notifications);
}

/// `ProcessRequestQueue`: runs the request at the front, unless there is none
/// or it is already running.
fn process_request_queue(inner: &Rc<Inner>) {
    let request = {
        let mut state = inner.state.borrow_mut();
        match state.pending_notification_requests.front_mut() {
            None => return,
            // The request is running.
            Some(slot) => match slot.take() {
                None => return,
                Some(request) => request,
            },
        }
    };
    match request {
        PendingRequest::Add {
            decode_requests,
            done,
        } => start_decoding_images(inner, decode_requests, done),
        PendingRequest::Remove { ids } => remove_notifications_and_process_next_request(inner, ids),
    }
}

/// `CompleteRequest`: removes the request that ran, then runs the next one.
fn complete_request(inner: &Rc<Inner>) {
    {
        let mut state = inner.state.borrow_mut();
        debug_assert!(!state.pending_notification_requests.is_empty());
        debug_assert!(matches!(
            state.pending_notification_requests.front(),
            Some(None)
        ));
        state.pending_notification_requests.pop_front();
    }
    process_request_queue(inner);
}

/// `AddNotificationsAndProcessNextRequest`.
fn add_notifications_and_process_next_request(inner: &Rc<Inner>, notifications: &[Notification]) {
    inner
        .notification_manager
        .set_notifications_internal(notifications);
    complete_request(inner);
}

/// `RemoveNotificationsAndProcessNextRequest`.
fn remove_notifications_and_process_next_request(
    inner: &Rc<Inner>,
    removed_notification_ids: BTreeSet<i64>,
) {
    let ids: Vec<i64> = removed_notification_ids.into_iter().collect();
    inner
        .notification_manager
        .remove_notifications_internal(&ids);
    complete_request(inner);
}

#[cfg(test)]
mod tests {
    use std::cell::RefCell;
    use std::collections::BTreeSet;
    use std::rc::Rc;

    use chromeos_ash_s11::phonehub::notification_manager::{
        NotificationManager, NotificationManagerState,
    };
    use chromium_base::feature::FeatureList;
    use chromium_proto::chromeos::ash::components::phonehub::proto::phonehub_api as proto;
    use services_device_s6::decode_image::DecodeImageCallback;

    use super::{ImageDecoderDelegate, NotificationProcessor};

    /// A notification manager that keeps the notifications in its state.
    #[derive(Default)]
    struct FakeNotificationManager {
        state: NotificationManagerState,
    }

    impl NotificationManager for FakeNotificationManager {
        fn state(&self) -> &NotificationManagerState {
            &self.state
        }

        fn dismiss_notification(&self, _notification_id: i64) {}

        fn send_inline_reply(&self, _notification_id: i64, _inline_reply_text: &str) {}
    }

    /// A decoder whose requests are answered by the test, in any order.
    #[derive(Default)]
    struct FakeImageDecoder {
        requests: Rc<RefCell<Vec<DecodeImageCallback>>>,
    }

    impl ImageDecoderDelegate for FakeImageDecoder {
        fn perform_image_decode(&self, _data: &[u8], callback: DecodeImageCallback) {
            self.requests.borrow_mut().push(callback);
        }
    }

    /// Answers every pending decode with an empty bitmap, as a failed decode.
    fn answer_pending_decodes(requests: &Rc<RefCell<Vec<DecodeImageCallback>>>) {
        loop {
            let pending: Vec<DecodeImageCallback> = std::mem::take(&mut *requests.borrow_mut());
            if pending.is_empty() {
                break;
            }
            for callback in pending {
                callback(None);
            }
        }
    }

    fn notification_proto(id: i64) -> proto::Notification {
        let action = proto::Action {
            id,
            r#type: proto::Action_InputType::TEXT,
            ..Default::default()
        };
        let origin_app = proto::App {
            icon: vec![1, 2, 3],
            ..Default::default()
        };
        proto::Notification {
            id,
            epoch_time_millis: 1000,
            title: "title".to_string(),
            text_content: "text".to_string(),
            actions: vec![action],
            origin_app: Some(origin_app),
            ..Default::default()
        }
    }

    struct Fixture {
        manager: Rc<FakeNotificationManager>,
        requests: Rc<RefCell<Vec<DecodeImageCallback>>>,
        processor: NotificationProcessor,
    }

    fn fixture() -> Fixture {
        let manager = Rc::new(FakeNotificationManager::default());
        let decoder = FakeImageDecoder::default();
        let requests = decoder.requests.clone();
        let processor =
            NotificationProcessor::new(manager.clone(), FeatureList::default(), Box::new(decoder));
        Fixture {
            manager,
            requests,
            processor,
        }
    }

    #[test]
    fn ignores_notifications_without_supported_action() {
        let f = fixture();
        let mut notification = notification_proto(1);
        notification.actions.clear();
        f.processor.add_notifications(&[notification]);
        assert_eq!(f.processor.num_pending_requests(), 0);
        assert!(f.manager.get_notification(1).is_none());
    }

    #[test]
    fn adds_notification_after_images_are_decoded() {
        let f = fixture();
        f.processor.add_notifications(&[notification_proto(1)]);
        assert_eq!(f.processor.num_pending_requests(), 1);
        assert!(f.manager.get_notification(1).is_none());

        answer_pending_decodes(&f.requests);
        assert_eq!(f.processor.num_pending_requests(), 0);
        assert!(f.manager.get_notification(1).is_some());
    }

    #[test]
    fn clear_drops_pending_additions() {
        let f = fixture();
        f.processor.add_notifications(&[notification_proto(1)]);
        f.processor.clear_notifications_and_pending_updates();
        assert_eq!(f.processor.num_pending_requests(), 0);

        // Answers that arrive after the clear are ignored.
        answer_pending_decodes(&f.requests);
        assert!(f.manager.get_notification(1).is_none());
    }

    #[test]
    fn remove_waits_behind_pending_addition() {
        let f = fixture();
        f.processor.add_notifications(&[notification_proto(1)]);
        let ids: BTreeSet<i64> = [1].into_iter().collect();
        f.processor.remove_notifications(&ids);
        assert_eq!(f.processor.num_pending_requests(), 2);

        answer_pending_decodes(&f.requests);
        assert_eq!(f.processor.num_pending_requests(), 0);
        assert!(f.manager.get_notification(1).is_none());
    }
}

#[cfg(test)]
mod cpp_tests {
    //! The tests of `notification_processor_unittest.cc`, with the same inputs
    //! and expected values.

    use std::cell::RefCell;
    use std::collections::{BTreeSet, VecDeque};
    use std::rc::Rc;

    use ash_constants_s1::ash_features::PHONE_HUB_CALL_NOTIFICATION;
    use chromeos_ash_s11::phonehub::notification_manager::{
        NotificationManager, NotificationManagerState,
    };
    use chromeos_ash_s7::notification::{ActionType, Category, InteractionBehavior, Notification};
    use chromium_base::feature::FeatureList;
    use chromium_mojom::skia::public::mojom::bitmap::BitmapN32;
    use chromium_mojom::skia::public::mojom::image_info::{
        AlphaType as MojomAlphaType, BitmapN32ImageInfo,
    };
    use chromium_proto::chromeos::ash::components::phonehub::proto::phonehub_api as proto;
    use services_device_s6::decode_image::DecodeImageCallback;
    use third_party_api::skia::{color_set_rgb, AlphaType, Bitmap, Color, ImageInfo, N32};
    use ui_gfx_s1::image::Image;

    use super::{ImageDecoderDelegate, NotificationProcessor};

    const NOTIFICATION_ID_A: i64 = 1;
    const NOTIFICATION_ID_B: i64 = 2;
    const NOTIFICATION_ID_C: i64 = 3;

    const INLINE_REPLY_ID_A: i64 = 3;
    const INLINE_REPLY_ID_B: i64 = 4;

    const OPENABLE_ACTION_ID: i64 = -2;
    const ANSWER_ACTION_ID: i64 = 1;
    const DECLINE_ACTION_ID: i64 = 2;
    const HANGUP_ACTION_ID: i64 = 3;

    const ICON_DATA_A: &[u8] = b"icon_a";
    const ICON_DATA_B: &[u8] = b"icon_b";

    const SHARED_IMAGE_A: &[u8] = b"shared_image_a";
    const SHARED_IMAGE_B: &[u8] = b"shared_image_b";

    const CONTACT_IMAGE_A: &[u8] = b"contact_image_a";
    const CONTACT_IMAGE_B: &[u8] = b"contact_image_b";

    /// The garbage colour of the C++ tests, for the monochrome icon, as its
    /// red, green and blue components.
    const ICON_RGB: (u8, u8, u8) = (0x12, 0x34, 0x56);

    /// The colour of [`ICON_RGB`].
    fn icon_color() -> Color {
        color_set_rgb(ICON_RGB.0, ICON_RGB.1, ICON_RGB.2)
    }

    /// `TestBitmap()`: a 1x1 bitmap, which the fake decoder answers with.
    fn test_bitmap() -> BitmapN32 {
        BitmapN32 {
            image_info: BitmapN32ImageInfo {
                alpha_type: MojomAlphaType::PREMUL,
                width: 1,
                height: 1,
                color_transfer_function: None,
                color_to_xyz_matrix: None,
            },
            pixel_data: vec![0; 4],
        }
    }

    /// `TestImage()`: the image of [`test_bitmap`], built without the code
    /// under test.
    fn test_image() -> Image {
        let info = ImageInfo {
            width: 1,
            height: 1,
            color_type: N32,
            alpha_type: AlphaType::Premul,
            color_space: None,
        };
        let bitmap = Bitmap::from_pixels(info, 4, vec![0; 4]).expect("valid 1x1 bitmap");
        Image::create_from_1x_bitmap(bitmap).expect("valid image")
    }

    /// `gfx::test::AreImagesEqual`: the same size and pixels, or both empty.
    fn images_equal(actual: &Image, expected: &Image) -> bool {
        if actual.is_empty() || expected.is_empty() {
            return actual.is_empty() && expected.is_empty();
        }
        actual.size() == expected.size()
            && actual.as_bitmap().pixels() == expected.as_bitmap().pixels()
    }

    /// `FakeNotificationManager`: keeps the notifications in its state.
    #[derive(Default)]
    struct FakeNotificationManager {
        state: NotificationManagerState,
    }

    impl NotificationManager for FakeNotificationManager {
        fn state(&self) -> &NotificationManagerState {
            &self.state
        }

        fn dismiss_notification(&self, _notification_id: i64) {}

        fn send_inline_reply(&self, _notification_id: i64, _inline_reply_text: &str) {}
    }

    /// The decodes that the processor started and that the test has not
    /// answered yet, in the order they were started.
    #[derive(Clone, Default)]
    struct PendingDecodes(Rc<RefCell<VecDeque<DecodeImageCallback>>>);

    impl PendingDecodes {
        /// `NumberOfDecodeImageCallbacks()`.
        fn count(&self) -> usize {
            self.0.borrow().len()
        }

        /// `RunNextCallback(bitmap)`. The callback runs with no borrow held,
        /// since it may start more decodes.
        fn run_next(&self, bitmap: Option<BitmapN32>) {
            let callback = self.0.borrow_mut().pop_front().expect("a pending decode");
            callback(bitmap);
        }

        /// `RunAllCallbacks()`.
        fn run_all(&self) {
            while self.count() > 0 {
                self.run_next(Some(test_bitmap()));
            }
        }

        /// `RunAllCallbacksWithEmpty()`.
        fn run_all_with_empty(&self) {
            while self.count() > 0 {
                self.run_next(None);
            }
        }
    }

    /// `FakeImageDecoderDelegate`.
    struct FakeImageDecoderDelegate {
        pending: PendingDecodes,
    }

    impl ImageDecoderDelegate for FakeImageDecoderDelegate {
        fn perform_image_decode(
            &self,
            _data: &[u8],
            single_image_decoded_closure: DecodeImageCallback,
        ) {
            self.pending
                .0
                .borrow_mut()
                .push_back(single_image_decoded_closure);
        }
    }

    struct Fixture {
        manager: Rc<FakeNotificationManager>,
        pending: PendingDecodes,
        processor: NotificationProcessor,
    }

    impl Fixture {
        fn new() -> Self {
            let manager = Rc::new(FakeNotificationManager::default());
            let pending = PendingDecodes::default();
            let mut features = FeatureList::default();
            features.set_enabled(&PHONE_HUB_CALL_NOTIFICATION, true);
            let processor = NotificationProcessor::new(
                manager.clone(),
                features,
                Box::new(FakeImageDecoderDelegate {
                    pending: pending.clone(),
                }),
            );
            Self {
                manager,
                pending,
                processor,
            }
        }

        /// `NumPendingRequests()`.
        fn num_pending_requests(&self) -> usize {
            self.processor.num_pending_requests()
        }

        /// `fake_notification_manager()->num_notifications()`. Counts the IDs
        /// that these tests use, `1` to `3`.
        fn num_notifications(&self) -> usize {
            [NOTIFICATION_ID_A, NOTIFICATION_ID_B, NOTIFICATION_ID_C]
                .into_iter()
                .filter(|&id| self.manager.get_notification(id).is_some())
                .count()
        }

        fn notification(&self, id: i64) -> Option<Notification> {
            self.manager.get_notification(id)
        }
    }

    /// `CreateNewInlineReplyableNotification`: a text reply action, and an
    /// openable action when `openable` is set.
    fn inline_replyable_notification(
        id: i64,
        inline_reply_id: i64,
        icon: &[u8],
        shared_image: &[u8],
        contact_image: &[u8],
        openable: bool,
        streamability: proto::AppStreamabilityStatus,
    ) -> proto::Notification {
        let mut actions = vec![proto::Action {
            id: inline_reply_id,
            r#type: proto::Action_InputType::TEXT,
            ..Default::default()
        }];
        if openable {
            actions.push(proto::Action {
                id: OPENABLE_ACTION_ID,
                r#type: proto::Action_InputType::OPEN,
                ..Default::default()
            });
        }
        proto::Notification {
            id,
            origin_app: Some(proto::App {
                icon: icon.to_vec(),
                app_streamability_status: streamability,
                ..Default::default()
            }),
            contact_image: contact_image.to_vec(),
            shared_image: shared_image.to_vec(),
            category: proto::Notification_Category::CONVERSATION,
            actions,
            ..Default::default()
        }
    }

    /// An inline-replyable notification with the default streamability.
    fn replyable(id: i64, inline_reply_id: i64, icon: &[u8]) -> proto::Notification {
        inline_replyable_notification(
            id,
            inline_reply_id,
            icon,
            &[],
            &[],
            false,
            proto::AppStreamabilityStatus::STREAMABLE,
        )
    }

    /// `CreateNewInlineReplyableMonochromeIconNotification`: the monochrome mask
    /// is always set, and the colour only when one is given.
    fn monochrome_notification(
        id: i64,
        inline_reply_id: i64,
        color: Option<(u8, u8, u8)>,
        icon: &[u8],
    ) -> proto::Notification {
        let mut notification = replyable(id, inline_reply_id, icon);
        let origin_app = notification
            .origin_app
            .get_or_insert_with(proto::App::default);
        origin_app.monochrome_icon_mask = Some(icon.to_vec());
        if let Some((red, green, blue)) = color {
            origin_app.monochrome_icon_color = Some(proto::ColorRgb {
                red: u32::from(red),
                green: u32::from(green),
                blue: u32::from(blue),
                ..Default::default()
            });
        }
        notification
    }

    /// `CreateNonTextTypeNotification`: only an openable action.
    fn non_text_notification(id: i64, icon: &[u8]) -> proto::Notification {
        proto::Notification {
            id,
            origin_app: Some(proto::App {
                icon: icon.to_vec(),
                ..Default::default()
            }),
            actions: vec![proto::Action {
                id: OPENABLE_ACTION_ID,
                r#type: proto::Action_InputType::OPEN,
                ..Default::default()
            }],
            ..Default::default()
        }
    }

    /// `CreateIncomingCallNotification`.
    fn incoming_call_notification(id: i64) -> proto::Notification {
        proto::Notification {
            id,
            origin_app: Some(proto::App::default()),
            category: proto::Notification_Category::INCOMING_CALL,
            actions: vec![
                proto::Action {
                    id: ANSWER_ACTION_ID,
                    call_action: proto::Action_CallAction::ANSWER,
                    ..Default::default()
                },
                proto::Action {
                    id: DECLINE_ACTION_ID,
                    call_action: proto::Action_CallAction::DECLINE,
                    ..Default::default()
                },
            ],
            ..Default::default()
        }
    }

    /// `CreateOngoingCallNotification`.
    fn ongoing_call_notification(id: i64) -> proto::Notification {
        proto::Notification {
            id,
            origin_app: Some(proto::App::default()),
            category: proto::Notification_Category::ONGOING_CALL,
            actions: vec![
                proto::Action {
                    id: HANGUP_ACTION_ID,
                    call_action: proto::Action_CallAction::HANGUP,
                    ..Default::default()
                },
                proto::Action {
                    id: OPENABLE_ACTION_ID,
                    r#type: proto::Action_InputType::OPEN,
                    ..Default::default()
                },
            ],
            ..Default::default()
        }
    }

    fn remove_set(ids: &[i64]) -> BTreeSet<i64> {
        ids.iter().copied().collect()
    }

    #[test]
    fn failed_to_decode_image() {
        let f = Fixture::new();
        f.processor
            .add_notifications(&[inline_replyable_notification(
                NOTIFICATION_ID_A,
                INLINE_REPLY_ID_A,
                ICON_DATA_A,
                &[],
                &[],
                false,
                proto::AppStreamabilityStatus::STREAMABLE,
            )]);
        // The decoder failed for both the colour icon and the monochrome mask.
        f.pending.run_next(None);
        f.pending.run_next(None);

        let notification = f.notification(NOTIFICATION_ID_A).expect("notification");
        assert!(notification.app_metadata().color_icon.is_empty());
        assert!(notification.app_metadata().monochrome_icon_mask.is_some());
        assert!(notification.shared_image().is_none());
        assert!(notification.contact_image().is_none());
    }

    #[test]
    fn should_skip_decode_image_if_not_available() {
        let f = Fixture::new();
        f.processor
            .add_notifications(&[non_text_notification(NOTIFICATION_ID_A, ICON_DATA_A)]);

        assert_eq!(f.pending.count(), 0);
        f.pending.run_all();

        assert_eq!(f.num_notifications(), 0);
    }

    #[test]
    fn monochrome_icon_fields_populated_correctly() {
        let f = Fixture::new();

        // Legacy notifications don't supply color and should not be filled in.
        f.processor.add_notifications(&[replyable(
            NOTIFICATION_ID_A,
            INLINE_REPLY_ID_A,
            ICON_DATA_A,
        )]);
        f.pending.run_all();

        let notification = f.notification(NOTIFICATION_ID_A).expect("notification");
        assert!(images_equal(
            &notification.app_metadata().color_icon,
            &test_image()
        ));
        assert!(notification.app_metadata().icon_color.is_none());

        // Monochrome notifications without a color should not have icon_color
        // filled.
        f.processor.add_notifications(&[monochrome_notification(
            NOTIFICATION_ID_A,
            INLINE_REPLY_ID_A,
            None,
            ICON_DATA_A,
        )]);
        f.pending.run_all();

        let notification = f.notification(NOTIFICATION_ID_A).expect("notification");
        assert!(notification.app_metadata().icon_is_monochrome);
        assert!(images_equal(
            &notification.app_metadata().color_icon,
            &test_image()
        ));
        assert!(notification.app_metadata().icon_color.is_none());

        // Monochrome notifications with a color should have icon_color filled.
        f.processor.add_notifications(&[monochrome_notification(
            NOTIFICATION_ID_A,
            INLINE_REPLY_ID_A,
            Some(ICON_RGB),
            ICON_DATA_A,
        )]);
        f.pending.run_all();

        let notification = f.notification(NOTIFICATION_ID_A).expect("notification");
        assert!(notification.app_metadata().icon_is_monochrome);
        assert!(images_equal(
            &notification.app_metadata().color_icon,
            &test_image()
        ));
        assert_eq!(notification.app_metadata().icon_color, Some(icon_color()));

        // Monochrome notifications without an icon should not fill in color.
        f.processor.add_notifications(&[monochrome_notification(
            NOTIFICATION_ID_A,
            INLINE_REPLY_ID_A,
            Some(ICON_RGB),
            &[],
        )]);
        f.pending.run_all_with_empty();

        let notification = f.notification(NOTIFICATION_ID_A).expect("notification");
        assert!(notification.app_metadata().icon_is_monochrome);
        assert!(notification.app_metadata().color_icon.is_empty());
        assert!(notification.app_metadata().icon_color.is_none());
    }

    #[test]
    fn image_field_populated_correctly() {
        let f = Fixture::new();

        // The icon should be populated. The shared and contact image should be
        // null.
        f.processor.add_notifications(&[replyable(
            NOTIFICATION_ID_A,
            INLINE_REPLY_ID_A,
            ICON_DATA_A,
        )]);
        f.pending.run_all();

        let notification = f.notification(NOTIFICATION_ID_A).expect("notification");
        assert!(images_equal(
            &notification.app_metadata().color_icon,
            &test_image()
        ));
        assert!(notification.shared_image().is_none());
        assert!(notification.contact_image().is_none());

        // The icon and shared image should be populated. The contact image
        // should be null.
        f.processor
            .add_notifications(&[inline_replyable_notification(
                NOTIFICATION_ID_A,
                INLINE_REPLY_ID_A,
                ICON_DATA_A,
                SHARED_IMAGE_A,
                &[],
                false,
                proto::AppStreamabilityStatus::STREAMABLE,
            )]);
        f.pending.run_all();

        let notification = f.notification(NOTIFICATION_ID_A).expect("notification");
        assert!(images_equal(
            &notification.app_metadata().color_icon,
            &test_image()
        ));
        assert!(images_equal(
            notification.shared_image().expect("shared image"),
            &test_image()
        ));
        assert!(notification.contact_image().is_none());

        // The icon and contact image should be populated. The shared image
        // should be null.
        f.processor
            .add_notifications(&[inline_replyable_notification(
                NOTIFICATION_ID_A,
                INLINE_REPLY_ID_A,
                ICON_DATA_A,
                &[],
                CONTACT_IMAGE_A,
                false,
                proto::AppStreamabilityStatus::STREAMABLE,
            )]);
        f.pending.run_all();

        let notification = f.notification(NOTIFICATION_ID_A).expect("notification");
        assert!(images_equal(
            &notification.app_metadata().color_icon,
            &test_image()
        ));
        assert!(notification.shared_image().is_none());
        assert!(images_equal(
            notification.contact_image().expect("contact image"),
            &test_image()
        ));

        // All images should be populated.
        f.processor
            .add_notifications(&[inline_replyable_notification(
                NOTIFICATION_ID_A,
                INLINE_REPLY_ID_A,
                ICON_DATA_A,
                SHARED_IMAGE_A,
                CONTACT_IMAGE_A,
                false,
                proto::AppStreamabilityStatus::STREAMABLE,
            )]);
        f.pending.run_all();

        let notification = f.notification(NOTIFICATION_ID_A).expect("notification");
        assert!(images_equal(
            &notification.app_metadata().color_icon,
            &test_image()
        ));
        assert!(images_equal(
            notification.shared_image().expect("shared image"),
            &test_image()
        ));
        assert!(images_equal(
            notification.contact_image().expect("contact image"),
            &test_image()
        ));
    }

    #[test]
    fn streamability_status() {
        let f = Fixture::new();
        f.processor
            .add_notifications(&[inline_replyable_notification(
                NOTIFICATION_ID_A,
                INLINE_REPLY_ID_A,
                ICON_DATA_A,
                &[],
                &[],
                false,
                proto::AppStreamabilityStatus::BLOCK_LISTED,
            )]);
        f.pending.run_all();

        let notification = f.notification(NOTIFICATION_ID_A).expect("notification");
        assert_eq!(
            proto::AppStreamabilityStatus::BLOCK_LISTED,
            notification.app_metadata().app_streamability_status
        );
    }

    #[test]
    fn add_remove_clear_without_race() {
        let f = Fixture::new();
        // Two notifications with all images populated.
        f.processor.add_notifications(&[
            inline_replyable_notification(
                NOTIFICATION_ID_A,
                INLINE_REPLY_ID_A,
                ICON_DATA_A,
                SHARED_IMAGE_A,
                CONTACT_IMAGE_A,
                false,
                proto::AppStreamabilityStatus::STREAMABLE,
            ),
            inline_replyable_notification(
                NOTIFICATION_ID_B,
                INLINE_REPLY_ID_B,
                ICON_DATA_B,
                SHARED_IMAGE_B,
                CONTACT_IMAGE_B,
                false,
                proto::AppStreamabilityStatus::STREAMABLE,
            ),
        ]);

        // 8 image decode callbacks: each icon twice (colour and monochrome),
        // the two shared images and the two contact images.
        assert_eq!(f.pending.count(), 8);
        f.pending.run_all();

        assert_eq!(f.num_notifications(), 2);
        assert!(f.notification(NOTIFICATION_ID_A).is_some());
        assert!(f.notification(NOTIFICATION_ID_B).is_some());

        // Remove the notification with id NOTIFICATION_ID_A.
        f.processor
            .remove_notifications(&remove_set(&[NOTIFICATION_ID_A]));
        assert_eq!(f.num_notifications(), 1);
        assert!(f.notification(NOTIFICATION_ID_A).is_none());
        assert!(f.notification(NOTIFICATION_ID_B).is_some());

        // Clear all notifications.
        f.processor.clear_notifications_and_pending_updates();
        assert_eq!(f.num_notifications(), 0);
    }

    #[test]
    fn add_remove_with_race() {
        let f = Fixture::new();
        // Two notifications. A has a shared image, so it has three decodes and B
        // has two.
        f.processor.add_notifications(&[
            inline_replyable_notification(
                NOTIFICATION_ID_A,
                INLINE_REPLY_ID_A,
                ICON_DATA_A,
                SHARED_IMAGE_A,
                &[],
                false,
                proto::AppStreamabilityStatus::STREAMABLE,
            ),
            replyable(NOTIFICATION_ID_B, INLINE_REPLY_ID_B, ICON_DATA_B),
        ]);

        // One pending request, because the first set is being processed.
        assert_eq!(f.num_pending_requests(), 1);

        // Remove notification A while the first set is still being processed.
        f.processor
            .remove_notifications(&remove_set(&[NOTIFICATION_ID_A]));

        // Pending delete request, first in the queue.
        assert_eq!(f.num_pending_requests(), 2);
        assert_eq!(f.num_notifications(), 0);

        // Add a set of notifications such that only two images need to be decoded,
        // while neither the first set nor the remove request has finished.
        f.processor.add_notifications(&[replyable(
            NOTIFICATION_ID_A,
            INLINE_REPLY_ID_A,
            ICON_DATA_A,
        )]);

        // Pending add request, second in the queue.
        assert_eq!(f.num_pending_requests(), 3);
        assert_eq!(f.num_notifications(), 0);

        // Five decodes: two icons, two monochrome icons and a shared image. When
        // the last one is finished, the next request runs.
        assert_eq!(f.pending.count(), 5);
        assert_eq!(f.num_pending_requests(), 3);
        f.pending.run_next(Some(test_bitmap()));

        assert_eq!(f.pending.count(), 4);
        assert_eq!(f.num_pending_requests(), 3);
        f.pending.run_next(Some(test_bitmap()));

        assert_eq!(f.pending.count(), 3);
        assert_eq!(f.num_pending_requests(), 3);

        // The scheduled remove runs, then the add of notification A with one
        // image.
        f.pending.run_next(Some(test_bitmap()));
        f.pending.run_next(Some(test_bitmap()));
        f.pending.run_next(Some(test_bitmap()));
        assert_eq!(f.num_pending_requests(), 1);
        assert_eq!(f.pending.count(), 2);

        assert_eq!(f.num_notifications(), 1);
        assert!(f.notification(NOTIFICATION_ID_A).is_none());
        assert!(f.notification(NOTIFICATION_ID_B).is_some());

        // The last two decodes finish the add.
        f.pending.run_all();
        assert_eq!(f.num_pending_requests(), 0);
        assert_eq!(f.num_notifications(), 2);
        assert!(f.notification(NOTIFICATION_ID_A).is_some());
        assert!(f.notification(NOTIFICATION_ID_B).is_some());
    }

    #[test]
    fn add_clear_all_with_race() {
        let f = Fixture::new();
        f.processor.add_notifications(&[
            inline_replyable_notification(
                NOTIFICATION_ID_A,
                INLINE_REPLY_ID_A,
                ICON_DATA_A,
                SHARED_IMAGE_A,
                &[],
                false,
                proto::AppStreamabilityStatus::STREAMABLE,
            ),
            replyable(NOTIFICATION_ID_B, INLINE_REPLY_ID_B, ICON_DATA_A),
        ]);

        // Clearing the notifications invalidates all the callbacks in process
        // and clears the notifications at once.
        f.processor.clear_notifications_and_pending_updates();
        assert_eq!(f.num_notifications(), 0);
        f.pending.run_all();
        assert_eq!(f.num_pending_requests(), 0);
        assert_eq!(f.num_notifications(), 0);
        assert!(f.notification(NOTIFICATION_ID_A).is_none());
        assert!(f.notification(NOTIFICATION_ID_B).is_none());
    }

    #[test]
    fn interaction_behavior_populated_correctly() {
        let f = Fixture::new();

        // The notification is openable when an OPEN action is specified.
        f.processor
            .add_notifications(&[inline_replyable_notification(
                NOTIFICATION_ID_A,
                INLINE_REPLY_ID_A,
                &[],
                &[],
                &[],
                true,
                proto::AppStreamabilityStatus::STREAMABLE,
            )]);
        f.pending.run_all();

        let notification = f.notification(NOTIFICATION_ID_A).expect("notification");
        assert_eq!(
            InteractionBehavior::Openable,
            notification.interaction_behavior()
        );
        assert_eq!(Category::Conversation, notification.category());

        // The notification specifies no interaction behaviour when none is
        // available.
        f.processor
            .add_notifications(&[replyable(NOTIFICATION_ID_A, INLINE_REPLY_ID_A, &[])]);
        f.pending.run_all();

        let notification = f.notification(NOTIFICATION_ID_A).expect("notification");
        assert_eq!(
            InteractionBehavior::None,
            notification.interaction_behavior()
        );
        assert_eq!(Category::Conversation, notification.category());

        // The notification has the IncomingCall category when an answer action
        // is found.
        f.processor
            .add_notifications(&[incoming_call_notification(NOTIFICATION_ID_A)]);
        f.pending.run_all();

        let notification = f.notification(NOTIFICATION_ID_A).expect("notification");
        assert_eq!(Category::IncomingCall, notification.category());

        // The notification has the OngoingCall category when a hangup action is
        // found.
        f.processor
            .add_notifications(&[ongoing_call_notification(NOTIFICATION_ID_C)]);
        f.pending.run_all();

        let notification = f.notification(NOTIFICATION_ID_C).expect("notification");
        assert_eq!(Category::OngoingCall, notification.category());
    }

    #[test]
    fn action_id_map_populated_correctly() {
        let f = Fixture::new();

        // The inline reply notification has the reply action ID.
        f.processor
            .add_notifications(&[replyable(NOTIFICATION_ID_A, INLINE_REPLY_ID_A, &[])]);
        f.pending.run_all();

        let notification = f.notification(NOTIFICATION_ID_A).expect("notification");
        assert_eq!(notification.action_id_map().len(), 1);
        assert_eq!(
            notification.action_id_map().get(&ActionType::InlineReply),
            Some(&INLINE_REPLY_ID_A)
        );

        // The incoming call notification has the answer and decline action IDs.
        f.processor
            .add_notifications(&[incoming_call_notification(NOTIFICATION_ID_A)]);
        f.pending.run_all();

        let notification = f.notification(NOTIFICATION_ID_A).expect("notification");
        assert_eq!(notification.action_id_map().len(), 2);
        assert_eq!(
            notification.action_id_map().get(&ActionType::Answer),
            Some(&ANSWER_ACTION_ID)
        );
        assert_eq!(
            notification.action_id_map().get(&ActionType::Decline),
            Some(&DECLINE_ACTION_ID)
        );

        // The ongoing call notification has the hangup action ID.
        f.processor
            .add_notifications(&[ongoing_call_notification(NOTIFICATION_ID_C)]);
        f.pending.run_all();

        let notification = f.notification(NOTIFICATION_ID_C).expect("notification");
        assert_eq!(notification.action_id_map().len(), 1);
        assert_eq!(
            notification.action_id_map().get(&ActionType::Hangup),
            Some(&HANGUP_ACTION_ID)
        );
    }
}
