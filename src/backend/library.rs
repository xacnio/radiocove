use crate::backend::{stations::Station, storage::JsonFile};

pub const FILE_NAME: &str = "custom_stations.json";

pub type Library = JsonFile<Vec<Station>>;

pub fn push(stations: &mut Vec<Station>, mut station: Station) {
    station.all_index = stations
        .iter()
        .map(|s| s.all_index)
        .max()
        .unwrap_or(0)
        .saturating_add(1);
    station.fav_index = stations
        .iter()
        .map(|s| s.fav_index)
        .max()
        .unwrap_or(0)
        .saturating_add(1);
    stations.push(station);
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{fs, thread};

    #[test]
    fn concurrent_writers_keep_updates_to_existing_library() {
        let directory = tempfile::tempdir().unwrap();
        let path = directory.path().join(FILE_NAME);
        fs::write(
            &path,
            br#"[{"stationuuid":"one","name":"Original","url_resolved":"https://example.com/live"}]"#,
        )
        .unwrap();
        let store = Library::open(path.clone());
        thread::scope(|scope| {
            scope.spawn(|| {
                store
                    .update(|stations| stations[0].is_favorite = true)
                    .unwrap();
            });
            scope.spawn(|| {
                Library::open(path.clone())
                    .update(|stations| {
                        push(
                            stations,
                            Station {
                                stationuuid: "two".into(),
                                name: "New".into(),
                                ..Station::default()
                            },
                        );
                    })
                    .unwrap();
            });
        });

        let stations = store.read().unwrap();
        assert!(stations[0].is_favorite);
        assert_eq!(stations[0].url_resolved, "https://example.com/live");
        assert_eq!(stations[1].stationuuid, "two");
    }

    #[test]
    fn update_preserves_unreadable_json() {
        let directory = tempfile::tempdir().unwrap();
        let path = directory.path().join(FILE_NAME);
        let invalid = b"[broken";
        fs::write(&path, invalid).unwrap();

        assert!(Library::open(path.clone()).update(Vec::clear).is_err());
        assert_eq!(fs::read(path).unwrap(), invalid);
    }
}
