//! Capas dos jogos: por URL, por arquivo local ou em lote a partir de um JSON.
//!
//! Toda imagem é validada pela assinatura dos primeiros bytes e copiada para a pasta do app:
//! depois disso a capa não depende mais da URL nem do arquivo original.

use std::{
    collections::HashMap,
    fs,
    path::{Path, PathBuf},
    sync::Arc,
};

use serde_json::Value;
use url::Url;

use crate::{
    domain::{
        models::{CoverFailure, CoverImportReport},
        ports::{CoverStore, HttpFetcher},
    },
    error::{AppError, AppResult},
};

const MAX_IMAGE_BYTES: usize = 8 * 1024 * 1024;
const MAX_JSON_BYTES: usize = 5 * 1024 * 1024;

/// Chaves aceitas nos JSONs de capas (em ordem de preferência).
const TITLE_KEYS: &[&str] = &["title", "name", "game", "titulo", "nome", "jogo"];
const COVER_KEYS: &[&str] = &["cover", "image", "img", "url", "thumbnail", "capa", "imagem", "coverUrl", "cover_url"];
const CONTAINER_KEYS: &[&str] = &["covers", "games", "items", "capas", "jogos"];

/// Save que pode receber uma capa.
#[derive(Debug, Clone)]
pub struct CoverTarget {
    pub unit_id: String,
    pub title: String,
}

pub struct CoverService {
    store: Arc<dyn CoverStore>,
    http: Arc<dyn HttpFetcher>,
}

impl CoverService {
    pub fn new(store: Arc<dyn CoverStore>, http: Arc<dyn HttpFetcher>) -> Self {
        Self { store, http }
    }

    pub async fn set_from_url(&self, unit_id: &str, url: &str) -> AppResult<()> {
        let bytes = self.http.get(url.trim(), MAX_IMAGE_BYTES).await?;
        self.store_image(unit_id, &bytes)
    }

    pub fn set_from_file(&self, unit_id: &str, path: &Path) -> AppResult<()> {
        let bytes = read_limited(path, MAX_IMAGE_BYTES)?;
        self.store_image(unit_id, &bytes)
    }

    pub fn clear(&self, unit_id: &str) -> AppResult<()> {
        self.store.remove(unit_id)
    }

    /// Lê um JSON (URL ou arquivo) e aplica as capas aos saves que combinam pelo título.
    /// Só baixa a imagem dos jogos que o usuário tem: o JSON pode listar centenas.
    pub async fn import(&self, location: &str, targets: &[CoverTarget]) -> AppResult<CoverImportReport> {
        let location = location.trim();
        let (text, base) = self.read_json(location).await?;
        let entries = parse_entries(&text)?;

        // Cada save recebe uma capa só; se o JSON repetir o jogo, vale a última entrada.
        let mut chosen: HashMap<&str, (&CoverTarget, &str)> = HashMap::new();
        let mut unmatched = 0;
        for (title, cover) in &entries {
            match match_target(title, targets) {
                Some(target) => {
                    chosen.insert(&target.unit_id, (target, cover));
                }
                None => unmatched += 1,
            }
        }

        let mut report = CoverImportReport { entries: entries.len(), unmatched, ..Default::default() };
        // Ordem estável (a do JSON/biblioteca) para o relatório não variar a cada execução.
        for target in targets {
            let Some((_, cover)) = chosen.get(target.unit_id.as_str()) else { continue };
            match self.apply_entry(&base, &target.unit_id, cover).await {
                Ok(()) => report.applied.push(target.title.clone()),
                Err(err) => report.failed.push(CoverFailure { title: target.title.clone(), reason: err.to_string() }),
            }
        }
        Ok(report)
    }

