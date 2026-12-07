use std::{
    path::Path,
    sync::atomic::{AtomicBool, Ordering},
    time::Duration,
};

use serde_json::{json, Value};
use tracing::{error, info};

use crate::backend::{
    error::AppError,
    player::decoder::{CAPTURED_SAMPLES, CAPTURE_ACTIVE, RECOGNITION_SAMPLE_RATE},
    storage::JsonFile,
};

const HISTORY: &str = "identified_songs.json";
static IDENTIFYING_NOW: AtomicBool = AtomicBool::new(false);

pub fn history_file(data_dir: &Path) -> JsonFile<Vec<Value>> {
    JsonFile::open(data_dir.join(HISTORY))
}

pub fn save_song(data_dir: &Path, song: Value) -> Result<Vec<Value>, AppError> {
    history_file(data_dir).update(|songs| merge_song(songs, song))
}

fn merge_song(songs: &mut Vec<Value>, song: Value) {
    let mut new_song = song;
    let current_source_name = new_song["source"].as_str().unwrap_or("Unknown").to_string();
    let current_link = new_song["song_link"].as_str().unwrap_or("").to_string();

    if new_song["sources"].is_null() {
        new_song["sources"] = serde_json::json!([{
            "name": current_source_name,
            "link": current_link
        }]);
    }

    // A repeat of the latest song adds a source instead of a new entry.
    if let Some(last_song) = songs.get_mut(0) {
        if last_song["artist"] == new_song["artist"] && last_song["title"] == new_song["title"] {
            if let Some(sources) = last_song["sources"].as_array_mut() {
                let already_has_source = sources.iter().any(|s| s["name"] == current_source_name);
                if already_has_source {
                    return;
                } else {
                    sources.push(serde_json::json!({
                        "name": current_source_name,
                        "link": current_link
                    }));

                    let old_source = last_song["source"].as_str().unwrap_or("");
                    if !old_source.contains(&current_source_name) {
                        last_song["source"] = serde_json::Value::String(format!(
                            "{} + {}",
                            old_source, current_source_name
                        ));
                    }

                    if last_song["song_link"].as_str().unwrap_or("").is_empty() {
                        last_song["song_link"] = serde_json::Value::String(current_link);
                    }

                    last_song["found_at"] = new_song["found_at"].clone();
                }
            } else {
                let old_source = last_song["source"].as_str().unwrap_or("").to_string();
                let old_link = last_song["song_link"].as_str().unwrap_or("").to_string();

                if old_source == current_source_name {
                    return;
                }

                last_song["sources"] = serde_json::json!([
                    { "name": old_source.clone(), "link": old_link },
                    { "name": current_source_name.clone(), "link": current_link }
                ]);
                last_song["source"] =
                    serde_json::Value::String(format!("{} + {}", old_source, current_source_name));
            }
        } else {
            let exists_already = songs.iter().take(10).any(|item| {
                item["artist"] == new_song["artist"]
                    && item["title"] == new_song["title"]
                    && item["source"]
                        .as_str()
                        .unwrap_or("")
                        .contains(&current_source_name)
            });

            if exists_already {
                return;
            }

            songs.insert(0, new_song);
        }
    } else {
        songs.insert(0, new_song);
    }
    songs.truncate(100);
}

pub fn delete_song(data_dir: &Path, song: &Value) -> Result<Vec<Value>, AppError> {
    history_file(data_dir).update(|songs| {
        songs.retain(|saved| {
            saved["title"] != song["title"]
                || saved["artist"] != song["artist"]
                || saved["found_at"] != song["found_at"]
        })
    })
}

pub fn history_entry(mut song: Value, station: &str) -> Value {
    song["source"] = json!("Shazam");
    song["station_name"] = json!(station);
    song["found_at"] = json!(chrono::Local::now().to_rfc3339());
    song
}

struct CaptureGuard;

impl Drop for CaptureGuard {
    fn drop(&mut self) {
        CAPTURE_ACTIVE.store(false, Ordering::Relaxed);
        IDENTIFYING_NOW.store(false, Ordering::Release);
    }
}

