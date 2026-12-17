//! End-to-end check on Linux (as on a Steam Deck) with GachaHub's own code:
//! download a game through the download manager, find its executable, start it
//! through umu/Proton, and look at it. Needs internet, Xvfb and ImageMagick:
//!   GAME=arknights xvfb-run -a cargo test -p gachahub-core --test game_linux_e2e -- --ignored --nocapture
//! `SMOKE_GB=6` fetches only the smallest files up to that size plus the executables
//! (for games too big for a CI machine): the game then starts as far as it can without its data.
//! `EDITION=haoplay` picks a GFL2 edition.
#![cfg(target_os = "linux")]

use gachahub_core::{
    download_manager::{self, DownloadOptions},
    install::find_executable,
    launcher, umu, CoreEvent, EventSink,
};
use std::{
    collections::HashMap,
    process::Command,
    sync::{Arc, Mutex},
    time::{Duration, Instant},
};

fn screenshot(tag: &str) {
    let png = format!("/tmp/e2e-{tag}.png");
    let jpg = format!("/tmp/e2e-{tag}.jpg");
    let ok = Command::new("import")
        .args(["-window", "root", &png])
        .status()
        .is_ok_and(|s| s.success())
        && Command::new("convert")
            .args([&png, "-resize", "640x", "-quality", "60", &jpg])
            .status()
            .is_ok_and(|s| s.success());
    if ok {
        let hex: String = std::fs::read(&jpg)
            .unwrap_or_default()
            .iter()
            .map(|b| format!("{b:02x}"))
            .collect();
        println!("SHOT {tag} {hex}");
    }
}

fn running(name: &str) -> bool {
    Command::new("pgrep")
        .args(["-f", name])
        .output()
        .is_ok_and(|o| o.status.success())
}

