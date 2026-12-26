// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/feed/core/v2/public/feed_api.{h,cc}`.

use chromium_base::time::{Time, TimeDelta};
use chromium_proto::components::feed::core::proto::v2::store::DataOperation;
use chromium_proto::components::feed::core::proto::v2::ui::StreamUpdate;
use components_metrics_s2::feed::core::v2::public::common_enums::FeedUserActionType;
use url_s2::gurl::GURL;

use crate::stream_type::StreamType;
use crate::types::{
    DebugStreamData, EphemeralChangeId, ImageFetchId, NetworkResponse, OpenActionType, StreamKind,
    SurfaceId,
};

/// `feed::FeedApi`: the interface of the feed service for the UI.
///
/// The C++ class has no data members, and its constructor and destructor are
/// empty. The C++ `feedui::StreamUpdate`, `feedstore::DataOperation` and
/// `PersistentKeyValueStore` are the protocol buffers and the trait of the
/// other crates. `SurfaceRenderer` and `LoggingParameters` have no crate, so
/// the embedder names them through [`FeedApi::SurfaceRenderer`] and
/// [`FeedApi::LoggingParameters`]. The key-value store is named through
/// [`FeedApi::PersistentKeyValueStore`].
pub trait FeedApi {
    /// `feed::SurfaceRenderer`, the object that renders one surface.
    type SurfaceRenderer;
    /// `feed::LoggingParameters`, the logging data of one card.
    type LoggingParameters;
    /// `feed::PersistentKeyValueStore`, the store of the feed. Its trait is
    /// `components_sync_s5::persistent_key_value_store::PersistentKeyValueStore`.
    type PersistentKeyValueStore: ?Sized;

    /// `CreateSurface(const StreamType&)`.
    fn create_surface(&mut self, stream_type: &StreamType) -> SurfaceId;

    /// `DestroySurface(SurfaceId)`.
    fn destroy_surface(&mut self, surface: SurfaceId);

    /// `AttachSurface(SurfaceId, SurfaceRenderer*)`.
    fn attach_surface(&mut self, surface_id: SurfaceId, renderer: Self::SurfaceRenderer);

    /// `DetachSurface(SurfaceId)`.
    fn detach_surface(&mut self, surface_id: SurfaceId);

    /// `IsArticlesListVisible()`.
    fn is_articles_list_visible(&mut self) -> bool;

    /// `GetSessionId()`.
    fn get_session_id(&self) -> String;

    /// `ExecuteRefreshTask()`.
    fn execute_refresh_task(&mut self);

    /// `LoadMore(SurfaceId, OnceCallback<void(bool)>)`.
    fn load_more(&mut self, surface_id: SurfaceId, callback: Box<dyn FnOnce(bool)>);

    /// `ManualRefresh(SurfaceId, OnceCallback<void(bool)>)`.
    fn manual_refresh(&mut self, surface_id: SurfaceId, callback: Box<dyn FnOnce(bool)>);

    /// `FetchResource(url, method, header_names_and_values, post_data, callback)`.
    /// The header names and values and the post data are bytes: HTTP header
    /// bytes from the network and the body may not be UTF-8.
    fn fetch_resource(
        &mut self,
        url: &GURL,
        method: &str,
        header_names_and_values: &[Vec<u8>],
        post_data: &[u8],
        callback: Box<dyn FnOnce(NetworkResponse)>,
    );

    /// `FetchImage(const GURL&, OnceCallback<void(NetworkResponse)>)`.
    fn fetch_image(
        &mut self,
        url: &GURL,
        callback: Box<dyn FnOnce(NetworkResponse)>,
    ) -> ImageFetchId;

    /// `CancelImageFetch(ImageFetchId)`.
    fn cancel_image_fetch(&mut self, id: ImageFetchId);

    /// `GetPersistentKeyValueStore()`.
    fn get_persistent_key_value_store(&mut self) -> &mut Self::PersistentKeyValueStore;

    /// `ExecuteOperations(SurfaceId, std::vector<feedstore::DataOperation>)`.
    fn execute_operations(&mut self, surface_id: SurfaceId, operations: Vec<DataOperation>);

    /// `CreateEphemeralChange(SurfaceId, std::vector<feedstore::DataOperation>)`.
    fn create_ephemeral_change(
        &mut self,
        surface_id: SurfaceId,
        operations: Vec<DataOperation>,
    ) -> EphemeralChangeId;

    /// `CreateEphemeralChangeFromPackedData(SurfaceId, std::string_view)`. The
    /// packed data is binary, so it is a byte slice.
    fn create_ephemeral_change_from_packed_data(
        &mut self,
        surface_id: SurfaceId,
        data: &[u8],
    ) -> EphemeralChangeId;

    /// `CommitEphemeralChange(SurfaceId, EphemeralChangeId)`.
    fn commit_ephemeral_change(&mut self, surface_id: SurfaceId, id: EphemeralChangeId) -> bool;

