//! End-to-end check on Linux (as on a Steam Deck) with GachaHub's own code:
//! download a game through the download manager, find its executable, start it
//! through umu/Proton, and look at it. Needs internet, Xvfb and ImageMagick:
//!   GAME=arknights xvfb-run -a cargo test -p gachahub-core --test game_linux_e2e -- --ignored --nocapture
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
    let last: Arc<Mutex<Option<gachahub_core::install::InstallJob>>> = Arc::new(Mutex::new(None));
    let sink: EventSink = {
        let last = last.clone();
        Arc::new(move |ev| {
            if let CoreEvent::Download(j) = ev {
                *last.lock().unwrap() = Some(j);
            }
        })
    };
    let job = download_manager::start(
        sink,
        game.clone(),
        dir.to_string_lossy().into_owned(),
        DownloadOptions::default(),
    )
    .await
    .expect("start download");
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
