use std::{
    fs::{self, File, Permissions},
    io::Write,
    os::unix::fs::PermissionsExt,
    path::{Path, PathBuf},
};

use anyhow::{Context, Result, ensure};

use crate::{APP_ID, updates};

const ENTRY: &str = include_str!("../packaging/org.twome.Twome.desktop");
const ICON: &[u8] = include_bytes!("../twome_colored.svg");

pub fn install() -> Result<PathBuf> {
    let executable = updates::executable_path()?;
    let command = exec(&executable)?;
    let entry = ENTRY.replace("Exec=twome\n", &format!("Exec={command}\n"));

    let data = dirs::data_dir().context("Could not locate the user data directory")?;
    let applications = data.join("applications");
    let desktop_file = applications.join(format!("{APP_ID}.desktop"));
    let icon_file = data.join(format!("icons/hicolor/scalable/apps/{APP_ID}.svg"));
    fs::create_dir_all(&applications)?;
    let directory = File::open(&applications)?;
    directory.lock()?;

    // Install the icon before publishing the entry that refers to it.
    write_asset(&icon_file, ICON)?;
    write_asset(&desktop_file, entry.as_bytes())?;
    Ok(desktop_file)
}

fn write_asset(path: &Path, data: &[u8]) -> Result<()> {
    let parent = path
        .parent()
        .context("Desktop asset has no parent directory")?;
    fs::create_dir_all(parent)?;
    let mut temporary = tempfile::NamedTempFile::new_in(parent)?;
    temporary.write_all(data)?;
    temporary
        .as_file()
        .set_permissions(Permissions::from_mode(0o644))?;
    temporary
        .persist(path)
        .with_context(|| format!("Install {}", path.display()))?;
    Ok(())
}

fn exec_argument(argument: &str) -> String {
    if !argument.is_empty()
        && argument
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || b"/._-".contains(&byte))
    {
        return argument.to_owned();
    }
    let argument = argument.replace('%', "%%");
    let mut result = String::from("\"");
    for character in argument.chars() {
        if matches!(character, '"' | '`' | '$' | '\\') {
            result.push('\\');
        }
        result.push(character);
    }
    result.push('"');
    // Exec quoting is interpreted after the desktop-entry string escaping.
    result.replace('\\', "\\\\")
}

fn exec(executable: &Path) -> Result<String> {
    let executable = executable.to_str().context("Launcher path must be UTF-8")?;
    ensure!(
        !executable.contains(['=', '\n', '\r', '\t']),
        "Launcher path contains characters unsupported by .desktop files"
    );
    let mut words = Vec::new();
    // GIO checks the first word before expanding literal percent signs.
    if executable.contains('%') {
        words.extend(["env".into(), "--".into()]);
    }
    words.push(exec_argument(executable));
    Ok(words.join(" "))
}
