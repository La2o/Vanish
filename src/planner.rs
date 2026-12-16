//! A read-only proposal. Destinations are selected from the folders included in the scan.
use crate::Inventory;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashMap, HashSet};

#[derive(Deserialize, Serialize, Debug, Clone)]
pub struct Settings {
    pub copies: usize,
    pub reserve: u64,
    pub priority: Vec<u8>, // 0 = count existing copies only, 1 = normal, 2 = first
    pub destinations: Vec<bool>,
}
#[derive(Serialize, Debug)]
pub struct Budget {
    pub source: usize,
    pub disk: u32,
    pub free: u64,
    pub assigned: u64,
    pub files: usize,
}
#[derive(Serialize, Debug)]
pub struct Action {
    pub path: String,
    pub bytes: u64,
    pub copies: usize,
    pub priority: u8,
    pub destination: Option<usize>,
    pub reason: &'static str,
}
#[derive(Serialize, Debug, Default)]
pub struct Proposal {
    pub sources: Vec<String>,
    pub sample: bool,
    pub unique: usize,
    pub covered: usize,
    pub bytes: u64,
    pub needed: u64,
    pub assigned: usize,
    pub missing: usize,
    pub unresolved: usize,
    pub budgets: Vec<Budget>,
    pub warnings: Vec<String>,
    pub actions: Vec<Action>,
}
impl Proposal {
    fn checklist(&self, settings: &Settings, out: &mut impl std::io::Write) -> std::io::Result<()> {
        writeln!(out, "Vanish backup checklist")?;
        if self.sample {
            writeln!(out, "Example only. These are sample files.")?;
        }
        writeln!(
            out,
            "Aim for {} copies on separate drives, including the original.",
            settings.copies
        )?;
        writeln!(
            out,
            "{} of {} files already meet this goal.",
            self.covered, self.unique
        )?;
        writeln!(
            out,
            "{} suggested copies. {} still need a place to go.",
            self.assigned, self.missing
        )?;
        writeln!(
            out,
            "\nNo files were copied. Use File Explorer to copy each file to the folder shown."
        )?;
        writeln!(
            out,
            "Keep the originals. If a name is already taken, keep both files. Scan again when done."
        )?;
        for warning in &self.warnings {
            writeln!(out, "\n{warning}")?;
        }
        for item in &self.actions {
            if let Some(dest) = item.destination {
                writeln!(
                    out,
                    "\n[ ] Copy: {}\n    To folder: {}",
                    item.path, self.sources[dest]
                )?;
            } else {
                writeln!(
                    out,
                    "\n[!] Still needs a copy: {}\n    {}",
                    item.path, item.reason
                )?;
            }
        }
        Ok(())
    }

    pub fn export(&self, settings: &Settings, path: &std::path::Path) -> Result<(), String> {
        #[derive(Serialize)]
        struct Export<'a> {
            settings: &'a Settings,
            plan: &'a Proposal,
        }
        let path = crate::recovery::local_target(path)?;
        let mut tmp =
            tempfile::NamedTempFile::new_in(path.parent().unwrap()).map_err(|e| e.to_string())?;
        {
            use std::io::Write;
            let mut writer = std::io::BufWriter::new(&mut tmp);
            if path
                .extension()
                .is_some_and(|ext| ext.eq_ignore_ascii_case("txt"))
            {
                self.checklist(settings, &mut writer)
                    .map_err(|e| e.to_string())?;
            } else {
                serde_json::to_writer_pretty(
                    &mut writer,
                    &Export {
                        settings,
                        plan: self,
                    },
                )
                .map_err(|e| e.to_string())?;
            }
            writer.flush().map_err(|e| e.to_string())?;
        }
        tmp.as_file().sync_all().map_err(|e| e.to_string())?;
        tmp.persist_noclobber(path).map_err(|e| e.to_string())?;
        Ok(())
    }
}
struct Group<'a> {
    path: &'a str,
    bytes: u64,
    priority: u8,
    disks: HashSet<u32>,
    unknown: bool,
}
#[cfg(windows)]
fn available(path: &str, disk: u32) -> Option<u64> {
    use std::{os::windows::ffi::OsStrExt, path::PathBuf};
    use windows_sys::Win32::Storage::FileSystem::GetDiskFreeSpaceExW;
    let root = crate::scan::validate(&[PathBuf::from(path)])
        .ok()?
        .remove(0);
    if crate::disk::identify(&root) != Some(disk) {
        return None;
    }
    let buf: Vec<u16> = root.as_os_str().encode_wide().chain([0]).collect();
    let mut bytes = 0;
    // SAFETY: the path is nul-terminated and the caller's output is live for the call.
    (unsafe {
        GetDiskFreeSpaceExW(
            buf.as_ptr(),
            &mut bytes,
            std::ptr::null_mut(),
            std::ptr::null_mut(),
        )
    } != 0)
        .then_some(bytes)
}
#[cfg(not(windows))]
fn available(_: &str, _: u32) -> Option<u64> {
    None
}

