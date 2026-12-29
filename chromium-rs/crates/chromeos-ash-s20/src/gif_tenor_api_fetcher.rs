// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `chromeos/ash/components/emoji/gif_tenor_api_fetcher`: reads the responses
//! of the Tenor API (categories, featured, search and posts).
//!
//! The five `Fetch*` functions of the C++ are associated functions of
//! [`GifTenorApiFetcher`]. Each one sends its request through an
//! `EndpointFetcher` of `components-endpoint-fetcher-s1`, over any
//! `RequestLoader`. [`crate::shared_url_request_loader::SharedUrlRequestLoader`]
//! sends it through a `SharedURLLoaderFactory`. `ash::GetChannel()` is the
//! `channel` argument.

use chromium_base::value::{Dict, List, Value};
use chromium_mojom::chromeos::ash::components::emoji::tenor_types::{
    GifResponse, GifUrls, PaginatedGifResponses,
};
use chromium_mojom::ui::gfx::geometry::mojom::geometry::Size as MojomSize;
use chromium_mojom::url::mojom::url::Url as MojomUrl;
use std::rc::Rc;

use chromium_base::time::TimeDelta;
use components_endpoint_fetcher_s1::endpoint_fetcher::{
    AccessTokenSource, AuthType, EndpointFetcher, EndpointResponse, FetchErrorType, HttpMethod,
    RequestLoader, RequestParamsBuilder,
};
use components_signin_s1::access_token_info::AccessTokenInfo;
use components_signin_s1::consent_level::ConsentLevel;
use components_signin_s1::oauth_consumer_id::OAuthConsumerId;
use components_variations_s2::channel::Channel;
use google_apis_gaia_s1::google_service_auth_error::GoogleServiceAuthError;
use net_base_s1::url_util::append_query_parameter;
use net_http_s1::http_status_code::HttpStatusCode;
use net_log_s1::network_traffic_annotation::{
    define_network_traffic_annotation, NetworkTrafficAnnotationTag, StringLiteralToHash,
};
use ui_gfx_s1::geometry::size::Size;
use url_parse_s1::{gurl, Url, GURL};

/// `kTenorBaseUrl`.
const TENOR_BASE_URL: &str = "https://tenor.googleapis.com";
/// `kContentFilterName` and `kContentFilterValue`.
const CONTENT_FILTER_NAME: &str = "contentfilter";
const CONTENT_FILTER_VALUE: &str = "high";
/// `kArRangeName` and `kArRangeValue`.
const AR_RANGE_NAME: &str = "ar_range";
const AR_RANGE_VALUE: &str = "wide";
/// `kMediaFilterName` and `kMediaFilterValue`.
const MEDIA_FILTER_NAME: &str = "media_filter";
const MEDIA_FILTER_VALUE: &str = "gif,tinygif,tinygifpreview";
/// `kClientKeyName` and `kClientKeyValue`.
const CLIENT_KEY_NAME: &str = "client_key";
const CLIENT_KEY_VALUE: &str = "chromeos";
/// `kPosName`.
const POS_NAME: &str = "pos";
/// `kSearchApi`.
const SEARCH_API: &str = "/v2/search";
/// `kCategoriesApi`.
const CATEGORIES_API: &str = "/v2/categories";
/// `kFeaturedApi`.
const FEATURED_API: &str = "/v2/featured";
/// `kPostsApi`.
const POSTS_API: &str = "/v2/posts";

/// `GifTenorApiFetcher::Error`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum GifTenorApiFetcherError {
    NetError,
    HttpError,
}

/// `base::expected<T, GifTenorApiFetcher::Error>`.
pub type GifTenorResult<T> = Result<T, GifTenorApiFetcherError>;

/// `GifTenorApiFetcher::GetCategoriesCallback`.
pub type GetCategoriesCallback = Box<dyn FnOnce(GifTenorResult<Vec<String>>)>;

/// `GifTenorApiFetcher::TenorGifsApiCallback`.
pub type TenorGifsApiCallback = Box<dyn FnOnce(GifTenorResult<PaginatedGifResponses>)>;

/// `GifTenorApiFetcher::GetGifsByIdsCallback`.
pub type GetGifsByIdsCallback = Box<dyn FnOnce(GifTenorResult<Vec<GifResponse>>)>;

/// `GifTenorApiFetcher`. The C++ class holds no state; its functions are
/// static, so the unit struct has no fields.
#[derive(Clone, Copy, Debug, Default)]
pub struct GifTenorApiFetcher;

/// `net::HTTP_OK`.
const HTTP_OK: i32 = HttpStatusCode::HTTP_OK.0;

/// `FindList(base::optional_ref<const base::DictValue>, key)`: a list of a
/// dictionary that may be missing.
fn find_list<'a>(result: Option<&'a Dict>, key: &str) -> Option<&'a List> {
    result?.get(key)?.as_list()
}

/// `GURL(const char*)` reads the string up to its first NUL.
fn c_str(text: &str) -> &str {
    text.split('\0').next().unwrap_or("")
}

/// A GURL from a string, and whether it is valid.
fn valid_url(spec: &str) -> Option<GURL> {
    let url = gurl(spec);
    url.is_valid().then_some(url)
}

/// The two `dims` values of a media format: `[width, height]`, both integers.
fn dims(media: &Dict) -> Option<(i32, i32)> {
    let list = media.get("dims")?.as_list()?;
    if list.len() != 2 {
        return None;
    }
    let width = list.first()?.as_int()?;
    let height = list.last()?.as_int()?;
    Some((width, height))
}

