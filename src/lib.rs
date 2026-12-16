//! Vanish was created by La2o. Local file inventory, loss analysis and recovery.
#[cfg(windows)]
mod disk;
#[cfg(windows)]
pub mod ghost;
pub mod history;
pub mod planner;
pub mod recovery;
mod scan;
pub use scan::{Progress, scan};
use serde::Serialize;
use std::collections::{HashMap, HashSet};

#[derive(Serialize, serde::Deserialize, Clone, Debug)]
pub struct Source {
    pub path: String,
    pub disk: Option<u32>,
    pub files: usize,
    pub bytes: u64,
}
#[derive(Serialize, serde::Deserialize, Clone, Debug)]
pub struct Issue {
    pub path: String,
    pub reason: String,
}
#[derive(Default, Serialize, Debug)]
pub struct Inventory {
    pub snapshot: Option<history::Snapshot>,
    pub historical: bool,
    pub sources: Vec<Source>,
    pub skipped: usize,
    pub issues: Vec<Issue>,
    #[serde(skip)]
    entries: Vec<Entry>,
    #[serde(skip)]
    directories: Vec<(usize, String)>,
    #[serde(skip)]
    blocks: HashMap<blake3::Hash, Vec<blake3::Hash>>,
    #[serde(skip)]
    sample: bool,
}
#[derive(Debug)]
struct Entry {
    stamp: Option<[u8; 32]>,
    path: String,
    source: usize,
    bytes: u64,
    hash: blake3::Hash,
}

#[derive(Clone, Copy, Debug, serde::Deserialize, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Mode {
    Disk,
    Folder,
}

#[derive(Default, Serialize, Debug)]
pub struct Summary {
    pub affected: usize,
    pub bytes: u64,
    pub unmatched: usize,
    pub unmatched_bytes: u64,
    pub unique_missing_bytes: u64,
    pub lost_sources: Vec<usize>,
    pub uncertain: usize,
}
#[derive(Serialize, Debug)]
pub struct Row<'a> {
    pub path: &'a str,
    pub bytes: u64,
    pub matching_path: Option<&'a str>,
}
#[derive(Serialize, Debug)]
pub struct Report<'a> {
    pub summary: Summary,
    pub rows: Vec<Row<'a>>,
    pub total: usize,
}
#[derive(serde::Deserialize, Default)]
pub struct Filter {
    pub query: String,
    pub matched: Option<bool>,
    pub offset: usize,
    pub limit: Option<usize>,
}

impl Inventory {
    fn add(&mut self, source: usize, path: String, bytes: u64, hash: blake3::Hash) {
        self.sources[source].files += 1;
        self.sources[source].bytes += bytes;
        self.entries.push(Entry {
            stamp: None,
            source,
            path,
            bytes,
            hash,
        });
    }

    pub fn simulate(
        &self,
        target: usize,
        mode: Mode,
        filter: &Filter,
    ) -> Result<Report<'_>, String> {
        let selected = self.sources.get(target).ok_or("Select a source first.")?;
        let mut summary = Summary::default();
        let mut surviving = HashMap::new();
        let mut lost = vec![false; self.sources.len()];
        for (i, source) in self.sources.iter().enumerate() {
            lost[i] = match mode {
                Mode::Folder => target == i,
                Mode::Disk => {
                    Some(
                        selected
                            .disk
                            .ok_or("Disk identity unavailable. Use folder mode.")?,
                    ) == source.disk
                }
            };
            if lost[i] {
                summary.lost_sources.push(i)
            } else if matches!(mode, Mode::Disk) && source.disk.is_none() {
                summary.uncertain += 1
            }
        }
        for e in &self.entries {
            if !lost[e.source]
                && (matches!(mode, Mode::Folder) || self.sources[e.source].disk.is_some())
            {
                surviving.entry(e.hash).or_insert(e.path.as_str());
            }
        }
        let query = filter.query.to_lowercase();
        let mut rows = Vec::new();
        let mut total = 0;
        let mut missing = HashSet::new();
        for e in self.entries.iter().filter(|e| lost[e.source]) {
            summary.affected += 1;
            summary.bytes += e.bytes;
            let matching_path = surviving.get(&e.hash).copied();
            if matching_path.is_none() {
                summary.unmatched += 1;
                summary.unmatched_bytes += e.bytes;
                if missing.insert(e.hash) {
                    summary.unique_missing_bytes += e.bytes;
                }
            }
            if filter.matched.is_some_and(|m| m != matching_path.is_some())
                || (!query.is_empty() && !e.path.to_lowercase().contains(&query))
            {
                continue;
            }
            if total >= filter.offset && rows.len() < filter.limit.unwrap_or(usize::MAX) {
                rows.push(Row {
                    path: &e.path,
                    bytes: e.bytes,
                    matching_path,
                });
            }
            total += 1;
        }
        Ok(Report {
            summary,
            rows,
            total,
        })
    }

    pub fn demo() -> Self {
        let mut data = Self {
            sample: true,
            ..Default::default()
        };
        for (i, path) in [r"C:\Users\Alex\Pictures", r"D:\Studio", r"E:\Backup"]
            .iter()
            .enumerate()
        {
            data.sources.push(Source {
                path: path.to_string(),
                disk: Some(i as u32),
                files: 0,
                bytes: 0,
            });
        }
        let files = [
            ("Iceland\\North coast.tif", 124, 5),
            ("Iceland\\Glacier.mov", 2410, 7),
            ("Family\\Summer 2025.mp4", 1480, 1),
            ("Film\\Contact sheet.pdf", 18, 3),
            ("Film\\Roll 04.dng", 54, 1),
            ("Family\\Album.psd", 302, 5),
            ("Family\\Birthday.jpg", 8, 1),
            ("Iceland\\Sunrise.raw", 48, 7),
            ("Launch\\Teaser.mp4", 3500, 6),
            ("Sessions\\Mix.wav", 640, 2),
            ("Studio\\Brand.svg", 1, 3),
            ("Archive\\Project notes.txt", 1, 4),
            ("Archive\\Highlights.mp4", 860, 4),
            ("Sessions\\Interview.wav", 512, 6),
        ];
        for (name, mb, mask) in files {
            for i in 0..3 {
                if mask & (1 << i) != 0 {
                    let path = format!("{}\\{name}", data.sources[i].path);
                    data.add(i, path, mb * 1_000_000, blake3::hash(name.as_bytes()));
                }
            }
        }
        data
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn partitions_and_unknown_disks_never_inflate_coverage() {
        let mut data = Inventory::demo();
        data.sources[1].disk = Some(0);
        data.sources[2].disk = None;
        let result = data.simulate(0, Mode::Disk, &Filter::default()).unwrap();
        assert_eq!(result.summary.lost_sources, vec![0, 1]);
        assert_eq!(result.summary.uncertain, 1);
        assert_eq!(result.summary.affected, result.summary.unmatched);
        assert!(result.summary.unique_missing_bytes < result.summary.bytes);
        assert!(data.simulate(2, Mode::Disk, &Filter::default()).is_err());
    }
    #[test]
    fn filtering_preserves_totals() {
        let data = Inventory::demo();
        let filter = Filter {
            query: "FAMILY".into(),
            matched: Some(false),
            offset: 1,
            limit: Some(1),
        };
        let report = data.simulate(0, Mode::Folder, &filter).unwrap();
        assert_eq!(report.total, 2);
        assert_eq!(report.rows.len(), 1);
        assert_eq!(report.summary.affected, 9);
    }
}
