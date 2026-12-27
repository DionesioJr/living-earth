use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use serde_json::{Map, Value};

use super::{
    Choice, Profile, RATE_LIMITS, RENDER_SCALES, SOUND_VOLUMES, Settings, TARGET_RATES, TEXT_SIZES,
};

const FOLDER: &str = "Earth";
const FORMER_FOLDER: &str = "Terra";
const FILE_NAME: &str = "settings.json";
const DAMAGED_NAME: &str = "settings.damaged.json";
const DAMAGED_WARNING: &str = "O arquivo de configurações está danificado: o padrão está em uso";

pub struct Store {
    pub current: Settings,
    saved: Settings,
    path: Option<PathBuf>,
    pub warning: Option<String>,
}

pub fn user_file() -> Option<PathBuf> {
    let path = user_folder(FOLDER)?.join(FILE_NAME);
    if let Some(former) = user_folder(FORMER_FOLDER) {
        bring_former(&former.join(FILE_NAME), &path);
    }
    Some(path)
}

fn bring_former(former: &Path, path: &Path) {
    if path.exists() || !former.is_file() {
        return;
    }
    if let Some(folder) = path.parent()
        && fs::create_dir_all(folder).is_ok()
    {
        let _ = fs::copy(former, path);
    }
}

fn user_folder(name: &str) -> Option<PathBuf> {
    let variable = |name: &str| {
        std::env::var_os(name)
            .filter(|value| !value.is_empty())
            .map(PathBuf::from)
    };
    Some(if cfg!(windows) {
        variable("APPDATA")?.join(name)
    } else if cfg!(target_os = "macos") {
        variable("HOME")?
            .join("Library/Application Support")
            .join(name)
    } else {
        variable("XDG_CONFIG_HOME")
            .or_else(|| Some(variable("HOME")?.join(".config")))?
            .join(name.to_lowercase())
    })
}

impl Store {
    pub fn in_memory() -> Self {
        Self {
            current: Settings::default(),
            saved: Settings::default(),
            path: None,
            warning: None,
        }
    }

    pub fn open(path: Option<PathBuf>) -> Self {
        let mut store = Self::in_memory();
        let Some(path) = path else {
            return store;
        };
        match fs::read_to_string(&path) {
            Ok(text) => match read(&text) {
                Some(settings) => store.saved = settings,
                None => {
                    store.warning = Some(DAMAGED_WARNING.to_owned());
                    let _ = fs::copy(&path, path.with_file_name(DAMAGED_NAME));
                }
            },
            Err(error) if error.kind() == io::ErrorKind::NotFound => {}
            Err(error) => {
                store.warning = Some(format!("Não foi possível ler as configurações: {error}"));
                if error.kind() == io::ErrorKind::InvalidData {
                    let _ = fs::copy(&path, path.with_file_name(DAMAGED_NAME));
                }
            }
        }
        store.current = store.saved;
        store.path = Some(path);
        store
    }

    pub fn for_this_run(&mut self, change: impl FnOnce(&mut Settings)) {
        change(&mut self.current);
    }

    pub fn change(&mut self, change: impl FnOnce(&mut Settings)) {
        let before = fields(&self.current);
        change(&mut self.current);
        for (name, value) in fields(&self.current) {
            if before.get(&name) != Some(&value) {
                set(&mut self.saved, &name, &value);
            }
        }
        self.save();
    }

    pub fn choose(&mut self, profile: Profile) {
        self.current.apply(profile);
        self.saved.apply(profile);
        self.save();
    }

    pub fn restore_default(&mut self) {
        let dismissed = self.saved.suggestion_dismissed;
        self.saved = Settings {
            suggestion_dismissed: dismissed,
            ..Settings::default()
        };
        self.current = self.saved;
        self.save();
    }

    fn save(&mut self) {
        if let Some(path) = &self.path {
            self.warning = write(path, &self.saved)
                .err()
                .map(|error| format!("Não foi possível salvar as configurações: {error}"));
        }
    }
}

fn write(path: &Path, settings: &Settings) -> io::Result<()> {
    if let Some(folder) = path.parent() {
        fs::create_dir_all(folder)?;
    }
    let mut all = Map::new();
    let profile = settings.profile().map_or("custom", Profile::key);
    all.insert("profile".to_owned(), profile.into());
    all.extend(fields(settings));
    let text = serde_json::to_string_pretty(&Value::Object(all))?;
    let partial = path.with_extension("tmp");
    fs::write(&partial, text + "\n")?;
    fs::rename(partial, path)
}

