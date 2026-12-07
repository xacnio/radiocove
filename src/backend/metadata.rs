use std::time::Duration;

use serde_json::{json, Value};

pub async fn enrich(title: &str, station: &str) -> Option<Value> {
    if !title.contains(" - ") {
        return None;
    }
    let client = reqwest::Client::builder()
        .timeout(Duration::from_secs(8))
        .build()
        .ok()?;
    let response = client
        .get("https://itunes.apple.com/search")
        .query(&[("term", title), ("limit", "1"), ("media", "music")])
        .send()
        .await
        .ok()?
        .error_for_status()
        .ok()?;
    let payload: Value = response.json().await.ok()?;
    let item = payload["results"].as_array()?.first()?;
    let artist = item["artistName"].as_str()?;
    let track = item["trackName"].as_str()?;
    let link = item["trackViewUrl"].as_str().unwrap_or_default();
    let cover = item["artworkUrl100"]
        .as_str()
        .unwrap_or_default()
        .replace("100x100", "600x600");

    Some(json!({
        "artist": artist,
        "title": track,
        "album": item["collectionName"].as_str().unwrap_or_default(),
        "cover": cover,
        "song_link": link,
        "original_title": title,
        "station_name": station,
        "found_at": chrono::Local::now().to_rfc3339(),
        "source": "iTunes",
        "sources": [{ "name": "iTunes", "link": link }],
    }))
}
