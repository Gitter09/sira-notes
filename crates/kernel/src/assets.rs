use std::{
    fs::{self, File, OpenOptions},
    io::{self, Read, Write},
    path::Path,
};

use sha2::{Digest, Sha256};

use crate::{Asset, Error, Result};

pub(crate) fn require_dir(path: &Path) -> Result<()> {
    if fs::symlink_metadata(path)?.is_dir() {
        Ok(())
    } else {
        Err(Error::Invalid(format!(
            "not a directory: {}",
            path.display()
        )))
    }
}

pub(crate) fn open_regular(path: &Path) -> Result<File> {
    let mut options = OpenOptions::new();
    options.read(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.custom_flags(libc::O_NOFOLLOW | libc::O_NONBLOCK);
    }
    #[cfg(not(unix))]
    if !fs::symlink_metadata(path)?.is_file() {
        return Err(Error::Invalid(format!(
            "not a regular file: {}",
            path.display()
        )));
    }
    let file = options.open(path)?;
    if !file.metadata()?.is_file() {
        return Err(Error::Invalid(format!(
            "not a regular file: {}",
            path.display()
        )));
    }
    Ok(file)
}

#[cfg(unix)]
fn open_staging(root: &Path) -> Result<File> {
    use std::{ffi::OsStr, os::unix::fs::OpenOptionsExt};

    let root = OpenOptions::new()
        .read(true)
        .custom_flags(libc::O_DIRECTORY | libc::O_NOFOLLOW)
        .open(root)?;
    open_child(&root, OsStr::new("staging"), libc::O_DIRECTORY)
}

#[cfg(unix)]
pub(crate) fn open_staged(root: &Path, staging: &mut Option<File>, source: &Path) -> Result<File> {
    use std::path::Component;

    // Match only the lexical prefix; resolving the source would follow links.
    let invalid = || Error::Invalid("attachment must be a regular file under staging".into());
    let relative = source
        .strip_prefix(root)
        .and_then(|path| path.strip_prefix("staging"))
        .map_err(|_| invalid())?;
    if !relative
        .components()
        .all(|part| matches!(part, Component::Normal(_)))
    {
        return Err(invalid());
    }
    let mut names = relative.iter();
    let name = names.next_back().ok_or_else(invalid)?;
    let staging: &File = match staging {
        Some(file) => file,
        None => staging.insert(open_staging(root)?),
    };
    let mut directory = None;
    for component in names {
        directory = Some(open_child(
            directory.as_ref().unwrap_or(staging),
            component,
            libc::O_DIRECTORY,
        )?);
    }
    let file = open_child(
        directory.as_ref().unwrap_or(staging),
        name,
        libc::O_NONBLOCK,
    )?;
    if !file.metadata()?.is_file() {
        return Err(invalid());
    }
    Ok(file)
}

#[cfg(unix)]
pub(crate) fn open_child(
    directory: &File,
    name: &std::ffi::OsStr,
    flags: libc::c_int,
) -> Result<File> {
    use std::{
        ffi::CString,
        os::{
            fd::{AsRawFd, FromRawFd},
            unix::ffi::OsStrExt,
        },
    };

    let invalid = || Error::Invalid("invalid staging path component".into());
    let name = CString::new(name.as_bytes()).map_err(|_| invalid())?;
    // SAFETY: The directory fd and NUL-terminated component stay live for the call.
    let fd = unsafe {
        libc::openat(
            directory.as_raw_fd(),
            name.as_ptr(),
            flags | libc::O_RDONLY | libc::O_CLOEXEC | libc::O_NOFOLLOW,
        )
    };
    if fd == -1 {
        let error = io::Error::last_os_error();
        return match error.raw_os_error() {
            Some(
                libc::ELOOP
                | libc::EMLINK
                | libc::ENOTDIR
                | libc::ENXIO
                | libc::ENODEV
                | libc::EOPNOTSUPP,
            ) => Err(invalid()),
            _ => Err(error.into()),
        };
    }
    // SAFETY: A successful openat returns a new, owned descriptor.
    Ok(unsafe { File::from_raw_fd(fd) })
}

#[cfg(not(unix))]
pub(crate) fn open_staged(_: &Path, _: &mut Option<File>, _: &Path) -> Result<File> {
    Err(Error::Unsupported("secure staging requires Unix".into()))
}

pub(crate) fn sync_dir(path: &Path) -> Result<()> {
    #[cfg(unix)]
    File::open(path)?.sync_all()?;
    #[cfg(not(unix))]
    let _ = path;
    Ok(())
}

pub(crate) fn check_digest(digest: &str) -> Result<()> {
    if digest.len() == 64
        && digest
            .bytes()
            .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
    {
        Ok(())
    } else {
        Err(Error::Corrupt("invalid asset digest".into()))
    }
}

pub(crate) fn copy_verified(
    mut file: File,
    mut output: impl Write,
    digest: &str,
    size: u64,
) -> Result<()> {
    let mut hash = Sha256::new();
    let mut remaining = size;
    let mut buffer = [0u8; 64 * 1024];
    loop {
        let count = match file.read(&mut buffer) {
            Err(error) if error.kind() == io::ErrorKind::Interrupted => continue,
            result => result?,
        };
        if count == 0 {
            break;
        }
        remaining = remaining
            .checked_sub(count as u64)
            .ok_or_else(|| Error::Corrupt("asset length mismatch".into()))?;
        let bytes = &buffer[..count];
        output.write_all(bytes)?;
        hash.update(bytes);
    }
    let mut expected = [0; 32];
    hex::decode_to_slice(digest, &mut expected)
        .map_err(|_| Error::Corrupt("invalid asset digest".into()))?;
    if remaining != 0 || hash.finalize()[..] != expected {
        return Err(Error::Corrupt("asset length or digest mismatch".into()));
    }
    Ok(())
}

pub(crate) fn install(root: &Path, source: &Path, asset: &Asset) -> Result<()> {
    install_verified(root, source, &asset.digest, asset.size_bytes)
}

pub(crate) fn install_verified(root: &Path, source: &Path, digest: &str, size: u64) -> Result<()> {
    install_with(root, digest, size, || open_regular(source))
}

pub(crate) fn install_from_file(root: &Path, file: File, asset: &Asset) -> Result<()> {
    install_with(root, &asset.digest, asset.size_bytes, || Ok(file))
}

fn install_with(
    root: &Path,
    digest: &str,
    size: u64,
    open: impl FnOnce() -> Result<File>,
) -> Result<()> {
    check_digest(digest)?;
    require_dir(root)?;
    let directory = root.join("assets");
    require_dir(&directory)?;
    let mut temp = tempfile::NamedTempFile::new_in(&directory)?;
    copy_verified(open()?, temp.as_file_mut(), digest, size)?;
    temp.as_file().sync_all()?;
    let target = directory.join(digest);
    match temp.persist_noclobber(&target) {
        Ok(_) => (),
        Err(error) if error.error.kind() == io::ErrorKind::AlreadyExists => {
            copy_verified(open_regular(&target)?, io::sink(), digest, size)?;
        }
        Err(error) => return Err(error.error.into()),
    }
    sync_dir(&directory)
}
