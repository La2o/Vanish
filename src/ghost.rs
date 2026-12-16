//! An NTFS placeholder tree. Data requests are served exclusively from local scan results.
use crate::{
    recovery::Plan,
    scan::{self, BLOCK},
};
use std::{
    collections::HashMap,
    ffi::OsStr,
    fs::{self, File},
    io,
    mem::{offset_of, size_of},
    os::windows::{ffi::OsStrExt, fs::OpenOptionsExt, io::AsRawHandle},
    path::{Path, PathBuf},
    sync::{Arc, LazyLock, Mutex},
};
use windows_sys::Win32::{
    Foundation::STATUS_CLOUD_FILE_UNSUCCESSFUL,
    Storage::{CloudFilters::*, FileSystem::*},
};
static SESSIONS: LazyLock<Mutex<HashMap<i64, Arc<Plan>>>> = LazyLock::new(Default::default);

fn wide(p: impl AsRef<OsStr>) -> Vec<u16> {
    p.as_ref().encode_wide().chain([0]).collect()
}
fn check(code: i32, stage: &str) -> Result<(), String> {
    if code < 0 {
        Err(format!(
            "Ghost Drive {stage} failed (0x{code:08X}). Windows requires local NTFS storage and the Cloud Files filter."
        ))
    } else {
        Ok(())
    }
}
fn transfer(info: &CF_CALLBACK_INFO, offset: i64, length: i64, buf: Option<&[u8]>) -> bool {
    let op = CF_OPERATION_INFO {
        StructSize: size_of::<CF_OPERATION_INFO>() as u32,
        Type: CF_OPERATION_TYPE_TRANSFER_DATA,
        ConnectionKey: info.ConnectionKey,
        TransferKey: info.TransferKey,
        RequestKey: info.RequestKey,
        ..Default::default()
    };
    let data = CF_OPERATION_PARAMETERS_0_0 {
        Offset: offset,
        Length: length,
        Flags: 0,
        Buffer: buf.map_or(std::ptr::null(), |b| b.as_ptr().cast()),
        CompletionStatus: if buf.is_some() {
            0
        } else {
            STATUS_CLOUD_FILE_UNSUCCESSFUL
        },
    };
    let mut params = CF_OPERATION_PARAMETERS {
        ParamSize: (offset_of!(CF_OPERATION_PARAMETERS, Anonymous) + size_of_val(&data)) as u32,
        Anonymous: CF_OPERATION_PARAMETERS_0 { TransferData: data },
    };
    // SAFETY: CfExecute consumes the typed union and range synchronously.
    unsafe { CfExecute(&op, &mut params) >= 0 }
}
unsafe extern "system" fn fetch(
    info: *const CF_CALLBACK_INFO,
    params: *const CF_CALLBACK_PARAMETERS,
) {
    // SAFETY: registered exclusively as FETCH_DATA. Windows owns these for the duration of the callback.
    let (info, request) = unsafe { (&*info, (*params).Anonymous.FetchData) };
    let offset = request.RequiredFileOffset;
    let length = request.RequiredLength;
    let result = std::panic::catch_unwind(|| -> Option<()> {
        if info.FileIdentityLength != 8 || info.FileIdentity.is_null() || offset < 0 || length <= 0
        {
            return None;
        }
        // SAFETY: validated eight-byte file identity, potentially unaligned.
        let id = unsafe { info.FileIdentity.cast::<u64>().read_unaligned() } as usize;
        let plan = SESSIONS.lock().ok()?.get(&info.ConnectionKey)?.clone();
        let size = plan.length(id).ok()?;
        if size != info.FileSize as u64 || offset as u64 >= size {
            return None;
        }
        let end = (offset as u64).checked_add(length as u64)?.min(size);
        for i in (offset as u64 / BLOCK as u64)..end.div_ceil(BLOCK as u64) {
            let buf = plan.block(id, i).ok()?;
            if !transfer(
                info,
                (i * BLOCK as u64) as i64,
                buf.len() as i64,
                Some(&buf),
            ) {
                return None;
            }
        }
        Some(())
    });
    if !matches!(result, Ok(Some(()))) {
        transfer(info, offset, length, None);
    }
}
static CALLBACKS: [CF_CALLBACK_REGISTRATION; 2] = [
    CF_CALLBACK_REGISTRATION {
        Type: CF_CALLBACK_TYPE_FETCH_DATA,
        Callback: Some(fetch),
    },
    CF_CALLBACK_REGISTRATION {
        Type: CF_CALLBACK_TYPE_NONE,
        Callback: None,
    },
];