/// `ParseGifs`. Entries that are missing a field, or that have a URL that is
/// not valid, are skipped.
fn parse_gifs(results: &List) -> Vec<GifResponse> {
    let mut gifs = Vec::new();
    for result in results {
        let Some(gif) = result.as_dict() else {
            continue;
        };
        let Some(id) = gif.get("id").and_then(Value::as_str) else {
            continue;
        };
        let Some(content_description) = gif.get("content_description").and_then(Value::as_str)
        else {
            continue;
        };
        let Some(media_formats) = gif.get("media_formats").and_then(Value::as_dict) else {
            continue;
        };
        let Some(full_gif) = media_formats.get("gif").and_then(Value::as_dict) else {
            continue;
        };
        let Some((full_width, full_height)) = dims(full_gif) else {
            continue;
        };
        let Some(full_url) = full_gif.get("url").and_then(Value::as_str) else {
            continue;
        };
        let Some(full_gurl) = valid_url(c_str(full_url)) else {
            continue;
        };
        let Some(preview_gif) = media_formats.get("tinygif").and_then(Value::as_dict) else {
            continue;
        };
        let Some((preview_width, preview_height)) = dims(preview_gif) else {
            continue;
        };
        let Some(preview_url) = preview_gif.get("url").and_then(Value::as_str) else {
            continue;
        };
        let Some(preview_gurl) = valid_url(c_str(preview_url)) else {
            continue;
        };
        let Some(tiny_gif_preview) = media_formats.get("tinygifpreview").and_then(Value::as_dict)
        else {
            continue;
        };
        let Some(tiny_gif_preview_url) = tiny_gif_preview.get("url").and_then(Value::as_str) else {
            continue;
        };
        // The C++ builds this GURL from a std::string, so there is no cut at NUL.
        let Some(tiny_gif_preview_gurl) = valid_url(tiny_gif_preview_url) else {
            continue;
        };
        let preview_size = Size::new(preview_width, preview_height);
        let full_size = Size::new(full_width, full_height);
        gifs.push(GifResponse {
            id: id.to_owned(),
            content_description: content_description.to_owned(),
            url: GifUrls {
                full: mojom_url(&full_gurl),
                preview: mojom_url(&preview_gurl),
                preview_image: mojom_url(&tiny_gif_preview_gurl),
            },
            preview_size: mojom_size(&preview_size),
            full_size: mojom_size(&full_size),
        });
    }
    gifs
}

/// The mojom URL of a GURL. A canonical GURL is ASCII.
fn mojom_url(url: &GURL) -> MojomUrl {
    MojomUrl {
        url: String::from_utf8_lossy(url.spec()).into_owned(),
    }
}

/// The mojom size of a `gfx::Size`.
fn mojom_size(size: &Size) -> MojomSize {
    MojomSize {
        width: size.width(),
        height: size.height(),
    }
}

/// `ParseCategoriesResponse`.
fn parse_categories_response(result: Option<&Dict>) -> GifTenorResult<Vec<String>> {
    let Some(tags) = find_list(result, "tags") else {
        return Err(GifTenorApiFetcherError::HttpError);
    };
    let mut categories = Vec::new();
    for tag in tags {
        let Some(category) = tag.as_dict() else {
            continue;
        };
        let Some(name) = category.get("name").and_then(Value::as_str) else {
            continue;
        };
        categories.push(name.to_owned());
    }
    Ok(categories)
}

/// `ParsePaginatedGifsResponse`.
fn parse_paginated_gifs_response(result: Option<&Dict>) -> GifTenorResult<PaginatedGifResponses> {
    let Some(gifs) = find_list(result, "results") else {
        return Err(GifTenorApiFetcherError::HttpError);
    };
    let next = result
        .and_then(|dict| dict.get("next"))
        .and_then(Value::as_str)
        .unwrap_or("")
        .to_owned();
    Ok(PaginatedGifResponses {
        next,
        results: parse_gifs(gifs),
    })
}

/// `ParseGifsResponse`.
fn parse_gifs_response(result: Option<&Dict>) -> GifTenorResult<Vec<GifResponse>> {
    let Some(gifs) = find_list(result, "results") else {
        return Err(GifTenorApiFetcherError::HttpError);
    };
    Ok(parse_gifs(gifs))
}

/// `GetUrl`: the URL of a Tenor endpoint, with the fixed filters, and `pos`
/// when it is given.
fn get_url(endpoint: &str, pos: Option<&str>) -> GURL {
    let deps = Url::default();
    let base = gurl(TENOR_BASE_URL);
    let mut url = append_query_parameter(
        &deps,
        &base.resolve(&deps, endpoint.as_bytes()),
        CONTENT_FILTER_NAME,
        CONTENT_FILTER_VALUE,
    );
    url = append_query_parameter(&deps, &url, AR_RANGE_NAME, AR_RANGE_VALUE);
    url = append_query_parameter(&deps, &url, MEDIA_FILTER_NAME, MEDIA_FILTER_VALUE);
    url = append_query_parameter(&deps, &url, CLIENT_KEY_NAME, CLIENT_KEY_VALUE);
    if let Some(pos) = pos {
        url = append_query_parameter(&deps, &url, POS_NAME, pos);
    }
    url
}

