//! Per-user supplier configuration. The API key stays in the OS credential store.
use anyhow::Result;

#[cfg(target_os = "linux")]
mod store {
    use anyhow::{Context, Result, bail, ensure};
    use std::io::Write;
    use std::process::{Command, Stdio};

    // Shared with the original Copperfold setup prompt.
    const ATTRIBUTES: [&str; 4] = [
        "application",
        "org.copperfold.Copperfold",
        "service",
        "mouser-search",
    ];

    pub fn read() -> Result<Option<String>> {
        let output = Command::new("secret-tool")
            .arg("lookup")
            .args(ATTRIBUTES)
            .stdin(Stdio::null())
            .output()
            .context("Install secret-tool to access the Linux credential store")?;
        if !output.status.success() {
            if output.status.code() == Some(1) && output.stderr.is_empty() {
                return Ok(None);
            }
            bail!("Could not read the Mouser key from the Linux credential store");
        }
        let text = String::from_utf8(output.stdout).context("Invalid saved key encoding")?;
        Ok(Some(text.trim().to_owned()))
    }
    pub fn change(key: Option<&str>) -> Result<()> {
        if let Some(key) = key {
            let mut child = Command::new("secret-tool")
                .args(["store", "--label=Copperfold — Mouser Search API"])
                .args(ATTRIBUTES)
                .stdin(Stdio::piped())
                .stderr(Stdio::null())
                .spawn()
                .context("Install secret-tool to save the Mouser key")?;
            let write = child
                .stdin
                .take()
                .expect("piped stdin")
                .write_all(key.as_bytes());
            let status = child.wait()?;
            write?;
            ensure!(
                status.success(),
                "Could not save the Mouser key in the Linux credential store"
            );
        } else if read()?.is_some() {
            let status = Command::new("secret-tool")
                .arg("clear")
                .args(ATTRIBUTES)
                .status()?;
            ensure!(status.success(), "Could not remove the Mouser key");
        }
        Ok(())
    }
}
#[cfg(any(target_os = "macos", windows))]
mod store {
    use anyhow::{Context, Result};
    fn entry() -> Result<keyring::Entry> {
        Ok(keyring::Entry::new(
            "org.copperfold.Copperfold",
            "mouser-search",
        )?)
    }
    pub fn read() -> Result<Option<String>> {
        match entry()?.get_password() {
            Ok(key) => Ok(Some(key)),
            Err(keyring::Error::NoEntry) => Ok(None),
            Err(_) => anyhow::bail!("Could not access the Mouser key in your credential store"),
        }
    }
    pub fn change(key: Option<&str>) -> Result<()> {
        let entry = entry()?;
        if let Some(key) = key {
            entry
                .set_password(key)
                .context("Could not save the Mouser key")?;
        } else {
            match entry.delete_credential() {
                Ok(()) | Err(keyring::Error::NoEntry) => (),
                Err(_) => anyhow::bail!("Could not remove the Mouser key"),
            }
        }
        Ok(())
    }
}
pub(super) use store::change;

pub(super) fn configured() -> Result<bool> {
    Ok(store::read()?.is_some_and(|key| !key.is_empty()))
}

pub(super) fn read() -> Result<String> {
    store::read()?.filter(|s| !s.is_empty()).ok_or_else(|| {
        anyhow::anyhow!("Set your Mouser Search API key in Preferences / Parts Providers.")
    })
}
