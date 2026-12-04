//! Fonte mGBA: arquivos `.sav` (um por jogo) numa pasta.
//!
//! O mGBA grava o `.sav` **ao lado da ROM**, a menos que `savegamePath` esteja definido em
//! `config.ini`. Por isso a pasta é detectada pela configuração quando existe e, senão, sugerida
//! a partir das ROMs abertas recentemente (`qt.ini`). O usuário sempre pode escolher outra.

use std::{
    collections::{HashMap, HashSet},
    fs,
    path::{Path, PathBuf},
    sync::Arc,
    time::Duration,
};

use super::{
    common::{modified_at, read_unless_in_use, sorted_entries},
    ini::Ini,
};
use crate::{
    domain::{
        hashing::sha256_hex,
        models::{FileEntry, FolderOrigin, GbaSettings, SaveFolderCandidate, SourceInfo, SyncUnit, UnitKind},
        ports::{CoverStore, RemoteScope, SaveSource, SourceScan},
    },
    error::AppResult,
    infrastructure::fs_store::TEMP_MARKER,
};

pub const GBA_ID: &str = "gba";
const GROUP: &str = "Jogos de GBA";
const PROCESS_NAMES: &[&str] = &["mgba"];
const DEBOUNCE: Duration = Duration::from_secs(5);
const SAVE_EXTENSION: &str = "sav";

// ---------------------------------------------------------------------------
// Detecção a partir da configuração do mGBA
// ---------------------------------------------------------------------------

/// Pastas de configuração conhecidas do mGBA (Windows, Linux e Flatpak).
pub fn config_dirs() -> Vec<PathBuf> {
    let mut dirs_found = Vec::new();
    if let Some(config) = dirs::config_dir() {
        // Windows usa `mGBA`; Linux usa `mgba`. Testar os dois cobre os dois.
        dirs_found.push(config.join("mGBA"));
        dirs_found.push(config.join("mgba"));
    }
    if let Some(home) = dirs::home_dir() {
        dirs_found.push(home.join(".var/app/io.mgba.mGBA/config/mgba"));
    }
    dirs_found
}

#[derive(Debug, Default, PartialEq, Eq)]
pub struct MgbaDetection {
    pub config_found: bool,
    /// `savegamePath` definido no mGBA.
    pub configured_dir: Option<PathBuf>,
    /// Pastas das ROMs recentes (e da última pasta aberta), da mais recente para a mais antiga.
    pub recent_rom_dirs: Vec<PathBuf>,
}

pub fn detect(config_dirs: &[PathBuf]) -> MgbaDetection {
    let mut detection = MgbaDetection::default();
    let mut seen = HashSet::new();

    for dir in config_dirs {
        let config = fs::read_to_string(dir.join("config.ini")).ok().map(|t| Ini::parse(&t));
        let qt = fs::read_to_string(dir.join("qt.ini")).ok().map(|t| Ini::parse(&t));
        detection.config_found |= config.is_some();

        if let Some(config) = &config {
            let ports = |key| ["ports.qt", "ports.sdl"].iter().find_map(|s| config.get(s, key)).filter(|v| !v.is_empty());

            if detection.configured_dir.is_none()
                && let Some(path) = ports("savegamePath").map(PathBuf::from).filter(|p| p.is_dir())
            {
                detection.configured_dir = Some(path);
            }
        }

        // ROMs recentes primeiro; `lastDirectory` (último diálogo de arquivo) por último.
        let recent = qt.iter().flat_map(|qt| qt.values_sorted("mru")).filter_map(|rom| {
            Path::new(unquote(rom)).parent().map(Path::to_path_buf)
        });
        let last = config
            .iter()
            .filter_map(|c| ["ports.qt", "ports.sdl"].iter().find_map(|s| c.get(s, "lastDirectory")))
            .filter(|v| !v.is_empty())
            .map(|v| PathBuf::from(unquote(v)));

        for path in recent.chain(last).filter(|p| p.is_dir()) {
            if seen.insert(path.clone()) {
                detection.recent_rom_dirs.push(path);
            }
        }
    }
    detection
}

