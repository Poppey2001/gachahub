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

#[tokio::test(flavor = "multi_thread")]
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

    // 3) GachaHub's Linux way: create the prefix (WebView2 below needs it), then
    //    unpack the launcher from the installer with 7-Zip (no installer under Wine)
    let prefix = std::env::temp_dir().join("sp-prefix");
    let _ = std::fs::remove_dir_all(&prefix);
    let found = tokio::task::block_in_place(|| {
        official::unpack_launcher(&installer, &sp.launch_via, &prefix)
    });
    println!("STEP unpack_launcher: {found:?} ({:?})", t0.elapsed());
    if let Ok(l) = &found {
        if let Ok(entries) = std::fs::read_dir(l.parent().unwrap()) {
            let names: Vec<_> = entries
                .flatten()
                .map(|e| e.file_name().to_string_lossy().into_owned())
                .collect();
            println!("STEP launcher folder: {names:?}");
        }
    }
    let found = found.ok();
    let launcher_exe = found.expect("launcher present after install");

    // 4) WebView2 (as GachaHub's prepare_prefix does)
    let wv = tokio::task::block_in_place(webview2::installer_blocking).expect("webview2 download");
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

    // 5) start the launcher and look at it – two ways
    let app = std::fs::read_dir(launcher_exe.parent().unwrap())
        .unwrap()
        .flatten()
        .map(|e| e.path().join("SilverPalaceLauncherGlobal.exe"))
        .find(|p| p.is_file());
    println!("STEP launcher app: {app:?}");
    let variants: Vec<(&str, String, Vec<String>)> = vec![
        (
            "shortcut",
            launcher_exe.to_string_lossy().into_owned(),
            vec!["--from-shortcut".into()],
        ),
        (
            "app",
            app.map(|p| p.to_string_lossy().into_owned())
                .unwrap_or_default(),
            Vec::new(),
        ),
    ];
    for (tag, exe, args) in variants {
        if exe.is_empty() {
            continue;
        }
        let mut env = HashMap::new();
        env.insert("GAMEID".to_string(), "umu-default".to_string());
        env.insert("PROTON_LOG".to_string(), "1".to_string());
        // CI machines have no GPU: DXVK cannot start there, use WineD3D (OpenGL) instead
        env.insert("PROTON_USE_WINED3D".to_string(), "1".to_string());
        env.insert("PROTON_LOG_DIR".to_string(), "/tmp/proton-logs".to_string());
        let _ = std::fs::create_dir_all("/tmp/proton-logs");
        let (_, mut child) = launcher::launch_exe(
            "silverpalace",
            &exe,
            "auto",
            "",
            "",
            &prefix.to_string_lossy(),
            args.clone(),
            env,
            false,
            false,
            false,
            false,
        )
        .expect("launcher start");
        for secs in [25u64, 50] {
            tokio::time::sleep(Duration::from_secs(25)).await;
            println!(
                "STEP {tag} {args:?} after {secs}s: SilverPalaceLauncherGlobal running={} child_exited={:?}",
                running("SilverPalaceLauncherGlobal"),
                child.try_wait().ok().flatten().map(|s| s.code())
            );
            screenshot(&format!("{tag}-{secs}s"));
        }
        let _ = child.kill();
        let _ = Command::new("pkill").args(["-f", "SilverPalace"]).status();
        let _ = Command::new("pkill").args(["-f", "Launcher.exe"]).status();
        tokio::time::sleep(Duration::from_secs(5)).await;
        // what Proton/Wine said
        for e in std::fs::read_dir("/tmp/proton-logs")
            .into_iter()
            .flatten()
            .flatten()
        {
            let text = std::fs::read_to_string(e.path()).unwrap_or_default();
            let interesting: Vec<&str> = text
                .lines()
                .filter(|l| {
                    l.contains("err:")
                        || l.contains("Unhandled")
                        || l.contains("exit")
                        || l.contains("vulkan")
                        || l.contains("dxvk")
                        || l.contains("not found")
                        || l.contains("67")
                })
                .collect();
            println!(
                "STEP log {} ({} lines), last relevant:",
                e.file_name().to_string_lossy(),
                text.lines().count()
            );
            for l in interesting.iter().rev().take(25).rev() {
                println!("LOG {tag} {}", &l[..l.len().min(220)]);
            }
            let _ = std::fs::remove_file(e.path());
        }
    }
    println!("STEP done ({:?})", t0.elapsed());
}
