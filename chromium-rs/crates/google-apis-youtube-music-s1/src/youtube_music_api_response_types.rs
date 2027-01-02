// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `google_apis/youtube_music/youtube_music_api_response_types.h` and
//! its `.cc`.
//!
//! `RegisterJSONConverter` becomes `convert_dict`: it reads the same keys, in
//! the same order, with the same rules as `base::JSONValueConverter`. A missing
//! key leaves the field as it was. A key with a value of the wrong type fails the
//! whole conversion. `CreateFrom` returns `None` when the conversion fails.

use std::fmt;

use chromium_base::value::{Dict, Value};
use url_s2::gurl::GURL;

const NAME_KEY: &str = "name";
const TITLE_KEY: &str = "title";
const MUSIC_RECOMMENDATIONS_KEY: &str = "musicRecommendations";
const MUSIC_SECTION_KEY: &str = "musicSection";
const WIDTH_KEY: &str = "widthPixels";
const HEIGHT_KEY: &str = "heightPixels";
const URI_KEY: &str = "uri";
const PLAYBACK_REPORTING_TOKEN_KEY: &str = "playbackReportingToken";
const DESCRIPTION_KEY: &str = "description";
const ITEM_COUNT_KEY: &str = "itemCount";
const IMAGES_KEY: &str = "images";
const ARTIST_KEY: &str = "artist";
const ARTIST_REFERENCES_KEY: &str = "artistReferences";
const OWNER_KEY: &str = "owner";
const PLAYLIST_KEY: &str = "playlist";
const CONTEXT_KEY: &str = "context";
const SIZE_KEY: &str = "size";
const QUEUE_KEY: &str = "queue";
const DURATION_KEY: &str = "duration";
const EXPLICIT_TYPE_KEY: &str = "explicitType";
const TRACK_KEY: &str = "track";
const STREAMS_KEY: &str = "streams";
const ITEM_KEY: &str = "item";
const MANIFEST_KEY: &str = "manifest";

/// The JSON conversion of one struct: the fields of `RegisterJSONConverter`.
trait JsonConvert: Default {
    fn convert_dict(&mut self, dict: &Dict) -> bool;
}

/// `JSONValueConverter::Convert` for a value that must be a dictionary.
fn convert_value<T: JsonConvert>(value: &Value, out: &mut T) -> bool {
    match value.as_dict() {
        Some(dict) => out.convert_dict(dict),
        None => false,
    }
}

/// `CreateFrom`: a new object, or `None` when the conversion fails.
fn create_from<T: JsonConvert>(value: &Value) -> Option<Box<T>> {
    let mut out = T::default();
    if convert_value(value, &mut out) {
        Some(Box::new(out))
    } else {
        None
    }
}

/// `RegisterIntField`. The value must be an integer.
fn int_field(dict: &Dict, key: &str, out: &mut i32) -> bool {
    match dict.get(key) {
        None => true,
        Some(value) => match value.as_int() {
            Some(n) => {
                *out = n;
                true
            }
            None => false,
        },
    }
}

/// `RegisterStringField`. The value must be a string.
fn string_field(dict: &Dict, key: &str, out: &mut String) -> bool {
    match dict.get(key) {
        None => true,
        Some(value) => match value.as_str() {
            Some(text) => {
                *out = text.to_owned();
                true
            }
            None => false,
        },
    }
}

/// `RegisterCustomField<GURL>` with `ConvertToGurl`. The value must be a
/// string; `GURL(input)` always succeeds, and an invalid URL is kept as it is.
fn gurl_field(dict: &Dict, key: &str, out: &mut GURL) -> bool {
    match dict.get(key) {
        None => true,
        Some(value) => match value.as_str() {
            Some(text) => {
                *out = url_parse_s1::gurl(text);
                true
            }
            None => false,
        },
    }
}

/// `RegisterNestedField`. The value must be a dictionary.
fn nested_field<T: JsonConvert>(dict: &Dict, key: &str, out: &mut T) -> bool {
    match dict.get(key) {
        None => true,
        Some(value) => convert_value(value, out),
    }
}