/// The URL of the categories request.
pub fn categories_url() -> GURL {
    let deps = Url::default();
    append_query_parameter(
        &deps,
        &gurl(TENOR_BASE_URL).resolve(&deps, CATEGORIES_API.as_bytes()),
        CLIENT_KEY_NAME,
        CLIENT_KEY_VALUE,
    )
}

/// The URL of the featured GIFs request.
pub fn featured_gifs_url(pos: Option<&str>) -> GURL {
    get_url(FEATURED_API, pos)
}

/// The URL of the search request. `limit` is added as its decimal text.
pub fn gif_search_url(query: &str, pos: Option<&str>, limit: Option<i32>) -> GURL {
    let deps = Url::default();
    let mut url = get_url(SEARCH_API, pos);
    url = append_query_parameter(&deps, &url, "q", query);
    if let Some(limit) = limit {
        url = append_query_parameter(&deps, &url, "limit", &limit.to_string());
    }
    url
}

/// The URL of the posts request for `ids`, joined with commas.
pub fn gifs_by_ids_url(ids: &[String]) -> GURL {
    let deps = Url::default();
    let url = append_query_parameter(
        &deps,
        &gurl(TENOR_BASE_URL).resolve(&deps, POSTS_API.as_bytes()),
        CLIENT_KEY_NAME,
        CLIENT_KEY_VALUE,
    );
    append_query_parameter(&deps, &url, "ids", &ids.join(","))
}

/// `GetError`: a network error, or an HTTP error otherwise.
fn get_error(response: &EndpointResponse) -> GifTenorApiFetcherError {
    if response.error_type == Some(FetchErrorType::NetError) {
        GifTenorApiFetcherError::NetError
    } else {
        GifTenorApiFetcherError::HttpError
    }
}

/// `base::JSONReader::ReadDict(response, JSON_PARSE_RFC)`: a dictionary, or
/// `None` for text that is not a JSON dictionary.
fn read_dict(response: &[u8]) -> Option<Dict> {
    let text = std::str::from_utf8(response).ok()?;
    match Value::from_json(text)? {
        Value::Dict(dict) => Some(dict),
        _ => None,
    }
}

/// `FetchCategoriesResponseHandler`. Calls `callback` with the result of the
/// response. The caller keeps the fetcher alive until then, as the C++ does.
pub fn fetch_categories_response_handler(
    callback: GetCategoriesCallback,
    response: &EndpointResponse,
) {
    if response.http_status_code != HTTP_OK {
        callback(Err(get_error(response)));
        return;
    }
    callback(parse_categories_response(
        read_dict(&response.response).as_ref(),
    ));
}

/// `TenorGifsApiResponseHandler`, for the featured and search endpoints.
pub fn tenor_gifs_api_response_handler(
    callback: TenorGifsApiCallback,
    response: &EndpointResponse,
) {
    if response.http_status_code != HTTP_OK {
        callback(Err(get_error(response)));
        return;
    }
    callback(parse_paginated_gifs_response(
        read_dict(&response.response).as_ref(),
    ));
}

/// `FetchGifsByIdsResponseHandler`.
pub fn fetch_gifs_by_ids_response_handler(
    callback: GetGifsByIdsCallback,
    response: &EndpointResponse,
) {
    if response.http_status_code != HTTP_OK {
        callback(Err(get_error(response)));
        return;
    }
    callback(parse_gifs_response(read_dict(&response.response).as_ref()));
}

/// The identity of the `EndpointFetcher` of the Tenor requests. They use the
/// API key and no account, so no value of this type is made.
pub enum NoIdentity {}

impl AccessTokenSource for NoIdentity {
    fn has_primary_account(&self, _consent_level: ConsentLevel) -> bool {
        match *self {}
    }

    fn fetch_access_token(
        &self,
        _oauth_consumer_id: OAuthConsumerId,
        _consent_level: ConsentLevel,
        _callback: Box<dyn FnOnce(GoogleServiceAuthError, AccessTokenInfo)>,
    ) {
        match *self {}
    }
}

/// `kTimeout`: 10 seconds.
const TIMEOUT_MS: i64 = 10_000;

/// `kHttpContentType`.
const HTTP_CONTENT_TYPE: &str = "application/json";

/// `kHttpMethod`: GET.
const HTTP_METHOD: HttpMethod = HttpMethod::Get;

/// The traffic annotation of the search requests.
fn search_annotation() -> NetworkTrafficAnnotationTag {
    define_network_traffic_annotation(
        StringLiteralToHash::new("chromeos_emoji_picker_search_fetcher"),
        r#"
      semantics {
        sender: "ChromeOS Emoji Picker"
        description:
          "Gets a list of the most relevant GIFs from the tenor API "
          "(https://developers.google.com/tenor) for a given search term."
        trigger:
          "When a user opens the emoji picker and selects the GIF section, "
          "then type in a search query in the search bar."
        internal {
          contacts {
              email: "e14s-eng@google.com"
          }
        }
        user_data {
          type: USER_CONTENT
        }
        data:
          "Text a user has typed into a text field."
          "Position of the next batch of GIFs, used for infinite scroll."
          "Authentication to this API is done through Chrome's API key."
        destination: GOOGLE_OWNED_SERVICE
        last_reviewed: "2024-09-30"
      }
      policy {
        cookies_allowed: NO
        setting:
          "No setting. The feature does nothing by default. Users must take"
          "an explicit action to trigger it."
        policy_exception_justification:
          "Not implemented, not considered useful. This request is part of a "
          "flow which is user-initiated, and is not a background request."
      }
"#,
    )
}

