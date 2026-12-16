use std::{
    fs::OpenOptions,
    os::windows::{fs::OpenOptionsExt, io::AsRawHandle},
    path::Path,
};
use windows_sys::Win32::{
    Storage::FileSystem::*,
    System::{IO::DeviceIoControl, Ioctl::*},
};

// Only count simple volumes backed by one Windows disk. Unknown mappings
// stay usable for folder comparison, never as evidence of an independent disk.
pub fn identify(path: &Path) -> Option<u32> {
    let prefix = match path.components().next()? {
        std::path::Component::Prefix(p) => p.kind(),
        _ => return None,
    };
    let letter = match prefix {
        std::path::Prefix::Disk(d) | std::path::Prefix::VerbatimDisk(d) => char::from(d),
        _ => return None,
    };
    let volume = OpenOptions::new()
        .read(true)
        .access_mode(0)
        .share_mode(FILE_SHARE_READ | FILE_SHARE_WRITE | FILE_SHARE_DELETE)
        .open(format!(r"\\.\{letter}:"))
        .ok()?;
    let mut out = VOLUME_DISK_EXTENTS::default();
    let mut n = 0;
    // SAFETY: the volume handle lives through this synchronous query and the
    // output buffer holds one extent. Multiple extents are rejected.
    let ok = unsafe {
        DeviceIoControl(
            volume.as_raw_handle(),
            IOCTL_VOLUME_GET_VOLUME_DISK_EXTENTS,
            std::ptr::null(),
            0,
            (&raw mut out).cast(),
            size_of_val(&out) as u32,
            &mut n,
            std::ptr::null_mut(),
        )
    };
    if ok == 0 || out.NumberOfDiskExtents != 1 || n < size_of_val(&out) as u32 {
        return None;
    }
    let number = out.Extents[0].DiskNumber;
    let disk = OpenOptions::new()
        .read(true)
        .access_mode(0)
        .share_mode(FILE_SHARE_READ | FILE_SHARE_WRITE)
        .open(format!(r"\\.\PhysicalDrive{number}"))
        .ok()?;
    let query = STORAGE_PROPERTY_QUERY {
        PropertyId: StorageDeviceProperty,
        QueryType: PropertyStandardQuery,
        ..Default::default()
    };
    let mut desc = STORAGE_DEVICE_DESCRIPTOR::default();
    // SAFETY: both typed structures are valid for the exact sizes supplied.
    let ok = unsafe {
        DeviceIoControl(
            disk.as_raw_handle(),
            IOCTL_STORAGE_QUERY_PROPERTY,
            (&raw const query).cast(),
            size_of_val(&query) as u32,
            (&raw mut desc).cast(),
            size_of_val(&desc) as u32,
            &mut n,
            std::ptr::null_mut(),
        )
    };
    let simple = [
        BusTypeAta,
        BusTypeSata,
        BusTypeNvme,
        BusTypeUsb,
        BusTypeSd,
        BusTypeMmc,
        BusTypeSas,
        BusTypeUfs,
    ];
    (ok != 0 && n >= 36 && simple.contains(&desc.BusType)).then_some(number)
}
