// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! The delegate of capture mode, `ash/public/cpp/capture_mode/capture_mode_delegate.h`.
//!
//! The header is an interface. The types that other crates own (the windows, the
//! images, the mojo pipes, the video conference types, the web view and the
//! capture mode result enums) are associated types of `CaptureModeDelegate`.

use std::path::{Path, PathBuf};

use chromium_base::token::UnguessableToken;
use components_user_manager_s1::account_id::AccountId;
use third_party_api::skia::Bitmap;
use ui_gfx_s1::image::Image;
use ui_gfx_s2::geometry::rect::Rect;
use url_s2::gurl::GURL;

/// Invoked with `proceed`: true if capture mode may continue.
pub type OnCaptureModeDlpRestrictionChecked = Box<dyn FnOnce(bool)>;
/// Invoked with the remaining free space of DriveFS, or -1 on error.
pub type OnGotDriveFsFreeSpace = Box<dyn FnOnce(i64)>;
/// Invoked with the detected text, or `None` if the detection found nothing.
pub type OnTextDetectionComplete = Box<dyn FnOnce(Option<String>)>;
/// Invoked with each search URL that is fetched.
pub type OnSearchUrlFetchedCallback = Box<dyn FnMut(GURL)>;
/// Invoked with the image search and text detection results when an error occurs.
pub type OnLensErrorCallback<ImageSearchResult, TextDetectionResult> =
    Box<dyn FnOnce(ImageSearchResult, TextDetectionResult)>;

/// Whether a capture path is enforced or recommended by admin policy.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Default)]
pub enum CapturePathEnforcement {
    #[default]
    None,
    Managed,
    Recommended,
}

/// The path to which capture should be saved if enforced or recommended by admin
/// policy.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct PolicyCapturePath {
    pub path: PathBuf,
    pub enforcement: CapturePathEnforcement,
}

/// The delegate of capture mode.
pub trait CaptureModeDelegate {
    /// The aura window that a capture covers.
    type Window: ?Sized;
    /// The mojo remote of the recording service.
    type RecordingServiceRemote;
    /// The mojo receiver of the audio stream factory.
    type AudioStreamFactoryReceiver;
    /// The mojo receiver of the video source provider.
    type VideoSourceProviderReceiver;
    /// The web view of the search results.
    type SearchResultsView: ?Sized;
    /// The video conference manager client.
    type VideoConferenceClient: ?Sized;
    /// The usage status of video conference media.
    type VideoConferenceMediaUsageStatus;
    /// A video conference media device, e.g. a camera or a microphone.
    type VideoConferenceMediaDevice;
    /// The result of an image search.
    type ImageSearchResult;
    /// The result of text detection.
    type TextDetectionResult;

    /// Returns the path to the default downloads directory of the currently active
    /// user. This function can only be called if the user is logged in.
    fn get_user_default_downloads_folder(&self) -> PathBuf;

    /// Opens the screenshot or screen recording item with the default handler.
    fn open_screen_capture_item(&self, file_path: &Path);

    /// Opens the screenshot item in an image editor.
    fn open_screenshot_in_image_editor(&self, file_path: &Path);

    /// Returns true if the current user is using the 24-hour format (i.e. 14:00 vs.
    /// 2:00 PM). This is used to build the file name of the captured image or
    /// video.
    fn uses_24_hour_format(&self) -> bool;

    /// Called when capture mode is being started to check if there are any content
    /// currently on the screen that are restricted by DLP. `shutting_down` is true
    /// if the lock state controller has received a request to shut down. `callback`
    /// is called with `proceed` set to true if capture mode initialization is
    /// allowed to continue, or set to false if it should be aborted.
    fn check_capture_mode_init_restriction_by_dlp(
        &self,
        shutting_down: bool,
        callback: OnCaptureModeDlpRestrictionChecked,
    );

    /// Checks whether capture of the region defined by `window` and `bounds` is
    /// currently allowed by the Data Leak Prevention feature. `callback` is called
    /// with `proceed` set to true if capture of that region is allowed, or set to
    /// false otherwise.
    fn check_capture_operation_restriction_by_dlp(
        &self,
        window: &Self::Window,
        bounds: &Rect,
        callback: OnCaptureModeDlpRestrictionChecked,
    );

    /// Returns whether screen capture is allowed by an enterprise policy.
    fn is_capture_allowed_by_policy(&self) -> bool;

    /// Returns whether search is allowed by the browser enterprise policy.
    fn is_search_allowed_by_policy(&self) -> bool;

    /// Called when a video capture for `window` and `bounds` area is started, so
    /// that Data Leak Prevention can start observing the area.
    /// `on_area_restricted_callback` is called when the area becomes restricted so
    /// that the capture should be interrupted.
    fn start_observing_restricted_content(
        &self,
        window: &Self::Window,
        bounds: &Rect,
        on_area_restricted_callback: Box<dyn FnOnce()>,
    );

    /// Called when the running video capture is stopped. DLP is checked to
    /// determine if there were any restricted content warnings during the
    /// recording. `callback` is called with `proceed` set to true to keep the video,
    /// or false to delete it.
    fn stop_observing_restricted_content(&self, callback: OnCaptureModeDlpRestrictionChecked);

    /// Notifies DLP that taking a screenshot was attempted. Called after checking
    /// DLP restrictions.
    fn on_capture_image_attempted(&self, window: &Self::Window, bounds: &Rect);