/// The traffic annotation of the categories request.
fn categories_annotation() -> NetworkTrafficAnnotationTag {
    define_network_traffic_annotation(
        StringLiteralToHash::new("chromeos_emoji_picker_categories_fetcher"),
        r#"
      semantics {
        sender: "ChromeOS Emoji Picker"
        description:
          "Gets GIF categories from the tenor API "
          "(https://developers.google.com/tenor)."
        trigger:
          "When a user opens the emoji picker and select the GIF section."
        internal {
          contacts {
              email: "e14s-eng@google.com"
          }
        }
        user_data {
          type: USER_CONTENT
        }
        data:
          "None, (authentication to this API is done through Chrome's API key)."
        destination: GOOGLE_OWNED_SERVICE
        last_reviewed: "2024-09-30"
      }
      policy {
        cookies_allowed: NO
        setting:
          "No setting. The feature does nothing by default. Users must take "
          "an explicit action to trigger it."
        policy_exception_justification:
          "Not implemented, not considered useful. This request is part of a "
          "flow which is user-initiated, and is not a background request."
      }
  "#,
    )
}

/// The traffic annotation of the featured request.
fn featured_annotation() -> NetworkTrafficAnnotationTag {
    define_network_traffic_annotation(
        StringLiteralToHash::new("chromeos_emoji_picker_featured_fetcher"),
        r#"
      semantics {
        sender: "ChromeOS Emoji Picker"
        description:
          "Gets featured GIFs from the tenor API "
          "(https://developers.google.com/tenor)."
        trigger:
          "When a user opens the emoji picker and selects the GIF section, "
          "and the trending GIFs subcategory is active."
        internal {
          contacts {
              email: "e14s-eng@google.com"
          }
        }
        user_data {
          type: USER_CONTENT
        }
        data:
          "Position of the next batch of GIFs, used for infiniate scroll."
          "Authentication to this API is done through Chrome's API key."
        destination: GOOGLE_OWNED_SERVICE
        last_reviewed: "2024-09-30"
      }
      policy {
        cookies_allowed: NO
        setting:
          "No setting. The feature does nothing by default. Users must take"
          "an explicit action to trigger it."
        policy_exception_justification:
          "Not implemented, not considered useful. This request is part of a "
          "flow which is user-initiated, and is not a background request."
      }
  "#,
    )
}

/// The traffic annotation of the posts request.
fn posts_annotation() -> NetworkTrafficAnnotationTag {
    define_network_traffic_annotation(
        StringLiteralToHash::new("chromeos_emoji_picker_posts_fetcher"),
        r#"
      semantics {
        sender: "ChromeOS Emoji Picker"
        description:
          "Gets a list of GIFs from the tenor API "
          "(https://developers.google.com/tenor) for the specified IDs."
        trigger:
          "When a user opens the emoji picker and selects the GIF section, "
          "and the recent GIFs subcategory is active."
        internal {
          contacts {
              email: "e14s-eng@google.com"
          }
        }
        user_data {
          type: USER_CONTENT
        }
        data:
          "The IDs of the GIFS saved in recent."
          "Authentication to this API is done through Chrome's API key."
        destination: GOOGLE_OWNED_SERVICE
        last_reviewed: "2024-09-30"
      }
      policy {
        cookies_allowed: NO
        setting:
          "No setting. The feature does nothing by default. Users must take"
          "an explicit action to trigger it."
        policy_exception_justification:
          "Not implemented, not considered useful. This request is part of a "
          "flow which is user-initiated, and is not a background request."
      }
  "#,
    )
}

/// `CreateEndpointFetcher`: an `EndpointFetcher` for a GET request that uses
/// the API key of `channel`. `loader` sends the request.
fn create_endpoint_fetcher<L: RequestLoader + 'static>(
    loader: Rc<L>,
    channel: Channel,
    url: GURL,
    annotation_tag: NetworkTrafficAnnotationTag,
) -> Rc<EndpointFetcher<NoIdentity, L>> {
    let params = RequestParamsBuilder::new(HTTP_METHOD, annotation_tag)
        .set_auth_type(AuthType::ChromeApiKey)
        .set_channel(channel)
        .set_content_type(HTTP_CONTENT_TYPE)
        .set_timeout(TimeDelta::from_millis(TIMEOUT_MS))
        .set_url(url)
        .build();
    EndpointFetcher::new(None, loader, params)
}

/// Starts the request of `fetcher`, and calls `handler` with the response. The
/// fetcher stays alive until then, as the C++ moves it into the callback.
fn fetch_with_handler<L: RequestLoader + 'static>(
    fetcher: Rc<EndpointFetcher<NoIdentity, L>>,
    handler: impl FnOnce(&EndpointResponse) + 'static,
) {
    let keep_alive = Rc::clone(&fetcher);
    fetcher.fetch(Box::new(move |response: Box<EndpointResponse>| {
        handler(&response);
        drop(keep_alive);
    }));
}

