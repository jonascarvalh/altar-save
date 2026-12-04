//! Fontes de saves (emuladores). Para adicionar um emulador, implemente `SaveSource`
//! num novo módulo e registre-o em `DefaultSourceProvider`.

mod common;
mod ini;
pub mod mgba;
pub mod pcsx2;
mod ps2_icon_sys;

use std::sync::Arc;

use crate::domain::{
    models::AppSettings,
    ports::{CoverStore, RegisteredSource, SourceProvider},
};

pub struct DefaultSourceProvider {
    covers: Arc<dyn CoverStore>,
}

impl DefaultSourceProvider {
    pub fn new(covers: Arc<dyn CoverStore>) -> Self {
        Self { covers }
    }
}

impl SourceProvider for DefaultSourceProvider {
    fn sources(&self, settings: &AppSettings) -> Vec<RegisteredSource> {
        vec![
            RegisteredSource {
                source: Arc::new(pcsx2::Pcsx2Source::new(&settings.pcsx2)),
                enabled: settings.pcsx2.enabled,
                auto_sync: settings.pcsx2.auto_sync,
            },
            RegisteredSource {
                source: Arc::new(mgba::MgbaSource::new(&settings.gba, self.covers.clone())),
                enabled: settings.gba.enabled,
                auto_sync: settings.gba.auto_sync,
            },
        ]
    }
}
