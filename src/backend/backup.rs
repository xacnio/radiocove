use std::{
    fs::File,
    io::{self, Write},
    path::{Component, Path},
};

use serde::{Deserialize, Serialize};
use serde_json::Value;
use zip::{write::SimpleFileOptions, ZipArchive, ZipWriter};

use crate::backend::{
    error::AppError,
    library::{Library, FILE_NAME},
    recognition,
    stations::Station,
};

const SONGS: &str = "identified_songs.json";

#[derive(Clone, Copy, Serialize, Deserialize)]
pub struct BackupOptions {
    pub include_radios: bool,
    pub include_songs: bool,
    pub include_images: bool,
}

#[derive(Serialize)]
pub struct BackupMetadata {
    pub radio_count: usize,
    pub song_count: usize,
    pub has_images: bool,
    pub path: String,
}

pub fn analyze(path: &Path) -> Result<BackupMetadata, AppError> {
    let result = (|| -> anyhow::Result<_> {
        let mut zip = ZipArchive::new(File::open(path)?)?;
        let has_images = zip
            .file_names()
            .any(|name| image_name(Path::new(name)).is_some());
        let radios: Option<Vec<Value>> = read_entry(&mut zip, FILE_NAME)?;
        let songs: Option<Vec<Value>> = read_entry(&mut zip, SONGS)?;
        Ok(BackupMetadata {
            radio_count: radios.map_or(0, |items| items.len()),
            song_count: songs.map_or(0, |items| items.len()),
            has_images,
            path: path.to_string_lossy().into_owned(),
        })
    })();
    result.map_err(error)
}

pub fn export(
    path: &Path,
    data_dir: &Path,
    cache_dir: &Path,
    library: &Library,
    options: BackupOptions,
    progress: impl Fn(u32),
) -> Result<(), AppError> {
    let result = (|| -> anyhow::Result<()> {
        let directory = path
            .parent()
            .filter(|dir| !dir.as_os_str().is_empty())
            .unwrap_or(Path::new("."));
        let mut file = tempfile::NamedTempFile::new_in(directory)?;
        let mut zip = ZipWriter::new(file.as_file_mut());
        let flags =
            SimpleFileOptions::default().compression_method(zip::CompressionMethod::Deflated);
        let mut stations = if options.include_radios || options.include_images {
            library.read()?
        } else {
            Vec::new()
        };
        let mut images = std::collections::BTreeMap::new();

        for station in &mut stations {
            if let Some(path) = local_image(&station.favicon) {
                let name = path.file_name().and_then(|name| name.to_str());
                if let Some(name) = name.filter(|_| options.include_images) {
                    if let Some(image) = [cache_dir.join(name), data_dir.join(name)]
                        .into_iter()
                        .find(|candidate| candidate.is_file())
                    {
                        images.insert(name.to_owned(), image);
                    }
                    station.favicon = format!("file:///{name}");
                } else {
                    station.favicon.clear();
                }
            }
        }

        if options.include_radios {
            zip.start_file(FILE_NAME, flags)?;
            serde_json::to_writer_pretty(&mut zip, &stations)?;
        }
        progress(20);

        if options.include_songs {
            zip.start_file(SONGS, flags)?;
            serde_json::to_writer_pretty(&mut zip, &recognition::history_file(data_dir).read()?)?;
        }
        progress(40);
        let total = images.len().max(1);
        for (index, (name, image)) in images.into_iter().enumerate() {
            zip.start_file(format!("images/{name}"), flags)?;
            io::copy(&mut File::open(image)?, &mut zip)?;
            progress((40 + index * 59 / total) as u32);
        }
        zip.finish()?;
        file.as_file().sync_all()?;
        file.persist(path)?;
        progress(100);
        Ok(())
    })();
    result.map_err(error)
}

