use std::{env, path::PathBuf, process::ExitCode, sync::atomic::AtomicBool};
use vanish::{Filter, Inventory, Mode, scan};

fn run() -> Result<(), String> {
    let mut args = env::args().skip(1);
    let command = args.next().unwrap_or_default();
    let flag = AtomicBool::new(false);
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
