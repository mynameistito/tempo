//! Per-user offline installer. The embedded executable needs no runtime downloads.
use std::{env, fs, io, io::Write, path::PathBuf, process::Command};
const EXE: &[u8] = include_bytes!(env!("TEMPO_BINARY"));
fn install() -> io::Result<()> {
    let sandbox = env::var_os("TEMPO_INSTALL_TEST").map(PathBuf::from);
    let base = sandbox.clone().unwrap_or_else(|| {
        PathBuf::from(env::var_os("LOCALAPPDATA").expect("Windows profile")).join("Programs")
    });
    let dest = base.join("Tempo");
    if sandbox.is_none() {
        println!(
            "Install Tempo for this account in {}? [y/N]",
            dest.display()
        );
        let mut answer = String::new();
        io::stdin().read_line(&mut answer)?;
        if !answer.trim().eq_ignore_ascii_case("y") {
            return Ok(());
        }
    }
    fs::create_dir_all(&dest)?;
    let path = dest.join("Tempo.exe");
    let temp = dest.join("Tempo.new");
    let mut file = fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(&temp)?;
    file.write_all(EXE)?;
    file.sync_all()?;
    drop(file);
    if let Err(e) = fs::rename(&temp, &path) {
        fs::remove_file(&temp)?;
        return Err(e);
    }
    if sandbox.is_none() {
        let status=Command::new("powershell.exe").env("TEMPO_EXE",&path).args(["-NoProfile","-NonInteractive","-Command",
 r#"$ErrorActionPreference='Stop'; $w=New-Object -ComObject WScript.Shell; $l=$w.CreateShortcut((Join-Path ([Environment]::GetFolderPath('Programs')) 'Tempo.lnk')); $l.TargetPath=$env:TEMPO_EXE; $l.Save()"#]).status()?;
        if !status.success() {
            return Err(io::Error::other("Could not create Start menu shortcut"));
        }
    }
    println!("Installed {}", path.display());
    Ok(())
}
fn main() {
    if let Err(e) = install() {
        eprintln!("Close Tempo and stop its tray scheduler before updating. {e}");
        std::process::exit(1)
    }
}