#[tokio::test(flavor = "multi_thread")]
#[ignore]
async fn game_linux_e2e() {
    let game = std::env::var("GAME").unwrap_or_else(|_| "arknights".into());
    let t0 = Instant::now();
    let umu_run = match umu::find() {
        Some(p) => p,
        None => umu::install().await.expect("umu install"),
    };
    println!("STEP umu {} ({:?})", umu_run.display(), t0.elapsed());

    // 1) download through the download manager (the real code path of the INSTALL button)
    let dir = std::env::temp_dir().join(format!("e2e-{game}"));
    let _ = std::fs::remove_dir_all(&dir);
    let smoke: Option<u64> = std::env::var("SMOKE_GB")
        .ok()
        .and_then(|v| v.parse::<f64>().ok())
        .map(|gb| (gb * 1e9) as u64);
    let edition = std::env::var("EDITION").ok().filter(|e| !e.is_empty());
    println!(
        "STEP mode: {} (free space {:.0} GB)",
        if smoke.is_some() {
            "smoke (partial install)"
        } else {
            "full install"
        },
        gachahub_core::mover::free_space(&std::env::temp_dir()).unwrap_or(0) as f64 / 1e9
    );
    let last: Arc<Mutex<Option<gachahub_core::install::InstallJob>>> = Arc::new(Mutex::new(None));
    let sink: EventSink = {
        let last = last.clone();
        Arc::new(move |ev| {
            if let CoreEvent::Download(j) = ev {
                *last.lock().unwrap() = Some(j);
            }
        })
    };
    let opts = DownloadOptions {
        max_bytes: smoke,
        edition: edition.clone(),
        ..DownloadOptions::default()
    };
    let job = download_manager::start(
        sink.clone(),
        game.clone(),
        dir.to_string_lossy().into_owned(),
        opts,
    )
    .await
    .expect("start download");
    // never fill the machine: a full install needs its size (plus a margin) free
    let free = gachahub_core::mover::free_space(&std::env::temp_dir()).unwrap_or(u64::MAX);
    let needs = if smoke.is_some() {
        smoke.unwrap()
    } else {
        job.total_bytes + job.total_bytes / 8
    };
    if needs > free {
        let _ = download_manager::cancel(&sink, &job.id);
        panic!(
            "NOT ENOUGH DISK on this machine: needs {:.0} GB, free {:.0} GB",
            needs as f64 / 1e9,
            free as f64 / 1e9
        );
    }
    println!(
        "STEP download started: {} {:?} total {:.1} GB",
        job.game_id,
        job.version,
        job.total_bytes as f64 / 1e9
    );
    let mut tick = 0;
    loop {
        tokio::time::sleep(Duration::from_secs(5)).await;
        let j = last.lock().unwrap().clone();
        if let Some(j) = j {
            tick += 1;
            if tick % 6 == 0 {
                println!(
                    "STEP progress {:.0}% {} {:.1}/{:.1} GB {:.0} MB/s",
                    j.progress * 100.0,
                    j.phase,
                    j.downloaded_bytes as f64 / 1e9,
                    j.total_bytes as f64 / 1e9,
                    j.speed_bytes as f64 / 1e6
                );
            }
            match j.phase.as_str() {
                "ready" => break,
                "error" | "cancelled" => panic!("download failed: {:?}", j.message),
                _ => {}
            }
        }
        assert!(
            t0.elapsed() < Duration::from_secs(50 * 60),
            "download too slow"
        );
    }
    println!(
        "STEP downloaded ({:?}), version file: {:?}",
        t0.elapsed(),
        download_manager::installed_version(&dir.to_string_lossy())
    );

    // 2) executable detection
    let exe = find_executable(&dir, &game).expect("game executable found");
    println!("STEP exe {}", exe.display());

    // 3) start through umu/Proton (software GPU on CI → WineD3D)
    let prefix = std::env::temp_dir().join(format!("e2e-prefix-{game}"));
    let mut env = HashMap::new();
    env.insert("PROTON_USE_WINED3D".to_string(), "1".to_string());
    if let Some(e) = &edition {
        env.insert(
            "GAMEID".to_string(),
            gachahub_core::games::umu_id(&game, Some(e)),
        );
    }
    env.insert("PROTON_LOG".to_string(), "1".to_string());
    env.insert("PROTON_LOG_DIR".to_string(), "/tmp/e2e-logs".to_string());
    let _ = std::fs::create_dir_all("/tmp/e2e-logs");
    let (res, mut child) = launcher::launch_exe(
        &game,
        &exe.to_string_lossy(),
        "auto",
        "",
        "",
        &prefix.to_string_lossy(),
        Vec::new(),
        env,
        false,
        false,
        false,
        false,
    )
    .expect("start through umu");
    println!("STEP started: {}", res.command_preview);
    let exe_name = exe.file_name().unwrap().to_string_lossy().into_owned();
    for secs in [30u64, 60, 90] {
        tokio::time::sleep(Duration::from_secs(30)).await;
        println!(
            "STEP after {secs}s: {exe_name} running={} wrapper_exited={:?}",
            running(&exe_name),
            child.try_wait().ok().flatten().map(|s| s.code())
        );
        screenshot(&format!("{game}-{secs}s"));
        // windows the game opened (name, size)
        if let Ok(o) = Command::new("xwininfo").args(["-root", "-tree"]).output() {
            let t = String::from_utf8_lossy(&o.stdout);
            let wins: Vec<&str> = t
                .lines()
                .filter(|l| {
                    l.contains('"') && !l.contains("has no name") && !l.contains("(has no name)")
                })
                .take(8)
                .collect();
            println!(
                "STEP windows after {secs}s: {}",
                wins.iter()
                    .map(|l| l.trim())
                    .collect::<Vec<_>>()
                    .join(" | ")
            );
        }
    }
    let _ = child.kill();
    let _ = Command::new("pkill").args(["-f", &exe_name]).status();
    for e in std::fs::read_dir("/tmp/e2e-logs")
        .into_iter()
        .flatten()
        .flatten()
    {
        let text = std::fs::read_to_string(e.path()).unwrap_or_default();
        println!(
            "STEP log {} ({} lines)",
            e.file_name().to_string_lossy(),
            text.lines().count()
        );
        for l in text
            .lines()
            .filter(|l| l.contains("err:") || l.contains("Unhandled") || l.contains("Failed"))
            .rev()
            .take(15)
            .collect::<Vec<_>>()
            .into_iter()
            .rev()
        {
            println!("LOG {}", &l[..l.len().min(220)]);
        }
    }
    println!("STEP done ({:?})", t0.elapsed());
}
