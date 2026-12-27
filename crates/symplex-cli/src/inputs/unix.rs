use super::Kind;
use rustix::fs::{self, AtFlags, Dir, FileType, Mode, OFlags};
use std::{fs::File, io, path::Path};

pub(super) struct Directory(File);

fn flags() -> OFlags {
    OFlags::RDONLY | OFlags::NOFOLLOW | OFlags::CLOEXEC | OFlags::NONBLOCK
}

impl Directory {
    pub fn root(path: &Path) -> io::Result<Self> {
        Ok(Self(
            fs::open(path, flags() | OFlags::DIRECTORY, Mode::empty())?.into(),
        ))
    }

    pub fn entries(&self) -> io::Result<impl Iterator<Item = io::Result<String>>> {
        Ok(Dir::read_from(&self.0)?.filter_map(|entry| {
            let entry = match entry {
                Ok(entry) => entry,
                Err(e) => return Some(Err(e.into())),
            };
            match entry.file_name().to_str() {
                Ok("." | "..") => None,
                Ok(name) => Some(Ok(name.to_owned())),
                Err(_) => Some(Err(io::ErrorKind::InvalidData.into())),
            }
        }))
    }

    pub fn kind(&self, name: &str) -> io::Result<Kind> {
        let stat = fs::statat(&self.0, name, AtFlags::SYMLINK_NOFOLLOW)?;
        Ok(match FileType::from_raw_mode(stat.st_mode) {
            FileType::Directory => Kind::Directory,
            FileType::RegularFile => Kind::File,
            _ => Kind::Other,
        })
    }

    pub fn child(&self, name: &str) -> io::Result<Self> {
        Ok(Self(
            fs::openat(&self.0, name, flags() | OFlags::DIRECTORY, Mode::empty())?.into(),
        ))
    }

    pub fn file(&self, name: &str) -> io::Result<File> {
        let file = File::from(fs::openat(&self.0, name, flags(), Mode::empty())?);
        if !file.metadata()?.is_file() {
            return Err(io::ErrorKind::InvalidInput.into());
        }
        Ok(file)
    }
}

impl Directory {
    // Keep the temporary and the destination on the same directory handle.
    pub fn replace(&self, name: &str, bytes: &[u8]) -> io::Result<()> {
        use std::io::Write;
        let temp = format!(".symplex-{}.tmp", std::process::id());
        let flags = OFlags::WRONLY | OFlags::CREATE | OFlags::EXCL | OFlags::CLOEXEC;
        let mut file = File::from(fs::openat(
            &self.0,
            temp.as_str(),
            flags,
            Mode::RUSR | Mode::WUSR,
        )?);
        let operation = || -> io::Result<()> {
            file.write_all(bytes)?;
            file.sync_all()?;
            drop(file);
            fs::renameat(&self.0, temp.as_str(), &self.0, name)?;
            Ok(())
        };
        let result = operation();
        if result.is_err() {
            fs::unlinkat(&self.0, temp.as_str(), AtFlags::empty())?;
        }
        result
    }
}
