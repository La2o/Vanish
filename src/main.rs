#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use std::{
    path::PathBuf,
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, Ordering},
    },
};
use tauri::Manager;
use vanish::recovery::{Outcome, Plan};
use vanish::{Filter, Inventory, Mode, Progress};
use vanish::{
    history::{Catalog, Diff, Snapshot},
    planner::{Proposal, Settings},
};

#[derive(Default)]
struct Session {
    data: Mutex<Inventory>,
    proposal: Mutex<Option<(Settings, Proposal)>>,
    progress: Mutex<Progress>,
    cancel: AtomicBool,
    running: AtomicBool,
    recovery: Mutex<Option<Arc<Plan>>>,
    #[cfg(windows)]
    drive: Mutex<Option<vanish::ghost::Drive>>,
}
type Shared = Arc<Session>;
impl Session {
    fn plan(&self) -> Result<Arc<Plan>, String> {
        self.recovery
            .lock()
            .unwrap()
            .clone()
            .ok_or("Open an inventory and scan surviving folders.".into())
    }
    #[cfg(windows)]
    fn detach(&self) -> Result<(), String> {
        let mut drive = self.drive.lock().unwrap();
        if let Some(d) = drive.as_mut() {
            let result = d.unmount();
            if d.letter().is_empty() {
                *drive = None;
            }
            result?;
        }
        *drive = None;
        Ok(())
    }
    #[cfg(not(windows))]
    fn detach(&self) -> Result<(), String> {
        Ok(())
    }
}
async fn work<T: Send + 'static>(
    state: &Shared,
    job: impl FnOnce(Shared) -> Result<T, String> + Send + 'static,
) -> Result<T, String> {
    if state.running.swap(true, Ordering::AcqRel) {
        return Err("Another task is in progress.".into());
    }
    state.cancel.store(false, Ordering::Relaxed);
    *state.progress.lock().unwrap() = Progress::default();
    let session = state.clone();
    let result = tauri::async_runtime::spawn_blocking(move || job(session)).await;
    state.running.store(false, Ordering::Release);
    result.map_err(|e| e.to_string())?
}
#[tauri::command]
async fn save_map(
    source: usize,
    state: tauri::State<'_, Shared>,
) -> Result<Option<String>, String> {
    let Some(file) = rfd::AsyncFileDialog::new()
        .set_title("Save this file list on another drive")
        .add_filter("Vanish file list", &["vanish"])
        .set_file_name("My files.vanish")
        .save_file()
        .await
    else {
        return Ok(None);
    };
    let path = file.path().to_owned();
    work(state.inner(), move |s| {
        s.data.lock().unwrap().save_inventory(source, &path)?;
        Ok(Some(path.display().to_string()))
    })
    .await
}
#[tauri::command]
async fn choose_map() -> Option<PathBuf> {
    rfd::AsyncFileDialog::new()
        .add_filter("Vanish inventory", &["vanish"])
        .pick_file()
        .await
        .map(|p| p.path().to_owned())
}
#[tauri::command]
async fn prepare(
    path: Option<PathBuf>,
    snapshot: Option<i64>,
    source: Option<usize>,
    roots: Vec<PathBuf>,
    state: tauri::State<'_, Shared>,
) -> Result<(), String> {
    work(state.inner(), move |s| {
        s.detach()?;
        let update = |p: &Progress| *s.progress.lock().unwrap() = p.clone();
        let plan = match (path, snapshot, source) {
            (Some(path), None, None) => Plan::prepare(&path, &roots, &s.cancel, update)?,
            (None, Some(id), Some(index)) => Plan::from_scan(
                &Catalog::local()?.load(id)?,
                index,
                &roots,
                &s.cancel,
                update,
            )?,
            _ => return Err("Choose a past scan or a .vanish file first.".into()),
        };
        *s.recovery.lock().unwrap() = Some(Arc::new(plan));
        Ok(())
    })
    .await
}
#[tauri::command]
async fn review(
    query: String,
    missing: bool,
    offset: usize,
    state: tauri::State<'_, Shared>,
) -> Result<serde_json::Value, String> {
    let plan = state.plan()?;
    tauri::async_runtime::spawn_blocking(move || {
        serde_json::to_value(plan.page(&query, missing, offset, 60)).map_err(|e| e.to_string())
    })
    .await
    .map_err(|e| e.to_string())?
}
#[tauri::command]
async fn restore(
    only: Option<usize>,
    state: tauri::State<'_, Shared>,
) -> Result<Option<Outcome>, String> {
    let Some(parent) = rfd::AsyncFileDialog::new()
        .set_title("Choose where to create a new Vanish Recovery folder")
        .pick_folder()
        .await
    else {
        return Ok(None);
    };
    let parent = parent.path().to_owned();
    work(state.inner(), move |s| {
        let plan = s.plan()?;
        let dest = (1..=10000)
            .map(|n| parent.join(format!("Vanish Recovery {n}")))
            .find(|p| !p.exists())
            .ok_or("Choose another folder.")?;
        plan.restore(&dest, only, &s.cancel, |p| {
            *s.progress.lock().unwrap() = p.clone()
        })
        .map(Some)
    })
    .await
}
#[tauri::command]
async fn mount(state: tauri::State<'_, Shared>) -> Result<String, String> {
    #[cfg(windows)]
    return work(state.inner(), move |s| {
        let mut drive = s.drive.lock().unwrap();
        if drive.is_none() {
            *drive = Some(vanish::ghost::Drive::mount(s.plan()?)?);
        }
        Ok(drive.as_ref().unwrap().letter().to_string())
    })
    .await;
    #[cfg(not(windows))]
    Err("Ghost Drive requires Windows.".into())
}
#[tauri::command]
async fn eject(close: bool, state: tauri::State<'_, Shared>) -> Result<(), String> {
    work(state.inner(), move |s| {
        s.detach()?;
        if close {
            *s.recovery.lock().unwrap() = None;
        }
        Ok(())
    })
    .await
}
#[tauri::command]
async fn pick() -> Vec<PathBuf> {
    rfd::AsyncFileDialog::new()
        .set_title("Select folders for a read-only scan")
        .pick_folders()
        .await
        .unwrap_or_default()
        .into_iter()
        .map(|f| f.path().to_owned())
        .collect()
}
#[tauri::command]
fn stop(state: tauri::State<Shared>) {
    state.cancel.store(true, Ordering::Relaxed)
}
#[tauri::command]
fn progress(state: tauri::State<Shared>) -> Progress {
    state.progress.lock().unwrap().clone()
}

