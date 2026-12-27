use crate::error::{Error, Result, io};
use crate::json::JsonFile;
use crate::paths::Paths;
use crate::presets::open_library;
use es_model::studio::{Look, PresetContent, StudioDefault, StudioPreset};
use es_model::{FormatKind, PresetLibrary};
use std::io::ErrorKind;
use std::mem::discriminant;
use std::path::PathBuf;
use uuid::Uuid;

#[derive(Debug, Clone, PartialEq)]
pub enum Entry {
    Usable(StudioPreset),
    Newer(u32),
    Damaged(String),
}

#[derive(Debug, Clone, PartialEq)]
pub struct Listed {
    pub id: Uuid,
    pub entry: Entry,
}

/// Why the chosen default was not used.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DefaultUnusable(pub Uuid);

fn file(paths: &Paths, id: Uuid) -> PathBuf {
    paths.studio_presets_dir().join(format!("{id}.json"))
}

fn load(paths: &Paths, id: Uuid) -> Result<Option<StudioPreset>> {
    if id.is_nil() {
        return Ok(Some(StudioPreset::built_in()));
    }
    let path = file(paths, id);
    let Some(file) = JsonFile::<StudioPreset>::open_existing(&path, FormatKind::StudioPreset)?
    else {
        return Ok(None);
    };
    if let Some(version) = file.newer_version() {
        return Err(Error::NewerVersion { version });
    }
    let preset = file.value;
    let sound = match &preset.content {
        PresetContent::Look(look) => look.is_sound(),
        PresetContent::Export(_) => true,
    };
    if preset.id != id || !sound {
        return Err(Error::Damaged);
    }
    Ok(Some(preset))
}

pub fn read(paths: &Paths, id: Uuid) -> Result<StudioPreset> {
    load(paths, id)?.ok_or_else(|| io(&file(paths, id))(ErrorKind::NotFound.into()))
}

/// The built-in preset first, then by name; unusable files last.
pub fn list(paths: &Paths) -> Result<Vec<Listed>> {
    let dir = paths.studio_presets_dir();
    let files = match std::fs::read_dir(&dir) {
        Ok(files) => Some(files),
        Err(e) if e.kind() == ErrorKind::NotFound => None,
        Err(e) => return Err(io(&dir)(e)),
    };
    let mut found = Vec::new();
    for item in files.into_iter().flatten() {
        let path = item.map_err(io(&dir))?.path();
        let json = path.extension().is_some_and(|e| e == "json");
        let stem = path.file_stem().and_then(|s| s.to_str());
        let Some(id) = stem.and_then(|s| Uuid::parse_str(s).ok()) else {
            continue;
        };
        if !json || id.is_nil() || path != file(paths, id) {
            continue;
        }
        let entry = match load(paths, id) {
            Ok(Some(preset)) => Entry::Usable(preset),
            Ok(None) => continue,
            Err(Error::NewerVersion { version }) => Entry::Newer(version),
            Err(error) => Entry::Damaged(error.to_string()),
        };
        found.push(Listed { id, entry });
    }
    found.sort_by_cached_key(|listed| match &listed.entry {
        Entry::Usable(p) => (false, p.name.to_lowercase(), listed.id),
        _ => (true, String::new(), listed.id),
    });
    let built_in = Listed {
        id: Uuid::nil(),
        entry: Entry::Usable(StudioPreset::built_in()),
    };
    found.insert(0, built_in);
    Ok(found)
}

/// Creates the preset or writes over it. The name is made unique among presets of its kind.
pub fn save(paths: &Paths, preset: &StudioPreset) -> Result<StudioPreset> {
    if preset.id.is_nil() {
        return Err(Error::BuiltInPreset);
    }
    load(paths, preset.id)?;
    let listed = list(paths)?;
    let others = listed.iter().filter_map(|l| match &l.entry {
        Entry::Usable(p) if p.id != preset.id => Some(p),
        _ => None,
    });
    let same_kind = others.filter(|p| discriminant(&p.content) == discriminant(&preset.content));
    let saved = StudioPreset {
        name: PresetLibrary::unique_among(&preset.name, same_kind.map(|p| p.name.as_str())),
        ..preset.clone()
    };
    let path = file(paths, saved.id);
    let mut target = JsonFile::fresh(&path, FormatKind::StudioPreset);
    target.value = saved;
    target.save()?;
    Ok(target.value)
}

pub fn rename(paths: &Paths, id: Uuid, name: &str) -> Result<StudioPreset> {
    let preset = read(paths, id)?;
    save(
        paths,
        &StudioPreset {
            name: name.into(),
            ..preset
        },
    )
}

/// A damaged file may be removed; one from a newer easyshot is left alone.
pub fn delete(paths: &Paths, id: Uuid) -> Result<()> {
    if id.is_nil() {
        return Err(Error::BuiltInPreset);
    }
    if let Err(error @ Error::NewerVersion { .. }) = load(paths, id) {
        return Err(error);
    }
    let path = file(paths, id);
    std::fs::remove_file(&path).map_err(io(&path))
}

fn open_default(paths: &Paths) -> Result<JsonFile<StudioDefault>> {
    open_library(
        &paths.studio_default_file(),
        &paths.studio_default_recovery_file(),
        FormatKind::StudioDefault,
    )
}

pub fn default_id(paths: &Paths) -> Result<Option<Uuid>> {
    Ok(open_default(paths)?.value.preset)
}

pub fn set_default(paths: &Paths, id: Option<Uuid>) -> Result<()> {
    let id = id.filter(|id| !id.is_nil());
    if let Some(id) = id
        && !matches!(read(paths, id)?.content, PresetContent::Look(_))
    {
        return Err(Error::NotALook);
    }
    let mut file = open_default(paths)?;
    file.value.preset = id;
    file.save()
}

/// The look a new recording starts with: the built-in one when the chosen preset is unusable.
pub fn default_look(paths: &Paths) -> (Look, Option<DefaultUnusable>) {
    let id = match default_id(paths) {
        Ok(Some(id)) => id,
        Ok(None) => return (Look::default(), None),
        Err(error) => {
            tracing::warn!(%error, "cannot read the default video preset");
            return (Look::default(), None);
        }
    };
    match load(paths, id) {
        Ok(Some(StudioPreset {
            content: PresetContent::Look(look),
            ..
        })) => (*look, None),
        _ => (Look::default(), Some(DefaultUnusable(id))),
    }
}