    async fn read_json(&self, location: &str) -> AppResult<(String, Base)> {
        if location.is_empty() {
            return Err(AppError::Validation("Informe a URL ou o arquivo do JSON.".into()));
        }
        let (bytes, base) = if is_http(location) {
            let url = Url::parse(location).map_err(|_| AppError::Validation(format!("URL inválida: {location}")))?;
            (self.http.get(location, MAX_JSON_BYTES).await?, Base::Url(url))
        } else {
            let path = PathBuf::from(location);
            let dir = path.parent().map(Path::to_path_buf).unwrap_or_default();
            (read_limited(&path, MAX_JSON_BYTES)?, Base::Dir(dir))
        };
        let text = String::from_utf8(bytes).map_err(|_| AppError::Validation("O JSON deve estar em UTF-8.".into()))?;
        Ok((text, base))
    }

    async fn apply_entry(&self, base: &Base, unit_id: &str, cover: &str) -> AppResult<()> {
        let bytes = match base.resolve(cover)? {
            Resolved::Url(url) => self.http.get(url.as_str(), MAX_IMAGE_BYTES).await?,
            Resolved::File(path) => read_limited(&path, MAX_IMAGE_BYTES)?,
        };
        self.store_image(unit_id, &bytes)
    }

    fn store_image(&self, unit_id: &str, bytes: &[u8]) -> AppResult<()> {
        let extension = image_extension(bytes).ok_or_else(|| {
            if looks_like_html(bytes) {
                AppError::Validation("Isso é uma página da web, não uma imagem. Use o link direto da imagem.".into())
            } else {
                AppError::Validation("O arquivo não é uma imagem PNG, JPEG, WebP ou GIF.".into())
            }
        })?;
        self.store.save(unit_id, bytes, extension)
    }
}

// ---------------------------------------------------------------------------
// Origem dos caminhos relativos do JSON
// ---------------------------------------------------------------------------

enum Base {
    Url(Url),
    Dir(PathBuf),
}

enum Resolved {
    Url(Url),
    File(PathBuf),
}

impl Base {
    /// Um JSON da internet só pode apontar para URLs: nunca para arquivos deste computador.
    fn resolve(&self, cover: &str) -> AppResult<Resolved> {
        let cover = cover.trim();
        match self {
            Base::Url(base) => {
                let url = base
                    .join(cover)
                    .map_err(|_| AppError::Validation(format!("Endereço de imagem inválido: {cover}")))?;
                if !matches!(url.scheme(), "http" | "https") {
                    return Err(AppError::Validation("Um JSON da internet só pode apontar para URLs http(s).".into()));
                }
                Ok(Resolved::Url(url))
            }
            Base::Dir(dir) => {
                if is_http(cover) {
                    let url = Url::parse(cover)
                        .map_err(|_| AppError::Validation(format!("Endereço de imagem inválido: {cover}")))?;
                    return Ok(Resolved::Url(url));
                }
                let path = Path::new(cover);
                Ok(Resolved::File(if path.is_absolute() { path.to_path_buf() } else { dir.join(path) }))
            }
        }
    }
}

fn is_http(value: &str) -> bool {
    let lower = value.get(..8).unwrap_or(value).to_ascii_lowercase();
    lower.starts_with("http://") || lower.starts_with("https://")
}

fn read_limited(path: &Path, max_bytes: usize) -> AppResult<Vec<u8>> {
    let meta = fs::metadata(path).map_err(|_| AppError::NotFound(format!("Arquivo não encontrado: {}", path.display())))?;
    if !meta.is_file() {
        return Err(AppError::Validation(format!("Não é um arquivo: {}", path.display())));
    }
    if meta.len() > max_bytes as u64 {
        return Err(AppError::Validation(format!("O arquivo passa do limite de {} MB.", max_bytes / (1024 * 1024))));
    }
    Ok(fs::read(path)?)
}

// ---------------------------------------------------------------------------
// Imagem
// ---------------------------------------------------------------------------

/// Formato pela assinatura dos bytes. SVG fica de fora de propósito: pode conter script.
pub fn image_extension(bytes: &[u8]) -> Option<&'static str> {
    match bytes {
        [0x89, b'P', b'N', b'G', 0x0D, 0x0A, 0x1A, 0x0A, ..] => Some("png"),
        [0xFF, 0xD8, 0xFF, ..] => Some("jpg"),
        [b'G', b'I', b'F', b'8', ..] => Some("gif"),
        [b'R', b'I', b'F', b'F', _, _, _, _, b'W', b'E', b'B', b'P', ..] => Some("webp"),
        _ => None,
    }
}