    /// Launches the Recording Service into a separate utility process.
    fn launch_recording_service(&self) -> Self::RecordingServiceRemote;

    /// Binds the given AudioStreamFactory `receiver` to the audio service.
    fn bind_audio_stream_factory(&self, receiver: Self::AudioStreamFactoryReceiver);

    /// Called when a capture mode session starts or stops.
    fn on_session_state_changed(&self, started: bool);

    /// Called after the controller resets its remote instance of the service.
    fn on_service_remote_reset(&self);

    /// Gets the DriveFS mount point. Returns true if the Drive is mounted and sets
    /// `path`; returns false otherwise.
    fn get_drive_fs_mount_point_path(&self, path: &mut PathBuf) -> bool;

    /// Returns the absolute path for the user's Android Play files.
    fn get_android_files_path(&self) -> PathBuf;

    /// Returns the absolute path for the user's Linux Files.
    fn get_linux_files_path(&self) -> PathBuf;

    /// Gets the OneDrive mount point. Returns empty if OneDrive is not mounted.
    fn get_one_drive_mount_point_path(&self) -> PathBuf;

    /// Gets the OneDrive virtual path indicating that files should be saved there.
    fn get_one_drive_virtual_path(&self) -> PathBuf;

    /// Returns the path to save files if policy set by admin.
    fn get_policy_capture_path(&self) -> PolicyCapturePath;

    /// Connects the given `receiver` to the VideoSourceProvider implementation in
    /// the video capture service.
    fn connect_to_video_source_provider(&self, receiver: Self::VideoSourceProviderReceiver);

    /// Gets the remaining free space on DriveFS and invokes `callback` with that
    /// value, or -1 if there's an error in computing the DriveFS quota.
    fn get_drive_fs_free_space_bytes(&self, callback: OnGotDriveFsFreeSpace);

    /// Returns true if camera support is disabled by admins via the
    /// `SystemFeaturesDisableList` policy, false otherwise.
    fn is_camera_disabled_by_policy(&self) -> bool;

    /// Returns true if audio recording is disabled by admins via the
    /// `AudioCaptureAllowed` policy.
    fn is_audio_capture_disabled_by_policy(&self) -> bool;

    /// Registers the given `client` as a video conference manager client with the
    /// provided `client_id`.
    fn register_video_conference_manager_client(
        &self,
        client: &Self::VideoConferenceClient,
        client_id: &UnguessableToken,
    );

    /// Unregisters the client whose ID is the given `client_id` from the video
    /// conference manager.
    fn unregister_video_conference_manager_client(&self, client_id: &UnguessableToken);

    /// Updates the video conference manager with the given media usage `status`.
    /// This will in-turn update the video conference panel on the shelf.
    fn update_video_conference_manager(&self, status: Self::VideoConferenceMediaUsageStatus);

    /// Requests that the video conference manager notifies the user that the given
    /// `device` is being used for a screen recording while the device is disabled.
    fn notify_device_used_while_disabled(&self, device: Self::VideoConferenceMediaDevice);

    /// Requests to finalize the location for the saved file, e.g. move it to cloud
    /// storage if it was saved to a temporary local location, on behalf of the
    /// initiating `account_id`. `callback` is called after the file is confirmed to
    /// be in the final location with a bool success flag and the final file path.
    fn finalize_saved_file(
        &self,
        callback: Box<dyn FnOnce(bool, PathBuf)>,
        path: &Path,
        thumbnail: &Image,
        for_video: bool,
        account_id: &AccountId,
    );

    /// Returns a temporary location where a file with the capture should be saved
    /// instead of `path`, if needed, e.g. to be uploaded to cloud later.
    fn redirect_file_path(&self, path: &Path) -> PathBuf;

    /// Returns an instance of the concrete class of `SearchResultsView`.
    fn create_search_results_view(&self) -> Box<Self::SearchResultsView>;

    /// Performs OCR to detect text in `image` and invokes `callback` with the full
    /// detected text contents. `callback` is invoked with `None` if no text is
    /// detected. If this is called while the OCR service is still being
    /// initialized, then the previous request is cancelled and its callback is
    /// invoked with `None`.
    fn detect_text_in_image(&self, image: &Bitmap, callback: OnTextDetectionComplete);

    /// Sends the captured `image` to the Lens Web API for image search and text
    /// detection (if enabled), on behalf of `account_id`. Invokes `search_callback`
    /// when the image search response is fetched, then `text_callback` when the
    /// text detection response is fetched. Invokes `error_callback` if an error
    /// occurs or an unexpected response is received.
    fn send_lens_web_region_search(
        &self,
        image: &Image,
        is_standalone_session: bool,
        account_id: &AccountId,
        search_callback: OnSearchUrlFetchedCallback,
        text_callback: OnTextDetectionComplete,
        error_callback: OnLensErrorCallback<Self::ImageSearchResult, Self::TextDetectionResult>,
    );

    /// Returns true if the network is currently in an offline or unknown state.
    fn is_network_connection_offline(&self) -> bool;

    /// Deletes the remote file under `path` and calls `callback` with the result.
    fn delete_remote_file(&self, path: &Path, callback: Box<dyn FnOnce(bool)>);

    /// Returns true if Google is the default search engine for the active user,
    /// and false otherwise.
    fn active_user_default_search_provider_is_google(&self) -> bool;
}
