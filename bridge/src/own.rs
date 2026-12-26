//! The widgets of Tableston itself (widgets/). They are ordinary iCUE widgets, compiled in, so that
//! they can be installed with one press and stay in step with this program.
use std::collections::BTreeMap;
use std::path::Path;

macro_rules! files {
    ($name:literal: $($file:literal),+) => {
        &[$(($file, include_bytes!(concat!("../../widgets/", $name, "/", $file)).as_slice())),+]
    };
}

type Files = &'static [(&'static str, &'static [u8])];

const ALL: &[(&str, Files)] = &[
    ("obs", files!("obs": "manifest.json", "index.html", "translation.json", "resources/icon.svg", "scripts/obs.js", "scripts/app.js", "styles/style.css")),
    ("discord", files!("discord": "manifest.json", "index.html", "translation.json", "resources/icon.svg", "scripts/app.js", "styles/style.css")),
];

pub fn names() -> impl Iterator<Item = &'static str> {
    ALL.iter().map(|(n, _)| *n)
}

/// `source`: "tableston:<name>", which can never be a file.
pub fn files(source: &Path) -> Option<BTreeMap<String, Vec<u8>>> {
    let name = source.to_str()?.strip_prefix("tableston:")?;
    let (_, files) = ALL.iter().find(|(n, _)| *n == name)?;
    Some(files.iter().map(|(n, b)| (n.to_string(), b.to_vec())).collect())
}
