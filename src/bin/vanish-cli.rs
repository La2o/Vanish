use std::{env, path::PathBuf, process::ExitCode, sync::atomic::AtomicBool};
use vanish::{Filter, Inventory, Mode, scan};
use vanish::{history::Catalog, planner::Settings};

fn print_json(value: &impl serde::Serialize) -> Result<(), String> {
    serde_json::to_writer_pretty(std::io::stdout().lock(), value).map_err(|e| e.to_string())
}

fn run() -> Result<(), String> {
    let mut args = env::args().skip(1);
    let command = args.next().unwrap_or_default();
    let flag = AtomicBool::new(false);
    let id = |v: Option<String>| {
        v.and_then(|n| n.parse::<i64>().ok())
            .filter(|n| *n > 0)
            .ok_or("Supply a valid snapshot ID.")
    };
    match command.as_str() {
        "track" => {
            let mut args = args.peekable();
            let full = args.next_if(|s| s == "--full").is_some();
            let paths = args.map(PathBuf::from).collect::<Vec<_>>();
            return print_json(&Catalog::local()?.record(&paths, full, &flag, |_| {})?);
        }
        "history" => return print_json(&Catalog::local()?.list()?),
        "diff" => {
            return print_json(&Catalog::local()?.diff(
                id(args.next())?,
                id(args.next())?,
                0,
                usize::MAX,
            )?);
        }
        "export" => {
            let data = Catalog::local()?.load(id(args.next())?)?;
            let source = args
                .next()
                .and_then(|n| n.parse::<usize>().ok())
                .ok_or("Supply a zero-based folder index.")?;
            return data.save_inventory(
                source,
                &PathBuf::from(args.next().ok_or("Supply a new .vanish filename.")?),
            );
        }
        "backup-plan" => {
            let copies = args
                .next()
                .and_then(|s| s.parse().ok())
                .ok_or("Specify 2 or 3 copies.")?;
            let roots = args.map(PathBuf::from).collect::<Vec<_>>();
            let data = scan(&roots, &flag, |_| {})?;
            return print_json(&data.backup_plan(&Settings {
                copies,
                reserve: 1024 * 1024 * 1024,
                priority: vec![1; roots.len()],
                destinations: vec![true; roots.len()],
            })?);
        }
        _ => {}
    }
    let mut next = |name: &str| {
        args.next()
            .map(PathBuf::from)
            .ok_or_else(|| format!("Missing {name}. Try --help."))
    };
    if command == "snapshot" {
        let root = next("original folder")?;
        let dest = next("output .vanish inventory")?;
        if args.next().is_some() {
            return Err("Save one original folder per inventory.".into());
        }
        let data = scan(&[root], &flag, |_| {})?;
        data.save_inventory(0, &dest)?;
        println!(
            "{}",
            serde_json::to_string_pretty(&data).map_err(|e| e.to_string())?
        );
        return Ok(());
    }
    if matches!(command.as_str(), "plan" | "restore" | "ghost") {
        let map = next("inventory")?;
        let dest = if command == "restore" {
            Some(next("new destination")?)
        } else {
            None
        };
        let roots: Vec<_> = args.map(PathBuf::from).collect();
        let plan = vanish::recovery::Plan::prepare(&map, &roots, &flag, |_| {})?;
        if let Some(dest) = dest {
            let result = plan.restore(&dest, None, &flag, |_| {})?;
            println!(
                "{}",
                serde_json::to_string_pretty(&result).map_err(|e| e.to_string())?
            );
            if result.missing + result.failed > 0 {
                return Err("Partial recovery. Review missing or failed files.".into());
            }
        } else if command == "plan" {
            serde_json::to_writer_pretty(
                std::io::stdout().lock(),
                &plan.page("", false, 0, usize::MAX),
            )
            .map_err(|e| e.to_string())?;
        } else {
            #[cfg(windows)]
            {
                let mut drive = vanish::ghost::Drive::mount(std::sync::Arc::new(plan))?;
                println!(
                    "Mounted {}\\ locally. Press Enter to eject.",
                    drive.letter()
                );
                std::io::stdin()
                    .read_line(&mut String::new())
                    .map_err(|e| e.to_string())?;
                drive.unmount()?;
            }
            #[cfg(not(windows))]
            return Err("Ghost Drive requires Windows.".into());
        }
        return Ok(());
    }
    let (data, mode) = match command.as_str() {
        "demo" => (Inventory::demo(), Mode::Disk),
        "disk" | "folder" => {
            let roots: Vec<_> = args.map(PathBuf::from).collect();
            (
                scan(&roots, &AtomicBool::new(false), |_| {})?,
                if command == "disk" {
                    Mode::Disk
                } else {
                    Mode::Folder
                },
            )
        }
        "" | "-h" | "--help" => {
            println!(
                "Vanish was created by La2o · https://github.com/La2o\nFree for personal use. Commercial use requires a paid license.\n\nvanish-cli demo\nvanish-cli disk TARGET [OTHER_FOLDER ...]\nvanish-cli folder TARGET [OTHER_FOLDER ...]\n\nPrint a JSON report. Disk mode removes all scanned roots on the target disk.\nFolder mode removes only TARGET and can count matches on the same disk.\nOnly hashed files count. Review skipped items. Paths in reports may be private."
            );
            println!(
                "\nvanish-cli snapshot ORIGINAL OUTPUT.vanish\nvanish-cli plan MAP.vanish SURVIVOR [MORE ...]\nvanish-cli restore MAP.vanish NEW_DEST SURVIVOR [MORE ...]\nvanish-cli ghost MAP.vanish SURVIVOR [MORE ...]\n\nUse trusted inventories only. Ghost Drive is temporary. Press Enter to eject."
            );
            println!(
                "\nvanish-cli track [--full] FOLDER [MORE ...]\nvanish-cli history\nvanish-cli diff OLD_ID NEW_ID\nvanish-cli export ID FOLDER_INDEX NEW.vanish\nvanish-cli backup-plan 2|3 FOLDER [MORE ...]\n\nTrack saves local metadata. Folder indices start at 0. Backup planning is read-only with 1 GiB reserved per target."
            );
            return Ok(());
        }
        _ => return Err("Unknown mode. Try vanish-cli --help.".into()),
    };
    let report = data.simulate(0, mode, &Filter::default())?;
    #[derive(serde::Serialize)]
    struct Output<'a> {
        demo: bool,
        mode: Mode,
        inventory: &'a Inventory,
        report: vanish::Report<'a>,
    }
    serde_json::to_writer_pretty(
        std::io::stdout().lock(),
        &Output {
            demo: command == "demo",
            mode,
            inventory: &data,
            report,
        },
    )
    .map_err(|e| e.to_string())
}
fn main() -> ExitCode {
    match run() {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("{e}");
            ExitCode::FAILURE
        }
    }
}
