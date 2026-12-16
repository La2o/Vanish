//! Local snapshots. Content hashes and file names are private metadata.
use crate::{Entry, Inventory, Issue, Progress, Source, scan};
use rusqlite::{Connection, OptionalExtension, params};
use serde::{Deserialize, Serialize};
use std::{
    collections::{HashMap, HashSet},
    path::{Path, PathBuf},
    sync::atomic::{AtomicBool, Ordering},
    time::{SystemTime, UNIX_EPOCH},
};

type Result<T> = std::result::Result<T, String>;
fn err(e: impl ToString) -> String {
    e.to_string()
}

#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct Snapshot {
    pub id: i64,
    pub time: u64,
    pub sources: Vec<Source>,
    pub skipped: usize,
    pub reused: usize,
    pub bytes_read: u64,
    pub full: bool,
}
#[derive(Serialize, Deserialize)]
struct Extra {
    directories: Vec<(usize, String)>,
    issues: Vec<Issue>,
}
#[derive(Serialize)]
pub struct Change {
    pub path: String,
    pub kind: &'static str,
    pub bytes: u64,
}
#[derive(Default, Serialize)]
pub struct Diff {
    pub added: usize,
    pub changed: usize,
    pub removed: usize,
    pub lost_copy: usize,
    pub unchanged: usize,
    pub uncertain: bool,
    pub total: usize,
    pub rows: Vec<Change>,
}

