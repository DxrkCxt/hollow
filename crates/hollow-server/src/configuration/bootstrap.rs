// SPDX-License-Identifier: GPL-3.0-only

use std::fs;
use std::io::{self, ErrorKind};
use std::path::Path;

use super::features::write_default_settings_tree;

pub(super) fn initialize(
    config_path: &Path,
    root: &Path,
    default_config: &str,
) -> io::Result<String> {
    let staging = root.join(".hollow-init");
    fs::create_dir_all(&staging)?;
    // Keep the lock file in place so every initializer opens the same file.
    let lock = fs::File::options()
        .read(true)
        .write(true)
        .create(true)
        .truncate(false)
        .open(staging.join("lock"))?;
    lock.lock()?;

    if exists(config_path)? {
        return fs::read_to_string(config_path);
    }

    // An interrupted startup may leave staged files. Rewrite them before publishing.
    let staged_config = staging.join("config.yml");
    fs::write(&staged_config, default_config)?;
    let settings = root.join("settings");
    let config_uses_settings_path = config_path
        .file_name()
        .is_some_and(|name| name.eq_ignore_ascii_case("settings"));
    if !config_uses_settings_path && !exists(&settings)? {
        write_default_settings_tree(&staging)?;
        publish(&staging.join("settings"), &settings)?;
    }
    // Publish the config last. Readers opening it can also see the complete settings tree.
    publish(&staged_config, config_path)?;
    fs::read_to_string(config_path)
}

fn publish(staged: &Path, destination: &Path) -> io::Result<()> {
    if !exists(destination)?
        && let Err(error) = fs::rename(staged, destination)
        && !exists(destination)?
    {
        return Err(error);
    }
    Ok(())
}

fn exists(path: &Path) -> io::Result<bool> {
    match fs::symlink_metadata(path) {
        Ok(_) => Ok(true),
        Err(error) if error.kind() == ErrorKind::NotFound => Ok(false),
        Err(error) => Err(error),
    }
}
