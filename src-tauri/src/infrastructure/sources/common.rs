//! Helpers de sistema de arquivos compartilhados pelas fontes de saves.

use std::{fs, path::Path};

use chrono::{DateTime, Utc};

use crate::error::{AppResult, is_file_in_use};

/// Lê o arquivo; `None` se ele estiver aberto com exclusividade por outro processo
/// (ex.: o emulador rodando o jogo no Windows).
pub fn read_unless_in_use(path: &Path) -> AppResult<Option<Vec<u8>>> {
    match fs::read(path) {
        Ok(bytes) => Ok(Some(bytes)),
        Err(err) if is_file_in_use(&err) => Ok(None),
        Err(err) => Err(err.into()),
    }
}

pub fn sorted_entries(dir: &Path) -> AppResult<Vec<fs::DirEntry>> {
    let mut entries: Vec<_> = fs::read_dir(dir)?.filter_map(Result::ok).collect();
    entries.sort_by_key(|e| e.file_name());
    Ok(entries)
}

pub fn modified_at(path: &Path) -> Option<DateTime<Utc>> {
    fs::metadata(path).and_then(|m| m.modified()).ok().map(DateTime::<Utc>::from)
}
