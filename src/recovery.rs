//! Portable relative paths and checksums. Never use a manifest as a source of file handles.
use crate::{
    Inventory, Progress,
    scan::{self, BLOCK},
};
use serde::{Deserialize, Serialize};
use std::{
    collections::{HashMap, HashSet},
    fs::{self, File},
    io::{Read, Seek, SeekFrom, Write},
    path::{Path, PathBuf},
    sync::atomic::{AtomicBool, Ordering},
};
use tempfile::NamedTempFile;

const MAGIC: &[u8] = b"VANISH1\n";
const MAX_SIZE: u64 = 256 * 1024 * 1024;
type Result<T> = std::result::Result<T, String>;
fn err(e: impl ToString) -> String {
    e.to_string()
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Manifest {
    directories: Vec<String>,
    files: Vec<Record>,
    skipped_in_scan: usize,
}
#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Record {
    path: String,
    bytes: u64,
    hash: String,
}

fn safe_component(name: &str) -> bool {
    if name.is_empty()
        || name.ends_with(['.', ' '])
        || name.encode_utf16().count() > 255
        || name
            .chars()
            .any(|c| c.is_control() || r#"\/:*?"<>|"#.contains(c))
    {
        return false;
    }
    let stem = name
        .split('.')
        .next()
        .unwrap_or("")
        .trim_end()
        .to_uppercase();
    !matches!(
        stem.as_str(),
        "AUX" | "CON" | "PRN" | "NUL" | "CONIN$" | "CONOUT$" | "CLOCK$"
    ) && !["COM", "LPT"].iter().any(|p| {
        stem.strip_prefix(p)
            .is_some_and(|s| s.chars().count() == 1 && "0123456789¹²³".contains(s))
    })
}

impl Manifest {
    fn validate(&self) -> Result<()> {
        let mut dirs = HashSet::new();
        let mut seen = HashSet::new();
        let mut total = 0u64;
        for path in self
            .directories
            .iter()
            .chain(self.files.iter().map(|f| &f.path))
        {
            if path.len() > 8192
                || path.split('/').count() > 256
                || !path.split('/').all(safe_component)
                || !seen.insert(path.to_lowercase())
            {
                return Err(format!("Unsafe or duplicate inventory path: {path:.120}"));
            }
        }
        for path in &self.directories {
            dirs.insert(path.as_str());
        }
        for path in self
            .directories
            .iter()
            .chain(self.files.iter().map(|f| &f.path))
        {
            if path
                .rsplit_once('/')
                .is_some_and(|(parent, _)| !dirs.contains(parent))
            {
                return Err("Missing directory in inventory.".into());
            }
        }
        for r in &self.files {
            let hash = blake3::Hash::from_hex(&r.hash).map_err(err)?;
            if r.bytes > i64::MAX as u64 || (r.bytes == 0 && hash != blake3::hash(b"")) {
                return Err("Invalid file data.".into());
            }
            total = total.checked_add(r.bytes).ok_or("Inventory too large.")?;
        }
        Ok(())
    }
    fn load(path: &Path) -> Result<Self> {
        let path = local_target(path)?;
        let file = readable(&path)?;
        if file.metadata().map_err(err)?.len() > MAX_SIZE {
            return Err("Inventory exceeds 256 MiB.".into());
        }
        let mut bytes = Vec::new();
        file.take(MAX_SIZE + 1)
            .read_to_end(&mut bytes)
            .map_err(err)?;
        if bytes.len() as u64 > MAX_SIZE
            || bytes.len() < 73
            || !bytes.starts_with(MAGIC)
            || bytes[72] != b'\n'
            || blake3::hash(&bytes[73..]).to_hex().as_bytes() != &bytes[8..72]
        {
            return Err("Damaged or unsupported Vanish inventory.".into());
        }
        let mut m: Self = serde_json::from_slice(&bytes[73..]).map_err(err)?;
        m.validate()?;
        m.directories.sort();
        Ok(m)
    }
}

pub(crate) fn local_target(path: &Path) -> Result<PathBuf> {
    let abs = std::path::absolute(path).map_err(err)?;
    let name = abs
        .file_name()
        .and_then(|s| s.to_str())
        .filter(|s| safe_component(s))
        .ok_or("Invalid destination name.")?;
    let parent = abs.parent().ok_or("Choose a path inside a local folder.")?;
    Ok(scan::validate(&[parent.to_owned()])?[0].join(name))
}
fn readable(path: &Path) -> Result<File> {
    let m = fs::symlink_metadata(path).map_err(err)?;
    if !m.is_file() || scan::excluded(&m) {
        return Err("Link or non-local file rejected.".into());
    }
    let mut opts = File::options();
    opts.read(true);
    #[cfg(windows)]
    {
        use std::os::windows::fs::OpenOptionsExt;
        use windows_sys::Win32::Storage::FileSystem::*;
        opts.custom_flags(FILE_FLAG_OPEN_REPARSE_POINT)
            .share_mode(FILE_SHARE_READ);
    }
    let f = opts.open(path).map_err(err)?;
    if scan::excluded(&f.metadata().map_err(err)?) {
        return Err("File changed or became unavailable.".into());
    }
    Ok(f)
}

impl Inventory {
    fn manifest(&self, source: usize) -> Result<Manifest> {
        if self.sample {
            return Err("Scan real folders before saving an inventory.".into());
        }
        let base = &self.sources.get(source).ok_or("Unknown source.")?.path;
        let rel = |p: &str| -> Result<String> {
            let relative = Path::new(p).strip_prefix(base).map_err(err)?;
            Ok(relative
                .iter()
                .map(|part| part.to_string_lossy())
                .collect::<Vec<_>>()
                .join("/"))
        };
        let mut m = Manifest {
            directories: vec![],
            files: vec![],
            skipped_in_scan: self.skipped,
        };
        for (i, dir) in &self.directories {
            if *i == source {
                m.directories.push(rel(dir)?)
            }
        }
        for e in self.entries.iter().filter(|e| e.source == source) {
            m.files.push(Record {
                path: rel(&e.path)?,
                bytes: e.bytes,
                hash: e.hash.to_string(),
            });
        }
        m.validate()?;
        m.directories.sort();
        Ok(m)
    }
    pub fn save_inventory(&self, source: usize, path: &Path) -> Result<()> {
        let m = self.manifest(source)?;
        let bytes = serde_json::to_vec(&m).map_err(err)?;
        if bytes.len() as u64 + 73 > MAX_SIZE {
            return Err("Inventory too large. Scan smaller folders.".into());
        }
        let dest = local_target(path)?;
        let mut tmp = NamedTempFile::new_in(dest.parent().unwrap()).map_err(err)?;
        writeln!(tmp, "VANISH1\n{}", blake3::hash(&bytes)).map_err(err)?;
        tmp.write_all(&bytes).map_err(err)?;
        tmp.as_file().sync_all().map_err(err)?;
        tmp.persist_noclobber(dest).map_err(err)?;
        Ok(())
    }
}

struct Copies {
    paths: Vec<PathBuf>,
    blocks: Vec<blake3::Hash>,
}
pub struct Plan {
    manifest: Manifest,
    copies: HashMap<blake3::Hash, Copies>,
    hashes: Vec<blake3::Hash>,
    skipped: usize,
}
#[derive(Serialize)]
pub struct Item<'a> {
    pub id: usize,
    pub path: &'a str,
    pub bytes: u64,
    pub available: bool,
}
#[derive(Serialize)]
pub struct Page<'a> {
    pub count: usize,
    pub available: usize,
    pub bytes: u64,
    pub skipped: usize,
    pub original_skipped: usize,
    pub total: usize,
    pub rows: Vec<Item<'a>>,
}
#[derive(Serialize, Default, Debug)]
pub struct Outcome {
    pub restored: usize,
    pub bytes: u64,
    pub missing: usize,
    pub failed: usize,
    pub errors: Vec<String>,
    pub cancelled: bool,
    pub destination: String,
}
impl Plan {
    pub fn prepare(
        inventory: &Path,
        folders: &[PathBuf],
        cancel: &AtomicBool,
        update: impl FnMut(&Progress),
    ) -> Result<Self> {
        Self::match_folders(Manifest::load(inventory)?, folders, cancel, update)
    }
    pub fn from_scan(
        data: &Inventory,
        source: usize,
        folders: &[PathBuf],
        cancel: &AtomicBool,
        update: impl FnMut(&Progress),
    ) -> Result<Self> {
        Self::match_folders(data.manifest(source)?, folders, cancel, update)
    }
    fn match_folders(
        manifest: Manifest,
        folders: &[PathBuf],
        cancel: &AtomicBool,
        update: impl FnMut(&Progress),
    ) -> Result<Self> {
        let hashes = manifest
            .files
            .iter()
            .map(|r| blake3::Hash::from_hex(&r.hash).map_err(err))
            .collect::<Result<Vec<_>>>()?;
        let needed: HashSet<_> = hashes
            .iter()
            .copied()
            .zip(manifest.files.iter().map(|f| f.bytes))
            .collect();
        let mut data = scan::inventory(folders, cancel, update, true)?;
        let mut copies = HashMap::new();
        for entry in data.entries {
            if needed.contains(&(entry.hash, entry.bytes)) {
                copies
                    .entry(entry.hash)
                    .or_insert_with(|| Copies {
                        paths: Vec::new(),
                        blocks: data.blocks.remove(&entry.hash).unwrap_or_default(),
                    })
                    .paths
                    .push(entry.path.into());
            }
        }
        Ok(Self {
            manifest,
            copies,
            hashes,
            skipped: data.skipped,
        })
    }
    pub fn items(&self) -> impl Iterator<Item = Item<'_>> {
        self.manifest.files.iter().enumerate().map(|(id, f)| Item {
            id,
            path: &f.path,
            bytes: f.bytes,
            available: f.bytes == 0 || self.copies.contains_key(&self.hashes[id]),
        })
    }
    pub fn directories(&self) -> &[String] {
        &self.manifest.directories
    }
    pub fn page(&self, query: &str, missing_only: bool, offset: usize, limit: usize) -> Page<'_> {
        let mut p = Page {
            count: self.hashes.len(),
            available: 0,
            bytes: 0,
            skipped: self.skipped,
            original_skipped: self.manifest.skipped_in_scan,
            total: 0,
            rows: vec![],
        };
        let query = query.to_lowercase();
        for item in self.items() {
            if item.available {
                p.available += 1;
                p.bytes += item.bytes;
            }
            if (missing_only && item.available)
                || (!query.is_empty() && !item.path.to_lowercase().contains(&query))
            {
                continue;
            }
            if p.total >= offset && p.rows.len() < limit {
                p.rows.push(item);
            }
            p.total += 1;
        }
        p
    }
    pub(crate) fn length(&self, id: usize) -> Result<u64> {
        self.manifest
            .files
            .get(id)
            .map(|f| f.bytes)
            .ok_or("Unknown file.".into())
    }
    // Block hashes come from hashing a whole matching candidate during preparation.
    // A replaced or disconnected copy can never supply unverified bytes.
    pub fn block(&self, id: usize, index: u64) -> Result<Vec<u8>> {
        let size = self.length(id)?;
        let offset = index
            .checked_mul(BLOCK as u64)
            .filter(|&n| n < size)
            .ok_or("Invalid block.")?;
        let hash = self.hashes[id];
        let copies = self.copies.get(&hash).ok_or("File has no match.")?;
        let expected = if size <= BLOCK as u64 {
            hash
        } else {
            *copies
                .blocks
                .get(index as usize)
                .ok_or("Missing block index.")?
        };
        let mut buf = vec![0; (size - offset).min(BLOCK as u64) as usize];
        for p in &copies.paths {
            let Ok(path) = local_target(p) else { continue };
            let Ok(mut f) = readable(&path) else { continue };
            if f.metadata().is_ok_and(|m| m.len() == size)
                && f.seek(SeekFrom::Start(offset)).is_ok()
                && f.read_exact(&mut buf).is_ok()
                && blake3::hash(&buf) == expected
            {
                return Ok(buf);
            }
        }
        Err("All matching copies changed or became unavailable. Scan again.".into())
    }

    pub fn restore(
        &self,
        dest: &Path,
        only: Option<usize>,
        cancel: &AtomicBool,
        mut update: impl FnMut(&Progress),
    ) -> Result<Outcome> {
        if let Some(id) = only {
            self.length(id)?;
        }
        if cancel.load(Ordering::Relaxed) {
            return Err("Cancelled.".into());
        }
        let root = local_target(dest)?;
        fs::create_dir(&root).map_err(|e| format!("Choose a new recovery folder. {e}"))?;
        let mut out = Outcome {
            destination: scan::display(&root),
            ..Default::default()
        };
        let mut progress = Progress::default();
        for dir in self.directories() {
            if cancel.load(Ordering::Relaxed) {
                out.cancelled = true;
                return Ok(out);
            }
            if only.is_some_and(|id| !self.manifest.files[id].path.starts_with(&format!("{dir}/")))
            {
                continue;
            }
            fs::create_dir(local_target(&root.join(dir))?).map_err(err)?;
        }
        for item in self
            .items()
            .filter(|item| only.is_none_or(|id| item.id == id))
        {
            if cancel.load(Ordering::Relaxed) {
                out.cancelled = true;
                break;
            }
            if !item.available {
                out.missing += 1;
                continue;
            }
            let mut copy = || -> Result<()> {
                let path = local_target(&root.join(item.path))?;
                let mut tmp = NamedTempFile::new_in(path.parent().unwrap()).map_err(err)?;
                for block in 0..item.bytes.div_ceil(BLOCK as u64) {
                    if cancel.load(Ordering::Relaxed) {
                        return Err("Cancelled.".into());
                    }
                    let buf = self.block(item.id, block)?;
                    tmp.write_all(&buf).map_err(err)?;
                    progress.bytes += buf.len() as u64;
                    update(&progress);
                }
                tmp.as_file().sync_all().map_err(err)?;
                tmp.as_file_mut().rewind().map_err(err)?;
                let mut hash = blake3::Hasher::new();
                let mut buf = vec![0; BLOCK];
                loop {
                    if cancel.load(Ordering::Relaxed) {
                        return Err("Cancelled.".into());
                    }
                    let n = tmp.read(&mut buf).map_err(err)?;
                    if n == 0 {
                        break;
                    }
                    hash.update(&buf[..n]);
                }
                if hash.finalize() != self.hashes[item.id] {
                    return Err("Read-back verification failed.".into());
                }
                tmp.persist_noclobber(path).map_err(err)?;
                Ok(())
            };
            match copy() {
                Ok(()) => {
                    out.restored += 1;
                    out.bytes += item.bytes;
                    progress.files += 1;
                }
                Err(_) if cancel.load(Ordering::Relaxed) => {
                    out.cancelled = true;
                    break;
                }
                Err(e) => {
                    out.failed += 1;
                    if out.errors.len() < 100 {
                        out.errors.push(format!("{} — {e}", item.path));
                    }
                }
            }
        }
        Ok(out)
    }
}