fn file_id(path: &Path) -> Option<(u32, u32, u32)> {
    let f = File::options()
        .read(true)
        .access_mode(0)
        .custom_flags(FILE_FLAG_OPEN_REPARSE_POINT)
        .open(path)
        .ok()?;
    let mut info = BY_HANDLE_FILE_INFORMATION::default();
    // SAFETY: a live handle with a full output structure.
    if unsafe { GetFileInformationByHandle(f.as_raw_handle(), &mut info) } == 0
        || info.nNumberOfLinks != 1
    {
        return None;
    }
    Some((
        info.dwVolumeSerialNumber,
        info.nFileIndexHigh,
        info.nFileIndexLow,
    ))
}

// Prevent saving unrelated work on the temporary drive. Set permissions only
// on new cache directory handles, never on the backing files or source folders.
fn seal_cache_dir(dir: &Path) -> Result<(), String> {
    use windows_sys::Win32::{
        Foundation::LocalFree,
        Security::{Authorization::*, *},
    };
    let handle = File::options()
        .read(true)
        .access_mode(WRITE_DAC | FILE_READ_ATTRIBUTES)
        .custom_flags(FILE_FLAG_BACKUP_SEMANTICS | FILE_FLAG_OPEN_REPARSE_POINT)
        .open(dir)
        .map_err(|e| e.to_string())?;
    let mut sd = std::ptr::null_mut();
    // Deny FILE_ADD_FILE and FILE_ADD_SUBDIRECTORY. Owner and system retain
    // the access needed for lazy reads and cleanup. No inherited changes.
    let policy = windows_sys::w!("D:P(D;;0x00000006;;;WD)(A;;FA;;;OW)(A;;FA;;;SY)");
    // SAFETY: valid constant descriptor, output owned until LocalFree.
    unsafe {
        if ConvertStringSecurityDescriptorToSecurityDescriptorW(
            policy,
            SDDL_REVISION_1,
            &mut sd,
            std::ptr::null_mut(),
        ) == 0
        {
            return Err(io::Error::last_os_error().to_string());
        }
        let ok = SetKernelObjectSecurity(handle.as_raw_handle(), DACL_SECURITY_INFORMATION, sd);
        let err = io::Error::last_os_error();
        LocalFree(sd);
        if ok == 0 {
            return Err(err.to_string());
        }
    }
    Ok(())
}
pub struct Drive {
    root: PathBuf,
    connection: Option<i64>,
    registered: bool,
    letter: Option<String>,
    dirs: Vec<PathBuf>,
    files: Vec<(PathBuf, (u32, u32, u32))>,
}
impl Drive {
    pub fn letter(&self) -> &str {
        self.letter.as_deref().unwrap_or("")
    }
    pub fn mount(plan: Arc<Plan>) -> Result<Self, String> {
        if !plan.items().any(|e| e.available) {
            return Err("No files are available.".into());
        }
        let temp = std::env::temp_dir();
        scan::validate(std::slice::from_ref(&temp))?;
        // Keep explicit ownership of individual cache entries. Never recursively delete a visible folder.
        let root = tempfile::Builder::new()
            .prefix("Vanish-Ghost-")
            .tempdir_in(temp)
            .map_err(|e| e.to_string())?
            .keep();
        let path = wide(&root);
        let mut drive = Self {
            root,
            registered: false,
            connection: None,
            letter: None,
            dirs: vec![],
            files: vec![],
        };
        let reg = CF_SYNC_REGISTRATION {
            StructSize: size_of::<CF_SYNC_REGISTRATION>() as u32,
            ProviderName: windows_sys::w!("Vanish"),
            ProviderVersion: windows_sys::w!("0.3.0"),
            ..Default::default()
        };
        let policies = CF_SYNC_POLICIES {
            StructSize: size_of::<CF_SYNC_POLICIES>() as u32,
            Hydration: CF_HYDRATION_POLICY {
                Primary: CF_HYDRATION_POLICY_PARTIAL,
                Modifier: 0,
            },
            Population: CF_POPULATION_POLICY {
                Primary: CF_POPULATION_POLICY_ALWAYS_FULL,
                Modifier: 0,
            },
            ..Default::default()
        };
        // SAFETY: all strings are nul-terminated, structures initialized and owned through these calls.
        check(
            unsafe { CfRegisterSyncRoot(path.as_ptr(), &reg, &policies, 0) },
            "registration",
        )?;
        drive.registered = true;
        let mut key = 0;
        check(
            unsafe {
                CfConnectSyncRoot(
                    path.as_ptr(),
                    CALLBACKS.as_ptr(),
                    std::ptr::null(),
                    0,
                    &mut key,
                )
            },
            "connection",
        )?;
        drive.connection = Some(key);
        SESSIONS.lock().unwrap().insert(key, plan.clone());
        for dir in plan.directories() {
            let p = drive.root.join(dir);
            fs::create_dir(&p).map_err(|e| format!("Creating projected folder {dir}: {e}"))?;
            drive.dirs.push(p);
        }
        for item in plan.items().filter(|e| e.available) {
            let target = drive.root.join(item.path);
            let dir = wide(target.parent().unwrap());
            let name = wide(target.file_name().unwrap());
            let identity = item.id as u64;
            let mut entry = CF_PLACEHOLDER_CREATE_INFO {
                RelativeFileName: name.as_ptr(),
                FsMetadata: CF_FS_METADATA {
                    BasicInfo: FILE_BASIC_INFO {
                        FileAttributes: FILE_ATTRIBUTE_READONLY
                            | FILE_ATTRIBUTE_NOT_CONTENT_INDEXED,
                        ..Default::default()
                    },
                    FileSize: item.bytes as i64,
                },
                FileIdentity: (&raw const identity).cast(),
                FileIdentityLength: 8,
                Flags: CF_PLACEHOLDER_CREATE_FLAG_MARK_IN_SYNC,
                ..Default::default()
            };
            // SAFETY: one placeholder, its buffers and ID live until CfCreatePlaceholders returns.
            check(
                unsafe {
                    CfCreatePlaceholders(dir.as_ptr(), &mut entry, 1, 0, std::ptr::null_mut())
                },
                "file creation",
            )?;
            check(entry.Result, "placeholder")?;
            drive.files.push((
                target.clone(),
                file_id(&target).ok_or("Could not identify cache file.")?,
            ));
        }
        for dir in drive.dirs.iter().rev() {
            seal_cache_dir(dir)?
        }
        seal_cache_dir(&drive.root)?;
        let mask = unsafe { GetLogicalDrives() };
        if mask == 0 {
            return Err(io::Error::last_os_error().to_string());
        }
        for c in (b'G'..=b'Z').rev() {
            if mask & (1 << (c - b'A')) != 0 {
                continue;
            }
            let letter = format!("{}:", c as char);
            let device = wide(&letter);
            let mut test = [0u16; 512];
            // Never intentionally shadow an assigned letter, including a disconnected mapping.
            if unsafe { QueryDosDeviceW(device.as_ptr(), test.as_mut_ptr(), 512) } != 0
                || io::Error::last_os_error().raw_os_error() != Some(2)
            {
                continue;
            }
            if unsafe { DefineDosDeviceW(0, device.as_ptr(), path.as_ptr()) } != 0 {
                drive.letter = Some(letter);
                return Ok(drive);
            }
        }
        Err("No free local drive letter from G to Z.".into())
    }
    pub fn unmount(&mut self) -> Result<(), String> {
        if self.root.as_os_str().is_empty() {
            return Ok(());
        }
        let path = wide(&self.root);
        if let Some(letter) = &self.letter {
            // SAFETY: remove only this exact mapping. Other DOS devices are never removed.
            if unsafe {
                DefineDosDeviceW(
                    DDD_REMOVE_DEFINITION | DDD_EXACT_MATCH_ON_REMOVE,
                    wide(letter).as_ptr(),
                    path.as_ptr(),
                )
            } == 0
            {
                return Err(format!(
                    "Cannot detach {letter} — {}",
                    io::Error::last_os_error()
                ));
            }
            self.letter = None;
        }
        if let Some(key) = self.connection {
            check(unsafe { CfDisconnectSyncRoot(key) }, "disconnect")?;
            self.connection = None;
            SESSIONS.lock().unwrap().remove(&key);
        }
        if self.registered {
            check(unsafe { CfUnregisterSyncRoot(path.as_ptr()) }, "unregister")?;
            self.registered = false;
        }
        // Windows drops unhydrated entries on unregister. Only remove remaining
        // read-only cache files if their identity still matches what we created.
        for (p, id) in &self.files {
            if scan::validate(&[p.parent().unwrap().to_owned()]).is_err() || file_id(p) != Some(*id)
            {
                continue;
            }
            if let Ok(m) = fs::symlink_metadata(p)
                && m.is_file()
                && !scan::excluded(&m)
                && m.permissions().readonly()
            {
                use std::os::windows::fs::MetadataExt;
                unsafe {
                    SetFileAttributesW(
                        wide(p).as_ptr(),
                        m.file_attributes() & !FILE_ATTRIBUTE_READONLY,
                    );
                }
                let _ = fs::remove_file(p);
            }
        }
        for d in self.dirs.iter().rev() {
            if scan::validate(std::slice::from_ref(d)).is_ok() {
                let _ = fs::remove_dir(d);
            }
        }
        let detached = std::mem::take(&mut self.root);
        if detached.exists() && fs::remove_dir(&detached).is_err() {
            return Err(format!(
                "Drive detached. Some cache files remain in {}",
                detached.display()
            ));
        }
        Ok(())
    }
}
impl Drop for Drive {
    fn drop(&mut self) {
        let _ = self.unmount();
    }
}
