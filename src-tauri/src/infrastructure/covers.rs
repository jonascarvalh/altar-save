//! Capas escolhidas pelo usuário, em arquivos na pasta de dados do app.
//!
//! O nome do arquivo é `<hash do ID da unidade>-<hash do conteúdo>.<ext>`:
//! - o primeiro hash evita qualquer problema de caracteres do ID e travessia de diretório;
//! - o segundo muda quando a imagem muda, então a interface nunca mostra uma capa em cache.

use std::{
    fs,
    path::{Path, PathBuf},
};

use crate::{
    domain::{hashing::sha256_hex, ports::CoverStore},
    error::{AppError, AppResult},
};

pub struct FsCoverStore {
    dir: PathBuf,
}

impl FsCoverStore {
    pub fn new(dir: impl Into<PathBuf>) -> Self {
        Self { dir: dir.into() }
    }

    fn prefix(unit_id: &str) -> String {
        format!("{}-", &sha256_hex(unit_id.as_bytes())[..16])
    }

    /// Arquivos de capa da unidade (normalmente zero ou um).
    fn files_of(&self, unit_id: &str) -> Vec<PathBuf> {
        let prefix = Self::prefix(unit_id);
        fs::read_dir(&self.dir)
            .into_iter()
            .flatten()
            .filter_map(Result::ok)
            .filter(|e| e.file_name().to_string_lossy().starts_with(&prefix))
            .map(|e| e.path())
            .collect()
    }
}

impl CoverStore for FsCoverStore {
    fn get(&self, unit_id: &str) -> Option<PathBuf> {
        self.files_of(unit_id).into_iter().find(|p| p.is_file() && !is_temp(p))
    }

    fn save(&self, unit_id: &str, bytes: &[u8], extension: &str) -> AppResult<()> {
        if extension.is_empty() || !extension.chars().all(|c| c.is_ascii_alphanumeric()) {
            return Err(AppError::Internal(format!("Extensão de capa inválida: {extension}")));
        }
        fs::create_dir_all(&self.dir)?;

        let name = format!("{}{}.{extension}", Self::prefix(unit_id), &sha256_hex(bytes)[..12]);
        let target = self.dir.join(&name);
        let tmp = self.dir.join(format!("{name}.tmp"));
        fs::write(&tmp, bytes)?;
        fs::rename(&tmp, &target)?;

        // Só depois de gravar a nova: se falhar, a capa antiga continua valendo.
        for old in self.files_of(unit_id).into_iter().filter(|p| *p != target) {
            let _ = fs::remove_file(old);
        }
        Ok(())
    }

    fn remove(&self, unit_id: &str) -> AppResult<()> {
        for file in self.files_of(unit_id) {
            fs::remove_file(file)?;
        }
        Ok(())
    }
}

fn is_temp(path: &Path) -> bool {
    path.extension().is_some_and(|e| e == "tmp")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn saves_replaces_and_removes() {
        let tmp = tempfile::tempdir().unwrap();
        let store = FsCoverStore::new(tmp.path().join("covers"));
        assert!(store.get("gba/saves/A").is_none());

        store.save("gba/saves/A", b"one", "png").unwrap();
        let first = store.get("gba/saves/A").unwrap();
        assert_eq!(fs::read(&first).unwrap(), b"one");

        // Imagem nova: caminho novo (evita cache) e a antiga some.
        store.save("gba/saves/A", b"two", "jpg").unwrap();
        let second = store.get("gba/saves/A").unwrap();
        assert_ne!(first, second);
        assert!(!first.exists());
        assert_eq!(fs::read(&second).unwrap(), b"two");

        // Capas de outras unidades não se misturam.
        assert!(store.get("gba/saves/B").is_none());

        store.remove("gba/saves/A").unwrap();
        assert!(store.get("gba/saves/A").is_none());
    }

    #[test]
    fn rejects_unsafe_extension() {
        let tmp = tempfile::tempdir().unwrap();
        let store = FsCoverStore::new(tmp.path());
        assert!(store.save("x", b"a", "../png").is_err());
        assert!(store.save("x", b"a", "").is_err());
    }
}
