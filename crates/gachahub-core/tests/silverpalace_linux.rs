//! End-to-end check of the Silver Palace flow on Linux (as on a Steam Deck),
//! using GachaHub's own functions. Needs internet, Xvfb, 7z and ImageMagick:
//!   xvfb-run -a cargo test -p gachahub-core --test silverpalace_linux -- --ignored --nocapture
#![cfg(target_os = "linux")]

use gachahub_core::{games::GameRegistry, launcher, official, umu, webview2};
use std::{
    collections::HashMap,
    path::Path,
    process::Command,
    time::{Duration, Instant},
};

fn screenshot(tag: &str) {
    let png = format!("/tmp/sp-{tag}.png");
    let jpg = format!("/tmp/sp-{tag}.jpg");
    let ok = Command::new("import")
        .args(["-window", "root", &png])
        .status()
        .is_ok_and(|s| s.success())
        && Command::new("convert")
            .args([&png, "-resize", "640x", "-quality", "60", &jpg])
            .status()
            .is_ok_and(|s| s.success());
    if ok {
        let bytes = std::fs::read(&jpg).unwrap_or_default();
        let hex: String = bytes.iter().map(|b| format!("{b:02x}")).collect();
        println!("SHOT {tag} {hex}");
    }
}

fn running(name: &str) -> bool {
    Command::new("pgrep")
        .args(["-f", name])
        .output()
        .is_ok_and(|o| o.status.success())
}

fn wait_child(mut child: std::process::Child, max: Duration) -> Option<i32> {
    let start = Instant::now();
    loop {
        if let Ok(Some(s)) = child.try_wait() {
            return s.code();
        }
        if start.elapsed() > max {
            let _ = child.kill();
            return None;
        }
        std::thread::sleep(Duration::from_secs(2));
    }
}

fn run(prefix: &Path, exe: &str, args: &[&str], max: Duration) -> Option<i32> {
    let mut env = HashMap::new();
    env.insert("GAMEID".to_string(), "umu-default".to_string());
    let (_, child) = launcher::launch_exe(
        "silverpalace",
        exe,
        "auto",
        "",
        "",
        &prefix.to_string_lossy(),
        args.iter().map(|s| s.to_string()).collect(),
        env,
        false,
        false,
        false,
        false,
    )
    .expect("start through umu");
    wait_child(child, max)
}

#[tokio::test]
#[ignore]
async fn silverpalace_linux_e2e() {
    let t0 = Instant::now();
    // 1) umu-launcher (GachaHub downloads it like on SteamOS)
    let umu_run = match umu::find() {
        Some(p) => p,
        None => umu::install().await.expect("umu install"),
    };
    println!("STEP umu: {} ({:?})", umu_run.display(), t0.elapsed());

    // 2) official launcher installer
    let games = GameRegistry::builtin().games;
    let sp = games.iter().find(|g| g.id == "silverpalace").unwrap();
    let dir = std::env::temp_dir().join("sp-installer");
    let installer = official::download_installer(&sp.official_launchers[0], &dir, |_, _| {})
        .await
        .expect("installer download");
    println!(
        "STEP installer: {} {} bytes ({:?})",
        installer.display(),
        std::fs::metadata(&installer).unwrap().len(),
        t0.elapsed()
    );

    // 3) run the installer silently inside a fresh Proton prefix
    let prefix = std::env::temp_dir().join("sp-prefix");
    let _ = std::fs::remove_dir_all(&prefix);
    let code = tokio::task::block_in_place(|| {
        run(
            &prefix,
            &installer.to_string_lossy(),
            &["/S"],
            Duration::from_secs(900),
        )
    });
    let rel = sp.launch_via.clone();
    let mut found = official::find_launcher(&rel, Some(&prefix));
    println!(
        "STEP silent installer exit={code:?} launcher={found:?} ({:?})",
        t0.elapsed()
    );
    screenshot("after-installer");

    // 3b) fallback: unpack the installer with 7-Zip (Nadare's approach)
    if found.is_none() {
        let target = prefix.join("drive_c/Program Files/SilverPalaceLauncherGlobal");
        std::fs::create_dir_all(&target).unwrap();
        let out = Command::new("7z")
            .arg("x")
            .arg("-y")
            .arg(format!("-o{}", target.display()))
            .arg(&installer)
            .output()
            .expect("7z");
        println!(
            "STEP 7z exit={:?} {}",
            out.status.code(),
            String::from_utf8_lossy(&out.stdout)
                .lines()
                .rev()
                .take(3)
                .collect::<Vec<_>>()
                .join(" | ")
        );
        found = official::find_launcher(&rel, Some(&prefix));
        println!("STEP after 7z launcher={found:?}");
        if let Ok(entries) = std::fs::read_dir(&target) {
            let names: Vec<_> = entries
                .flatten()
                .map(|e| e.file_name().to_string_lossy().into_owned())
                .collect();
            println!("STEP launcher folder: {names:?}");
        }
    }
    let launcher_exe = found.expect("launcher present after install");

    // 4) WebView2 (as GachaHub's prepare_prefix does)
    let wv = webview2::installer_blocking().expect("webview2 download");
    let code = tokio::task::block_in_place(|| {
        run(
            &prefix,
            &wv.to_string_lossy(),
            &["/silent", "/install"],
            Duration::from_secs(900),
        )
    });
    println!(
        "STEP webview2 exit={code:?} installed={} ({:?})",
        webview2::installed(&prefix),
        t0.elapsed()
    );

    // 5) start the launcher and look at it
    let mut env = HashMap::new();
    env.insert("GAMEID".to_string(), "umu-default".to_string());
    let (_, mut child) = launcher::launch_exe(
        "silverpalace",
        &launcher_exe.to_string_lossy(),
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
    .expect("launcher start");
    for secs in [20u64, 40, 70] {
        tokio::time::sleep(Duration::from_secs(if secs == 20 {
            20
        } else {
            secs - if secs == 40 { 20 } else { 40 }
        }))
        .await;
        println!(
            "STEP launcher after {secs}s: Launcher.exe running={} SilverPalaceLauncherGlobal running={} child_exited={:?}",
            running("Launcher.exe"),
            running("SilverPalaceLauncherGlobal"),
            child.try_wait().ok().flatten().map(|s| s.code())
        );
        screenshot(&format!("launcher-{secs}s"));
    }
    let _ = child.kill();
    let _ = Command::new("pkill").args(["-f", "SilverPalace"]).status();
    println!("STEP done ({:?})", t0.elapsed());
}
