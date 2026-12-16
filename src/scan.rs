use crate::{Inventory, Issue, Source};
use std::{
    fs::{self, File, Metadata},
    io::{self, Read},
    path::{Path, PathBuf},
    sync::atomic::{AtomicBool, Ordering},
    time::{Duration, Instant},
};

#[derive(Default, serde::Serialize, Clone)]
pub struct Progress {
    pub files: usize,
    pub reused: usize,
    pub bytes: u64,
    pub skipped: usize,
}

pub(crate) fn excluded(m: &Metadata) -> bool {
    #[cfg(windows)]
    {
        use std::os::windows::fs::MetadataExt;
        use windows_sys::Win32::Storage::FileSystem::*;
        if m.file_attributes()
            & (FILE_ATTRIBUTE_REPARSE_POINT
                | FILE_ATTRIBUTE_OFFLINE
                | FILE_ATTRIBUTE_RECALL_ON_DATA_ACCESS
                | FILE_ATTRIBUTE_RECALL_ON_OPEN)
            != 0
        {
            return true;
        }
    }
    m.is_symlink() || (!m.is_file() && !m.is_dir())
}
pub(crate) fn display(p: &Path) -> String {
    let path = p.to_string_lossy();
    #[cfg(windows)]
    if let Some(normal) = path.strip_prefix(r"\\?\") {
        return normal.to_string();
    }
    path.into_owned()
}
fn key(p: &Path) -> PathBuf {
    if cfg!(windows) {
        PathBuf::from(display(p).to_lowercase())
    } else {
        p.to_owned()
    }
}
pub(crate) fn local(path: &Path) -> Result<(), String> {
    #[cfg(windows)]
    {
        use std::path::{Component, Prefix};
        use windows_sys::Win32::Storage::FileSystem::GetDriveTypeW;
        let err = "Use a local disk, not a network path or device.".to_string();
        let Some(Component::Prefix(p)) = path.components().next() else {
            return Err(err);
        };
        let (Prefix::VerbatimDisk(d) | Prefix::Disk(d)) = p.kind() else {
            return Err(err);
        };
        let root = [d as u16, 58, 92, 0];
        // SAFETY: root is a nul-terminated drive root. Reject remote and unknown types.
        if !matches!(unsafe { GetDriveTypeW(root.as_ptr()) }, 2 | 3 | 5 | 6) {
            return Err(err);
        }
    }
    #[cfg(not(windows))]
    let _ = path;
    Ok(())
}
pub(crate) fn validate(roots: &[PathBuf]) -> Result<Vec<PathBuf>, String> {
    if roots.is_empty() {
        return Err("Choose at least one folder.".into());
    }
    let mut paths = Vec::new();
    let mut keys: Vec<PathBuf> = Vec::new();
    for input in roots {
        let absolute = std::path::absolute(input).map_err(|e| e.to_string())?;
        local(&absolute)?;
        for ancestor in absolute.ancestors().filter(|a| a.has_root()) {
            let m = fs::symlink_metadata(ancestor)
                .map_err(|e| format!("{} — {e}", display(ancestor)))?;
            if !m.is_dir() || excluded(&m) {
                return Err(format!(
                    "Choose a local folder without links or placeholders — {}",
                    display(ancestor)
                ));
            }
        }
        let root = input.canonicalize().map_err(|e| e.to_string())?;
        #[cfg(windows)]
        if !matches!(root.components().next(),Some(std::path::Component::Prefix(p)) if matches!(p.kind(),std::path::Prefix::VerbatimDisk(_)|std::path::Prefix::Disk(_)))
        {
            return Err("Only local drive paths are supported.".into());
        }
        let k = key(&root);
        if keys
            .iter()
            .any(|other| k.starts_with(other) || other.starts_with(&k))
        {
            return Err(format!(
                "Folders must be separate. {} overlaps another selection.",
                display(&root)
            ));
        }
        keys.push(k);
        paths.push(root);
    }
    Ok(paths)
}
fn skip(data: &mut Inventory, path: &Path, why: impl ToString) {
    data.skipped += 1;
    if data.issues.len() < 100 {
        data.issues.push(Issue {
            path: display(path),
            reason: why.to_string(),
        })
    }
}
fn same(a: &Metadata, b: &Metadata) -> bool {
    !excluded(b)
        && b.is_file()
        && a.len() == b.len()
        && a.modified().is_ok()
        && a.modified().ok() == b.modified().ok()
}
#[cfg(windows)]
fn identity(f: &File) -> Option<[u8; 32]> {
    use std::os::windows::io::AsRawHandle;
    use windows_sys::Win32::Storage::FileSystem::*;
    let mut id = FILE_ID_INFO::default();
    let mut times = FILE_BASIC_INFO::default();
    // SAFETY: both output buffers match the requested class and f remains open.
    unsafe {
        if GetFileInformationByHandleEx(
            f.as_raw_handle(),
            FileIdInfo,
            (&raw mut id).cast(),
            size_of_val(&id) as u32,
        ) == 0
            || GetFileInformationByHandleEx(
                f.as_raw_handle(),
                FileBasicInfo,
                (&raw mut times).cast(),
                size_of_val(&times) as u32,
            ) == 0
        {
            return None;
        }
    }
    if id.FileId.Identifier == [0; 16] || times.ChangeTime <= 0 || times.LastWriteTime <= 0 {
        return None;
    }
    let mut h = blake3::Hasher::new();
    h.update(&id.VolumeSerialNumber.to_le_bytes())
        .update(&id.FileId.Identifier);
    for n in [times.CreationTime, times.ChangeTime, times.LastWriteTime] {
        h.update(&n.to_le_bytes());
    }
    Some(*h.finalize().as_bytes())
}
#[cfg(unix)]
fn identity(f: &File) -> Option<[u8; 32]> {
    use std::os::unix::fs::MetadataExt;
    let m = f.metadata().ok()?;
    let mut h = blake3::Hasher::new();
    for n in [
        m.dev(),
        m.ino(),
        m.ctime() as u64,
        m.ctime_nsec() as u64,
        m.mtime() as u64,
        m.mtime_nsec() as u64,
    ] {
        h.update(&n.to_le_bytes());
    }
    Some(*h.finalize().as_bytes())
}
#[cfg(not(any(windows, unix)))]
fn identity(_: &File) -> Option<[u8; 32]> {
    None
}
pub(crate) type Cache = std::collections::HashMap<String, (u64, [u8; 32], blake3::Hash)>;
pub(crate) struct Options {
    pub blocks: bool,
    pub cache: Option<Cache>,
    pub exclude: Option<PathBuf>,
}
struct FileHash {
    hash: blake3::Hash,
    stamp: Option<[u8; 32]>,
    reused: bool,
}
fn hash_file(
    path: &Path,
    meta: &Metadata,
    buffer: &mut [u8],
    blocks: &mut Option<Vec<blake3::Hash>>,
    cache: Option<&Cache>,
    mut tick: impl FnMut(u64) -> bool,
) -> io::Result<FileHash> {
    let mut options = File::options();
    options.read(true);
    #[cfg(windows)]
    {
        use std::os::windows::fs::OpenOptionsExt;
        use windows_sys::Win32::Storage::FileSystem::*;
        options.custom_flags(FILE_FLAG_OPEN_REPARSE_POINT | FILE_FLAG_SEQUENTIAL_SCAN);
        if cache.is_some() {
            options.share_mode(FILE_SHARE_READ);
        }
    }
    let mut file = options.open(path)?;
    if !same(meta, &file.metadata()?) {
        return Err(io::Error::other("Changed before reading"));
    }
    let stamp = cache.and_then(|_| identity(&file));
    if let (Some(stamp), Some(cache)) = (stamp, cache)
        && let Some((len, old, hash)) = cache.get(&display(path))
        && *len == meta.len()
        && *old == stamp
        && same(meta, &fs::symlink_metadata(path)?)
        && identity(&file) == Some(stamp)
    {
        return Ok(FileHash {
            hash: *hash,
            stamp: Some(stamp),
            reused: true,
        });
    }
    let mut hasher = blake3::Hasher::new();
    let mut bytes = 0;
    while bytes < meta.len() {
        let n = (meta.len() - bytes).min(buffer.len() as u64) as usize;
        file.read_exact(&mut buffer[..n])?;
        if let Some(v) = blocks
            && meta.len() > buffer.len() as u64
        {
            v.push(blake3::hash(&buffer[..n]))
        }
        bytes += n as u64;
        if !tick(n as u64) {
            return Err(io::Error::other("Cancelled"));
        }
        hasher.update(&buffer[..n]);
    }
    if bytes != meta.len()
        || (stamp.is_some() && stamp != identity(&file))
        || !same(meta, &file.metadata()?)
        || !same(meta, &fs::symlink_metadata(path)?)
    {
        return Err(io::Error::other("Changed while reading"));
    }
    Ok(FileHash {
        hash: hasher.finalize(),
        stamp,
        reused: false,
    })
}

