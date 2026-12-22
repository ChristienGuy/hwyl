//! Config types. Loading + live reload from `~/.config/helm/config.toml`: HELM-7.

#[allow(dead_code)]
#[derive(Debug, Clone, PartialEq)]
pub struct Config {
    pub gap: f64,
    pub hud_enabled: bool,
}

impl Default for Config {
    fn default() -> Self {
        Self {
            gap: 0.0,
            hud_enabled: true,
        }
    }
}