fn looks_like_html(bytes: &[u8]) -> bool {
    let head = String::from_utf8_lossy(&bytes[..bytes.len().min(512)]).to_ascii_lowercase();
    let head = head.trim_start();
    head.starts_with("<!doctype html") || head.starts_with("<html") || head.contains("<head")
}

// ---------------------------------------------------------------------------
// JSON de capas
// ---------------------------------------------------------------------------

/// Lê `(título, capa)` de um dos formatos aceitos:
///
/// ```json
/// { "Pokemon - Emerald": "https://site/emerald.png" }
/// [ { "title": "Pokemon - Emerald", "cover": "emerald.png" } ]
/// { "games": [ ... ] }
/// ```
pub fn parse_entries(text: &str) -> AppResult<Vec<(String, String)>> {
    let value: Value = serde_json::from_str(text.trim_start_matches('\u{feff}'))
        .map_err(|e| AppError::Validation(format!("JSON inválido: {e}")))?;

    let root = match &value {
        Value::Object(map) => CONTAINER_KEYS
            .iter()
            .find_map(|key| map.get(*key).filter(|v| v.is_array() || v.is_object()))
            .unwrap_or(&value),
        _ => &value,
    };

    let entries: Vec<(String, String)> = match root {
        Value::Array(items) => items.iter().filter_map(entry_from_object).collect(),
        Value::Object(map) => map
            .iter()
            .filter_map(|(title, v)| match v {
                Value::String(cover) => Some((title.clone(), cover.clone())),
                // `{ "Jogo": { "cover": "..." } }`: o título é a chave.
                Value::Object(_) => first_string(v, COVER_KEYS).map(|cover| (title.clone(), cover)),
                _ => None,
            })
            .collect(),
        _ => Vec::new(),
    };

    let entries: Vec<_> = entries
        .into_iter()
        .map(|(t, c)| (t.trim().to_string(), c.trim().to_string()))
        .filter(|(t, c)| !t.is_empty() && !c.is_empty())
        .collect();
    if entries.is_empty() {
        return Err(AppError::Validation(
            "Nenhuma capa reconhecida no JSON. Use {\"Nome do jogo\": \"url-da-imagem\"} ou uma lista de {\"title\", \"cover\"}."
                .into(),
        ));
    }
    Ok(entries)
}

fn entry_from_object(item: &Value) -> Option<(String, String)> {
    Some((first_string(item, TITLE_KEYS)?, first_string(item, COVER_KEYS)?))
}

fn first_string(value: &Value, keys: &[&str]) -> Option<String> {
    let map = value.as_object()?;
    keys.iter().find_map(|key| {
        map.iter()
            .find(|(k, _)| k.eq_ignore_ascii_case(key))
            .and_then(|(_, v)| v.as_str())
            .map(str::to_string)
    })
}

// ---------------------------------------------------------------------------
// Casamento de títulos
// ---------------------------------------------------------------------------

/// `Pokemon - Emerald Version (USA, Europe) [!]` → `pokemonemeraldversion`.
/// Ignora o que está entre parênteses/colchetes (região, revisão), caixa e pontuação.
pub fn normalize_title(title: &str) -> String {
    let mut out = String::new();
    let mut depth = 0u32;
    for c in title.chars() {
        match c {
            '(' | '[' => depth += 1,
            ')' | ']' => depth = depth.saturating_sub(1),
            c if depth == 0 && c.is_alphanumeric() => out.extend(c.to_lowercase()),
            _ => {}
        }
    }
    out
}

