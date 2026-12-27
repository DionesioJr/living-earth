use super::*;
use crate::settings::{Distance, Names, Shadows};

struct Folder(PathBuf);

impl Folder {
    fn new(name: &str) -> Self {
        let path = std::env::temp_dir().join(format!("terra-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&path);
        fs::create_dir_all(&path).unwrap();
        Self(path)
    }

    fn file(&self) -> PathBuf {
        self.0.join("inner").join(FILE_NAME)
    }

    fn holding(name: &str, text: &str) -> Self {
        let folder = Self::new(name);
        fs::create_dir_all(folder.0.join("inner")).unwrap();
        fs::write(folder.file(), text).unwrap();
        folder
    }
}

impl Drop for Folder {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

#[test]
fn what_was_changed_is_read_back() {
    let folder = Folder::new("round-trip");
    let mut store = Store::open(Some(folder.file()));
    assert!(!folder.file().exists());
    store.change(|settings| {
        settings.graphics.shadows = Shadows::Off;
        settings.graphics.view = Distance::Near;
        settings.names = Names::Main;
        settings.text_size = 150;
        settings.rate_limit = 45;
        settings.vsync = false;
        settings.target_rate = 60;
        settings.suggestion_dismissed = true;
    });
    assert_eq!(store.warning, None);
    let reread = Store::open(Some(folder.file()));
    assert_eq!(reread.current, store.current);
    assert!(
        fs::read_to_string(folder.file())
            .unwrap()
            .contains("\"custom\"")
    );
}

#[test]
fn every_profile_survives_the_file() {
    let folder = Folder::new("profiles");
    for (profile, _, _) in Profile::ALL {
        Store::open(Some(folder.file())).choose(*profile);
        let reread = Store::open(Some(folder.file()));
        assert_eq!(reread.current.profile(), Some(*profile));
    }
}

#[test]
fn a_damaged_file_gives_the_default_says_so_and_keeps_a_copy() {
    for (name, text) in [("broken", "{\"vsync\": fal"), ("list", "[1, 2]")] {
        let folder = Folder::holding(name, text);
        let store = Store::open(Some(folder.file()));
        assert_eq!(store.current, Settings::default());
        assert_eq!(store.warning.as_deref(), Some(DAMAGED_WARNING));
        let copy = folder.file().with_file_name(DAMAGED_NAME);
        assert_eq!(fs::read_to_string(copy).unwrap(), text);
    }
}

#[test]
fn unknown_missing_and_wrong_fields_are_tolerated() {
    let folder = Folder::holding(
        "unknown",
        r#"{"future": {"a": 1}, "shadows": "simple", "render_scale": 33,
            "clouds": "yes", "text_size": 125}"#,
    );
    let store = Store::open(Some(folder.file()));
    let expected = Settings::default();
    assert_eq!(store.warning, None);
    assert_eq!(store.current.graphics.shadows, Shadows::Simple);
    assert_eq!(store.current.text_size, 125);
    assert_eq!(
        store.current.graphics.render_scale,
        expected.graphics.render_scale
    );
    assert_eq!(store.current.graphics.clouds, expected.graphics.clouds);
}

#[test]
fn a_profile_alone_fills_the_rest() {
    let folder = Folder::holding("profile-only", r#"{"profile": "performance"}"#);
    let store = Store::open(Some(folder.file()));
    assert_eq!(store.current.profile(), Some(Profile::Performance));
}

#[test]
fn the_command_line_wins_for_the_run_and_is_not_saved() {
    let folder = Folder::holding("command-line", r#"{"profile": "maximum"}"#);
    let mut store = Store::open(Some(folder.file()));
    store.for_this_run(|settings| settings.apply(Profile::Performance));
    assert_eq!(store.current.profile(), Some(Profile::Performance));
    store.change(|settings| settings.text_size = 150);
    store.change(|settings| settings.sound_volume = 0);
    let reread = Store::open(Some(folder.file()));
    assert_eq!(reread.current.profile(), Some(Profile::Maximum));
    assert_eq!(reread.current.text_size, 150);
    assert_eq!(reread.current.sound_volume, 0);
}

#[test]
fn restoring_the_default_keeps_the_dismissed_suggestion() {
    let folder = Folder::new("restore");
    let mut store = Store::open(Some(folder.file()));
    store.change(|settings| {
        settings.suggestion_dismissed = true;
        settings.overlay = crate::settings::Overlay::Hidden;
    });
    store.choose(Profile::Performance);
    store.restore_default();
    let reread = Store::open(Some(folder.file()));
    assert_eq!(reread.current.profile(), Some(Profile::Quality));
    assert_eq!(reread.current.overlay, crate::settings::Overlay::Complete);
    assert!(reread.current.suggestion_dismissed);
}

#[test]
fn without_a_file_nothing_is_written() {
    let mut store = Store::open(None);
    store.change(|settings| settings.vsync = false);
    assert!(!store.current.vsync);
    assert_eq!(store.warning, None);
}

#[test]
fn choices_saved_under_the_former_name_are_kept() {
    let root = std::env::temp_dir().join(format!("earth-former-{}", std::process::id()));
    let (former, path) = (
        root.join("Terra/settings.json"),
        root.join("Earth/settings.json"),
    );
    std::fs::create_dir_all(former.parent().unwrap()).unwrap();
    std::fs::write(&former, "first").unwrap();
    bring_former(&former, &path);
    assert_eq!(std::fs::read_to_string(&path).unwrap(), "first");
    std::fs::write(&former, "later").unwrap();
    bring_former(&former, &path);
    assert_eq!(std::fs::read_to_string(&path).unwrap(), "first");
    assert!(former.exists());
    std::fs::remove_dir_all(root).unwrap();
}
