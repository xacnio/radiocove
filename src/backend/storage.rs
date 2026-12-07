use std::{
    fs::{self, File, OpenOptions},
    io::{BufReader, BufWriter, ErrorKind, Write},
    marker::PhantomData,
    path::{Path, PathBuf},
};

use serde::{de::DeserializeOwned, Serialize};

use crate::backend::error::AppError;

#[derive(Clone)]
pub struct JsonFile<T> {
    path: PathBuf,
    value: PhantomData<T>,
}

impl<T: Default + DeserializeOwned + Serialize> JsonFile<T> {
    pub fn open(path: PathBuf) -> Self {
        Self {
            path,
            value: PhantomData,
        }
    }

    pub fn read(&self) -> Result<T, AppError> {
        match File::open(&self.path) {
            Ok(file) => serde_json::from_reader(BufReader::new(file)).map_err(settings_error),
            Err(error) if error.kind() == ErrorKind::NotFound => Ok(T::default()),
            Err(error) => Err(settings_error(error)),
        }
    }

    pub fn update(&self, update: impl FnOnce(&mut T)) -> Result<T, AppError> {
        let _lock = self.lock()?;
        let mut stations = self.read()?;
        update(&mut stations);
        self.write(&stations)?;
        Ok(stations)
    }

    pub fn replace(&self, stations: &T) -> Result<(), AppError> {
        let _lock = self.lock()?;
        self.write(stations)
    }

    fn directory(&self) -> &Path {
        self.path
            .parent()
            .filter(|dir| !dir.as_os_str().is_empty())
            .unwrap_or(Path::new("."))
    }

    fn lock(&self) -> Result<File, AppError> {
        fs::create_dir_all(self.directory()).map_err(settings_error)?;
        let lock_path = self.path.with_extension("json.lock");
        let file = OpenOptions::new()
            .read(true)
            .write(true)
            .create(true)
            .truncate(false)
            .open(lock_path)
            .map_err(settings_error)?;
        file.lock().map_err(settings_error)?;
        Ok(file)
    }

    fn write(&self, stations: &T) -> Result<(), AppError> {
        let mut temp = tempfile::NamedTempFile::new_in(self.directory()).map_err(settings_error)?;
        {
            let mut writer = BufWriter::new(temp.as_file_mut());
            serde_json::to_writer_pretty(&mut writer, stations).map_err(settings_error)?;
            writer.flush().map_err(settings_error)?;
        }
        temp.as_file().sync_all().map_err(settings_error)?;
        temp.persist(&self.path).map_err(settings_error)?;
        Ok(())
    }
}

fn settings_error(error: impl std::fmt::Display) -> AppError {
    AppError::Settings(error.to_string())
}
