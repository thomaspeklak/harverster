use std::fs;
use std::io::Write;
use std::path::PathBuf;

fn pid_path() -> PathBuf {
    if let Some(dir) = std::env::var_os("XDG_RUNTIME_DIR") {
        return PathBuf::from(dir).join("harvester.pid");
    }
    let uid = unsafe { libc::getuid() };
    PathBuf::from(format!("/tmp/harvester-{uid}.pid"))
}

/// If another instance is alive, send SIGTERM and return true.
pub fn signal_existing() -> bool {
    let path = pid_path();
    let Ok(content) = fs::read_to_string(&path) else {
        return false;
    };
    let Ok(pid) = content.trim().parse::<i32>() else {
        return false;
    };
    if pid <= 1 {
        return false;
    }
    unsafe {
        if libc::kill(pid, 0) == 0 {
            libc::kill(pid, libc::SIGTERM);
            return true;
        }
    }
    false
}

/// Writes our PID to the lock file and returns a guard that removes it on drop.
pub fn lock() -> Option<Lock> {
    let path = pid_path();
    let mut f = fs::File::create(&path).ok()?;
    writeln!(f, "{}", std::process::id()).ok()?;
    Some(Lock { path })
}

pub struct Lock {
    path: PathBuf,
}

impl Drop for Lock {
    fn drop(&mut self) {
        let _ = fs::remove_file(&self.path);
    }
}
