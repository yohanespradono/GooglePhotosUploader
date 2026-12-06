use serde::{Deserialize, Serialize};

#[derive(Serialize)]
pub struct BatchCreateRequest<'a> {
    #[serde(rename = "albumId", skip_serializing_if = "Option::is_none")]
    pub album_id: Option<&'a str>,
    #[serde(rename = "newMediaItems")]
    pub new_media_items: Vec<NewMediaItem<'a>>,
}

#[derive(Serialize)]
pub struct NewMediaItem<'a> {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub description: Option<&'a str>,
    #[serde(rename = "simpleMediaItem")]
    pub simple_media_item: SimpleMediaItem<'a>,
}

#[derive(Serialize)]
pub struct SimpleMediaItem<'a> {
    #[serde(rename = "fileName")]
    pub file_name: &'a str,
    #[serde(rename = "uploadToken")]
    pub upload_token: &'a str,
}

#[derive(Deserialize, Default)]
pub struct BatchCreateResponse {
    #[serde(rename = "newMediaItemResults", default)]
    pub new_media_item_results: Vec<NewMediaItemResult>,
}

#[derive(Deserialize)]
pub struct NewMediaItemResult {
    #[serde(rename = "uploadToken", default)]
    pub upload_token: Option<String>,
    #[serde(default)]
    pub status: Option<Status>,
    #[serde(rename = "mediaItem", default)]
    pub media_item: Option<MediaItem>,
}

#[derive(Deserialize)]
pub struct Status {
    #[serde(default)]
    pub code: Option<i32>,
    #[serde(default)]
    pub message: Option<String>,
}

#[derive(Deserialize)]
pub struct MediaItem {
    #[serde(default)]
    pub id: Option<String>,
    #[serde(rename = "productUrl", default)]
    pub product_url: Option<String>,
    #[serde(default)]
    pub filename: Option<String>,
}

#[derive(Deserialize, Default)]
pub struct ListAlbumsResponse {
    #[serde(default)]
    pub albums: Vec<Album>,
    #[serde(rename = "nextPageToken", default)]
    pub next_page_token: Option<String>,
}

#[derive(Deserialize, Clone)]
pub struct Album {
    pub id: String,
    #[serde(default)]
    pub title: Option<String>,
}

#[derive(Serialize)]
pub struct CreateAlbumRequest<'a> {
    pub album: CreateAlbumBody<'a>,
}

#[derive(Serialize)]
pub struct CreateAlbumBody<'a> {
    pub title: &'a str,
}
