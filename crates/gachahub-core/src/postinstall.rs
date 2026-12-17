use serde::Serialize;
use std::{
    collections::HashMap,
    time::{SystemTime, UNIX_EPOCH},
};
#[cfg(unix)]
use std::{fs, process::Command};

#[cfg(not(target_os = "windows"))]
const GENSHIN_LINUX: &str = include_str!("../postinstall/genshin-linux.sh");

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PostInstallSettings {
    pub override_enabled: bool,
    pub install_path: String,
    pub runtime: String,
    pub runner_version: String,
    pub runner_path: String,
    pub prefix_path: String,
    pub launch_arguments: String,
    pub environment_variables: String,
    pub gamescope_enabled: bool,
    pub game_mode_enabled: bool,
    pub mango_hud_enabled: bool,
    pub prevent_sleep: bool,
    pub auto_update: bool,
    pub allow_preloads: bool,
    pub update_channel: String,
    pub mods_enabled: bool,
    pub verify_before_launch: bool,
    pub xxmi_enabled: bool,
    pub post_install_profile: String,
    pub post_install_applied_at: String,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DetectedPostInstallTools {
    pub game_mode: bool,
    pub gamescope: bool,
    pub mango_hud: bool,
    pub umu: bool,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PostInstallResult {
    pub game_id: String,
    pub platform: String,
    pub executable_path: String,
    pub settings: PostInstallSettings,
    pub detected: DetectedPostInstallTools,
    pub warnings: Vec<String>,
}

fn parse_bool(value: Option<&String>) -> bool {
    matches!(
        value.map(String::as_str),
        Some("true") | Some("1") | Some("yes")
    )
}

fn now_stamp() -> String {
    let secs = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs();
    secs.to_string()
}

fn parse_output(stdout: &str) -> (HashMap<String, String>, Vec<String>) {
    let mut values = HashMap::new();
    let mut warnings = Vec::new();
    for line in stdout.lines() {
        let Some((key, value)) = line.split_once('=') else {
            continue;
        };
        if key == "warning" {
            warnings.push(value.to_string());
        } else {
            values.insert(key.to_string(), value.to_string());
        }
    }
    (values, warnings)
}

#[cfg(unix)]
fn run_script(
    script: &str,
    extension: &str,
    install_path: &str,
    prefix_path: &str,
) -> Result<String, String> {
    use std::os::unix::fs::PermissionsExt;
    let file = std::env::temp_dir().join(format!(
        "gachahub-postinstall-{}-{}.{}",
        std::process::id(),
        now_stamp(),
        extension
    ));
    fs::write(&file, script).map_err(|e| format!("post-install script write failed: {e}"))?;
    let mut perms = fs::metadata(&file)
        .map_err(|e| e.to_string())?
        .permissions();
    perms.set_mode(0o700);
    fs::set_permissions(&file, perms).map_err(|e| e.to_string())?;
    let output = Command::new("bash")
        .arg(&file)
        .arg(install_path)
        .arg(prefix_path)
        .output()
        .map_err(|e| format!("post-install script failed to start: {e}"))?;
    let _ = fs::remove_file(&file);
    if !output.status.success() {
        return Err(String::from_utf8_lossy(&output.stderr).trim().to_string());
    }
    Ok(String::from_utf8_lossy(&output.stdout).to_string())
}

#[cfg(target_os = "windows")]
fn windows_defaults(install_path: &str, prefix_path: &str) -> String {
    let mut out = String::new();
    for (k, v) in [
        ("profileVersion", "genshin-defaults-v1"),
        ("gameId", "genshin"),
        ("platform", "windows"),
        ("installPath", install_path),
        ("prefixPath", prefix_path),
        ("executablePath", ""),
        ("runtime", "native"),
        ("runnerVersion", "Native"),
        ("runnerPath", ""),
        ("launchArguments", ""),
        ("environmentVariables", ""),
        ("gamescopeEnabled", "false"),
        ("gameModeEnabled", "false"),
        ("mangoHudEnabled", "false"),
        ("preventSleep", "true"),
        ("autoUpdate", "true"),
        ("allowPreloads", "true"),
        ("updateChannel", "stable"),
        ("modsEnabled", "false"),
        ("verifyBeforeLaunch", "false"),
        ("xxmiEnabled", "false"),
        ("hasGameMode", "false"),
        ("hasGamescope", "false"),
        ("hasMangoHud", "false"),
        ("hasUmu", "false"),
        ("warning", "Keine Anti-Cheat- oder Schutzmechanismus-Workarounds werden automatisch gesetzt."),
        ("warning", "GenshinImpact.exe wurde im Installationspfad noch nicht gefunden. Der Pfad wird trotzdem als Standard übernommen."),
    ] {
        out.push_str(&format!("{k}={v}\n"));
    }
    out
}

pub fn defaults(
    game_id: &str,
    install_path: &str,
    prefix_path: &str,
) -> Result<PostInstallResult, String> {
    if game_id != "genshin" {
        return Err(format!("no post-install profile registered for {game_id}"));
    }

    // Windows: plain native defaults, computed here (no PowerShell script –
    // running temp scripts with a bypassed execution policy alarms antivirus).
    #[cfg(target_os = "windows")]
    let stdout = windows_defaults(install_path, prefix_path);
    #[cfg(not(target_os = "windows"))]
    let stdout = run_script(GENSHIN_LINUX, "sh", install_path, prefix_path)?;

    let (mut values, mut warnings) = parse_output(&stdout);
    // The game binary is found by name or by its version info (see
    // `install::scan_executables`), also when the script found nothing.
    if values
        .get("executablePath")
        .is_none_or(|v| v.trim().is_empty())
    {
        if let Some(exe) =
            crate::install::find_executable(&crate::expand_user(install_path), "genshin")
        {
            values.insert("executablePath".into(), exe.to_string_lossy().into_owned());
            warnings.retain(|w| !w.contains("GenshinImpact.exe"));
        }
    }
    let get = |key: &str| values.get(key).cloned().unwrap_or_default();

    Ok(PostInstallResult {
        game_id: "genshin".into(),
        platform: get("platform"),
        executable_path: get("executablePath"),
        settings: PostInstallSettings {
            override_enabled: true,
            install_path: get("installPath"),
            runtime: get("runtime"),
            runner_version: get("runnerVersion"),
            runner_path: get("runnerPath"),
            prefix_path: get("prefixPath"),
            launch_arguments: get("launchArguments"),
            environment_variables: get("environmentVariables"),
            gamescope_enabled: parse_bool(values.get("gamescopeEnabled")),
            game_mode_enabled: parse_bool(values.get("gameModeEnabled")),
            mango_hud_enabled: parse_bool(values.get("mangoHudEnabled")),
            prevent_sleep: parse_bool(values.get("preventSleep")),
            auto_update: parse_bool(values.get("autoUpdate")),
            allow_preloads: parse_bool(values.get("allowPreloads")),
            update_channel: get("updateChannel"),
            mods_enabled: parse_bool(values.get("modsEnabled")),
            verify_before_launch: parse_bool(values.get("verifyBeforeLaunch")),
            xxmi_enabled: parse_bool(values.get("xxmiEnabled")),
            post_install_profile: get("profileVersion"),
            post_install_applied_at: now_stamp(),
        },
        detected: DetectedPostInstallTools {
            game_mode: parse_bool(values.get("hasGameMode")),
            gamescope: parse_bool(values.get("hasGamescope")),
            mango_hud: parse_bool(values.get("hasMangoHud")),
            umu: parse_bool(values.get("hasUmu")),
        },
        warnings,
    })
}

#[cfg(all(test, target_os = "linux"))]
mod tests {
    use crate::settings::{Config, GameSettings, RuntimeKind};

    /// Zero configuration on Linux: a fresh config resolves to umu with an automatic Proton,
    /// and the Genshin post-install does not pin a Proton folder it happens to find.
    #[test]
    fn linux_defaults_need_no_configuration() {
        // fresh config: auto runtime, no runner path, umu is what launches an .exe
        let cfg = Config::default();
        for id in ["genshin", "hsr", "zzz", "wuwa", "arknights", "pgr", "nte"] {
            let r = cfg.resolved(id);
            assert_eq!(r.runtime, RuntimeKind::Auto, "{id}");
            assert!(r.runner_path.trim().is_empty(), "{id}");
            assert!(
                crate::umu::needed_for(r.runtime.as_str(), "Game.exe"),
                "{id}"
            );
        }
        // a machine with several Proton builds installed
        let home = std::env::temp_dir().join(format!("gachahub-pi-{}", std::process::id()));
        for d in [
            ".local/share/Steam/compatibilitytools.d/GE-Proton9-27",
            ".steam/steam/steamapps/common/Proton Experimental",
            ".local/share/gachahub/runners/DWProton-9",
        ] {
            std::fs::create_dir_all(home.join(d)).unwrap();
        }
        let old_home = std::env::var_os("HOME");
        std::env::set_var("HOME", &home);
        let game = home.join("Games/genshin");
        std::fs::create_dir_all(&game).unwrap();
        let result = super::defaults(
            "genshin",
            &game.to_string_lossy(),
            &home.join("pfx").to_string_lossy(),
        );
        if let Some(h) = old_home {
            std::env::set_var("HOME", h);
        }
        let result = result.expect("post-install runs");
        let mut gs = GameSettings::default();
        gs.apply_detected(&result.settings);
        assert_eq!(gs.runtime, Some(RuntimeKind::Auto));
        assert!(
            gs.runner_path.as_deref().unwrap_or("").is_empty(),
            "{:?}",
            gs.runner_path
        );
        assert!(
            gs.runner_version.as_deref().unwrap_or("").is_empty(),
            "{:?}",
            gs.runner_version
        );
        let _ = std::fs::remove_dir_all(&home);
    }
}
