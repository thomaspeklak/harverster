use std::path::PathBuf;
use std::process::Command;

pub fn launch_prompt_gui(wait: bool) -> Result<bool, String> {
    let bin = locate_prompt_binary()
        .ok_or("could not locate harvester-spy-notify binary")?;
    launch_bin(&bin, wait)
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

fn locate_prompt_binary() -> Option<PathBuf> {
    locate_sibling_binary(&[
        format!("harvester-spy-notify{}", std::env::consts::EXE_SUFFIX),
        format!("harvester_spy_notify{}", std::env::consts::EXE_SUFFIX),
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