pub fn scan(
    roots: &[PathBuf],
    cancel: &AtomicBool,
    update: impl FnMut(&Progress),
) -> Result<Inventory, String> {
    inventory(roots, cancel, update, false)
}
pub(crate) const BLOCK: usize = 1024 * 1024;
pub(crate) fn inventory(
    roots: &[PathBuf],
    cancel: &AtomicBool,
    update: impl FnMut(&Progress),
    index_blocks: bool,
) -> Result<Inventory, String> {
    run(
        roots,
        cancel,
        update,
        Options {
            blocks: index_blocks,
            cache: None,
            exclude: None,
        },
    )
}
pub(crate) fn run(
    roots: &[PathBuf],
    cancel: &AtomicBool,
    mut update: impl FnMut(&Progress),
    options: Options,
) -> Result<Inventory, String> {
    let roots = validate(roots)?;
    if let Some(path) = &options.exclude
        && roots.iter().any(|p| key(p).starts_with(key(path)))
    {
        return Err("Select folders outside Vanish's history directory.".into());
    }
    let mut data = Inventory::default();
    let mut buffer = vec![0; BLOCK];
    let mut progress = Progress::default();
    let mut last = Instant::now();
    let check = || {
        if cancel.load(Ordering::Relaxed) {
            Err("Scan cancelled.".to_string())
        } else {
            Ok(())
        }
    };
    for (idx, root) in roots.into_iter().enumerate() {
        #[cfg(windows)]
        let disk = crate::disk::identify(&root);
        #[cfg(not(windows))]
        let disk = None;
        data.sources.push(Source {
            path: display(&root),
            disk,
            files: 0,
            bytes: 0,
        });
        let mut stack = vec![root.clone()];
        while let Some(dir) = stack.pop() {
            check()?;
            if !fs::symlink_metadata(&dir).is_ok_and(|m| m.is_dir() && !excluded(&m)) {
                skip(&mut data, &dir, "Directory changed or unavailable");
                continue;
            }
            let entries = match fs::read_dir(&dir) {
                Ok(list) => list,
                Err(e) => {
                    skip(&mut data, &dir, e);
                    continue;
                }
            };
            for entry in entries {
                check()?;
                let path = match entry {
                    Ok(e) => e.path(),
                    Err(e) => {
                        skip(&mut data, &dir, e);
                        continue;
                    }
                };
                let meta = match fs::symlink_metadata(&path) {
                    Ok(m) => m,
                    Err(e) => {
                        skip(&mut data, &path, e);
                        continue;
                    }
                };
                if excluded(&meta) || path.to_str().is_none() {
                    skip(
                        &mut data,
                        &path,
                        "Link, placeholder, special file or unsupported path",
                    );
                    continue;
                }
                if meta.is_dir() {
                    if options
                        .exclude
                        .as_ref()
                        .is_some_and(|skip| key(skip) == key(&path))
                    {
                        continue;
                    }
                    data.directories.push((idx, display(&path)));
                    stack.push(path);
                    continue;
                }
                progress.skipped = data.skipped;
                if last.elapsed() >= Duration::from_millis(125) {
                    update(&progress);
                    last = Instant::now()
                }
                let mut blocks = options.blocks.then(Vec::new);
                let result = hash_file(
                    &path,
                    &meta,
                    &mut buffer,
                    &mut blocks,
                    options.cache.as_ref(),
                    |bytes| {
                        progress.bytes += bytes;
                        if last.elapsed() >= Duration::from_millis(125) {
                            update(&progress);
                            last = Instant::now()
                        }
                        !cancel.load(Ordering::Relaxed)
                    },
                );
                check()?;
                match result {
                    Ok(FileHash {
                        hash,
                        stamp,
                        reused,
                    }) => {
                        if let Some(list) = blocks
                            && !list.is_empty()
                        {
                            data.blocks.insert(hash, list);
                        }
                        data.add(idx, display(&path), meta.len(), hash);
                        data.entries.last_mut().unwrap().stamp = stamp;
                        progress.reused += usize::from(reused);
                        progress.files += 1
                    }
                    Err(e) => skip(&mut data, &path, e),
                }
            }
        }
        #[cfg(windows)]
        if disk.is_some() && crate::disk::identify(&root) != disk {
            return Err(
                "Disk mapping changed during scan. Reconnect the drives and try again.".into(),
            );
        }
    }
    check()?;
    progress.skipped = data.skipped;
    update(&progress);
    data.entries
        .sort_by(|a, b| b.bytes.cmp(&a.bytes).then_with(|| a.path.cmp(&b.path)));
    Ok(data)
}