impl Inventory {
    pub fn backup_plan(&self, settings: &Settings) -> Result<Proposal, String> {
        if self.historical {
            return Err("Rescan these folders before planning a backup.".into());
        }
        let space = self
            .sources
            .iter()
            .enumerate()
            .map(|(i, s)| {
                if self.sample {
                    Some([8, 16, 32][i] * 1024u64.pow(3))
                } else {
                    s.disk.and_then(|id| available(&s.path, id))
                }
            })
            .collect::<Vec<_>>();
        self.allocate(settings, &space)
    }
    fn allocate(&self, s: &Settings, space: &[Option<u64>]) -> Result<Proposal, String> {
        if !(2..=3).contains(&s.copies)
            || s.priority.len() != self.sources.len()
            || s.destinations.len() != self.sources.len()
            || s.priority.iter().any(|&v| v > 2)
            || !s.priority.iter().any(|&v| v > 0)
        {
            return Err("Choose two or three copies and at least one folder to protect.".into());
        }
        let mut plan = Proposal {
            sample: self.sample,
            sources: self.sources.iter().map(|s| s.path.clone()).collect(),
            ..Default::default()
        };
        if self.skipped > 0 {
            plan.warnings.push(format!(
                "{} skipped entries are outside this plan.",
                self.skipped
            ))
        }
        if let Some(snap) = &self.snapshot
            && snap.reused > 0
        {
            plan.warnings.push(format!(
                "{} files looked unchanged and were not read again. For extra certainty, check every file in More options.",
                snap.reused
            ))
        }
        let mut disks = BTreeMap::new();
        let mut ids = Vec::new();
        for (i, src) in self.sources.iter().enumerate() {
            let disk = src.disk.filter(|_| space[i].is_some());
            ids.push(disk);
            let (Some(disk), Some(free)) = (disk, space[i]) else {
                plan.warnings.push(format!(
                    "Cannot verify the disk for {}. Its copies are not counted.",
                    src.path
                ));
                continue;
            };
            if s.destinations[i] {
                // Only one budget per device, even if multiple roots share a partition.
                let current = disks.entry(disk).or_insert(Budget {
                    source: i,
                    disk,
                    free,
                    assigned: 0,
                    files: 0,
                });
                if free > current.free {
                    current.source = i;
                    current.free = free;
                }
            }
        }
        plan.budgets = disks.into_values().collect();
        let mut groups = HashMap::new();
        for e in &self.entries {
            let priority = s.priority[e.source];
            let g = groups.entry(e.hash).or_insert_with(|| Group {
                path: &e.path,
                priority,
                bytes: e.bytes,
                disks: HashSet::new(),
                unknown: false,
            });
            if priority > g.priority {
                g.priority = priority;
                g.path = &e.path;
            }
            if let Some(id) = ids[e.source] {
                g.disks.insert(id);
            } else {
                g.unknown = true
            }
        }
        let mut groups = groups
            .into_values()
            .filter(|g| g.priority > 0)
            .collect::<Vec<_>>();
        plan.unique = groups.len();
        plan.covered = groups.iter().filter(|g| g.disks.len() >= s.copies).count();
        // Give every group a second disk before filling third copies. At each pass
        // prioritize explicit preferences, restricted placement and then large files.
        let candidates = |g: &Group| {
            plan.budgets
                .iter()
                .filter(|b| !g.disks.contains(&b.disk))
                .count()
        };
        groups.sort_by_cached_key(|g| {
            (
                std::cmp::Reverse(g.priority),
                candidates(g),
                std::cmp::Reverse(g.bytes),
                g.path.to_owned(),
            )
        });
        for round in 1..s.copies {
            for g in &mut groups {
                let initial = g.disks.len();
                if initial > round {
                    continue;
                }
                let mut reason = "Choose a different drive";
                let mut destination = None;
                if initial == 0 {
                    if round > 1 {
                        continue;
                    }
                    plan.unresolved += 1;
                    reason = "Source disk unknown";
                } else {
                    plan.needed = plan.needed.saturating_add(g.bytes);
                    if g.unknown {
                        reason = "Drive unavailable. Connect it and scan again.";
                        plan.unresolved += 1;
                    } else {
                        let mut best = None;
                        for (j, b) in plan.budgets.iter().enumerate() {
                            if g.disks.contains(&b.disk) {
                                continue;
                            }
                            reason = "Not enough free space";
                            if let Some(left) = b
                                .free
                                .checked_sub(s.reserve)
                                .and_then(|n| n.checked_sub(b.assigned))
                                .and_then(|n| n.checked_sub(g.bytes))
                                && best.is_none_or(|(min, _)| left < min)
                            {
                                best = Some((left, j));
                            }
                        }
                        if let Some((_, j)) = best {
                            let b = &mut plan.budgets[j];
                            b.assigned += g.bytes;
                            b.files += 1;
                            g.disks.insert(b.disk);
                            destination = Some(b.source);
                            plan.assigned += 1;
                            plan.bytes += g.bytes;
                            reason = "Copy";
                        }
                    }
                }
                if destination.is_none() {
                    plan.missing += 1
                }
                plan.actions.push(Action {
                    path: g.path.into(),
                    priority: g.priority,
                    bytes: g.bytes,
                    copies: initial,
                    destination,
                    reason,
                });
            }
        }
        Ok(plan)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Source;
    fn setup() -> (Inventory, Settings) {
        let mut data = Inventory::default();
        for disk in [Some(0), Some(0), Some(1), Some(2)] {
            data.sources.push(Source {
                path: format!("folder{}", data.sources.len()),
                disk,
                bytes: 0,
                files: 0,
            });
        }
        for (i, p, n, k) in [
            (0, "a", 7, 0),
            (1, "alias", 7, 0),
            (1, "b", 6, 1),
            (1, "c", 3, 2),
            (2, "other c", 3, 2),
        ] {
            data.add(i, p.into(), n, blake3::hash(&[k]));
        }
        (
            data,
            Settings {
                copies: 2,
                reserve: 2,
                priority: vec![1, 2, 1, 1],
                destinations: vec![true; 4],
            },
        )
    }
    #[test]
    fn saved_checklist_explains_copies_and_shortfalls() {
        let (data, s) = setup();
        let plan = data
            .allocate(&s, &[Some(99), Some(99), Some(9), Some(1)])
            .unwrap();
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("My plan.txt");
        plan.export(&s, &path).unwrap();
        let text = std::fs::read_to_string(&path).unwrap();
        assert!(text.contains("No files were copied"));
        assert!(text.contains("[ ] Copy: alias\n    To folder: folder2"));
        assert!(text.contains("[!] Still needs a copy: b\n    Not enough free space"));
        assert!(plan.export(&s, &path).is_err());
    }
    #[test]
    fn duplicate_content_and_partitions_count_once() {
        let (data, s) = setup();
        let plan = data
            .allocate(&s, &[Some(99), Some(99), Some(9), Some(8)])
            .unwrap();
        assert_eq!((plan.unique, plan.covered, plan.budgets.len()), (3, 1, 3));
        assert_eq!((plan.assigned, plan.bytes, plan.missing), (2, 13, 0));
        assert_eq!(plan.actions[0].destination, Some(2));
        assert_eq!(plan.actions[1].destination, Some(3));
    }
    #[test]
    fn honors_priority_reserve_and_shortfall() {
        let (data, mut s) = setup();
        s.priority[1] = 1;
        s.priority[0] = 2;
        s.copies = 3;
        let p = data
            .allocate(&s, &[Some(100), Some(100), Some(10), Some(1)])
            .unwrap();
        assert_eq!(p.actions[0].path, "a");
        assert_eq!((p.needed, p.assigned, p.missing), (29, 1, 4));
        assert!(
            p.actions
                .iter()
                .all(|a| a.destination.is_none_or(|d| d == 2))
        );
    }
    #[test]
    fn unknown_disks_never_create_false_coverage() {
        let (data, s) = setup();
        let p = data
            .allocate(&s, &[None, None, Some(100), Some(100)])
            .unwrap();
        assert_eq!(p.covered, 0);
        assert_eq!(p.assigned, 0);
        assert!(p.unresolved > 0);
    }
}