pub async fn identify(phase: impl Fn(&'static str)) -> Result<Option<Value>, AppError> {
    if IDENTIFYING_NOW
        .compare_exchange(false, true, Ordering::Acquire, Ordering::Relaxed)
        .is_err()
    {
        return Ok(Some(serde_json::json!({
            "_error": true,
            "_error_type": "already_running",
            "_message": "An identification process is already in progress."
        })));
    }

    let _capture = CaptureGuard;
    let max_attempts = 3;

    for attempt in 1..=max_attempts {
        if attempt == 1 {
            phase("recording");
            info!(
                "Music identification: starting capture (attempt {}/{})",
                attempt, max_attempts
            );
        } else {
            phase("retrying");
            info!(
                "Music identification: retrying capture (attempt {}/{})",
                attempt, max_attempts
            );
        }

        {
            let mut samples = CAPTURED_SAMPLES.lock().unwrap();
            samples.clear();
        }
        CAPTURE_ACTIVE.store(true, Ordering::Relaxed);

        tokio::time::sleep(Duration::from_secs(7)).await;

        CAPTURE_ACTIVE.store(false, Ordering::Relaxed);

        let samples = {
            let mut s = CAPTURED_SAMPLES.lock().unwrap();
            std::mem::take(&mut *s)
        };

        if samples.is_empty() {
            if attempt == max_attempts {
                return Err(AppError::InvalidState(
                    "No audio samples captured. Is the radio playing?".into(),
                ));
            } else {
                continue;
            }
        }

        let sample_rate = RECOGNITION_SAMPLE_RATE.load(Ordering::Relaxed);
        info!(
            "Music identification: captured {} samples at {}Hz",
            samples.len(),
            sample_rate
        );

        phase("encoding");

        let shazam_pcm = if sample_rate != 16000 {
            info!("Resampling to 16000Hz for SongRec (Shazam)...");
            let ratio = sample_rate as f32 / 16000.0;
            let mut resampled = Vec::new();
            let mut i = 0.0;
            while (i as usize) < samples.len() {
                resampled.push(samples[i as usize]);
                i += ratio;
            }
            resampled
        } else {
            samples.clone()
        };

        let mut pcm_i16 = Vec::with_capacity(shazam_pcm.len() + 128);
        for &sample in &shazam_pcm {
            pcm_i16.push((sample.clamp(-1.0, 1.0) * 32767.0) as i16);
        }

        let remainder = pcm_i16.len() % 128;
        if remainder != 0 {
            let padding = 128 - remainder;
            pcm_i16.extend(std::iter::repeat_n(0, padding));
        }

        info!("Music identification: using FREE SHAZAM (SongRec)...");
        phase("sending");

        let shazam_result_thread = tokio::task::spawn_blocking(move || {
            let config = songrec::Config::default();
            let songrec_client = songrec::SongRec::new(config);
            songrec_client.recognize_from_samples(&pcm_i16, 16000)
        })
        .await;

        let shazam_result_thread = match shazam_result_thread {
            Ok(res) => res,
            Err(e) => {
                return Err(AppError::Network(format!("Thread error: {}", e)));
            }
        };

        match shazam_result_thread {
            Ok(rec_result) => {
                info!(
                    "Shazam MATCH FOUND: {} - {}",
                    rec_result.artist_name, rec_result.song_name
                );

                let raw = rec_result.raw_response;
                let images = raw
                    .get("track")
                    .and_then(|t: &serde_json::Value| t.get("images"));
                let cover = images
                    .and_then(|i: &serde_json::Value| {
                        i.get("coverarthq")
                            .or(i.get("coverart"))
                            .or(i.get("background"))
                    })
                    .and_then(|v: &serde_json::Value| v.as_str())
                    .unwrap_or("")
                    .to_string();

                let share_url = raw
                    .get("track")
                    .and_then(|t: &serde_json::Value| t.get("share"))
                    .and_then(|v: &serde_json::Value| v.get("href"))
                    .and_then(|v: &serde_json::Value| v.as_str())
                    .unwrap_or("")
                    .to_string();

                let artist = rec_result.artist_name.clone();
                let title = rec_result.song_name.clone();

                return Ok(Some(serde_json::json!({
                    "artist": artist,
                    "title": title,
                    "album": rec_result.album_name.unwrap_or_default(),
                    "release_date": rec_result.release_year.unwrap_or_default(),
                    "cover": cover,
                    "song_link": share_url,
                    "is_shazam": true
                })));
            }
            Err(e) => {
                let error_str = e.to_string().to_lowercase();
                if error_str.contains("no track found")
                    || error_str.contains("unrecognized")
                    || error_str.contains("not found")
                    || error_str.contains("fingerprint error")
                {
                    info!("Shazam (SongRec) attempt {} failed: No match.", attempt);
                } else {
                    error!("Shazam request error on attempt {}: {}", attempt, error_str);
                }
            }
        }
    }

    info!("Shazam failed after {} attempts.", max_attempts);

    Ok(Some(serde_json::json!({
        "_error": true,
        "_error_type": "no_match",
        "_message": "Song could not be identified. Please try again later."
    })))
}

pub fn days_since(timestamp: &str) -> Option<i64> {
    let date = chrono::DateTime::parse_from_rfc3339(timestamp).ok()?;
    Some(
        chrono::Local::now()
            .date_naive()
            .signed_duration_since(date.with_timezone(&chrono::Local).date_naive())
            .num_days(),
    )
}

pub fn song_timestamp(timestamp: &str) -> Option<i64> {
    chrono::DateTime::parse_from_rfc3339(timestamp)
        .ok()
        .map(|date| date.timestamp_millis())
}