    /// `RejectEphemeralChange(SurfaceId, EphemeralChangeId)`.
    fn reject_ephemeral_change(&mut self, surface_id: SurfaceId, id: EphemeralChangeId) -> bool;

    /// `ProcessThereAndBackAgain(std::string_view, const LoggingParameters&)`.
    fn process_there_and_back_again(
        &mut self,
        data: &[u8],
        logging_parameters: &Self::LoggingParameters,
    );

    /// `ProcessViewAction(std::string_view, const LoggingParameters&)`.
    fn process_view_action(&mut self, data: &[u8], logging_parameters: &Self::LoggingParameters);

    /// `WasUrlRecentlyNavigatedFromFeed(const GURL&)`.
    fn was_url_recently_navigated_from_feed(&mut self, url: &GURL) -> bool;

    /// `InvalidateContentCacheFor(StreamKind)`.
    fn invalidate_content_cache_for(&mut self, stream_kind: StreamKind);

    /// `RecordContentViewed(SurfaceId, uint64_t docid)`.
    fn record_content_viewed(&mut self, surface_id: SurfaceId, docid: u64);

    /// `ReportSliceViewed(SurfaceId, const std::string&)`.
    fn report_slice_viewed(&mut self, surface_id: SurfaceId, slice_id: &str);

    /// `ReportFeedViewed(SurfaceId)`.
    fn report_feed_viewed(&mut self, surface_id: SurfaceId);

    /// `ReportOpenAction(const GURL&, SurfaceId, const std::string&, OpenActionType)`.
    fn report_open_action(
        &mut self,
        url: &GURL,
        surface_id: SurfaceId,
        slice_id: &str,
        action_type: OpenActionType,
    );

    /// `ReportOpenVisitComplete(SurfaceId, base::TimeDelta)`.
    fn report_open_visit_complete(&mut self, surface_id: SurfaceId, visit_time: TimeDelta);

    /// `ReportStreamScrolled(SurfaceId, int distance_dp)`.
    fn report_stream_scrolled(&mut self, surface_id: SurfaceId, distance_dp: i32);

    /// `ReportStreamScrollStart(SurfaceId)`.
    fn report_stream_scroll_start(&mut self, surface_id: SurfaceId);

    /// `ReportOtherUserAction(SurfaceId, FeedUserActionType)`.
    fn report_other_user_action_for_surface(
        &mut self,
        surface_id: SurfaceId,
        action_type: FeedUserActionType,
    );

    /// `ReportOtherUserAction(const StreamType&, FeedUserActionType)`.
    fn report_other_user_action_for_stream_type(
        &mut self,
        stream_type: &StreamType,
        action_type: FeedUserActionType,
    );

    /// `ReportOtherUserAction(FeedUserActionType)`.
    fn report_other_user_action(&mut self, action_type: FeedUserActionType);

    /// `ReportInfoCardTrackViewStarted(SurfaceId, int info_card_type)`.
    fn report_info_card_track_view_started(&mut self, surface_id: SurfaceId, info_card_type: i32);

    /// `ReportInfoCardViewed(SurfaceId, int, int minimum_view_interval_seconds)`.
    fn report_info_card_viewed(
        &mut self,
        surface_id: SurfaceId,
        info_card_type: i32,
        minimum_view_interval_seconds: i32,
    );

    /// `ReportInfoCardClicked(SurfaceId, int info_card_type)`.
    fn report_info_card_clicked(&mut self, surface_id: SurfaceId, info_card_type: i32);

    /// `ReportInfoCardDismissedExplicitly(SurfaceId, int info_card_type)`.
    fn report_info_card_dismissed_explicitly(&mut self, surface_id: SurfaceId, info_card_type: i32);

    /// `ResetInfoCardStates(SurfaceId, int info_card_type)`.
    fn reset_info_card_states(&mut self, surface_id: SurfaceId, info_card_type: i32);

    /// `ReportContentSliceVisibleTimeForGoodVisits(SurfaceId, base::TimeDelta)`.
    fn report_content_slice_visible_time_for_good_visits(
        &mut self,
        surface_id: SurfaceId,
        elapsed: TimeDelta,
    );

    /// `GetFeedUrls(SurfaceId)`.
    fn get_feed_urls(&mut self, surface_id: SurfaceId) -> Vec<String>;

    /// `GetDebugStreamData()`.
    fn get_debug_stream_data(&mut self) -> DebugStreamData;

    /// `ForceRefreshForDebugging(const StreamType&)`.
    fn force_refresh_for_debugging(&mut self, stream_type: &StreamType);

    /// `DumpStateForDebugging()`.
    fn dump_state_for_debugging(&mut self) -> String;

    /// `SetForcedStreamUpdateForDebugging(const feedui::StreamUpdate&)`.
    fn set_forced_stream_update_for_debugging(&mut self, stream_update: &StreamUpdate);

    /// `GetLastFetchTime(SurfaceId)`.
    fn get_last_fetch_time(&mut self, surface_id: SurfaceId) -> Time;
}