/// Título igual (normalizado) ou, se for único, um que comece com o outro
/// ("Pokemon Emerald" encontra "Pokemon - Emerald Version (USA)"). Ambíguo = sem capa.
fn match_target<'a>(title: &str, targets: &'a [CoverTarget]) -> Option<&'a CoverTarget> {
    // Aceita também o ID completo, para JSONs gerados pelo próprio app ou à mão.
    if let Some(exact_id) = targets.iter().find(|t| t.unit_id == title) {
        return Some(exact_id);
    }
    let wanted = normalize_title(title);
    if wanted.is_empty() {
        return None;
    }
    let normalized: Vec<(&CoverTarget, String)> = targets.iter().map(|t| (t, normalize_title(&t.title))).collect();

    if let Some((target, _)) = normalized.iter().find(|(_, n)| *n == wanted) {
        return Some(target);
    }
    // Prefixos curtos casariam com qualquer coisa ("gba"): exige um mínimo.
    let mut fuzzy = normalized
        .iter()
        .filter(|(_, n)| wanted.len() >= 4 && n.len() >= 4 && (n.starts_with(&wanted) || wanted.starts_with(n.as_str())));
    match (fuzzy.next(), fuzzy.next()) {
        (Some((target, _)), None) => Some(target),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Mutex;

    use async_trait::async_trait;

    use super::*;
    use crate::infrastructure::covers::FsCoverStore;

    const PNG: &[u8] = &[0x89, b'P', b'N', b'G', 0x0D, 0x0A, 0x1A, 0x0A, 1, 2, 3];
    const JPG: &[u8] = &[0xFF, 0xD8, 0xFF, 0xE0, 1, 2];

    #[derive(Default)]
    struct FakeHttp {
        pages: HashMap<String, Vec<u8>>,
        requested: Mutex<Vec<String>>,
    }

    impl FakeHttp {
        fn with(pages: &[(&str, &[u8])]) -> Arc<Self> {
            Arc::new(Self {
                pages: pages.iter().map(|(u, b)| (u.to_string(), b.to_vec())).collect(),
                ..Default::default()
            })
        }
        fn requested(&self) -> Vec<String> {
            self.requested.lock().unwrap().clone()
        }
    }

    #[async_trait]
    impl HttpFetcher for FakeHttp {
        async fn get(&self, url: &str, _max: usize) -> AppResult<Vec<u8>> {
            self.requested.lock().unwrap().push(url.to_string());
            self.pages.get(url).cloned().ok_or_else(|| AppError::Validation("O servidor respondeu 404 Not Found.".into()))
        }
    }

    fn service(tmp: &Path, http: Arc<FakeHttp>) -> (CoverService, Arc<FsCoverStore>) {
        let store = Arc::new(FsCoverStore::new(tmp.join("covers")));
        (CoverService::new(store.clone(), http), store)
    }

    fn target(stem: &str) -> CoverTarget {
        CoverTarget { unit_id: format!("gba/saves/{stem}"), title: stem.to_string() }
    }

    #[test]
    fn detects_image_formats_and_rejects_the_rest() {
        assert_eq!(image_extension(PNG), Some("png"));
        assert_eq!(image_extension(JPG), Some("jpg"));
        assert_eq!(image_extension(b"GIF89a.."), Some("gif"));
        assert_eq!(image_extension(b"RIFF\0\0\0\0WEBPVP8 "), Some("webp"));
        assert_eq!(image_extension(b"<svg xmlns='http://www.w3.org/2000/svg'><script/></svg>"), None);
        assert_eq!(image_extension(b""), None);
    }

    #[test]
    fn normalizes_titles() {
        assert_eq!(normalize_title("Pokemon - Emerald Version (USA, Europe) [!]"), "pokemonemeraldversion");
        assert_eq!(normalize_title("  Zelda: The Minish Cap  "), "zeldatheminishcap");
        assert_eq!(normalize_title("Pokémon (BR)"), "pokémon");
        assert_eq!(normalize_title("(só região)"), "");
    }

    #[test]
    fn matches_exact_then_unique_prefix_but_not_ambiguous() {
        let targets = [
            target("Pokemon - Emerald Version (USA, Europe)"),
            target("Pokemon - FireRed Version (USA)"),
            target("Pokemon - FireRed Version (Rev 1)"),
            target("Zelda - The Minish Cap"),
        ];
        let found = |t: &str| match_target(t, &targets).map(|t| t.title.clone());

        assert_eq!(found("Zelda - The Minish Cap").as_deref(), Some("Zelda - The Minish Cap"));
        assert_eq!(found("zelda the minish cap (usa)").as_deref(), Some("Zelda - The Minish Cap"));
        assert_eq!(found("Pokemon Emerald").as_deref(), Some("Pokemon - Emerald Version (USA, Europe)"));
        assert_eq!(found("gba/saves/Zelda - The Minish Cap").as_deref(), Some("Zelda - The Minish Cap"));
        // Duas versões de FireRed: não chuta.
        assert_eq!(found("Pokemon FireRed"), None);
        // Prefixo curto demais e nome sem relação.
        assert_eq!(found("Pok"), None);
        assert_eq!(found("Metroid Fusion"), None);
        assert_eq!(found("(vazio)"), None);
    }

    #[test]
    fn parses_every_supported_json_shape() {
        let map = parse_entries(r#"{ "A": "a.png", "B": { "image": "b.png" }, "C": 3 }"#).unwrap();
        assert_eq!(map, vec![("A".into(), "a.png".into()), ("B".into(), "b.png".into())]);

        let list = parse_entries("\u{feff}[ { \"Title\": \"A\", \"Cover\": \"a.png\" }, { \"name\": \"B\", \"url\": \"b.png\" }, { \"x\": 1 } ]").unwrap();
        assert_eq!(list, vec![("A".into(), "a.png".into()), ("B".into(), "b.png".into())]);

        let nested = parse_entries(r#"{ "version": 1, "games": [ { "title": "A", "cover": "a.png" } ] }"#).unwrap();
        assert_eq!(nested, vec![("A".into(), "a.png".into())]);

        assert!(parse_entries("{}").unwrap_err().to_string().contains("Nenhuma capa"));
        assert!(parse_entries("[1,2]").is_err());
        assert!(parse_entries("não é json").unwrap_err().to_string().contains("JSON inválido"));
    }

    #[tokio::test]
    async fn sets_cover_from_url_and_rejects_web_pages() {
        let tmp = tempfile::tempdir().unwrap();
        let http = FakeHttp::with(&[
            ("https://img/ok.png", PNG),
            ("https://site/pagina", b"<!DOCTYPE html><html><head></head></html>"),
            ("https://img/estranho", b"MZ\x90\x00"),
        ]);
        let (svc, store) = service(tmp.path(), http);

        svc.set_from_url("gba/saves/A", "  https://img/ok.png ").await.unwrap();
        assert_eq!(fs::read(store.get("gba/saves/A").unwrap()).unwrap(), PNG);

        let html = svc.set_from_url("gba/saves/A", "https://site/pagina").await.unwrap_err().to_string();
        assert!(html.contains("página da web"), "{html}");
        let other = svc.set_from_url("gba/saves/A", "https://img/estranho").await.unwrap_err().to_string();
        assert!(other.contains("não é uma imagem"), "{other}");
        // Falhas não apagam a capa que já estava lá.
        assert_eq!(fs::read(store.get("gba/saves/A").unwrap()).unwrap(), PNG);

        svc.clear("gba/saves/A").unwrap();
        assert!(store.get("gba/saves/A").is_none());
    }

    #[test]
    fn sets_cover_from_local_file() {
        let tmp = tempfile::tempdir().unwrap();
        let (svc, store) = service(tmp.path(), FakeHttp::with(&[]));
        let img = tmp.path().join("capa.jpg");
        fs::write(&img, JPG).unwrap();
        svc.set_from_file("gba/saves/A", &img).unwrap();
        assert!(store.get("gba/saves/A").unwrap().extension().is_some_and(|e| e == "jpg"));

        let txt = tmp.path().join("nota.txt");
        fs::write(&txt, b"oi").unwrap();
        assert!(svc.set_from_file("gba/saves/A", &txt).is_err());
        assert!(svc.set_from_file("gba/saves/A", &tmp.path().join("nada.png")).is_err());
    }

    #[tokio::test]
    async fn imports_remote_json_resolving_relative_urls_and_only_fetching_owned_games() {
        let tmp = tempfile::tempdir().unwrap();
        let http = FakeHttp::with(&[
            (
                "https://cdn.exemplo.com/gba/capas.json",
                br#"{ "Zelda The Minish Cap": "img/zelda.png",
                     "Pokemon Emerald": "https://outro.com/emerald.jpg",
                     "Metroid Fusion": "img/metroid.png",
                     "Quebrado": "img/quebrado.png" }"#,
            ),
            ("https://cdn.exemplo.com/gba/img/zelda.png", PNG),
            ("https://outro.com/emerald.jpg", JPG),
        ]);
        let (svc, store) = service(tmp.path(), http.clone());
        let targets = [target("Pokemon - Emerald Version (USA, Europe)"), target("Zelda - The Minish Cap"), target("Quebrado")];

        let report = svc.import("https://cdn.exemplo.com/gba/capas.json", &targets).await.unwrap();

        assert_eq!(report.entries, 4);
        assert_eq!(report.unmatched, 1, "Metroid não está na biblioteca");
        assert_eq!(report.applied, vec!["Pokemon - Emerald Version (USA, Europe)", "Zelda - The Minish Cap"]);
        assert_eq!(report.failed.len(), 1);
        assert_eq!(report.failed[0].title, "Quebrado");
        assert!(report.failed[0].reason.contains("404"));
        assert!(!http.requested().iter().any(|u| u.contains("metroid")), "não baixa capa de jogo que o usuário não tem");
        assert!(store.get("gba/saves/Zelda - The Minish Cap").is_some());
    }

    #[tokio::test]
    async fn imports_local_json_with_relative_and_absolute_paths() {
        let tmp = tempfile::tempdir().unwrap();
        let dir = tmp.path().join("capas");
        fs::create_dir_all(&dir).unwrap();
        fs::write(dir.join("a.png"), PNG).unwrap();
        let absolute = tmp.path().join("b.jpg");
        fs::write(&absolute, JPG).unwrap();
        let json = dir.join("capas.json");
        fs::write(&json, serde_json::json!([
            { "title": "A", "cover": "a.png" },
            { "title": "B", "cover": absolute.display().to_string() },
        ]).to_string()).unwrap();

        let (svc, store) = service(tmp.path(), FakeHttp::with(&[]));
        let report = svc.import(&json.display().to_string(), &[target("A"), target("B")]).await.unwrap();

        assert_eq!(report.applied, vec!["A", "B"]);
        assert!(store.get("gba/saves/A").is_some() && store.get("gba/saves/B").is_some());
    }

    #[tokio::test]
    async fn remote_json_can_never_read_local_files() {
        let tmp = tempfile::tempdir().unwrap();
        let secret = tmp.path().join("segredo.png");
        fs::write(&secret, PNG).unwrap();

        let json = serde_json::json!({
            "A": secret.display().to_string(),
            "B": format!("file://{}", secret.display()),
        });
        let http = FakeHttp::with(&[("https://x.com/c.json", json.to_string().as_bytes())]);
        let (svc, store) = service(tmp.path(), http.clone());

        let report = svc.import("https://x.com/c.json", &[target("A"), target("B")]).await.unwrap();

        assert!(report.applied.is_empty(), "{report:?}");
        assert_eq!(report.failed.len(), 2);
        assert!(store.get("gba/saves/A").is_none() && store.get("gba/saves/B").is_none());
        // O caminho local foi tratado como caminho no servidor remoto, nunca aberto em disco.
        assert!(http.requested().iter().any(|u| u.starts_with("https://x.com/") && u.ends_with("segredo.png")));
    }

    #[tokio::test]
    async fn import_reports_clear_errors() {
        let tmp = tempfile::tempdir().unwrap();
        let (svc, _) = service(tmp.path(), FakeHttp::with(&[("https://x.com/vazio.json", b"{}")]));

        assert!(svc.import("  ", &[]).await.unwrap_err().to_string().contains("Informe"));
        assert!(svc.import("https://x.com/vazio.json", &[]).await.unwrap_err().to_string().contains("Nenhuma capa"));
        assert!(svc.import("https://x.com/nada.json", &[]).await.unwrap_err().to_string().contains("404"));
        assert!(svc.import(&tmp.path().join("nao.json").display().to_string(), &[]).await.is_err());
    }
}