/// O QSettings pode gravar valores entre aspas.
fn unquote(value: &str) -> &str {
    value.trim().trim_matches('"')
}

// ---------------------------------------------------------------------------
// Fonte
// ---------------------------------------------------------------------------

pub struct MgbaSource {
    saves_dir: Option<PathBuf>,
    detection: MgbaDetection,
    covers: Arc<dyn CoverStore>,
}

impl MgbaSource {
    pub fn new(settings: &GbaSettings, covers: Arc<dyn CoverStore>) -> Self {
        Self::with_config_dirs(settings, &config_dirs(), covers)
    }

    pub fn with_config_dirs(settings: &GbaSettings, config_dirs: &[PathBuf], covers: Arc<dyn CoverStore>) -> Self {
        let detection = detect(config_dirs);
        let saves_dir = settings
            .saves_dir
            .as_deref()
            .map(str::trim)
            .filter(|d| !d.is_empty())
            .map(|d| normalize_saves_dir(Path::new(d)))
            .or_else(|| detection.configured_dir.clone());
        Self { saves_dir, detection, covers }
    }

    /// Pré-visualização para uma pasta escolhida, sem salvar nada.
    pub fn preview(saves_dir: Option<&str>, covers: Arc<dyn CoverStore>) -> SourceInfo {
        let settings = GbaSettings { saves_dir: saves_dir.map(str::to_string), ..Default::default() };
        Self::new(&settings, covers).info()
    }

    /// Pastas que provavelmente têm os saves do usuário, para ele escolher com um clique.
    pub fn candidates(covers: Arc<dyn CoverStore>) -> Vec<SaveFolderCandidate> {
        let source = Self::new(&GbaSettings::default(), covers);
        let configured = source.detection.configured_dir.iter().map(|d| (d.clone(), FolderOrigin::Configured));
        let recent = source.detection.recent_rom_dirs.iter().map(|d| (d.clone(), FolderOrigin::RecentRom));

        let mut seen = HashSet::new();
        configured
            .chain(recent)
            .filter(|(dir, _)| seen.insert(dir.clone()))
            .map(|(dir, origin)| SaveFolderCandidate {
                saves: save_names(&dir),
                dir: dir.display().to_string(),
                origin,
            })
            .collect()
    }

    fn unit(path: &Path, name: &str) -> AppResult<SyncUnit> {
        let stem = stem_of(name);
        let bytes = read_unless_in_use(path)?;
        let files = bytes
            .as_ref()
            .map(|bytes| FileEntry {
                path: name.to_string(),
                sha256: sha256_hex(bytes),
                size: bytes.len() as u64,
                volatile: false,
            })
            .into_iter()
            .collect();
        Ok(SyncUnit {
            id: format!("{GBA_ID}/saves/{stem}"),
            source_id: GBA_ID.into(),
            group: GROUP.into(),
            title: stem,
            subtitle: Some(name.to_string()),
            tags: Vec::new(),
            kind: UnitKind::File,
            local_path: path.to_path_buf(),
            files,
            exists_locally: true,
            modified_at: modified_at(path),
            busy: bytes.is_none(),
        })
    }
}

/// Aceita a pasta, ou um arquivo dentro dela (um `.sav` ou a ROM).
pub fn normalize_saves_dir(path: &Path) -> PathBuf {
    if path.is_file() { path.parent().unwrap_or(path).to_path_buf() } else { path.to_path_buf() }
}

fn is_save_file(name: &str) -> bool {
    !name.starts_with('.')
        && !name.contains(TEMP_MARKER)
        && Path::new(name).extension().is_some_and(|e| e.eq_ignore_ascii_case(SAVE_EXTENSION))
}

/// `Pokemon - Emerald.sav` → `Pokemon - Emerald`.
fn stem_of(name: &str) -> String {
    Path::new(name).file_stem().map_or_else(|| name.to_string(), |s| s.to_string_lossy().into_owned())
}

fn save_names(dir: &Path) -> Vec<String> {
    sorted_entries(dir)
        .unwrap_or_default()
        .into_iter()
        .filter(|e| e.file_type().is_ok_and(|t| t.is_file()))
        .map(|e| e.file_name().to_string_lossy().into_owned())
        .filter(|name| is_save_file(name))
        .collect()
}