#[tauri::command]
async fn inventory(
    roots: Option<Vec<PathBuf>>,
    tracked: bool,
    full: bool,
    state: tauri::State<'_, Shared>,
) -> Result<serde_json::Value, String> {
    work(state.inner(), move |session| {
        let update = |p: &Progress| *session.progress.lock().unwrap() = p.clone();
        let data = match roots {
            None => Inventory::demo(),
            Some(paths) if tracked => {
                Catalog::local()?.record(&paths, full, &session.cancel, update)?
            }
            Some(paths) => vanish::scan(&paths, &session.cancel, update)?,
        };
        let info = serde_json::to_value(&data).map_err(|e| e.to_string())?;
        *session.data.lock().unwrap() = data;
        session.proposal.lock().unwrap().take();
        Ok(info)
    })
    .await
}
#[tauri::command]
async fn history() -> Result<Vec<Snapshot>, String> {
    tauri::async_runtime::spawn_blocking(|| Catalog::local()?.list())
        .await
        .map_err(|e| e.to_string())?
}
#[tauri::command]
async fn forget_snapshot(id: i64) -> Result<(), String> {
    tauri::async_runtime::spawn_blocking(move || Catalog::local()?.remove(id))
        .await
        .map_err(|e| e.to_string())?
}
#[tauri::command]
async fn changes(old: i64, new: i64, offset: usize) -> Result<Diff, String> {
    tauri::async_runtime::spawn_blocking(move || Catalog::local()?.diff(old, new, offset, 60))
        .await
        .map_err(|e| e.to_string())?
}
#[tauri::command]
async fn open_snapshot(
    id: i64,
    state: tauri::State<'_, Shared>,
) -> Result<serde_json::Value, String> {
    work(state.inner(), move |s| {
        let data = Catalog::local()?.load(id)?;
        let info = serde_json::to_value(&data).map_err(|e| e.to_string())?;
        *s.data.lock().unwrap() = data;
        s.proposal.lock().unwrap().take();
        Ok(info)
    })
    .await
}
#[tauri::command]
async fn backup(
    settings: Option<Settings>,
    offset: usize,
    state: tauri::State<'_, Shared>,
) -> Result<serde_json::Value, String> {
    work(state.inner(),move|s|{
        if let Some(settings)=settings{
            let p=s.data.lock().unwrap().backup_plan(&settings)?;
            *s.proposal.lock().unwrap()=Some((settings,p));
        }
        let guard=s.proposal.lock().unwrap();
        let (_,p)=guard.as_ref().ok_or("Calculate a plan first.")?;
        let rows=p.actions.iter().skip(offset).take(60).collect::<Vec<_>>();
        Ok(serde_json::json!({"unique":p.unique,"covered":p.covered,"bytes":p.bytes,"needed":p.needed,
            "assigned":p.assigned,"missing":p.missing,"budgets":p.budgets,"warnings":p.warnings,
            "total":p.actions.len(),"rows":rows}))
    }).await
}
#[tauri::command]
async fn export_plan(state: tauri::State<'_, Shared>) -> Result<Option<String>, String> {
    let Some(file) = rfd::AsyncFileDialog::new()
        .set_title("Save your checklist with a new name")
        .add_filter("Text file", &["txt"])
        .set_file_name("Vanish backup checklist.txt")
        .save_file()
        .await
    else {
        return Ok(None);
    };
    let path = file.path().to_owned();
    work(state.inner(), move |s| {
        let guard = s.proposal.lock().unwrap();
        let (settings, plan) = guard.as_ref().ok_or("Calculate a plan first.")?;
        plan.export(settings, &path)?;
        Ok(Some(path.display().to_string()))
    })
    .await
}
#[tauri::command]
async fn report(
    target: usize,
    mode: Mode,
    mut filter: Filter,
    state: tauri::State<'_, Shared>,
) -> Result<serde_json::Value, String> {
    filter.limit = Some(60);
    let session = state.inner().clone();
    tauri::async_runtime::spawn_blocking(move || {
        let data = session.data.lock().unwrap();
        let result = data.simulate(target, mode, &filter)?;
        serde_json::to_value(result).map_err(|e| e.to_string())
    })
    .await
    .map_err(|e| e.to_string())?
}
#[tauri::command]
fn open_link(destination: &str) -> Result<(), String> {
    let url = match destination {
        "support" => "https://ko-fi.com/ygsnaffy",
        "creator" => "https://github.com/La2o",
        _ => return Err("Unknown link.".into()),
    };
    open::that(url).map_err(|e| e.to_string())
}
fn main() {
    tauri::Builder::default()
        .manage(Shared::default())
        .invoke_handler(tauri::generate_handler![
            pick,
            stop,
            progress,
            inventory,
            report,
            open_link,
            save_map,
            choose_map,
            prepare,
            review,
            restore,
            mount,
            eject,
            history,
            forget_snapshot,
            changes,
            open_snapshot,
            backup,
            export_plan
        ])
        .build(tauri::generate_context!())
        .expect("Failed to start Vanish")
        .run(|app, event| {
            if matches!(event, tauri::RunEvent::Exit) {
                let session = app.state::<Shared>();
                session.cancel.store(true, Ordering::Relaxed);
                let _ = session.detach();
            }
        });
}
