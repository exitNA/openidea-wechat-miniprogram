use super::read;
use openidea_plugin::Project;
use serde::{
    Deserialize, Deserializer,
    de::{Error, MapAccess, Visitor},
};
use std::{collections::BTreeMap, fmt, marker::PhantomData};

// Derive rejects duplicate top-level fields. Reject duplicate component names
// too, instead of letting the last entry silently replace an earlier target.
#[derive(Default, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub(super) struct Config {
    pub miniprogram_root: String,
    #[serde(deserialize_with = "unique_map")]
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
fn unique_map<'de, D: Deserializer<'de>, V: Deserialize<'de>>(
    de: D,
) -> Result<BTreeMap<String, V>, D::Error> {
    struct Unique<V>(PhantomData<V>);
    impl<'de, V: Deserialize<'de>> Visitor<'de> for Unique<V> {
        type Value = BTreeMap<String, V>;
        fn expecting(&self, f: &mut fmt::Formatter) -> fmt::Result {
            f.write_str("unique path mappings")
        }
        fn visit_map<A: MapAccess<'de>>(self, mut map: A) -> Result<Self::Value, A::Error> {
            let mut paths = BTreeMap::new();
            while let Some((name, path)) = map.next_entry()? {
                if paths.insert(name, path).is_some() {
                    return Err(A::Error::custom("duplicate path mapping"));
                }
            }
            Ok(paths)
        }
    }
    de.deserialize_map(Unique(PhantomData))
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct TypeScriptConfig {
    compiler_options: TypeScriptOptions,
    extends: Option<serde_json::Value>,
}
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct TypeScriptOptions {
    base_url: String,
    #[serde(deserialize_with = "unique_map")]
    paths: BTreeMap<String, Vec<String>>,
    module_suffixes: Option<Vec<String>>,
    root_dirs: Option<Vec<String>>,
}

fn simple_path(path: &str) -> bool {
    path.split('/').all(|part| {
        !part.is_empty()
            && part
                .chars()
                .all(|c| c.is_alphanumeric() || matches!(c, '_' | '-'))
    })
}

// Only the app's explicit, non-inherited tsconfig and one simple alias mapping.
// No package/directory resolver or alternative path search.
pub(super) fn type_alias(
    project: &Project,
    app: &str,
    parent: &str,
    module: &str,
) -> Option<String> {
    let name = module.strip_prefix('@')?;
    if !simple_path(name.strip_prefix('/').unwrap_or(name)) {
        return None;
    }
    // A closer tsconfig can change the module binding. This limited resolver
    // does not interpret nested configurations, so do not fall back through one.
    let mut dir = parent;
    for _ in 0..16 {
        if dir.is_empty() {
            break;
        }
        match project.stat(&format!("{app}{dir}/tsconfig.json")) {
            Err(openidea_plugin::Error::NotFound(_)) => {}
            _ => return None,
        }
        dir = dir.rsplit_once('/').map_or("", |p| p.0);
    }
    if !dir.is_empty() {
        return None;
    }
    let raw = read(project, &format!("{app}tsconfig.json"))??;
    let config: TypeScriptConfig = serde_json::from_str(raw.trim_start_matches('\u{feff}')).ok()?;
    let options = config.compiler_options;
    if config.extends.is_some()
        || options.base_url != "."
        || options.module_suffixes.is_some()
        || options.root_dirs.is_some()
    {
        return None;
    }
    let mut target = None;
    for (alias, paths) in options.paths {
        let tail = if let Some((prefix, suffix)) = alias.split_once('*') {
            if suffix.contains('*') {
                return None;
            }
            let Some(tail) = module
                .strip_prefix(prefix)
                .and_then(|rest| rest.strip_suffix(suffix))
            else {
                continue;
            };
            if !suffix.is_empty()
                || !prefix.starts_with('@')
                || !prefix.ends_with('/')
                || !simple_path(tail)
            {
                return None;
            }
            Some(tail)
        } else if alias == module {
            None
        } else {
            continue;
        };
        let [path] = paths.as_slice() else {
            return None;
        };
        let path = path.strip_prefix("./").unwrap_or(path);
        let file = if let Some(tail) = tail {
            let prefix = path.strip_suffix("*")?;
            if !prefix.is_empty() && !prefix.ends_with('/') {
                return None;
            }
            format!("{prefix}{tail}")
        } else {
            path.to_owned()
        };
        if !simple_path(&file) || target.replace(super::join(app, "", &file)?).is_some() {
            return None;
        }
    }
    target
}