impl SaveSource for MgbaSource {
    fn id(&self) -> &str {
        GBA_ID
    }

    fn info(&self) -> SourceInfo {
        let dir = self.saves_dir.as_deref();
        let cards = dir.filter(|d| d.is_dir()).map(save_names).unwrap_or_default();
        let message = match dir {
            None => Some("Escolha a pasta onde o mGBA grava os .sav (por padrão, a mesma pasta da ROM).".to_string()),
            Some(d) if !d.is_dir() => Some(format!("Pasta não encontrada: {}", d.display())),
            Some(_) if cards.is_empty() => Some(
                "Nenhum .sav nesta pasta ainda. O mGBA só cria o arquivo depois que o jogo salva (o save do jogo, não o save state)."
                    .to_string(),
            ),
            Some(_) => None,
        };
        SourceInfo {
            id: GBA_ID.into(),
            name: "mGBA".into(),
            detected: dir.is_some_and(Path::is_dir),
            data_dir: dir.map(|d| d.display().to_string()),
            saves_dir: dir.map(|d| d.display().to_string()),
            config_found: self.detection.config_found,
            portable: false,
            cards,
            message,
        }
    }

    fn scan(&self) -> AppResult<SourceScan> {
        let Some(dir) = self.saves_dir.as_deref().filter(|d| d.is_dir()) else {
            return Ok(SourceScan::default());
        };

        let mut scan = SourceScan::default();
        // Jogos salvos em outra máquina chegam aqui como `<nome>.sav`.
        scan.remote_scopes.push(RemoteScope {
            id_prefix: format!("{GBA_ID}/saves/"),
            kind: UnitKind::File,
            group: Some(GROUP.into()),
            local_parent: dir.to_path_buf(),
            local_suffix: format!(".{SAVE_EXTENSION}"),
        });

        for entry in sorted_entries(dir)? {
            let name = entry.file_name().to_string_lossy().into_owned();
            if entry.file_type()?.is_file() && is_save_file(&name) {
                scan.units.push(Self::unit(&entry.path(), &name)?);
            }
        }
        Ok(scan)
    }

    fn watch_paths(&self) -> Vec<PathBuf> {
        self.saves_dir.iter().filter(|d| d.is_dir()).cloned().collect()
    }

    fn watch_debounce(&self) -> Duration {
        DEBOUNCE
    }

    /// A pasta costuma ser a das ROMs (e dos downloads): só o nível de cima e só `.sav`.
    fn watch_recursive(&self) -> bool {
        false
    }

    fn is_save_path(&self, path: &Path) -> bool {
        path.file_name().is_some_and(|n| is_save_file(&n.to_string_lossy()))
    }