pub struct Catalog {
    db: Connection,
    dir: PathBuf,
}
impl Catalog {
    pub fn local() -> Result<Self> {
        let root = std::env::var_os(if cfg!(windows) {
            "LOCALAPPDATA"
        } else {
            "HOME"
        })
        .ok_or("Local app storage unavailable.")?;
        Self::open(&PathBuf::from(root).join("Vanish/History"))
    }
    pub fn open(dir: &Path) -> Result<Self> {
        let dir = std::path::absolute(dir).map_err(err)?;
        scan::local(&dir)?;
        std::fs::create_dir_all(&dir).map_err(err)?;
        let dir = scan::validate(&[dir])?.remove(0);
        let file = dir.join("catalog.sqlite3");
        if std::fs::symlink_metadata(&file).is_ok_and(|m| scan::excluded(&m)) {
            return Err("Invalid history path.".into());
        }
        let db = Connection::open(&file).map_err(err)?;
        db.execute_batch("PRAGMA foreign_keys=ON; PRAGMA trusted_schema=OFF; PRAGMA secure_delete=ON;
            CREATE TABLE IF NOT EXISTS snapshots(id INTEGER PRIMARY KEY AUTOINCREMENT, summary TEXT NOT NULL, extra TEXT NOT NULL);
            CREATE TABLE IF NOT EXISTS versions(id INTEGER PRIMARY KEY, path TEXT NOT NULL, size INTEGER NOT NULL,
              hash BLOB NOT NULL, stamp BLOB NOT NULL, UNIQUE(path,size,hash,stamp));
            CREATE TABLE IF NOT EXISTS members(snap INTEGER NOT NULL REFERENCES snapshots(id) ON DELETE CASCADE,
              source INTEGER NOT NULL, version INTEGER NOT NULL REFERENCES versions(id), PRIMARY KEY(snap,version)) WITHOUT ROWID;").map_err(err)?;
        Ok(Self { db, dir })
    }
    pub fn list(&self) -> Result<Vec<Snapshot>> {
        let mut stmt = self
            .db
            .prepare("SELECT summary FROM snapshots ORDER BY id DESC")
            .map_err(err)?;
        let rows = stmt.query_map([], |r| r.get::<_, String>(0)).map_err(err)?;
        rows.map(|raw| serde_json::from_str(&raw.map_err(err)?).map_err(err))
            .collect()
    }
    fn visit(
        &self,
        id: i64,
        source: Option<usize>,
        mut f: impl FnMut(Entry) -> Result<()>,
    ) -> Result<()> {
        let mut stmt=self.db.prepare("SELECT m.source,v.path,v.size,v.hash,v.stamp FROM members m JOIN versions v ON v.id=m.version WHERE m.snap=?1 AND (?2 IS NULL OR m.source=?2)").map_err(err)?;
        let mut rows = stmt
            .query(params![id, source.map(|v| v as i64)])
            .map_err(err)?;
        while let Some(row) = rows.next().map_err(err)? {
            let hash: [u8; 32] = row.get(3).map_err(err)?;
            let stamp: Vec<u8> = row.get(4).map_err(err)?;
            f(Entry {
                source: usize::try_from(row.get::<_, i64>(0).map_err(err)?).map_err(err)?,
                path: row.get(1).map_err(err)?,
                bytes: u64::try_from(row.get::<_, i64>(2).map_err(err)?).map_err(err)?,
                hash: hash.into(),
                stamp: stamp.try_into().ok(),
            })?;
        }
        Ok(())
    }
    pub fn load(&self, id: i64) -> Result<Inventory> {
        let (raw, extra): (String, String) = self
            .db
            .query_row(
                "SELECT summary,extra FROM snapshots WHERE id=?",
                [id],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )
            .optional()
            .map_err(err)?
            .ok_or("Snapshot no longer exists.")?;
        let snapshot: Snapshot = serde_json::from_str(&raw).map_err(err)?;
        let extra: Extra = serde_json::from_str(&extra).map_err(err)?;
        let mut data = Inventory {
            sources: snapshot.sources.clone(),
            historical: true,
            skipped: snapshot.skipped,
            snapshot: Some(snapshot),
            directories: extra.directories,
            issues: extra.issues,
            ..Default::default()
        };
        self.visit(id, None, |entry| {
            if entry.source >= data.sources.len() {
                return Err("Invalid snapshot source.".into());
            }
            data.entries.push(entry);
            Ok(())
        })?;
        data.entries
            .sort_by(|a, b| b.bytes.cmp(&a.bytes).then_with(|| a.path.cmp(&b.path)));
        Ok(data)
    }
    pub fn remove(&mut self, id: i64) -> Result<()> {
        let tx = self.db.transaction().map_err(err)?;
        if tx
            .execute("DELETE FROM snapshots WHERE id=?", [id])
            .map_err(err)?
            == 0
        {
            return Err("Snapshot no longer exists.".into());
        }
        tx.execute(
            "DELETE FROM versions WHERE id NOT IN (SELECT version FROM members)",
            [],
        )
        .map_err(err)?;
        tx.commit().map_err(err)
    }
    pub fn record(
        &mut self,
        roots: &[PathBuf],
        full: bool,
        cancel: &AtomicBool,
        mut update: impl FnMut(&Progress),
    ) -> Result<Inventory> {
        let mut cache = scan::Cache::new();
        let paths = scan::validate(roots)?;
        let check = || {
            if cancel.load(Ordering::Relaxed) {
                Err("Scan cancelled.".to_string())
            } else {
                Ok(())
            }
        };
        if !full {
            let mut pending: HashSet<_> = paths.iter().map(|p| scan::display(p)).collect();
            for snapshot in self.list()? {
                check()?;
                for (index, source) in snapshot.sources.iter().enumerate() {
                    if pending.remove(&source.path) {
                        self.visit(snapshot.id, Some(index), |e| {
                            check()?;
                            if let Some(stamp) = e.stamp {
                                cache.insert(e.path, (e.bytes, stamp, e.hash));
                            }
                            Ok(())
                        })?;
                    }
                }
                if pending.is_empty() {
                    break;
                }
            }
        }
        let mut stats = Progress::default();
        let mut data = scan::run(
            &paths,
            cancel,
            |p| {
                stats = p.clone();
                update(p)
            },
            scan::Options {
                cache: Some(cache),
                blocks: false,
                exclude: Some(self.dir.clone()),
            },
        )?;
        check()?;
        let tx = self.db.transaction().map_err(err)?;
        let extra = Extra {
            directories: std::mem::take(&mut data.directories),
            issues: std::mem::take(&mut data.issues),
        };
        tx.execute(
            "INSERT INTO snapshots(summary,extra) VALUES ('',?)",
            [serde_json::to_string(&extra).map_err(err)?],
        )
        .map_err(err)?;
        data.directories = extra.directories;
        data.issues = extra.issues;
        let id = tx.last_insert_rowid();
        let summary = Snapshot {
            id,
            time: SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .map_err(err)?
                .as_millis() as u64,
            sources: data.sources.clone(),
            skipped: data.skipped,
            reused: stats.reused,
            bytes_read: stats.bytes,
            full,
        };
        tx.execute(
            "UPDATE snapshots SET summary=? WHERE id=?",
            params![serde_json::to_string(&summary).map_err(err)?, id],
        )
        .map_err(err)?;
        {
            let mut add=tx.prepare("INSERT INTO versions(path,size,hash,stamp) VALUES(?,?,?,?) ON CONFLICT DO NOTHING").map_err(err)?;
            let mut link=tx.prepare("INSERT INTO members(snap,source,version) SELECT ?1,?2,id FROM versions WHERE path=?3 AND size=?4 AND hash=?5 AND stamp=?6").map_err(err)?;
            for e in &data.entries {
                check()?;
                let stamp = e.stamp.as_ref().map_or(&[][..], |v| v.as_slice());
                add.execute(params![e.path, e.bytes as i64, e.hash.as_bytes(), stamp])
                    .map_err(err)?;
                if link
                    .execute(params![
                        id,
                        e.source as i64,
                        e.path,
                        e.bytes as i64,
                        e.hash.as_bytes(),
                        stamp
                    ])
                    .map_err(err)?
                    != 1
                {
                    return Err("Could not record file.".into());
                }
            }
        }
        check()?;
        tx.commit().map_err(err)?;
        data.snapshot = Some(summary);
        Ok(data)
    }
    pub fn diff(&self, old: i64, new: i64, offset: usize, limit: usize) -> Result<Diff> {
        let a = self.load(old)?;
        let b = self.load(new)?;
        let roots = |data: &Inventory| {
            data.sources
                .iter()
                .map(|s| s.path.clone())
                .collect::<HashSet<_>>()
        };
        if roots(&a) != roots(&b) {
            return Err("Choose snapshots of the same folders.".into());
        }
        let mut before: HashMap<_, _> = a.entries.iter().map(|e| (&e.path, e)).collect();
        let many = |data: &Inventory| {
            let mut first = HashMap::new();
            let mut multi = HashSet::new();
            for e in &data.entries {
                if let Some(disk) = data.sources[e.source].disk
                    && first.insert(e.hash, disk).is_some_and(|d| d != disk)
                {
                    multi.insert(e.hash);
                }
            }
            multi
        };
        let prev = many(&a);
        let now = many(&b);
        let mut diff = Diff {
            uncertain: a.skipped + b.skipped > 0
                || a.sources.iter().chain(&b.sources).any(|s| s.disk.is_none()),
            ..Default::default()
        };
        let mut append = |kind, e: &Entry| {
            if diff.total >= offset && diff.rows.len() < limit {
                diff.rows.push(Change {
                    kind,
                    path: e.path.clone(),
                    bytes: e.bytes,
                })
            }
            diff.total += 1;
        };
        for e in &b.entries {
            match before.remove(&e.path) {
                None => {
                    diff.added += 1;
                    append("Added", e);
                }
                Some(other) if other.hash != e.hash => {
                    diff.changed += 1;
                    append("Modified", e);
                }
                Some(_) if prev.contains(&e.hash) && !now.contains(&e.hash) => {
                    diff.lost_copy += 1;
                    append("Lost a spare copy", e);
                }
                Some(_) => diff.unchanged += 1,
            }
        }
        for e in &a.entries {
            if before.contains_key(&e.path) {
                diff.removed += 1;
                append("No longer seen", e)
            }
        }
        Ok(diff)
    }
}
