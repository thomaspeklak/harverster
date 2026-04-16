use crate::models::Config;
#[cfg(any(target_os = "linux", target_os = "macos"))]
use std::process::Command;
use thiserror::Error;

#[derive(Error, Debug)]
pub enum CredError {
    #[error(
        "credentials not found: set HARVEST_PAT and HARVEST_ACCOUNT_ID env vars, or run `harvester-cli setup`"
    )]
    NotFound,
    #[error("secret-tool error: {0}")]
    SecretTool(String),
}

/// Load credentials from env vars, falling back to OS secret store.
pub fn load_config() -> Result<Config, CredError> {
    let pat = try_env("HARVEST_PAT")
        .or_else(|| try_secret_tool("pat"))
        .ok_or(CredError::NotFound)?;

    let account_id = try_env("HARVEST_ACCOUNT_ID")
        .or_else(|| try_secret_tool("account_id"))
        .ok_or(CredError::NotFound)?;

    Ok(Config {
        pat,
        account_id,
        ..Config::default()
    })
}

/// Store credentials in the OS secret store.
pub fn store_credentials(pat: &str, account_id: &str) -> Result<(), CredError> {
    store_secret("pat", pat)?;
    store_secret("account_id", account_id)?;
    Ok(())
}

fn try_env(key: &str) -> Option<String> {
    std::env::var(key).ok().filter(|v| !v.is_empty())
}

#[cfg(target_os = "linux")]
fn try_secret_tool(key: &str) -> Option<String> {
    let output = Command::new("secret-tool")
        .args(["lookup", "service", "harvester", "key", key])
        .output()
        .ok()?;
    if output.status.success() {
        let val = String::from_utf8_lossy(&output.stdout).trim().to_string();
        if !val.is_empty() {
            return Some(val);
        }
    }
    None
}

#[cfg(target_os = "macos")]
fn try_secret_tool(key: &str) -> Option<String> {
    let output = Command::new("security")
        .args(["find-generic-password", "-s", "harvester", "-a", key, "-w"])
        .output()
        .ok()?;
    if output.status.success() {
        let val = String::from_utf8_lossy(&output.stdout).trim().to_string();
        if !val.is_empty() {
            return Some(val);
        }
    }
    None
}

#[cfg(not(any(target_os = "linux", target_os = "macos")))]
fn try_secret_tool(_key: &str) -> Option<String> {
    None
}

#[cfg(target_os = "linux")]
fn store_secret(key: &str, value: &str) -> Result<(), CredError> {
    let status = Command::new("secret-tool")
        .args([
            "store",
            "--label",
            &format!("harvester {key}"),
            "service",
            "harvester",
            "key",
            key,
        ])
        .stdin(std::process::Stdio::piped())
        .spawn()
        .and_then(|mut child| {
            use std::io::Write;
            if let Some(mut stdin) = child.stdin.take() {
                stdin.write_all(value.as_bytes())?;
            }
            child.wait()
        })
        .map_err(|e| CredError::SecretTool(e.to_string()))?;
    if !status.success() {
        return Err(CredError::SecretTool("secret-tool store failed".into()));
    }
    Ok(())
}

#[cfg(target_os = "macos")]
fn store_secret(key: &str, value: &str) -> Result<(), CredError> {
    let status = Command::new("security")
        .args([
            "add-generic-password",
            "-U",
            "-s",
            "harvester",
            "-a",
            key,
            "-w",
            value,
        ])
        .status()
        .map_err(|e| CredError::SecretTool(e.to_string()))?;
    if !status.success() {
        return Err(CredError::SecretTool(
            "security add-generic-password failed".into(),
        ));
    }
    Ok(())
}

#[cfg(not(any(target_os = "linux", target_os = "macos")))]
fn store_secret(_key: &str, _value: &str) -> Result<(), CredError> {
    Ok(())
}