    fn process_names(&self) -> &'static [&'static str] {
        PROCESS_NAMES
    }

    fn find_covers(&self, units: &[SyncUnit]) -> HashMap<String, PathBuf> {
        units.iter().filter_map(|u| Some((u.id.clone(), self.covers.get(&u.id)?))).collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::infrastructure::covers::FsCoverStore;

    fn covers(root: &Path) -> Arc<dyn CoverStore> {
        Arc::new(FsCoverStore::new(root.join("covers")))
    }

    fn source(root: &Path, saves: &Path) -> MgbaSource {
        let settings = GbaSettings { saves_dir: Some(saves.display().to_string()), ..Default::default() };
        MgbaSource::with_config_dirs(&settings, &[], covers(root))
    }

    #[test]
    fn scans_only_sav_files_in_the_top_level() {
        let tmp = tempfile::tempdir().unwrap();
        let dir = tmp.path().join("roms");
        fs::create_dir_all(dir.join("sub")).unwrap();
        fs::write(dir.join("Pokemon - Emerald.sav"), b"save").unwrap();
        fs::write(dir.join("Zelda.SAV"), b"zelda").unwrap();
        fs::write(dir.join("Pokemon - Emerald.gba"), b"rom").unwrap();
        fs::write(dir.join("Pokemon - Emerald.ss1"), b"state").unwrap();
        fs::write(dir.join(".hidden.sav"), b"x").unwrap();
        fs::write(dir.join(format!(".Zelda.sav{TEMP_MARKER}tmp")), b"x").unwrap();
        fs::write(dir.join("sub").join("Outro.sav"), b"x").unwrap();

        let scan = source(tmp.path(), &dir).scan().unwrap();
        let ids: Vec<_> = scan.units.iter().map(|u| u.id.as_str()).collect();
        assert_eq!(ids, vec!["gba/saves/Pokemon - Emerald", "gba/saves/Zelda"]);

        let unit = &scan.units[0];
        assert_eq!(unit.kind, UnitKind::File);
        assert_eq!(unit.subtitle.as_deref(), Some("Pokemon - Emerald.sav"));
        assert_eq!(unit.files.len(), 1);
        assert_eq!(unit.files[0].size, 4);

        let scope = &scan.remote_scopes[0];
        assert_eq!(scope.id_prefix, "gba/saves/");
        assert_eq!(scope.local_parent, dir);
        assert_eq!(scope.local_suffix, ".sav");
    }

    #[test]
    fn accepts_a_file_inside_the_folder() {
        let tmp = tempfile::tempdir().unwrap();
        let rom = tmp.path().join("Game.gba");
        fs::write(&rom, b"rom").unwrap();
        assert_eq!(normalize_saves_dir(&rom), tmp.path());
        assert_eq!(normalize_saves_dir(tmp.path()), tmp.path());
    }

    #[test]
    fn info_explains_each_situation() {
        let tmp = tempfile::tempdir().unwrap();
        let none = MgbaSource::with_config_dirs(&GbaSettings::default(), &[], covers(tmp.path()));
        assert!(!none.info().detected);
        assert!(none.info().message.unwrap().contains("Escolha a pasta"));

        let missing = source(tmp.path(), &tmp.path().join("nao-existe"));
        assert!(missing.info().message.unwrap().contains("não encontrada"));

        let empty = source(tmp.path(), tmp.path());
        let info = empty.info();
        assert!(info.detected);
        assert!(info.message.unwrap().contains("Nenhum .sav"));

        fs::write(tmp.path().join("G.sav"), b"x").unwrap();
        let info = source(tmp.path(), tmp.path()).info();
        assert_eq!(info.cards, vec!["G.sav"]);
        assert!(info.message.is_none());
    }

    #[test]
    fn watcher_filter_and_mode() {
        let tmp = tempfile::tempdir().unwrap();
        let s = source(tmp.path(), tmp.path());
        assert!(!s.watch_recursive());
        assert!(s.is_save_path(Path::new("/x/Game.sav")));
        assert!(s.is_save_path(Path::new("/x/Game.SAV")));
        assert!(!s.is_save_path(Path::new("/x/Game.gba")));
        assert!(!s.is_save_path(Path::new("/x/video.mp4")));
        assert!(!s.is_save_path(Path::new(&format!("/x/.Game.sav{TEMP_MARKER}tmp"))));
    }

    /// Reproduz o formato real: `savegamePath` vazio e ROMs recentes no `qt.ini`.
    fn mgba_config(root: &Path, savegame_path: &str, mru: &[&Path]) -> PathBuf {
        let cfg = root.join("mgba");
        fs::create_dir_all(&cfg).unwrap();
        fs::write(
            cfg.join("config.ini"),
            format!("[ports.qt]\nsavestatePath=\nsavegamePath={savegame_path}\nlastDirectory={}\n", root.join("last").display()),
        )
        .unwrap();
        let mru: String = mru.iter().enumerate().map(|(i, p)| format!("{i}={}\n", p.display())).collect();
        fs::write(cfg.join("qt.ini"), format!("[General]\nmaximized=true\n\n[mru]\n{mru}")).unwrap();
        cfg
    }

    #[test]
    fn detects_recent_rom_folders_when_savegame_path_is_empty() {
        let tmp = tempfile::tempdir().unwrap();
        let (a, b, last) = (tmp.path().join("A"), tmp.path().join("B"), tmp.path().join("last"));
        for d in [&a, &b, &last] {
            fs::create_dir_all(d).unwrap();
        }
        let cfg = mgba_config(tmp.path(), "", &[&a.join("one.gba"), &b.join("two.gba"), &a.join("three.gba")]);

        let detection = detect(&[cfg.clone()]);
        assert!(detection.config_found);
        assert_eq!(detection.configured_dir, None);
        // Mais recente primeiro, sem repetir, e a última pasta aberta por último.
        assert_eq!(detection.recent_rom_dirs, vec![a.clone(), b.clone(), last]);

        // Sem pasta configurada, nada é escolhido sozinho: o usuário confirma uma sugestão.
        let source = MgbaSource::with_config_dirs(&GbaSettings::default(), &[cfg], covers(tmp.path()));
        assert!(!source.info().detected);
    }

    #[test]
    fn savegame_path_wins_and_ignores_missing_dirs() {
        let tmp = tempfile::tempdir().unwrap();
        let saves = tmp.path().join("saves");
        fs::create_dir_all(&saves).unwrap();
        fs::write(saves.join("G.sav"), b"x").unwrap();

        let cfg = mgba_config(tmp.path(), &saves.display().to_string(), &[&tmp.path().join("gone").join("x.gba")]);
        let source = MgbaSource::with_config_dirs(&GbaSettings::default(), &[cfg.clone()], covers(tmp.path()));
        assert_eq!(source.info().saves_dir, Some(saves.display().to_string()));
        assert_eq!(source.scan().unwrap().units.len(), 1);
        // A pasta da ROM recente não existe mais: não vira sugestão.
        assert!(detect(&[cfg.clone()]).recent_rom_dirs.is_empty());

        // `savegamePath` apontando para pasta inexistente é ignorado.
        let cfg = mgba_config(tmp.path(), &tmp.path().join("gone").display().to_string(), &[]);
        assert_eq!(detect(&[cfg]).configured_dir, None);
    }

    #[test]
    fn explicit_setting_overrides_detection() {
        let tmp = tempfile::tempdir().unwrap();
        let (cfg_dir, mine) = (tmp.path().join("cfg"), tmp.path().join("mine"));
        fs::create_dir_all(&cfg_dir).unwrap();
        fs::create_dir_all(&mine).unwrap();
        let cfg = mgba_config(tmp.path(), &cfg_dir.display().to_string(), &[]);
        let settings = GbaSettings { saves_dir: Some(format!("  {}  ", mine.display())), ..Default::default() };
        let source = MgbaSource::with_config_dirs(&settings, &[cfg], covers(tmp.path()));
        assert_eq!(source.info().saves_dir, Some(mine.display().to_string()));
    }

    #[test]
    fn candidates_list_configured_then_recent_with_their_saves() {
        let tmp = tempfile::tempdir().unwrap();
        let rom_dir = tmp.path().join("roms");
        fs::create_dir_all(&rom_dir).unwrap();
        fs::write(rom_dir.join("G.sav"), b"x").unwrap();
        let cfg = mgba_config(tmp.path(), "", &[&rom_dir.join("G.gba")]);

        let source = MgbaSource::with_config_dirs(&GbaSettings::default(), &[cfg], covers(tmp.path()));
        let recent = source.detection.recent_rom_dirs.clone();
        assert_eq!(recent, vec![rom_dir.clone()]);
        assert_eq!(save_names(&rom_dir), vec!["G.sav"]);
    }

    #[test]
    fn exposes_covers_by_unit_id() {
        let tmp = tempfile::tempdir().unwrap();
        let dir = tmp.path().join("roms");
        fs::create_dir_all(&dir).unwrap();
        fs::write(dir.join("A.sav"), b"x").unwrap();
        fs::write(dir.join("B.sav"), b"x").unwrap();

        let store = FsCoverStore::new(tmp.path().join("covers"));
        store.save("gba/saves/A", b"img", "png").unwrap();

        let source = MgbaSource::with_config_dirs(
            &GbaSettings { saves_dir: Some(dir.display().to_string()), ..Default::default() },
            &[],
            Arc::new(store),
        );
        let units = source.scan().unwrap().units;
        let found = source.find_covers(&units);
        assert!(found.contains_key("gba/saves/A"));
        assert!(!found.contains_key("gba/saves/B"));
    }
}
