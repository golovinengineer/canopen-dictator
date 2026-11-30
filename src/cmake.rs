// SPDX-License-Identifier: MIT OR Apache-2.0

//! `dictator cmake`: the CMake package from `cmake/`, written to a per-user
//! directory and registered in CMake's user package registry, so a plain
//! `find_package(Dictator)` works however Dictator was installed.

use std::fs;
use std::io::ErrorKind;
use std::path::PathBuf;

use anyhow::{Context, Result, anyhow, bail};

const FILES: [(&str, &str); 3] = [
    ("Dictator.cmake", include_str!("../cmake/Dictator.cmake")),
    (
        "DictatorConfig.cmake",
        include_str!("../cmake/DictatorConfig.cmake"),
    ),
    (
        "DictatorConfigVersion.cmake",
        include_str!("../cmake/DictatorConfigVersion.cmake"),
    ),
];

fn home() -> Result<PathBuf> {
    std::env::var_os("HOME")
        .filter(|v| !v.is_empty())
        .map(PathBuf::from)
        .ok_or_else(|| anyhow!("HOME is not set"))
}

/// `%LOCALAPPDATA%` on Windows, Application Support on macOS,
/// `$XDG_DATA_HOME` (or `~/.local/share`) elsewhere.
pub fn dir() -> Result<PathBuf> {
    let base = if cfg!(windows) {
        std::env::var_os("LOCALAPPDATA")
            .filter(|v| !v.is_empty())
            .map(PathBuf::from)
            .ok_or_else(|| anyhow!("LOCALAPPDATA is not set"))?
    } else if cfg!(target_os = "macos") {
        home()?.join("Library/Application Support")
    } else {
        match std::env::var_os("XDG_DATA_HOME").filter(|v| !v.is_empty()) {
            Some(data) => PathBuf::from(data),
            None => home()?.join(".local/share"),
        }
    };
    Ok(base.join("dictator").join("cmake"))
}

/// A fixed entry name, so installing again replaces the entry.
#[cfg(not(windows))]
fn registry_entry() -> Result<PathBuf> {
    Ok(home()?.join(".cmake/packages/Dictator/dictator"))
}

/// On Windows the user package registry is in the registry: sets the fixed
/// entry to `dir`, or deletes it if `None`. Returns the entry, or `None` if
/// there was none to delete.
#[cfg(windows)]
fn windows_registry(dir: Option<&std::path::Path>) -> Result<Option<PathBuf>> {
    use std::ffi::OsStr;
    use std::os::windows::ffi::OsStrExt;
    use windows_sys::Win32::Foundation::{ERROR_FILE_NOT_FOUND, ERROR_SUCCESS};
    use windows_sys::Win32::System::Registry::{
        HKEY_CURRENT_USER, REG_SZ, RegDeleteKeyValueW, RegSetKeyValueW,
    };

    const KEY: &str = r"Software\Kitware\CMake\Packages\Dictator";
    let wide = |s: &OsStr| s.encode_wide().chain([0]).collect::<Vec<u16>>();
    let (key, name) = (wide(KEY.as_ref()), wide("dictator".as_ref()));
    // SAFETY: the strings are NUL-terminated and the data length is in bytes.
    let err = match dir {
        Some(dir) => {
            let data = wide(dir.as_os_str());
            unsafe {
                RegSetKeyValueW(
                    HKEY_CURRENT_USER,
                    key.as_ptr(),
                    name.as_ptr(),
                    REG_SZ,
                    data.as_ptr().cast(),
                    (data.len() * 2) as u32,
                )
            }
        }
        None => unsafe { RegDeleteKeyValueW(HKEY_CURRENT_USER, key.as_ptr(), name.as_ptr()) },
    };
    let entry = PathBuf::from(format!(r"HKEY_CURRENT_USER\{KEY}\dictator"));
    match err {
        ERROR_SUCCESS => Ok(Some(entry)),
        ERROR_FILE_NOT_FOUND if dir.is_none() => Ok(None),
        _ => Err(std::io::Error::from_raw_os_error(err as i32)).with_context(|| {
            let verb = if dir.is_some() { "writing" } else { "removing" };
            format!("{verb} {}", entry.display())
        }),
    }
}

/// Write the package, defaulting `DICTATOR_EXECUTABLE` to this binary, and
/// register it. Returns the files written.
pub fn install() -> Result<Vec<PathBuf>> {
    let exe = std::env::current_exe();
    // Not on Windows, where it gives a \\?\ path.
    #[cfg(not(windows))]
    let exe = exe.and_then(fs::canonicalize);
    let exe = exe.context("finding the dictator binary")?;
    // Windows paths take `/`, which CMake needs no escape for.
    let exe = exe
        .to_str()
        .ok_or_else(|| anyhow!("{} is not a UTF-8 path", exe.display()))?
        .replace('\\', if cfg!(windows) { "/" } else { "\\\\" })
        .replace('"', "\\\"")
        .replace('$', "\\$");
    // find_package always runs the version file first, so the default set
    // there reaches the config file too. EXISTS also replaces a cached path
    // from an earlier install whose binary has since moved.
    let default = format!(
        "if(NOT EXISTS \"${{DICTATOR_EXECUTABLE}}\")\n  \
         set(DICTATOR_EXECUTABLE \"{exe}\" CACHE FILEPATH \"dictator executable\" FORCE)\n\
         endif()\n"
    );
    let dir = dir()?;
    let mut written = Vec::new();
    let files = FILES.iter().map(|(name, text)| {
        let text = if *name == "DictatorConfigVersion.cmake" {
            format!("{default}{text}")
        } else {
            text.to_string()
        };
        (dir.join(name), text)
    });
    #[cfg(not(windows))]
    let files = files.chain([(registry_entry()?, dir.display().to_string())]);
    for (path, text) in files {
        let parent = path.parent().expect("package files are in a directory");
        fs::create_dir_all(parent).with_context(|| format!("creating {}", parent.display()))?;
        fs::write(&path, text).with_context(|| format!("writing {}", path.display()))?;
        written.push(path);
    }
    #[cfg(windows)]
    written.extend(windows_registry(Some(&dir))?);
    Ok(written)
}

/// `dictator cmake install | uninstall | dir`.
pub fn command(args: &[String]) -> Result<()> {
    match args {
        [cmd] if cmd == "install" => {
            for path in install()? {
                println!("wrote {}", path.display());
            }
        }
        [cmd] if cmd == "uninstall" => {
            let dir = dir()?;
            let files = FILES.iter().map(|(name, _)| dir.join(name));
            #[cfg(not(windows))]
            let files = files.chain([registry_entry()?]);
            for path in files {
                match fs::remove_file(&path) {
                    Ok(()) => println!("removed {}", path.display()),
                    Err(e) if e.kind() == ErrorKind::NotFound => {}
                    Err(e) => {
                        return Err(e).with_context(|| format!("removing {}", path.display()));
                    }
                }
            }
            #[cfg(windows)]
            if let Some(entry) = windows_registry(None)? {
                println!("removed {}", entry.display());
            }
            match fs::remove_dir(&dir) {
                Err(e)
                    if e.kind() != ErrorKind::NotFound
                        && e.kind() != ErrorKind::DirectoryNotEmpty =>
                {
                    return Err(e).with_context(|| format!("removing {}", dir.display()));
                }
                _ => {}
            }
        }
        [cmd] if cmd == "dir" => println!("{}", dir()?.display()),
        _ => bail!("cmake needs one of install, uninstall, dir"),
    }
    Ok(())
}