/// `RegisterRepeatedMessage`. The value must be a list, and each element a
/// dictionary that converts. Elements are added to `out` in order; a failed
/// element stops the conversion and is not added.
fn repeated_field<T: JsonConvert>(dict: &Dict, key: &str, out: &mut Vec<T>) -> bool {
    match dict.get(key) {
        None => true,
        Some(value) => {
            let Some(list) = value.as_list() else {
                return false;
            };
            for element in list {
                let mut item = T::default();
                if !convert_value(element, &mut item) {
                    return false;
                }
                out.push(item);
            }
            true
        }
    }
}

/// `StringPrintf` with `%s` takes the text up to the first NUL byte, through
/// `c_str()`.
fn c_str(text: &str) -> &str {
    text.split('\0').next().unwrap_or("")
}

/// The `ToString()` of each element, joined with ", ".
fn join_elements<T: fmt::Display>(items: &[T]) -> String {
    items
        .iter()
        .map(|item| item.to_string())
        .collect::<Vec<_>>()
        .join(", ")
}

/// The spec of a GURL. The canonical spec is ASCII.
fn spec_text(url: &GURL) -> String {
    String::from_utf8_lossy(url.spec()).into_owned()
}

/// An image of a playlist or a track.
#[derive(Debug, Default)]
pub struct Image {
    width: i32,
    height: i32,
    url: GURL,
}

impl Image {
    pub fn width(&self) -> i32 {
        self.width
    }

    pub fn height(&self) -> i32 {
        self.height
    }

    pub fn url(&self) -> &GURL {
        &self.url
    }
}

impl JsonConvert for Image {
    fn convert_dict(&mut self, dict: &Dict) -> bool {
        int_field(dict, WIDTH_KEY, &mut self.width)
            && int_field(dict, HEIGHT_KEY, &mut self.height)
            && gurl_field(dict, URI_KEY, &mut self.url)
    }
}

impl fmt::Display for Image {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "Image(width={}, height={}, url=\"{}\")",
            self.width,
            self.height,
            c_str(&spec_text(&self.url))
        )
    }
}

/// The owner of a playlist.
#[derive(Debug, Default)]
pub struct Owner {
    title: String,
}

impl Owner {
    pub fn title(&self) -> &str {
        &self.title
    }
}

impl JsonConvert for Owner {
    fn convert_dict(&mut self, dict: &Dict) -> bool {
        string_field(dict, TITLE_KEY, &mut self.title)
    }
}

impl fmt::Display for Owner {
    // The C++ format string has no closing parenthesis. The output keeps that.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "Owner(title=\"{}\"", c_str(&self.title))
    }
}

/// A playlist.
#[derive(Debug, Default)]
pub struct Playlist {
    name: String,
    title: String,
    description: String,
    item_count: i32,
    images: Vec<Image>,
    owner: Owner,
}

impl Playlist {
    pub fn create_from(value: &Value) -> Option<Box<Playlist>> {
        create_from(value)
    }

    pub fn name(&self) -> &str {
        &self.name
    }

    pub fn title(&self) -> &str {
        &self.title
    }

    pub fn description(&self) -> &str {
        &self.description
    }

    pub fn item_count(&self) -> i32 {
        self.item_count
    }

    pub fn images(&self) -> &[Image] {
        &self.images
    }

    pub fn mutable_images(&mut self) -> &mut Vec<Image> {
        &mut self.images
    }

    pub fn owner(&self) -> &Owner {
        &self.owner
    }
}

impl JsonConvert for Playlist {
    fn convert_dict(&mut self, dict: &Dict) -> bool {
        string_field(dict, NAME_KEY, &mut self.name)
            && string_field(dict, TITLE_KEY, &mut self.title)
            && string_field(dict, DESCRIPTION_KEY, &mut self.description)
            && int_field(dict, ITEM_COUNT_KEY, &mut self.item_count)
            && repeated_field(dict, IMAGES_KEY, &mut self.images)
            && nested_field(dict, OWNER_KEY, &mut self.owner)
    }
}

impl fmt::Display for Playlist {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "Playlist(name=\"{}\", title=\"{}\", description=\"{}\", item_count={}, \
             images=[{}], owner={})",
            c_str(&self.name),
            c_str(&self.title),
            c_str(&self.description),
            self.item_count,
            join_elements(&self.images),
            self.owner
        )
    }
}

