use super::Kind;
use std::{
    fs::{self, File},
    io,
    path::{Path, PathBuf},
};

pub(super) struct Directory(PathBuf);

fn kind(path: &Path) -> io::Result<Kind> {
    let metadata = fs::symlink_metadata(path)?;
    #[cfg(windows)]
    {
        use std::os::windows::fs::MetadataExt;
        const REPARSE_POINT: u32 = 0x400;
        if metadata.file_attributes() & REPARSE_POINT != 0 {
            return Ok(Kind::Other);
        }
    }
    Ok(if metadata.is_dir() {
        Kind::Directory
    } else if metadata.is_file() {
        Kind::File
    } else {
        Kind::Other
    })
}

impl Directory {
    pub fn root(path: &Path) -> io::Result<Self> {
        if !matches!(kind(path)?, Kind::Directory) {
            return Err(io::ErrorKind::InvalidInput.into());
        }
        Ok(Self(path.canonicalize()?))
    }

    pub fn entries(&self) -> io::Result<impl Iterator<Item = io::Result<String>>> {
        Ok(fs::read_dir(&self.0)?.map(|entry| {
            entry?
                .file_name()
                .into_string()
                .map_err(|_| io::ErrorKind::InvalidData.into())
        }))
    }

    pub fn kind(&self, name: &str) -> io::Result<Kind> {
        kind(&self.0.join(name))
    }

    fn checked(&self, name: &str) -> io::Result<PathBuf> {
        let path = self.0.join(name);
        if path.canonicalize()? != path {
            return Err(io::ErrorKind::InvalidInput.into());
        }
        Ok(path)
    }

    pub fn child(&self, name: &str) -> io::Result<Self> {
        Self::root(&self.checked(name)?)
    }
    pub fn file(&self, name: &str) -> io::Result<File> {
        File::open(self.checked(name)?)
    }
}

impl Directory {
    pub fn replace(&self, name: &str, bytes: &[u8]) -> io::Result<()> {
        use std::io::Write;
        let temp = self.0.join(format!(".symplex-{}.tmp", std::process::id()));
        let mut file = File::create_new(&temp)?;
        let operation = || -> io::Result<()> {
            file.write_all(bytes)?;
            file.sync_all()?;
            drop(file);
            fs::rename(&temp, self.0.join(name))
        };
        let result = operation();
        if result.is_err() {
            fs::remove_file(&temp)?;
        }
        result
    }
}
