use std::{
    fs,
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
};
use vanish::{recovery::Plan, scan};
static FLAG: AtomicBool = AtomicBool::new(false);
const RUN: &AtomicBool = &FLAG;
fn fixture() -> (tempfile::TempDir, Arc<Plan>, Vec<u8>) {
    let temp = tempfile::tempdir().unwrap();
    let base = temp.path();
    let src = base.join("source");
    let dest = base.join("survivors");
    let map = base.join("original.vanish");
    let bytes: Vec<u8> = (0..2_200_123).map(|x| (x % 251) as u8).collect();
    fs::create_dir_all(src.join("Trip/Empty")).unwrap();
    fs::create_dir(&dest).unwrap();
    fs::write(src.join("Trip/video.bin"), &bytes).unwrap();
    fs::write(src.join("notes.txt"), "Hello").unwrap();
    fs::write(src.join("empty.txt"), []).unwrap();
    fs::write(src.join("lost.txt"), "lost").unwrap();
    let data = scan(std::slice::from_ref(&src), RUN, |_| {}).unwrap();
    data.save_inventory(0, &map).unwrap();
    assert!(data.save_inventory(0, &map).is_err());
    fs::rename(&src, base.join("offline")).unwrap();
    fs::write(dest.join("renamed"), &bytes).unwrap();
    fs::write(dest.join("a"), "Hello").unwrap();
    fs::write(dest.join("b"), "Hello").unwrap();
    fs::write(dest.join("lost.txt"), "fake").unwrap();
    let plan = Plan::prepare(&map, &[dest], RUN, |_| {}).unwrap();
    (temp, Arc::new(plan), bytes)
}

#[test]
fn actual_recovery_without_original() {
    let (temp, plan, bytes) = fixture();
    let base = temp.path();
    fs::write(base.join("survivors/a"), "wrong").unwrap();
    let out = base.join("result");
    let report = plan.restore(&out, None, RUN, |_| {}).unwrap();
    assert_eq!((report.restored, report.missing, report.failed), (3, 1, 0));
    assert!(out.join("Trip/Empty").is_dir());
    assert_eq!(fs::read(out.join("Trip/video.bin")).unwrap(), bytes);
    assert_eq!(fs::read(out.join("notes.txt")).unwrap(), b"Hello");
    assert!(!out.join("lost.txt").exists());
    assert!(plan.restore(&out, None, RUN, |_| {}).is_err());
    assert_eq!(plan.page("", true, 0, 20).rows[0].path, "lost.txt");
}
#[test]
fn changed_copy_and_cancel_never_publish_partial_files() {
    let (temp, plan, mut bytes) = fixture();
    let base = temp.path();
    let cancel = AtomicBool::new(false);
    let r = plan
        .restore(&base.join("partial"), Some(0), &cancel, |_| {
            cancel.store(true, Ordering::Relaxed)
        })
        .unwrap();
    assert!(r.cancelled);
    assert!(!base.join("partial/Trip/video.bin").exists());
    bytes[1_048_577] ^= 1;
    fs::write(base.join("survivors/renamed"), &bytes).unwrap();
    assert!(plan.block(0, 1).is_err());
    let r = plan
        .restore(&base.join("failed"), Some(0), RUN, |_| {})
        .unwrap();
    assert_eq!(r.failed, 1);
    assert_eq!(fs::read_dir(base.join("failed/Trip")).unwrap().count(), 0);
}
#[test]
fn reject_bad_inventories() {
    let (temp, _, _) = fixture();
    let file = temp.path().join("original.vanish");
    let bad = |bytes: Vec<u8>| {
        fs::write(&file, bytes).unwrap();
        assert!(Plan::prepare(&file, &[temp.path().join("survivors")], RUN, |_| {}).is_err());
    };
    let valid = fs::read_to_string(&file).unwrap();
    bad(valid.replace("notes", "other").into_bytes());
    for name in [
        "../escape",
        "c:/other",
        "/absolute",
        "AUX.txt",
        "alt:stream",
        r"dir\\file",
        "x.",
        "LOST.TXT",
        "x//file",
    ] {
        let payload = valid[73..].replace("notes.txt", name);
        bad(format!("VANISH1\n{}\n{payload}", blake3::hash(payload.as_bytes())).into_bytes())
    }
}
#[cfg(windows)]
#[test]
#[ignore = "creates and removes a temporary local Windows drive letter"]
fn mount_rejects_new_content_and_drops_unopened_files() {
    let (temp, plan, mut bytes) = fixture();
    let drive = vanish::ghost::Drive::mount(plan).unwrap();
    let path = std::path::PathBuf::from(format!("{}\\", drive.letter()));
    bytes[0] ^= 1;
    fs::write(temp.path().join("survivors/renamed"), &bytes).unwrap();
    assert!(fs::read(path.join("Trip/video.bin")).is_err());
    drop(drive);
    assert!(!path.exists());
}
#[cfg(windows)]
#[test]
#[ignore = "creates and removes a temporary local Windows drive letter"]
fn mount_read_and_unmount() {
    use std::io::{Read, Seek, SeekFrom};
    let (temp, plan, bytes) = fixture();
    let mut drive = vanish::ghost::Drive::mount(plan).unwrap();
    let path = std::path::PathBuf::from(format!("{}\\", drive.letter()));
    println!("Mounted {}", path.display());
    assert!(path.join("Trip/Empty").is_dir());
    assert!(!path.join("lost.txt").exists());
    assert!(fs::File::create_new(path.join("added.txt")).is_err());
    assert!(fs::create_dir(path.join("Trip/new")).is_err());
    assert!(
        fs::OpenOptions::new()
            .write(true)
            .open(path.join("notes.txt"))
            .is_err()
    );
    assert_eq!(fs::read(path.join("notes.txt")).unwrap(), b"Hello");
    let mut f = fs::File::open(path.join("Trip/video.bin")).unwrap();
    f.seek(SeekFrom::Start(1_048_570)).unwrap();
    let mut buf = [0u8; 32];
    f.read_exact(&mut buf).unwrap();
    assert_eq!(&buf[..], &bytes[1_048_570..1_048_602]);
    drop(f);
    assert_eq!(fs::read(path.join("Trip/video.bin")).unwrap(), bytes);
    assert_eq!(fs::read(path.join("empty.txt")).unwrap().len(), 0);
    drive.unmount().unwrap();
    assert!(!path.exists());
    assert_eq!(
        fs::read(temp.path().join("survivors/renamed")).unwrap(),
        bytes
    );
}