/// A recommendation that holds a playlist.
#[derive(Debug, Default)]
pub struct MusicRecommendation {
    playlist: Playlist,
}

impl MusicRecommendation {
    pub fn playlist(&self) -> &Playlist {
        &self.playlist
    }
}

impl JsonConvert for MusicRecommendation {
    fn convert_dict(&mut self, dict: &Dict) -> bool {
        nested_field(dict, PLAYLIST_KEY, &mut self.playlist)
    }
}

impl fmt::Display for MusicRecommendation {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "MusicRecommendation(playlist={})", self.playlist)
    }
}

/// A section of music recommendations.
#[derive(Debug, Default)]
pub struct MusicSection {
    name: String,
    title: String,
    music_recommendations: Vec<MusicRecommendation>,
}

impl MusicSection {
    pub fn create_from(value: &Value) -> Option<Box<MusicSection>> {
        create_from(value)
    }

    pub fn name(&self) -> &str {
        &self.name
    }

    pub fn title(&self) -> &str {
        &self.title
    }

    pub fn music_recommendations(&self) -> &[MusicRecommendation] {
        &self.music_recommendations
    }

    pub fn mutable_music_recommendations(&mut self) -> &mut Vec<MusicRecommendation> {
        &mut self.music_recommendations
    }
}

impl JsonConvert for MusicSection {
    fn convert_dict(&mut self, dict: &Dict) -> bool {
        string_field(dict, NAME_KEY, &mut self.name)
            && string_field(dict, TITLE_KEY, &mut self.title)
            && repeated_field(
                dict,
                MUSIC_RECOMMENDATIONS_KEY,
                &mut self.music_recommendations,
            )
    }
}

impl fmt::Display for MusicSection {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "MusicSection(name=\"{}\", title=\"{}\", music_recommendations=[{}])",
            c_str(&self.name),
            c_str(&self.title),
            join_elements(&self.music_recommendations)
        )
    }
}

/// One top-level music recommendation: a section.
#[derive(Debug, Default)]
pub struct TopLevelMusicRecommendation {
    music_section: MusicSection,
}

impl TopLevelMusicRecommendation {
    pub fn create_from(value: &Value) -> Option<Box<TopLevelMusicRecommendation>> {
        create_from(value)
    }

    pub fn music_section(&self) -> &MusicSection {
        &self.music_section
    }
}

impl JsonConvert for TopLevelMusicRecommendation {
    fn convert_dict(&mut self, dict: &Dict) -> bool {
        nested_field(dict, MUSIC_SECTION_KEY, &mut self.music_section)
    }
}

impl fmt::Display for TopLevelMusicRecommendation {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "TopLevelMusicRecommendation(music_section={})",
            self.music_section
        )
    }
}

/// The top-level list of music recommendations.
#[derive(Debug, Default)]
pub struct TopLevelMusicRecommendations {
    top_level_music_recommendations: Vec<TopLevelMusicRecommendation>,
}

impl TopLevelMusicRecommendations {
    pub fn create_from(value: &Value) -> Option<Box<TopLevelMusicRecommendations>> {
        create_from(value)
    }

    pub fn top_level_music_recommendations(&self) -> &[TopLevelMusicRecommendation] {
        &self.top_level_music_recommendations
    }

    pub fn mutable_top_level_music_recommendations(
        &mut self,
    ) -> &mut Vec<TopLevelMusicRecommendation> {
        &mut self.top_level_music_recommendations
    }
}

impl JsonConvert for TopLevelMusicRecommendations {
    fn convert_dict(&mut self, dict: &Dict) -> bool {
        repeated_field(
            dict,
            MUSIC_RECOMMENDATIONS_KEY,
            &mut self.top_level_music_recommendations,
        )
    }
}

impl fmt::Display for TopLevelMusicRecommendations {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "TopLevelMusicRecommendations(top_level_music_recommendations=[{}])",
            join_elements(&self.top_level_music_recommendations)
        )
    }
}

/// A reference to an artist.
#[derive(Debug, Default)]
pub struct ArtistReference {
    artist: String,
    title: String,
}

impl ArtistReference {
    pub fn create_from(value: &Value) -> Option<Box<ArtistReference>> {
        create_from(value)
    }

    pub fn artist(&self) -> &str {
        &self.artist
    }

