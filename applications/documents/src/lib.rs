use std::{
    fs::{self, File},
    io::{self, Write},
    path::{Path, PathBuf},
};

pub const BUS_NAME: &str = "org.commons.Documents";
pub const OBJECT_PATH: &str = "/org/commons/Documents";
pub const INTERFACE: &str = "org.commons.Documents1";
pub const MAX_DOCUMENT_BYTES: usize = 1024 * 1024;

/// A private service-owned directory. Clients access it through D-Bus.
pub struct Documents {
    root: PathBuf,
}

impl Documents {
    pub fn open(root: impl AsRef<Path>) -> io::Result<Self> {
        let root = root.as_ref();
        if !fs::symlink_metadata(root)?.is_dir() {
            return Err(io::Error::other("state directory must be a real directory"));
        }
        Ok(Self { root: root.into() })
    }

    fn path(&self, name: &str) -> io::Result<PathBuf> {
        if name.is_empty()
            || name.len() > 128
            || name.starts_with('.')
            || !name
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b"._-".contains(&b))
        {
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                "invalid document name",
            ));
        }
        Ok(self.root.join(name))
    }

    pub fn create_document(&self, name: &str, text: &str) -> io::Result<()> {
        let path = self.path(name)?;
        if text.len() > MAX_DOCUMENT_BYTES {
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                "document exceeds 1 MiB",
            ));
        }
        let mut staged = tempfile::NamedTempFile::new_in(&self.root)?;
        staged.write_all(text.as_bytes())?;
        staged.as_file().sync_all()?;
        staged.persist_noclobber(path).map_err(|e| e.error)?;
        File::open(&self.root)?.sync_all()
    }

    pub fn read_document(&self, name: &str) -> io::Result<String> {
        let path = self.path(name)?;
        let metadata = fs::symlink_metadata(&path)?;
        if !metadata.is_file() || metadata.len() > MAX_DOCUMENT_BYTES as u64 {
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                "not a supported document",
            ));
        }
        fs::read_to_string(path)
    }

    pub fn list_documents(&self) -> io::Result<Vec<String>> {
        let mut names = Vec::new();
        for entry in fs::read_dir(&self.root)? {
            let entry = entry?;
            if entry.file_type()?.is_file()
                && let Some(name) = entry.file_name().to_str()
                && self.path(name).is_ok()
            {
                names.push(name.to_owned());
            }
        }
        names.sort();
        Ok(names)
    }
}

fn bus_error(error: io::Error) -> zbus::fdo::Error {
    match error.kind() {
        io::ErrorKind::InvalidInput => zbus::fdo::Error::InvalidArgs(error.to_string()),
        _ => zbus::fdo::Error::Failed(error.to_string()),
    }
}

#[zbus::interface(name = "org.commons.Documents1")]
impl Documents {
    fn create(&self, name: &str, text: &str) -> zbus::fdo::Result<()> {
        self.create_document(name, text).map_err(bus_error)
    }

    fn read(&self, name: &str) -> zbus::fdo::Result<String> {
        self.read_document(name).map_err(bus_error)
    }

    fn list(&self) -> zbus::fdo::Result<Vec<String>> {
        self.list_documents().map_err(bus_error)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn documents_survive_reopening_and_cannot_be_overwritten() {
        let dir = tempfile::tempdir().unwrap();
        let store = Documents::open(dir.path()).unwrap();
        store.create_document("hello.txt", "Hello").unwrap();
        assert!(store.create_document("hello.txt", "Replacement").is_err());
        let reopened = Documents::open(dir.path()).unwrap();
        assert_eq!(reopened.read_document("hello.txt").unwrap(), "Hello");
        assert_eq!(reopened.list_documents().unwrap(), ["hello.txt"]);
    }

    #[test]
    fn rejects_paths_symlinks_and_oversized_documents() {
        let dir = tempfile::tempdir().unwrap();
        let store = Documents::open(dir.path()).unwrap();
        for name in ["", ".", "..", "../escape", "/tmp/escape", ".hidden", "a/b"] {
            assert!(store.create_document(name, "test").is_err());
            assert!(store.read_document(name).is_err());
        }
        assert!(
            store
                .create_document("large", &"x".repeat(MAX_DOCUMENT_BYTES + 1))
                .is_err()
        );
        std::os::unix::fs::symlink("/etc/passwd", dir.path().join("link")).unwrap();
        assert!(store.read_document("link").is_err());
        assert!(store.create_document("link", "replacement").is_err());
        assert!(store.list_documents().unwrap().is_empty());
    }
}
