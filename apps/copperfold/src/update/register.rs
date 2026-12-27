use super::*;

pub(super) fn stable() -> Result<PathBuf> {
    #[cfg(target_os = "macos")]
    return Ok(directories::BaseDirs::new()
        .context("No home directory")?
        .home_dir()
        .join("Applications/Copperfold Managed.app/Contents/MacOS/copperfold"));
    #[cfg(not(target_os = "macos"))]
    Ok(root()?.join(bundle::APP))
}

#[cfg(not(windows))]
fn install_file(path: &Path, bytes: &[u8], check: bool) -> Result<()> {
    let dir = path.parent().unwrap();
    eda_engine::export::reject_links(dir)?;
    if path.try_exists()? || path.is_symlink() {
        ensure!(
            !path.is_symlink() && fs::read(path)? == bytes,
            "Existing registration at {}. Keep it or move it manually.",
            path.display()
        );
        return Ok(());
    }
    if check {
        return Ok(());
    }
    fs::create_dir_all(dir)?;
    let mut tmp = tempfile::NamedTempFile::new_in(dir)?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        tmp.as_file()
            .set_permissions(fs::Permissions::from_mode(0o644))?;
    }
    tmp.write_all(bytes)?;
    tmp.as_file().sync_all()?;
    tmp.persist_noclobber(path)?;
    Ok(())
}
#[cfg(target_os = "linux")]
fn desktop(path: &Path) -> Result<String> {
    let path = path.to_str().context("Non-Unicode launcher path")?;
    ensure!(
        !path.contains('=') && !path.chars().any(char::is_control),
        "Invalid desktop path"
    );
    let mut value = String::new();
    for c in path.chars() {
        if "\\\"$`".contains(c) {
            value.push('\\')
        }
        value.push(c);
    }
    let quoted = value.replace('\\', "\\\\").replace('%', "%%");
    Ok(include_str!("../../assets/linux/Copperfold.desktop")
        .replace("Exec=copperfold ", &format!("Exec=\"{quoted}\" ")))
}
#[cfg(target_os = "linux")]
fn register(path: &Path, check: bool) -> Result<()> {
    let dirs = directories::BaseDirs::new().context("No data directory")?;
    let data = dirs.data_dir();
    let entry = data.join("applications/Copperfold.desktop");
    let contents = desktop(path)?;
    install_file(&entry, contents.as_bytes(), true)?;
    let icons = data.join("icons/hicolor");
    macro_rules! sizes{
        ($($n:literal),*)=>{$(
            install_file(&icons.join(concat!($n,"x",$n,"/apps/copperfold.png")), include_bytes!(concat!("../../assets/icons/copperfold-",$n,".png")),check)?;
        )*}
    }
    sizes!("16", "32", "48", "64", "128", "256");
    install_file(
        &icons.join("scalable/apps/copperfold.svg"),
        include_bytes!("../../assets/icons/copperfold.svg"),
        check,
    )?;
    if check {
        return Ok(());
    }
    File::open(icons)?.set_modified(SystemTime::now())?;
    install_file(&entry, contents.as_bytes(), false)
}
#[cfg(windows)]
fn register(path: &Path, check: bool) -> Result<()> {
    let shell = std::env::var_os("SystemRoot").context("Missing Windows installation")?;
    let shell = PathBuf::from(shell).join("System32/WindowsPowerShell/v1.0/powershell.exe");
    let status = Command::new(shell)
        .args([
            "-NoProfile",
            "-NonInteractive",
            "-Command",
            r#"
$ErrorActionPreference='Stop'
$dir=[Environment]::GetFolderPath('Programs')
if (!$dir) {throw 'No personal Start menu'}
$path=Join-Path $dir 'Copperfold.lnk'
$w=New-Object -ComObject WScript.Shell
if (Test-Path -LiteralPath $path) {
    $s=$w.CreateShortcut($path)
    if ($s.TargetPath -ne $env:CF_LINK_TARGET -or $s.Arguments) {throw 'Existing Start menu entry'}
} elseif ($env:CF_LINK_WRITE -eq 'yes') {
    $tmp=Join-Path $dir (([guid]::NewGuid()).ToString()+'.lnk')
    $s=$w.CreateShortcut($tmp)
    $s.TargetPath=$env:CF_LINK_TARGET
    $s.IconLocation=$env:CF_LINK_TARGET+',0'
    $s.Save()
    [IO.File]::Move($tmp,$path)
}
"#,
        ])
        .env("CF_LINK_TARGET", path)
        .env("CF_LINK_WRITE", if check { "no" } else { "yes" })
        .status()?;
    ensure!(
        status.success(),
        "Cannot register Start menu shortcut. Check permissions and existing shortcuts."
    );
    Ok(())
}

pub(super) fn preflight() -> Result<()> {
    let path = stable()?;
    let dir = path.parent().unwrap();
    eda_engine::export::reject_links(dir)?;
    ensure!(
        !path.try_exists()? && !path.is_symlink(),
        "Existing application at {}. Start it or inspect manually.",
        path.display()
    );
    #[cfg(any(windows, target_os = "linux"))]
    register(&path, true)?;
    #[cfg(target_os = "macos")]
    ensure!(
        !dir.parent().unwrap().parent().unwrap().try_exists()?,
        "Existing managed app. Start it directly or inspect manually."
    );
    Ok(())
}
pub(super) fn create(source: &Path) -> Result<()> {
    preflight()?;
    let path = stable()?;
    let dir = path.parent().unwrap();
    #[cfg(target_os = "macos")]
    {
        let app = dir.parent().unwrap().parent().unwrap();
        fs::create_dir_all(app.parent().unwrap())?;
        fs::create_dir(app).context("Existing managed app · launch it or inspect manually")?;
        let contents = source.join("Copperfold.app/Contents");
        for name in ["Info.plist", "Resources/Copperfold.icns"] {
            install_file(
                &app.join("Contents").join(name),
                &fs::read(contents.join(name))?,
                false,
            )?;
        }
    }
    fs::create_dir_all(dir)?;
    let temp = tempfile::NamedTempFile::new_in(dir)?;
    fs::copy(source.join(bundle::APP), temp.path())?;
    temp.as_file().sync_all()?;
    #[cfg(target_os = "macos")]
    if let Some(q) = xattr::get(source.join("Copperfold.app"), "com.apple.quarantine")? {
        xattr::set(
            dir.parent().unwrap().parent().unwrap(),
            "com.apple.quarantine",
            &q,
        )?;
        xattr::set(temp.path(), "com.apple.quarantine", &q)?;
    }
    #[cfg(any(windows, target_os = "linux"))]
    register(&path, false)?;
    temp.persist_noclobber(&path)?;
    Ok(())
}

#[cfg(all(test, target_os = "linux"))]
#[test]
fn desktop_escapes_field_codes_and_quoted_characters() {
    let entry = desktop(Path::new("/home/Ω user/50%/bin/copperfold")).unwrap();
    assert!(entry.contains("Exec=\"/home/Ω user/50%%/bin/copperfold\" %f"));
    assert!(entry.contains("Icon=copperfold"));
    assert!(desktop(Path::new("/home/f\noo")).is_err());
    assert!(desktop(Path::new("/home/a=b")).is_err());
}
