use crate::core::export::load_export_templates;
use crate::core::websources::{WebSourceDef, load_web_sources};

/// User-configurable external templates and online-source definitions loaded from disk.
#[derive(Debug, Default, Clone)]
pub struct ExternalDefinitions {
    pub export_templates: Vec<(String, String)>,
    pub web_sources: Vec<WebSourceDef>,
}

impl ExternalDefinitions {
    pub fn load_from_disk() -> Self {
        let mut defs = Self::default();
        defs.reload_all();
        defs
    }

    pub fn reload_export_templates(&mut self) {
        self.export_templates = load_export_templates(None);
    }

    pub fn reload_web_sources(&mut self) {
        self.web_sources = load_web_sources(None);
    }

    pub fn reload_all(&mut self) {
        self.reload_export_templates();
        self.reload_web_sources();
    }
}