fn read(text: &str) -> Option<Settings> {
    let value: Value = serde_json::from_str(text.trim_start_matches('\u{feff}')).ok()?;
    let all = value.as_object()?;
    let mut settings = Settings::default();
    if let Some(profile) = all
        .get("profile")
        .and_then(Value::as_str)
        .and_then(Profile::from_key)
    {
        settings.apply(profile);
    }
    for (name, value) in all {
        set(&mut settings, name, value);
    }
    Some(settings)
}

fn fields(settings: &Settings) -> Map<String, Value> {
    let graphics = settings.graphics;
    [
        ("automatic", Value::from(graphics.automatic)),
        ("render_scale", graphics.render_scale.into()),
        ("upscaling", graphics.upscales.into()),
        ("view_distance", graphics.view.key().into()),
        ("trees", graphics.trees.into()),
        ("tree_distance", graphics.tree_distance.key().into()),
        ("ground_plants", graphics.plants.key().into()),
        ("shadows", graphics.shadows.key().into()),
        ("ambient_occlusion", graphics.occlusion.into()),
        ("sea_waves", graphics.sea.key().into()),
        ("clouds", graphics.clouds.key().into()),
        ("physical_sky", graphics.physical_sky.into()),
        ("facades", graphics.facades.key().into()),
        ("target_fps", settings.target_rate.into()),
        ("names", settings.names.key().into()),
        ("on_screen_information", settings.overlay.key().into()),
        ("text_size", settings.text_size.into()),
        ("sound_volume", settings.sound_volume.into()),
        ("fps_limit", settings.rate_limit.into()),
        ("vsync", settings.vsync.into()),
        ("suggestion_dismissed", settings.suggestion_dismissed.into()),
    ]
    .into_iter()
    .map(|(name, value)| (name.to_owned(), value))
    .collect()
}

fn set(settings: &mut Settings, name: &str, value: &Value) {
    let graphics = &mut settings.graphics;
    match name {
        "automatic" => flag(&mut graphics.automatic, value),
        "render_scale" => one_of(&mut graphics.render_scale, value, &RENDER_SCALES),
        "upscaling" => flag(&mut graphics.upscales, value),
        "view_distance" => choice(&mut graphics.view, value),
        "trees" => flag(&mut graphics.trees, value),
        "tree_distance" => choice(&mut graphics.tree_distance, value),
        "ground_plants" => choice(&mut graphics.plants, value),
        "shadows" => choice(&mut graphics.shadows, value),
        "ambient_occlusion" => flag(&mut graphics.occlusion, value),
        "sea_waves" => choice(&mut graphics.sea, value),
        "clouds" => choice(&mut graphics.clouds, value),
        "physical_sky" => flag(&mut graphics.physical_sky, value),
        "facades" => choice(&mut graphics.facades, value),
        "target_fps" => one_of(&mut settings.target_rate, value, &TARGET_RATES),
        "names" => choice(&mut settings.names, value),
        "on_screen_information" => choice(&mut settings.overlay, value),
        "text_size" => one_of(&mut settings.text_size, value, &TEXT_SIZES),
        "sound_volume" => one_of(&mut settings.sound_volume, value, &SOUND_VOLUMES),
        "fps_limit" => one_of(&mut settings.rate_limit, value, &RATE_LIMITS),
        "vsync" => flag(&mut settings.vsync, value),
        "suggestion_dismissed" => flag(&mut settings.suggestion_dismissed, value),
        _ => {}
    }
}

fn flag(field: &mut bool, value: &Value) {
    *field = value.as_bool().unwrap_or(*field);
}

fn choice<T: Choice>(field: &mut T, value: &Value) {
    *field = value.as_str().and_then(T::from_key).unwrap_or(*field);
}

fn one_of(field: &mut u32, value: &Value, allowed: &[u32]) {
    let found = value
        .as_u64()
        .and_then(|number| allowed.iter().find(|known| u64::from(**known) == number));
    *field = found.copied().unwrap_or(*field);
}

#[cfg(test)]
mod tests;
