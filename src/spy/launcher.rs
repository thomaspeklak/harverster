use std::path::Path;
use std::path::PathBuf;
use std::process::Command;

pub fn launch_prompt_gui(wait: bool) -> Result<bool, String> {
    if is_wayland_session() {
        if let Some(bin) = locate_wayland_prompt_binary() {
            return launch_bin(&bin, wait);
        }

        // We intentionally do not attempt a cargo fallback for the Wayland popup.
        // Building the GTK/layer-shell backend requires system packages and would fail noisily
        // on environments that only have the egui fallback available.
    }

    if let Some(bin) = locate_prompt_binary() {
        return launch_bin(&bin, wait);
    }

    // Development fallback when only harvester-cli has been built so far.
    if Path::new("Cargo.toml").exists() {
        return launch_via_cargo(wait);
    }

    Err("could not locate prompt GUI binary (`harvester-spy-notify` or `harvester-spy-notify-wayland`)".to_string())
}

fn launch_bin(bin: &PathBuf, wait: bool) -> Result<bool, String> {
    if wait {
        let status = Command::new(bin)
            .status()
            .map_err(|err| format!("failed to launch {}: {err}", bin.display()))?;
        Ok(status.success())
    } else {
        Command::new(bin)
            .spawn()
            .map_err(|err| format!("failed to launch {}: {err}", bin.display()))?;
        Ok(true)
    }
}

fn launch_via_cargo(wait: bool) -> Result<bool, String> {
    let mut cmd = Command::new("cargo");
    cmd.args(["run", "--quiet", "--bin", "harvester-spy-notify", "--"]);

    if wait {
        let status = cmd
            .status()
            .map_err(|err| format!("failed to launch prompt via cargo: {err}"))?;
        Ok(status.success())
    } else {
        cmd.spawn()
            .map_err(|err| format!("failed to launch prompt via cargo: {err}"))?;
        Ok(true)
    }
}

fn is_wayland_session() -> bool {
    std::env::var_os("WAYLAND_DISPLAY").is_some()
        || std::env::var("XDG_SESSION_TYPE")
            .map(|raw| raw.eq_ignore_ascii_case("wayland"))
            .unwrap_or(false)
}

fn locate_prompt_binary() -> Option<PathBuf> {
    locate_sibling_binary(&[
        format!("harvester-spy-notify{}", std::env::consts::EXE_SUFFIX),
        format!("harvester_spy_notify{}", std::env::consts::EXE_SUFFIX),
    ])
}

fn locate_wayland_prompt_binary() -> Option<PathBuf> {
    locate_sibling_binary(&[
        format!(
            "harvester-spy-notify-wayland{}",
            std::env::consts::EXE_SUFFIX
        ),
        format!(
            "harvester_spy_notify_wayland{}",
            std::env::consts::EXE_SUFFIX
        ),
    ])
}

fn locate_sibling_binary(candidates: &[String]) -> Option<PathBuf> {
    let current = std::env::current_exe().ok()?;
    let dir = current.parent()?;

    for name in candidates {
        let path = dir.join(name);
        if path.exists() {
            return Some(path);
        }
    }

    None
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Mutex;

    static ENV_LOCK: Mutex<()> = Mutex::new(());

    #[test]
    fn wayland_detection_uses_known_env_vars() {
        let _guard = ENV_LOCK.lock().expect("env lock poisoned");

        let old_wayland = std::env::var_os("WAYLAND_DISPLAY");
        let old_session = std::env::var_os("XDG_SESSION_TYPE");

        unsafe {
            std::env::remove_var("WAYLAND_DISPLAY");
            std::env::set_var("XDG_SESSION_TYPE", "x11");
        }
        assert!(!is_wayland_session());

        unsafe {
            std::env::set_var("WAYLAND_DISPLAY", "wayland-0");
        }
        assert!(is_wayland_session());

        match old_wayland {
            Some(value) => unsafe { std::env::set_var("WAYLAND_DISPLAY", value) },
            None => unsafe { std::env::remove_var("WAYLAND_DISPLAY") },
        }

        match old_session {
            Some(value) => unsafe { std::env::set_var("XDG_SESSION_TYPE", value) },
            None => unsafe { std::env::remove_var("XDG_SESSION_TYPE") },
        }
    }
}