    pub fn title(&self) -> &str {
        &self.title
    }
}

impl JsonConvert for ArtistReference {
    fn convert_dict(&mut self, dict: &Dict) -> bool {
        string_field(dict, ARTIST_KEY, &mut self.artist)
            && string_field(dict, TITLE_KEY, &mut self.title)
    }
}

impl fmt::Display for ArtistReference {
    // The C++ format string has no closing parenthesis. The output keeps that.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "ArtistReference(artist=\"{}\", title=\"{}\"",
            c_str(&self.artist),
            c_str(&self.title)
        )
    }
}

/// A track.
#[derive(Debug, Default)]
pub struct Track {
    name: String,
    title: String,
    duration: String,
    explicit_type: String,
    images: Vec<Image>,
    artist_references: Vec<ArtistReference>,
}

impl Track {
    pub fn create_from(value: &Value) -> Option<Box<Track>> {
        create_from(value)
    }

    pub fn name(&self) -> &str {
        &self.name
    }

    pub fn title(&self) -> &str {
        &self.title
    }

    pub fn duration(&self) -> &str {
        &self.duration
    }

    pub fn explicit_type(&self) -> &str {
        &self.explicit_type
    }

    pub fn images(&self) -> &[Image] {
        &self.images
    }

    pub fn mutable_images(&mut self) -> &mut Vec<Image> {
        &mut self.images
    }

    pub fn artist_references(&self) -> &[ArtistReference] {
        &self.artist_references
    }

    pub fn mutable_artist_references(&mut self) -> &mut Vec<ArtistReference> {
        &mut self.artist_references
    }
}

impl JsonConvert for Track {
    fn convert_dict(&mut self, dict: &Dict) -> bool {
        string_field(dict, NAME_KEY, &mut self.name)
            && string_field(dict, TITLE_KEY, &mut self.title)
            && string_field(dict, DURATION_KEY, &mut self.duration)
            && string_field(dict, EXPLICIT_TYPE_KEY, &mut self.explicit_type)
            && repeated_field(dict, IMAGES_KEY, &mut self.images)
            && repeated_field(dict, ARTIST_REFERENCES_KEY, &mut self.artist_references)
    }
}

impl fmt::Display for Track {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "Track(name=\"{}\", title=\"{}\", duration=\"{}\", explicit_type_={}, \
             images=[{}])",
            c_str(&self.name),
            c_str(&self.title),
            c_str(&self.duration),
            c_str(&self.explicit_type),
            join_elements(&self.images)
        )
    }
}

/// An item of the queue.
#[derive(Debug, Default)]
pub struct QueueItem {
    track: Track,
}

impl QueueItem {
    pub fn create_from(value: &Value) -> Option<Box<QueueItem>> {
        create_from(value)
    }

    pub fn track(&self) -> &Track {
        &self.track
    }
}

impl JsonConvert for QueueItem {
    fn convert_dict(&mut self, dict: &Dict) -> bool {
        nested_field(dict, TRACK_KEY, &mut self.track)
    }
}

impl fmt::Display for QueueItem {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "QueueItem(track={})", self.track)
    }
}

/// A stream of a playback manifest.
#[derive(Debug, Default)]
pub struct Stream {
    url: GURL,
    playback_reporting_token: String,
}

impl Stream {
    pub fn create_from(value: &Value) -> Option<Box<Stream>> {
        create_from(value)
    }

    pub fn playback_reporting_token(&self) -> &str {
        &self.playback_reporting_token
    }

    pub fn url(&self) -> &GURL {
        &self.url
    }
}

impl JsonConvert for Stream {
    fn convert_dict(&mut self, dict: &Dict) -> bool {
        gurl_field(dict, URI_KEY, &mut self.url)
            && string_field(
                dict,
                PLAYBACK_REPORTING_TOKEN_KEY,
                &mut self.playback_reporting_token,
            )
    }
}

impl fmt::Display for Stream {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "Stream(url=\"{}\", playback_reporting_token=\"{}\")",
            c_str(&spec_text(&self.url)),
            c_str(&self.playback_reporting_token)
        )
    }
}

/// The manifest of a playback: its streams.
#[derive(Debug, Default)]
pub struct PlaybackManifest {
    streams: Vec<Stream>,
}