// Select the closest project config, bounding both host calls and directory
// traversal. Never fall back to an outer app on an invalid nested config.
pub(super) fn app_root(project: &Project, root: &str, rel: &str) -> Option<String> {
    let mut dir = rel.rsplit_once('/').map_or("", |p| p.0);
    let mut nearest_app = None;
    for _ in 0..=16 {
        let prefix = if dir.is_empty() {
            format!("{root}/")
        } else {
            format!("{root}/{dir}/")
        };
        let path = format!("{prefix}project.config.json");
        match project.stat(&path) {
            Ok(_) => {
                let config = Config::load(project, &path)?;
                let base = config.miniprogram_root.as_str();
                if base.starts_with('/') || base.split('/').any(|s| s == "..") {
                    return None;
                }
                let suffix = super::join("", "", base.trim_end_matches('/'))?;
                return Some(if suffix.is_empty() {
                    prefix
                } else {
                    format!("{prefix}{suffix}/")
                });
            }
            Err(openidea_plugin::Error::NotFound(_)) => {}
            _ => return None,
        }
        if dir.is_empty() {
            return Some(nearest_app.unwrap_or(prefix));
        }
        if nearest_app.is_none() {
            match project.stat(&format!("{prefix}app.json")) {
                Ok(stat) if stat.kind == openidea_plugin::FileKind::File => {
                    nearest_app = Some(prefix)
                }
                Err(openidea_plugin::Error::NotFound(_)) => {}
                _ => return None,
            }
        }
        dir = dir.rsplit_once('/').map_or("", |p| p.0);
    }
    None
}

// Raw values retain byte ranges even when a path contains JSON escapes.
// Only the relevant fields are decoded. Repeated text elsewhere is ignored.
use serde_json::value::RawValue;
#[derive(Deserialize, Default)]
#[serde(default, rename_all = "camelCase")]
struct Links<'a> {
    #[serde(borrow)]
    pages: Vec<&'a RawValue>,
    #[serde(borrow)]
    using_components: BTreeMap<String, &'a RawValue>,
}

#[derive(Deserialize)]
struct Subpackage {
    root: String,
    pages: Vec<String>,
}
#[derive(Deserialize)]
struct Routes {
    pages: Vec<String>,
    #[serde(default, alias = "subPackages")]
    subpackages: Vec<Subpackage>,
}
impl Routes {
    fn unique(&self, id: &str) -> bool {
        if !page_id(id) {
            return false;
        }
        let mut count = self.pages.iter().filter(|p| p.as_str() == id).count();
        for package in &self.subpackages {
            let root = package.root.strip_suffix('/').unwrap_or(&package.root);
            if !page_id(root) {
                return false;
            }
            if let Some(page) = id.strip_prefix(root).and_then(|p| p.strip_prefix('/')) {
                count += package.pages.iter().filter(|p| p.as_str() == page).count();
            }
        }
        count == 1
    }
}
pub(super) fn page_id(id: &str) -> bool {
    !id.is_empty()
        && !id.starts_with(['/', '@', '~'])
        && !id.ends_with(".wxml")
        && super::join("", "", id).as_deref() == Some(id)
}

pub(super) fn registered(json: &str, id: &str, from: Option<&str>) -> bool {
    let json = json.trim_start_matches('\u{feff}').trim_start();
    json.starts_with('{')
        && serde_json::from_str::<Routes>(json).is_ok_and(|routes| {
            routes.unique(id) && from.is_none_or(|source| routes.unique(source))
        })
}

pub(super) fn link(text: &str, cursor: usize) -> Option<super::Target<'_>> {
    let json = text.trim_start_matches('\u{feff}').trim_start();
    if !json.starts_with('{')
        || (!json.contains("\"usingComponents\"") && !json.contains("\"pages\""))
    {
        return None;
    }
    let links: Links = serde_json::from_str(json).ok()?;
    let at_cursor = |value: &&RawValue| -> Option<String> {
        let raw = value.get();
        let start = (raw.as_ptr() as usize).checked_sub(text.as_ptr() as usize)?;
        if !(start + 1..start + raw.len() - 1).contains(&cursor) {
            return None;
        }
        serde_json::from_str(raw).ok()
    };
    if let Some(page) = links.pages.iter().find_map(at_cursor) {
        return registered(json, &page, None).then_some(super::Target::PagePath(page));
    }
    let path = links.using_components.values().find_map(at_cursor)?;
    // Config's custom deserializer rejects duplicate component keys.
    serde_json::from_str::<Config>(json).ok()?;
    Some(super::Target::ComponentPath(path))
}
