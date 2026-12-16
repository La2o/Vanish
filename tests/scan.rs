use std::{fs, path::PathBuf, sync::atomic::AtomicBool};
use vanish::{Filter, Mode, scan};

#[test]
fn renamed_files_wrong_contents_and_same_disk() {
    let temp = tempfile::tempdir().unwrap();
    let [a, b] = ["lost", "remaining"].map(|name| temp.path().join(name));
    fs::create_dir_all(a.join("nested")).unwrap();
    fs::create_dir(&b).unwrap();
    fs::write(a.join("nested").join("日本.txt"), b"abc").unwrap();
    fs::write(b.join("different.name"), b"abc").unwrap();
    fs::write(a.join("id"), b"data").unwrap();
    fs::write(b.join("id"), b"fake").unwrap();
    fs::write(a.join("second"), b"data").unwrap();
    fs::write(a.join("empty"), []).unwrap();
    let data = scan(&[a.clone(), b.clone()], &AtomicBool::new(false), |_| {}).unwrap();
    assert_eq!(data.skipped, 0);
    let r = data.simulate(0, Mode::Folder, &Filter::default()).unwrap();
    assert_eq!(r.summary.affected, 4);
    assert_eq!(r.summary.unmatched, 3);
    assert_eq!(r.summary.unmatched_bytes, 8);
    assert_eq!(r.summary.unique_missing_bytes, 4);
    assert_eq!(
        r.rows.iter().find_map(|e| e.matching_path),
        b.join("different.name").to_str()
    );
    assert_eq!(fs::read(a.join("id")).unwrap(), b"data");
    assert_eq!(fs::read_dir(&b).unwrap().count(), 2);
    if data.sources[0].disk.is_some() {
        let r = data.simulate(0, Mode::Disk, &Filter::default()).unwrap();
        assert_eq!(r.summary.unmatched, 6);
    }
}
#[test]
fn rejects_invalid_roots_and_cancellation() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().to_owned();
    let child = root.join("sub");
    fs::create_dir(&child).unwrap();
    let run = |paths: &[PathBuf], cancel| scan(paths, &AtomicBool::new(cancel), |_| {});
    assert!(run(&[], false).is_err());
    assert!(run(&[child.clone(), root.clone()], false).is_err());
    assert!(run(&[root.clone(), root.clone()], false).is_err());
    assert!(run(&[root], true).unwrap_err().contains("cancelled"));
    assert!(run(&[child.join("missing")], false).is_err());
}
#[test]
fn same_content_across_a_buffer_boundary() {
    let dir = tempfile::tempdir().unwrap();
    let roots = ["a", "b"].map(|n| dir.path().join(n));
    for r in &roots {
        fs::create_dir(r).unwrap();
        fs::write(r.join("large"), vec![13; 1024 * 1024 + 1]).unwrap();
    }
    let mut total = 0;
    let data = scan(&roots, &AtomicBool::new(false), |p| total = p.bytes).unwrap();
    assert_eq!(total, 2097154);
    assert_eq!(
        data.simulate(0, Mode::Folder, &Filter::default())
            .unwrap()
            .summary
            .unmatched,
        0
    );
}