impl PlaybackManifest {
    pub fn create_from(value: &Value) -> Option<Box<PlaybackManifest>> {
        create_from(value)
    }

    pub fn streams(&self) -> &[Stream] {
        &self.streams
    }

    pub fn mutable_streams(&mut self) -> &mut Vec<Stream> {
        &mut self.streams
    }
}

impl JsonConvert for PlaybackManifest {
    fn convert_dict(&mut self, dict: &Dict) -> bool {
        repeated_field(dict, STREAMS_KEY, &mut self.streams)
    }
}

impl fmt::Display for PlaybackManifest {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "PlaybackManifest(streams=[{}])",
            join_elements(&self.streams)
        )
    }
}

/// The context of a playback: the queue item and the manifest.
#[derive(Debug, Default)]
pub struct PlaybackContext {
    queue_item: QueueItem,
    playback_manifest: PlaybackManifest,
}

impl PlaybackContext {
    pub fn create_from(value: &Value) -> Option<Box<PlaybackContext>> {
        create_from(value)
    }

    pub fn queue_item(&self) -> &QueueItem {
        &self.queue_item
    }

    pub fn playback_manifest(&self) -> &PlaybackManifest {
        &self.playback_manifest
    }
}

impl JsonConvert for PlaybackContext {
    fn convert_dict(&mut self, dict: &Dict) -> bool {
        nested_field(dict, ITEM_KEY, &mut self.queue_item)
            && nested_field(dict, MANIFEST_KEY, &mut self.playback_manifest)
    }
}

impl fmt::Display for PlaybackContext {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "PlaybackContext(queue_item={}, playback_manifest={})",
            self.queue_item, self.playback_manifest
        )
    }
}

/// A queue.
#[derive(Debug, Default)]
pub struct Queue {
    name: String,
    size: i32,
    playback_context: PlaybackContext,
}

impl Queue {
    pub fn create_from(value: &Value) -> Option<Box<Queue>> {
        create_from(value)
    }

    /// Returns a copy, as the C++ getter returns `const std::string` by value.
    pub fn name(&self) -> String {
        self.name.clone()
    }

    pub fn size(&self) -> i32 {
        self.size
    }

    pub fn playback_context(&self) -> &PlaybackContext {
        &self.playback_context
    }
}

impl JsonConvert for Queue {
    fn convert_dict(&mut self, dict: &Dict) -> bool {
        string_field(dict, NAME_KEY, &mut self.name)
            && int_field(dict, SIZE_KEY, &mut self.size)
            && nested_field(dict, CONTEXT_KEY, &mut self.playback_context)
    }
}

impl fmt::Display for Queue {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "Queue(name=\"{}\", size={}, playback_context={})",
            c_str(&self.name),
            self.size,
            self.playback_context
        )
    }
}

/// The container of a queue.
#[derive(Debug, Default)]
pub struct QueueContainer {
    queue: Queue,
}

impl QueueContainer {
    pub fn create_from(value: &Value) -> Option<Box<QueueContainer>> {
        create_from(value)
    }

    pub fn queue(&self) -> &Queue {
        &self.queue
    }
}

impl JsonConvert for QueueContainer {
    fn convert_dict(&mut self, dict: &Dict) -> bool {
        nested_field(dict, QUEUE_KEY, &mut self.queue)
    }
}

impl fmt::Display for QueueContainer {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "QueueContainer(queue={})", self.queue)
    }
}

/// The result of a report of playback.
#[derive(Debug, Default)]
pub struct ReportPlaybackResult {
    playback_reporting_token: String,
}

impl ReportPlaybackResult {
    pub fn create_from(value: &Value) -> Option<Box<ReportPlaybackResult>> {
        create_from(value)
    }

    pub fn playback_reporting_token(&self) -> &str {
        &self.playback_reporting_token
    }
}

impl JsonConvert for ReportPlaybackResult {
    fn convert_dict(&mut self, dict: &Dict) -> bool {
        string_field(
            dict,
            PLAYBACK_REPORTING_TOKEN_KEY,
            &mut self.playback_reporting_token,
        )
    }
}

impl fmt::Display for ReportPlaybackResult {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "ReportPlaybackResult(playback_reporting_token={})",
            c_str(&self.playback_reporting_token)
        )
    }
}