pub fn restore(
    path: &Path,
    data_dir: &Path,
    cache_dir: &Path,
    library: &Library,
    options: BackupOptions,
    progress: impl Fn(u32),
) -> Result<(), AppError> {
    let result = (|| -> anyhow::Result<()> {
        let mut zip = ZipArchive::new(File::open(path)?)?;
        // Parse structured entries before overwriting any library or history file.
        let stations: Option<Vec<Station>> = if options.include_radios {
            read_entry(&mut zip, FILE_NAME)?
        } else {
            None
        };
        let songs: Option<Vec<Value>> = if options.include_songs {
            read_entry(&mut zip, SONGS)?
        } else {
            None
        };
        if options.include_images {
            std::fs::create_dir_all(cache_dir)?;
            for index in 0..zip.len() {
                let total = zip.len();
                let mut entry = zip.by_index(index)?;
                if let Some(name) = entry
                    .enclosed_name()
                    .as_deref()
                    .and_then(image_name)
                    .map(ToOwned::to_owned)
                {
                    if entry.is_file() {
                        let mut file = tempfile::NamedTempFile::new_in(cache_dir)?;
                        io::copy(&mut entry, &mut file)?;
                        file.flush()?;
                        file.persist(cache_dir.join(name))?;
                    }
                }
                progress((index * 90 / total) as u32);
            }
        }
        if let Some(mut stations) = stations {
            for station in &mut stations {
                if let Some(name) = local_image(&station.favicon).and_then(Path::file_name) {
                    let target = cache_dir.join(name);
                    let value = target.to_string_lossy().replace('\\', "/");
                    station.favicon = if cfg!(windows) {
                        format!("file:///{value}")
                    } else {
                        format!("file://{value}")
                    };
                }
            }
            library.replace(&stations)?;
        }
        if let Some(songs) = songs {
            recognition::history_file(data_dir).replace(&songs)?;
        }
        progress(100);
        Ok(())
    })();
    result.map_err(error)
}

fn read_entry<T: serde::de::DeserializeOwned>(
    zip: &mut ZipArchive<File>,
    name: &str,
) -> anyhow::Result<Option<T>> {
    match zip.by_name(name) {
        Ok(entry) => Ok(Some(serde_json::from_reader(io::BufReader::new(entry))?)),
        Err(zip::result::ZipError::FileNotFound) => Ok(None),
        Err(error) => Err(error.into()),
    }
}

fn image_name(path: &Path) -> Option<&std::ffi::OsStr> {
    let mut parts = path.components();
    match (parts.next(), parts.next(), parts.next()) {
        (Some(Component::Normal(directory)), Some(Component::Normal(name)), None)
            if directory == "images" =>
        {
            Some(name)
        }
        _ => None,
    }
}

fn local_image(favicon: &str) -> Option<&Path> {
    let path = favicon.strip_prefix("file://")?;
    let path = if cfg!(windows) {
        path.strip_prefix('/').unwrap_or(path)
    } else {
        path
    };
    Some(Path::new(path))
}

fn error(error: anyhow::Error) -> AppError {
    AppError::Settings(error.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn round_trip_preserves_library_history_and_managed_images() {
        let sandbox = tempfile::tempdir().unwrap();
        let from = sandbox.path().join("original");
        let to = sandbox.path().join("restored");
        let from_cache = sandbox.path().join("original-cache");
        let to_cache = sandbox.path().join("restored-cache");
        std::fs::create_dir(&from_cache).unwrap();
        std::fs::write(from_cache.join("cover.png"), b"cover").unwrap();
        let station = Station {
            stationuuid: "sample".into(),
            name: "Example".into(),
            url_resolved: "https://example.com/live".into(),
            favicon: "file:///cover.png".into(),
            is_favorite: true,
            ..Station::default()
        };
        let source = Library::open(from.join(FILE_NAME));
        source.replace(&vec![station]).unwrap();
        recognition::save_song(
            &from,
            serde_json::json!({
                "title": "Example track", "artist": "Example artist", "source": "Shazam"
            }),
        )
        .unwrap();
        let archive = sandbox.path().join("backup.zip");
        let options = BackupOptions {
            include_radios: true,
            include_songs: true,
            include_images: true,
        };
        export(&archive, &from, &from_cache, &source, options, |_| {}).unwrap();

        let metadata = analyze(&archive).unwrap();
        assert_eq!(metadata.radio_count, 1);
        assert_eq!(metadata.song_count, 1);
        assert!(metadata.has_images);

        let target = Library::open(to.join(FILE_NAME));
        restore(&archive, &to, &to_cache, &target, options, |_| {}).unwrap();
        let stations = target.read().unwrap();
        assert!(stations[0].is_favorite);
        assert_eq!(
            local_image(&stations[0].favicon).unwrap(),
            to_cache.join("cover.png")
        );
        assert_eq!(std::fs::read(to_cache.join("cover.png")).unwrap(), b"cover");
        assert_eq!(
            recognition::history_file(&to).read().unwrap()[0]["title"],
            "Example track"
        );
    }
}
