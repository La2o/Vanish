use std::{
    fs,
    sync::atomic::{AtomicBool, Ordering},
};
use vanish::history::Catalog;
static RUN: AtomicBool = AtomicBool::new(false);

#[test]
fn reusable_after_restart_and_recovery_export() {
    let t = tempfile::tempdir().unwrap();
    let a = t.path().join("src");
    let db = t.path().join("history");
    fs::create_dir_all(a.join("empty")).unwrap();
    for (name, bytes) in [("a", "alpha"), ("b", "bravo"), ("c", "cat")] {
        fs::write(a.join(name), bytes).unwrap();
    }
    let roots = [a.clone()];
    let snap = Catalog::open(&db)
        .unwrap()
        .record(&roots, false, &RUN, |_| {})
        .unwrap()
        .snapshot
        .unwrap();
    assert_eq!((snap.reused, snap.bytes_read), (0, 13));
    let mut c = Catalog::open(&db).unwrap();
    let next = c
        .record(&roots, false, &RUN, |_| {})
        .unwrap()
        .snapshot
        .unwrap();
    assert_eq!((next.reused, next.bytes_read), (3, 0));
    let mtime = fs::metadata(a.join("a")).unwrap().modified().unwrap();
    std::thread::sleep(std::time::Duration::from_millis(20));
    fs::write(a.join("a"), "xxxxx").unwrap();
    fs::File::options()
        .write(true)
        .open(a.join("a"))
        .unwrap()
        .set_modified(mtime)
        .unwrap();
    fs::rename(a.join("c"), a.join("d")).unwrap();
    let after = c
        .record(&roots, false, &RUN, |_| {})
        .unwrap()
        .snapshot
        .unwrap();
    assert_eq!((after.reused, after.bytes_read), (1, 8));
    let delta = c.diff(snap.id, after.id, 0, 1).unwrap();
    assert_eq!(
        (
            delta.added,
            delta.changed,
            delta.removed,
            delta.unchanged,
            delta.total,
            delta.rows.len()
        ),
        (1, 1, 1, 1, 3, 1)
    );
    let full = c
        .record(&roots, true, &RUN, |_| {})
        .unwrap()
        .snapshot
        .unwrap();
    assert_eq!((full.reused, full.bytes_read), (0, 13));
    assert_eq!(c.list().unwrap().len(), 4);
    c.remove(next.id).unwrap();
    assert!(c.load(next.id).is_err());
    let map = t.path().join("old.vanish");
    let old = c.load(snap.id).unwrap();
    assert!(old.historical);
    old.save_inventory(0, &map).unwrap();
    let plan = vanish::recovery::Plan::prepare(&map, &roots, &RUN, |_| {}).unwrap();
    assert_eq!(plan.page("", false, 0, 10).available, 2);
    let direct = vanish::recovery::Plan::from_scan(&old, 0, &roots, &RUN, |_| {}).unwrap();
    assert_eq!(direct.page("", false, 0, 10).available, 2);
    assert_eq!(direct.directories(), plan.directories());
    assert!(plan.directories().iter().any(|s| s == "empty"));
}
#[test]
fn cancellation_exclusion_and_scope() {
    let t = tempfile::tempdir().unwrap();
    let mut db = Catalog::open(&t.path().join("db")).unwrap();
    let roots = [t.path().to_owned()];
    let child = t.path().join("nested");
    fs::create_dir(&child).unwrap();
    fs::write(child.join("file"), b"one").unwrap();
    let first = db.record(&roots, false, &RUN, |_| {}).unwrap();
    assert_eq!(first.sources[0].files, 1);
    let cancel = AtomicBool::new(false);
    assert!(
        db.record(&roots, false, &cancel, |_| cancel
            .store(true, Ordering::Relaxed))
            .is_err()
    );
    assert_eq!(db.list().unwrap().len(), 1);
    let other = db.record(&[child], false, &RUN, |_| {}).unwrap();
    assert!(
        db.diff(
            first.snapshot.unwrap().id,
            other.snapshot.unwrap().id,
            0,
            10
        )
        .is_err()
    );
    assert!(
        db.record(&[t.path().join("db")], false, &RUN, |_| {})
            .is_err()
    );
}
