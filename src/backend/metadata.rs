use std::time::Duration;

use serde_json::{json, Value};

pub async fn enrich(title: &str, station: &str) -> Option<Value> {
    if !title.contains(" - ") || names_station(title, station) {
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
    // The search returns some song for any query; keep only the announced one.
    if !announces(title, artist, track) {
        return None;
    }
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

/// Lowercase words without diacritics.
fn words(text: &str) -> Vec<String> {
    let folded: String = text
        .to_lowercase()
        .chars()
        .filter(|&c| c != '\u{307}') // left over from lowercasing "İ"
        .map(|c| match c {
            'ç' => 'c',
            'ğ' => 'g',
            'ı' | 'í' | 'î' => 'i',
            'ö' | 'ó' | 'ô' => 'o',
            'ş' => 's',
            'ü' | 'ú' | 'û' => 'u',
            'á' | 'à' | 'â' | 'ä' => 'a',
            'é' | 'è' | 'ê' | 'ë' => 'e',
            'ñ' => 'n',
            c if c.is_alphanumeric() => c,
            _ => ' ',
        })
        .collect();
    folded.split_whitespace().map(str::to_owned).collect()
}

/// Station jingles and slogans come as "Slogan - Station Name".
fn names_station(title: &str, station: &str) -> bool {
    let station = words(station).concat();
    title.split(" - ").any(|part| {
        let part_words = words(part);
        let broadcaster = part_words
            .iter()
            .any(|word| ["fm", "radio", "radyo"].contains(&word.as_str()));
        let part = part_words.concat();
        !part.is_empty()
            && !station.is_empty()
            && (part == station
                || (broadcaster && (part.contains(&station) || station.contains(&part))))
    })
}

/// Whether the artist is named in one half of the title and the track in another.
fn announces(title: &str, artist: &str, track: &str) -> bool {
    let parts: Vec<Vec<String>> = title.split(" - ").map(words).collect();
    let shares = |part: &[String], name: &str| {
        words(name).iter().any(|word| {
            !["the", "and", "ve", "feat", "ft"].contains(&word.as_str()) && part.contains(word)
        })
    };
    parts.iter().enumerate().any(|(index, part)| {
        shares(part, artist)
            && parts
                .iter()
                .enumerate()
                .any(|(other, part)| other != index && shares(part, track))
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn station_slogans_are_not_songs() {
        assert!(names_station("Kalbini Dinle - Kalp FM", "Kalp FM"));
        assert!(names_station("Virgin Radio - Hit Music", "Virgin Radio Türkiye"));
        assert!(!names_station("Tarkan - Kuzu Kuzu", "Kalp FM"));
        assert!(!names_station("Queen - Radio Ga Ga", "Kalp FM"));
    }

    #[test]
    fn only_the_announced_song_is_kept() {
        assert!(announces("SEZEN AKSU - GİDİYORUM", "Sezen Aksu", "Gidiyorum"));
        assert!(announces("Gidiyorum - Sezen Aksu", "Sezen Aksu", "Gidiyorum"));
        assert!(!announces("Kalbini Dinle - Hep Seninle", "Ayşe", "Kalbini Dinle"));
    }
}