impl GifTenorApiFetcher {
    /// `FetchCategories`. `channel` is the channel of `ash::GetChannel()`.
    pub fn fetch_categories<L: RequestLoader + 'static>(
        loader: Rc<L>,
        channel: Channel,
        callback: GetCategoriesCallback,
    ) {
        let fetcher =
            create_endpoint_fetcher(loader, channel, categories_url(), categories_annotation());
        fetch_with_handler(fetcher, move |response: &EndpointResponse| {
            fetch_categories_response_handler(callback, response);
        });
    }

    /// `FetchFeaturedGifs`.
    pub fn fetch_featured_gifs<L: RequestLoader + 'static>(
        loader: Rc<L>,
        channel: Channel,
        pos: Option<&str>,
        callback: TenorGifsApiCallback,
    ) {
        let fetcher = create_endpoint_fetcher(
            loader,
            channel,
            featured_gifs_url(pos),
            featured_annotation(),
        );
        fetch_with_handler(fetcher, move |response: &EndpointResponse| {
            tenor_gifs_api_response_handler(callback, response);
        });
    }

    /// `FetchGifSearch`.
    pub fn fetch_gif_search<L: RequestLoader + 'static>(
        loader: Rc<L>,
        channel: Channel,
        query: &str,
        pos: Option<&str>,
        limit: Option<i32>,
        callback: TenorGifsApiCallback,
    ) {
        let fetcher = create_endpoint_fetcher(
            loader,
            channel,
            gif_search_url(query, pos, limit),
            search_annotation(),
        );
        fetch_with_handler(fetcher, move |response: &EndpointResponse| {
            tenor_gifs_api_response_handler(callback, response);
        });
    }

    /// `FetchGifSearchCancellable`. The returned fetcher cancels the request
    /// when it is dropped, and the callback then does not run. The handler does
    /// not keep the fetcher alive, as in C++.
    pub fn fetch_gif_search_cancellable<L: RequestLoader + 'static>(
        loader: Rc<L>,
        channel: Channel,
        query: &str,
        pos: Option<&str>,
        limit: Option<i32>,
        callback: TenorGifsApiCallback,
    ) -> Rc<EndpointFetcher<NoIdentity, L>> {
        let fetcher = create_endpoint_fetcher(
            loader,
            channel,
            gif_search_url(query, pos, limit),
            search_annotation(),
        );
        fetcher.fetch(Box::new(move |response: Box<EndpointResponse>| {
            tenor_gifs_api_response_handler(callback, &response);
        }));
        fetcher
    }

    /// `FetchGifsByIds`.
    pub fn fetch_gifs_by_ids<L: RequestLoader + 'static>(
        loader: Rc<L>,
        channel: Channel,
        ids: &[String],
        callback: GetGifsByIdsCallback,
    ) {
        let fetcher =
            create_endpoint_fetcher(loader, channel, gifs_by_ids_url(ids), posts_annotation());
        fetch_with_handler(fetcher, move |response: &EndpointResponse| {
            fetch_gifs_by_ids_response_handler(callback, response);
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::shared_url_request_loader::ResponseHeaderDeps;
    use components_endpoint_fetcher_s1::endpoint_fetcher::{
        HeaderList, LoadResult, OutgoingRequest,
    };
    use net_base_s2::net_error_list::{ERR_FAILED, OK};
    use net_http_s1::http_response_headers::HttpResponseHeaders;
    use std::cell::RefCell;
    use std::rc::Rc;

    fn gif_json(id: &str) -> String {
        format!(
            r#"{{
              "id": "{id}",
              "content_description": "cat",
              "media_formats": {{
                "gif": {{ "dims": [480, 270], "url": "https://media.tenor.com/full.gif" }},
                "tinygif": {{ "dims": [220, 124], "url": "https://media.tenor.com/tiny.gif" }},
                "tinygifpreview": {{ "url": "https://media.tenor.com/preview.png" }}
              }}
            }}"#
        )
    }

    fn dict(json: &str) -> Dict {
        match Value::from_json(json) {
            Some(Value::Dict(dict)) => dict,
            _ => panic!("test JSON is a dictionary"),
        }
    }

    fn response(status: i32, body: &str, error: Option<FetchErrorType>) -> EndpointResponse {
        EndpointResponse {
            response: body.as_bytes().to_vec(),
            http_status_code: status,
            error_type: error,
            headers: None,
            net_error_code: None,
        }
    }

    #[test]
    fn categories_are_read_by_name() {
        let body = r#"{"tags": [{"name": "cats"}, {"path": "x"}, 5, {"name": "dogs"}]}"#;
        let result = parse_categories_response(Some(&dict(body)));
        assert_eq!(Ok(vec!["cats".to_owned(), "dogs".to_owned()]), result);
    }

    #[test]
    fn missing_tags_is_an_http_error() {
        assert_eq!(
            Err(GifTenorApiFetcherError::HttpError),
            parse_categories_response(None)
        );
        assert_eq!(
            Err(GifTenorApiFetcherError::HttpError),
            parse_categories_response(Some(&dict(r#"{"results": []}"#)))
        );
    }

    #[test]
    fn gifs_with_every_field_are_parsed() {
        let body = format!(r#"{{"results": [{}]}}"#, gif_json("g1"));
        let parsed = parse_gifs_response(Some(&dict(&body))).expect("parsed");
        assert_eq!(1, parsed.len());
        assert_eq!("g1", parsed[0].id);
        assert_eq!("cat", parsed[0].content_description);
        assert_eq!("https://media.tenor.com/full.gif", parsed[0].url.full.url);
        assert_eq!(
            "https://media.tenor.com/tiny.gif",
            parsed[0].url.preview.url
        );
        assert_eq!(
            "https://media.tenor.com/preview.png",
            parsed[0].url.preview_image.url
        );
        assert_eq!(
            MojomSize {
                width: 220,
                height: 124
            },
            parsed[0].preview_size
        );
        assert_eq!(
            MojomSize {
                width: 480,
                height: 270
            },
            parsed[0].full_size
        );
    }

    #[test]
    fn gifs_that_miss_a_field_are_skipped() {
        let no_dims = gif_json("no-dims").replace(r#""dims": [480, 270],"#, "");
        let bad_dims = gif_json("three").replace("[480, 270]", "[480, 270, 1]");
        let float_dims = gif_json("float").replace("[480, 270]", "[480.5, 270]");
        let bad_url = gif_json("bad-url").replace("https://media.tenor.com/full.gif", "not a url");
        let body = format!(
            r#"{{"results": [{no_dims}, {bad_dims}, {float_dims}, {bad_url}, {}]}}"#,
            gif_json("kept")
        );
        let parsed = parse_gifs_response(Some(&dict(&body))).expect("parsed");
        let ids: Vec<&str> = parsed.iter().map(|gif| gif.id.as_str()).collect();
        assert_eq!(vec!["kept"], ids);
    }

    #[test]
    fn paginated_response_keeps_the_next_position() {
        let body = format!(r#"{{"next": "pos2", "results": [{}]}}"#, gif_json("g"));
        let parsed = parse_paginated_gifs_response(Some(&dict(&body))).expect("parsed");
        assert_eq!("pos2", parsed.next);
        assert_eq!(1, parsed.results.len());

        let without_next = format!(r#"{{"results": [{}]}}"#, gif_json("g"));
        let parsed = parse_paginated_gifs_response(Some(&dict(&without_next))).expect("parsed");
        assert_eq!("", parsed.next);
    }

    #[test]
    fn nul_in_full_url_cuts_the_url_as_c_strings_do() {
        let body = gif_json("nul").replace(
            "https://media.tenor.com/full.gif",
            "https://media.tenor.com/full.gif\\u0000junk",
        );
        let parsed = parse_gifs_response(Some(&dict(&format!(r#"{{"results": [{body}]}}"#))))
            .expect("parsed");
        assert_eq!(1, parsed.len());
        assert_eq!("https://media.tenor.com/full.gif", parsed[0].url.full.url);
    }

    #[test]
    fn categories_url_has_the_client_key_only() {
        assert_eq!(
            "https://tenor.googleapis.com/v2/categories?client_key=chromeos",
            String::from_utf8_lossy(categories_url().spec())
        );
    }

    #[test]
    fn featured_url_has_the_filters_and_position() {
        assert_eq!(
            "https://tenor.googleapis.com/v2/featured?contentfilter=high&ar_range=wide&media_filter=gif%2Ctinygif%2Ctinygifpreview&client_key=chromeos&pos=p2",
            String::from_utf8_lossy(featured_gifs_url(Some("p2")).spec())
        );
    }

    #[test]
    fn search_url_adds_query_and_limit() {
        let url = gif_search_url("hi there", None, Some(20));
        let spec = String::from_utf8_lossy(url.spec()).into_owned();
        assert!(spec.starts_with("https://tenor.googleapis.com/v2/search?"));
        // Spaces are written as '+', as net::AppendQueryParameter does.
        assert!(spec.ends_with("&q=hi+there&limit=20"));
    }

    #[test]
    fn posts_url_joins_ids_with_commas() {
        let ids = vec!["a".to_owned(), "b".to_owned()];
        let spec = String::from_utf8_lossy(gifs_by_ids_url(&ids).spec()).into_owned();
        assert_eq!(
            "https://tenor.googleapis.com/v2/posts?client_key=chromeos&ids=a%2Cb",
            spec
        );
    }

    #[test]
    fn http_error_status_maps_to_net_or_http_error() {
        let result = Rc::new(RefCell::new(None));
        let sink = Rc::clone(&result);
        fetch_categories_response_handler(
            Box::new(move |value| *sink.borrow_mut() = Some(value)),
            &response(500, "", None),
        );
        assert_eq!(
            Some(Err(GifTenorApiFetcherError::HttpError)),
            *result.borrow()
        );

        let sink = Rc::clone(&result);
        fetch_categories_response_handler(
            Box::new(move |value| *sink.borrow_mut() = Some(value)),
            &response(0, "", Some(FetchErrorType::NetError)),
        );
        assert_eq!(
            Some(Err(GifTenorApiFetcherError::NetError)),
            *result.borrow()
        );
    }

    #[test]
    fn ok_status_parses_the_body() {
        let result = Rc::new(RefCell::new(None));
        let sink = Rc::clone(&result);
        let body = format!(r#"{{"results": [{}]}}"#, gif_json("ids"));
        fetch_gifs_by_ids_response_handler(
            Box::new(move |value| *sink.borrow_mut() = Some(value)),
            &response(HTTP_OK, &body, None),
        );
        let value = result.borrow_mut().take().expect("callback ran");
        assert_eq!(1, value.expect("parsed").len());
    }

    /// `kFakeCategoriesResponse`.
    const FAKE_CATEGORIES_RESPONSE: &str = r##"
  {
    "tags": [
      {
        "image": "url1",
        "name": "#awesome",
        "path": "/v2/path1",
        "searchterm": "awesome"
      },
      {
        "image": "url2",
        "name": "#jk",
        "path": "/v2/path2",
        "searchterm": "jk"
      }
    ]
  }
"##;

    /// `kFakeGifsResponse`.
    const FAKE_GIFS_RESPONSE: &str = r##"
  {
    "next": "1",
    "results": [
      {
        "id": "0",
        "content_description": "GIF0",
        "media_formats": {
          "gif": {
            "dims": [
              498,
              339
            ],
            "url": "https://tenor.com/view/media.tenor.com/full_url0",
            "preview": ""
          },
          "tinygif": {
            "dims": [
              220,
              150
            ],
            "url": "https://tenor.com/view/media.tenor.com/preview_url0",
            "preview": ""
          },
          "tinygifpreview": {
            "dims": [
              220,
              150
            ],
            "url": "https://tenor.com/view/media.tenor.com/preview_image_url0",
            "preview": ""
          }
        }
      },
      {
        "id": "1",
        "content_description": "GIF1",
        "media_formats": {
          "gif": {
            "dims": [
              498,
              498
            ],
            "url": "https://tenor.com/view/media.tenor.com/full_url1",
            "preview": ""
          },
          "tinygif": {
            "dims": [
              220,
              220
            ],
            "url": "https://tenor.com/view/media.tenor.com/preview_url1",
            "preview": ""
          },
          "tinygifpreview": {
            "dims": [
              220,
              220
            ],
            "url": "https://tenor.com/view/media.tenor.com/preview_image_url1",
            "preview": ""
          }
        }
      }
    ]
  }
"##;

    /// The GIFs of `FAKE_GIFS_RESPONSE`, as `IsFakeGifs` expects them.
    fn fake_gifs() -> Vec<GifResponse> {
        let gif = |id: &str, description: &str, n: usize, preview: (i32, i32), full: (i32, i32)| {
            GifResponse {
                id: id.to_owned(),
                content_description: description.to_owned(),
                url: GifUrls {
                    full: MojomUrl {
                        url: format!("https://tenor.com/view/media.tenor.com/full_url{n}"),
                    },
                    preview: MojomUrl {
                        url: format!("https://tenor.com/view/media.tenor.com/preview_url{n}"),
                    },
                    preview_image: MojomUrl {
                        url: format!("https://tenor.com/view/media.tenor.com/preview_image_url{n}"),
                    },
                },
                preview_size: MojomSize {
                    width: preview.0,
                    height: preview.1,
                },
                full_size: MojomSize {
                    width: full.0,
                    height: full.1,
                },
            }
        };
        vec![
            gif("0", "GIF0", 0, (220, 150), (498, 339)),
            gif("1", "GIF1", 1, (220, 220), (498, 498)),
        ]
    }

    /// The callback of a request that the test has not answered yet.
    type PendingCallback = Box<dyn FnOnce(LoadResult)>;

    /// The loader of the tests. It keeps each request until the test answers
    /// it, as `network::TestURLLoaderFactory` does in the C++ tests.
    #[derive(Default)]
    struct FakeRequestLoader {
        pending: RefCell<Vec<PendingCallback>>,
    }

    impl FakeRequestLoader {
        /// `SimulateResponse`: answers the oldest pending request with
        /// `net_error`, the HTTP status `status` and `body`.
        fn respond(&self, net_error: i32, status: i32, body: &str) {
            let callback = self.pending.borrow_mut().remove(0);
            let raw = format!("HTTP/1.1 {status} Test\0\0");
            let headers = HttpResponseHeaders::new(&ResponseHeaderDeps, raw.as_bytes());
            callback(LoadResult {
                headers: Some(Rc::new(headers)),
                net_error_code: net_error,
                body: Some(body.as_bytes().to_vec()),
            });
        }
    }

    impl RequestLoader for FakeRequestLoader {
        fn load(&self, _request: OutgoingRequest, callback: Box<dyn FnOnce(LoadResult)>) {
            self.pending.borrow_mut().push(callback);
        }

        fn oauth2_chrome_client_id(&self) -> String {
            String::new()
        }

        fn add_default_api_key(&self, headers: &mut HeaderList, _channel: Channel) {
            headers.set_header("x-goog-api-key", "test-key");
        }
    }

    type Slot<T> = Rc<RefCell<Option<T>>>;

    /// A callback that stores its result in a slot the test reads.
    fn capture<T: 'static>() -> (Slot<T>, Box<dyn FnOnce(T)>) {
        let slot: Slot<T> = Rc::new(RefCell::new(None));
        let writer = Rc::clone(&slot);
        (
            slot,
            Box::new(move |value| *writer.borrow_mut() = Some(value)),
        )
    }

    fn taken<T>(slot: &Slot<T>) -> Option<T> {
        slot.borrow_mut().take()
    }

    #[test]
    fn fetch_categories() {
        let loader = Rc::new(FakeRequestLoader::default());
        let (slot, callback) = capture::<GifTenorResult<Vec<String>>>();
        GifTenorApiFetcher::fetch_categories(Rc::clone(&loader), Channel::Unknown, callback);
        loader.respond(OK, HttpStatusCode::HTTP_NOT_FOUND.0, "");
        assert_eq!(Some(Err(GifTenorApiFetcherError::HttpError)), taken(&slot));

        let (slot, callback) = capture::<GifTenorResult<Vec<String>>>();
        GifTenorApiFetcher::fetch_categories(Rc::clone(&loader), Channel::Unknown, callback);
        loader.respond(ERR_FAILED, HttpStatusCode::HTTP_NOT_FOUND.0, "");
        assert_eq!(Some(Err(GifTenorApiFetcherError::NetError)), taken(&slot));

        let (slot, callback) = capture::<GifTenorResult<Vec<String>>>();
        GifTenorApiFetcher::fetch_categories(Rc::clone(&loader), Channel::Unknown, callback);
        loader.respond(OK, HttpStatusCode::HTTP_OK.0, FAKE_CATEGORIES_RESPONSE);
        assert_eq!(
            Some(Ok(vec!["#awesome".to_owned(), "#jk".to_owned()])),
            taken(&slot)
        );
    }

    #[test]
    fn fetch_featured_gifs() {
        let loader = Rc::new(FakeRequestLoader::default());
        let (slot, callback) = capture::<GifTenorResult<PaginatedGifResponses>>();
        GifTenorApiFetcher::fetch_featured_gifs(
            Rc::clone(&loader),
            Channel::Unknown,
            Some(""),
            callback,
        );
        loader.respond(OK, HttpStatusCode::HTTP_NOT_FOUND.0, "");
        assert_eq!(Some(Err(GifTenorApiFetcherError::HttpError)), taken(&slot));

        let (slot, callback) = capture::<GifTenorResult<PaginatedGifResponses>>();
        GifTenorApiFetcher::fetch_featured_gifs(
            Rc::clone(&loader),
            Channel::Unknown,
            Some(""),
            callback,
        );
        loader.respond(ERR_FAILED, HttpStatusCode::HTTP_NOT_FOUND.0, "");
        assert_eq!(Some(Err(GifTenorApiFetcherError::NetError)), taken(&slot));

        let (slot, callback) = capture::<GifTenorResult<PaginatedGifResponses>>();
        GifTenorApiFetcher::fetch_featured_gifs(
            Rc::clone(&loader),
            Channel::Unknown,
            Some(""),
            callback,
        );
        loader.respond(OK, HttpStatusCode::HTTP_OK.0, FAKE_GIFS_RESPONSE);
        assert_eq!(
            Some(Ok(PaginatedGifResponses {
                next: "1".to_owned(),
                results: fake_gifs(),
            })),
            taken(&slot)
        );
    }

    #[test]
    fn fetch_gif_search() {
        let loader = Rc::new(FakeRequestLoader::default());
        let (slot, callback) = capture::<GifTenorResult<PaginatedGifResponses>>();
        GifTenorApiFetcher::fetch_gif_search(
            Rc::clone(&loader),
            Channel::Unknown,
            "",
            Some(""),
            None,
            callback,
        );
        loader.respond(OK, HttpStatusCode::HTTP_NOT_FOUND.0, "");
        assert_eq!(Some(Err(GifTenorApiFetcherError::HttpError)), taken(&slot));

        // As in the C++ test, the second request is a featured request.
        let (slot, callback) = capture::<GifTenorResult<PaginatedGifResponses>>();
        GifTenorApiFetcher::fetch_featured_gifs(
            Rc::clone(&loader),
            Channel::Unknown,
            Some(""),
            callback,
        );
        loader.respond(ERR_FAILED, HttpStatusCode::HTTP_NOT_FOUND.0, "");
        assert_eq!(Some(Err(GifTenorApiFetcherError::NetError)), taken(&slot));

        let (slot, callback) = capture::<GifTenorResult<PaginatedGifResponses>>();
        GifTenorApiFetcher::fetch_featured_gifs(
            Rc::clone(&loader),
            Channel::Unknown,
            Some(""),
            callback,
        );
        loader.respond(OK, HttpStatusCode::HTTP_OK.0, FAKE_GIFS_RESPONSE);
        assert_eq!(
            Some(Ok(PaginatedGifResponses {
                next: "1".to_owned(),
                results: fake_gifs(),
            })),
            taken(&slot)
        );
    }

    #[test]
    fn fetch_gifs_by_ids() {
        let loader = Rc::new(FakeRequestLoader::default());
        let (slot, callback) = capture::<GifTenorResult<Vec<GifResponse>>>();
        GifTenorApiFetcher::fetch_gifs_by_ids(Rc::clone(&loader), Channel::Unknown, &[], callback);
        loader.respond(OK, HttpStatusCode::HTTP_NOT_FOUND.0, "");
        assert_eq!(Some(Err(GifTenorApiFetcherError::HttpError)), taken(&slot));

        let (slot, callback) = capture::<GifTenorResult<Vec<GifResponse>>>();
        GifTenorApiFetcher::fetch_gifs_by_ids(Rc::clone(&loader), Channel::Unknown, &[], callback);
        loader.respond(ERR_FAILED, HttpStatusCode::HTTP_NOT_FOUND.0, "");
        assert_eq!(Some(Err(GifTenorApiFetcherError::NetError)), taken(&slot));

        let (slot, callback) = capture::<GifTenorResult<Vec<GifResponse>>>();
        GifTenorApiFetcher::fetch_gifs_by_ids(Rc::clone(&loader), Channel::Unknown, &[], callback);
        loader.respond(OK, HttpStatusCode::HTTP_OK.0, FAKE_GIFS_RESPONSE);
        assert_eq!(Some(Ok(fake_gifs())), taken(&slot));
    }
}
