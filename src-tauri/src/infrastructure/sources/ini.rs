//! Leitor mínimo de INI (seções e `chave = valor`), sem diferenciar maiúsculas.

use std::collections::HashMap;

#[derive(Debug, Default)]
pub struct Ini {
    sections: HashMap<String, HashMap<String, String>>,
}

impl Ini {
    pub fn parse(text: &str) -> Self {
        let mut ini = Ini::default();
        let mut section = String::new();

        for raw in text.trim_start_matches('\u{feff}').lines() {
            let line = raw.trim();
            if line.is_empty() || line.starts_with(';') || line.starts_with('#') {
                continue;
            }
            if let Some(name) = line.strip_prefix('[').and_then(|l| l.strip_suffix(']')) {
                section = name.trim().to_lowercase();
                continue;
            }
            if let Some((key, value)) = line.split_once('=') {
                ini.sections
                    .entry(section.clone())
                    .or_default()
                    .insert(key.trim().to_lowercase(), value.trim().to_string());
            }
        }
        ini
    }

    pub fn get(&self, section: &str, key: &str) -> Option<&str> {
        self.sections
            .get(&section.to_lowercase())?
            .get(&key.to_lowercase())
            .map(String::as_str)
    }

    /// Valores de uma seção ordenados pela chave (útil para listas como `0=`, `1=`, `2=`…).
    pub fn values_sorted(&self, section: &str) -> Vec<&str> {
        let Some(entries) = self.sections.get(&section.to_lowercase()) else {
            return Vec::new();
        };
        let mut pairs: Vec<(&String, &String)> = entries.iter().collect();
        // Chaves numéricas em ordem numérica (10 depois de 9), as demais em ordem alfabética.
        pairs.sort_by(|(a, _), (b, _)| match (a.parse::<u32>(), b.parse::<u32>()) {
            (Ok(x), Ok(y)) => x.cmp(&y),
            _ => a.cmp(b),
        });
        pairs.into_iter().map(|(_, v)| v.as_str()).collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_sections_case_insensitively() {
        let ini = Ini::parse("\u{feff}; comment\n[Folders]\nMemoryCards = memcards\n[MemoryCards]\nSlot1_Filename=Mcd001.ps2\n");
        assert_eq!(ini.get("folders", "memorycards"), Some("memcards"));
        assert_eq!(ini.get("MemoryCards", "Slot1_Filename"), Some("Mcd001.ps2"));
        assert_eq!(ini.get("MemoryCards", "missing"), None);
    }

    #[test]
    fn lists_section_values_in_numeric_key_order() {
        let ini = Ini::parse("[mru]\n10=/k\n2=/b\n0=/a\n");
        assert_eq!(ini.values_sorted("MRU"), vec!["/a", "/b", "/k"]);
        assert!(ini.values_sorted("none").is_empty());
    }
}
