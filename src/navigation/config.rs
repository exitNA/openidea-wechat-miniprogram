use super::read;
use openidea_plugin::Project;
use serde::{
    Deserialize, Deserializer,
    de::{Error, MapAccess, Visitor},
};
use std::{collections::BTreeMap, fmt};

// Derive rejects duplicate top-level fields. Reject duplicate component names
// too, instead of letting the last entry silently replace an earlier target.
#[derive(Default, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub(super) struct Config {
    pub miniprogram_root: String,
    #[serde(deserialize_with = "components")]
    pub using_components: BTreeMap<String, String>,
}
impl Config {
    pub fn load(project: &Project, path: &str) -> Option<Self> {
        match read(project, path)? {
            None => Some(Self::default()),
            Some(raw) => {
                let json = raw.trim_start_matches('\u{feff}').trim_start();
                if !json.starts_with('{') {
                    return None;
                }
                serde_json::from_str(json).ok()
            }
        }
    }
}
fn components<'de, D: Deserializer<'de>>(de: D) -> Result<BTreeMap<String, String>, D::Error> {
    struct Unique;
    impl<'de> Visitor<'de> for Unique {
        type Value = BTreeMap<String, String>;
        fn expecting(&self, f: &mut fmt::Formatter) -> fmt::Result {
            f.write_str("component paths")
        }
        fn visit_map<A: MapAccess<'de>>(self, mut map: A) -> Result<Self::Value, A::Error> {
            let mut paths = BTreeMap::new();
            while let Some((name, path)) = map.next_entry()? {
                if paths.insert(name, path).is_some() {
                    return Err(A::Error::custom("duplicate component"));
                }
            }
            Ok(paths)
        }
    }
    de.deserialize_map(Unique)
}
