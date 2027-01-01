use openidea_plugin::{
    Error, FileKind, Location, Position, Project, Range, host,
    providers::{Document, Providers},
    text,
};
mod config;
mod imports;
use config::Config;
mod markup;
mod script;
mod style;

// Internal path segment distinct from every identifier in a binding.
const ELEMENT: &str = "[]";
enum Target<'a> {
    Local(&'a str, usize),
    File(&'a str, &'static str),
    Image(&'a str),
    Tag(&'a str),
    ComponentPath(String),
    PagePath(String),
    Route(&'a str),
    Class(&'a str),
    Method(&'a str),
    Data(Vec<&'a str>),
    Template(&'a str),
    Export(&'a str, &'a str),
}
const MAX: usize = 1024 * 1024;

impl Providers for crate::Wechat {
    fn definition(&mut self, doc: &Document, at: Position) -> Vec<Location> {
        resolve(doc, at).into_iter().collect()
    }
}

fn resolve(doc: &Document, at: Position) -> Option<Location> {
    if doc.text.len() > MAX {
        return None;
    }
    let cursor = text::offset(&doc.text, at)?;
    if text::position(&doc.text, cursor) != at {
        return None;
    }
    let target = match doc.language.as_str() {
        "wxml" if doc.path.ends_with(".wxml") => markup::target(&doc.text, cursor)?,
        "wxss" if doc.path.ends_with(".wxss") => {
            Target::File(style::import(&doc.text, cursor)?, ".wxss")
        }
        "wxs" if doc.path.ends_with(".wxs") => {
            Target::File(script::require(&doc.text, cursor)?, ".wxs")
        }
        "json" if doc.path.ends_with(".json") => config::link(&doc.text, cursor)?,
        "javascript" if doc.path.ends_with(".js") => {
            Target::Route(script::route(&doc.text, cursor)?)
        }
        "typescript" if doc.path.ends_with(".ts") => {
            Target::Route(script::route(&doc.text, cursor)?)
        }
        _ => return None,
    };
    let project = host::project_of(&doc.path)?;
    let root = project.root().ok()?;
    let root = root.trim_end_matches('/');
    let rel = doc.path.strip_prefix(root)?.strip_prefix('/')?;
    if join("", "", rel)? != rel {
        return None;
    }
    let app = config::app_root(&project, root, rel)?;
    let local = doc.path.strip_prefix(&app)?;
    let parent = local.rsplit_once('/').map_or("", |p| p.0);
    let stem = doc.path.rsplit_once('.')?.0;
    let file = |path: String| {
        if path == doc.path || project.stat(&path).ok()?.kind != FileKind::File {
            return None;
        }
        Some(Location {
            path,
            range: Range::default(),
        })
    };
    match target {
        Target::Local(name, offset) => Some(location(doc.path.clone(), &doc.text, offset, name)),
        Target::File(src, ext) => {
            if !src.ends_with(ext) || src.starts_with(['@', '~']) {
                return None;
            }
            file(join(&app, parent, src)?)
        }
        Target::Image(src) => {
            if src.starts_with(['@', '~'])
                || !matches!(
                    src.rsplit_once('.')?.1.to_ascii_lowercase().as_str(),
                    "png" | "jpg" | "jpeg" | "gif" | "webp" | "svg" | "bmp" | "ico"
                )
            {
                return None;
            }
            file(join(&app, parent, src)?)
        }
        Target::Tag(tag) => {
            let page = Config::load(&project, &format!("{stem}.json"))?;
            let global;
            let (src, dir) = if let Some(v) = page.using_components.get(tag) {
                (v, parent)
            } else {
                global = Config::load(&project, &format!("{app}app.json"))?;
                (global.using_components.get(tag)?, "")
            };
            file(component_path(&app, dir, src)?)
        }
        Target::ComponentPath(src) => {
            if local != "app.json"
                && project.stat(&format!("{stem}.wxml")).ok()?.kind != FileKind::File
            {
                return None;
            }
            file(component_path(&app, parent, &src)?)
        }
        Target::PagePath(src) => {
            if local != "app.json" || !config::page_id(&src) {
                return None;
            }
            file(format!("{app}{src}.wxml"))
        }
        Target::Route(url) => {
            if doc.language != "wxml"
                && project.stat(&format!("{stem}.wxml")).ok()?.kind != FileKind::File
            {
                return None;
            }
            if !explicit(url) {
                return None;
            }
            let path = join(&app, parent, url)?;
            let id = path.strip_prefix(&app)?;
            let json = read(&project, &format!("{app}app.json"))??;
            // A component may be used from multiple pages. Its directory
            // cannot identify the current page for a relative navigation.
            let from = (!url.starts_with('/'))
                .then(|| local.rsplit_once('.').map(|p| p.0))
                .flatten();
            if !config::registered(&json, id, from) {
                return None;
            }
            file(format!("{path}.wxml"))
        }
        Target::Export(src, name) => {
            if !src.ends_with(".wxs") || src.starts_with(['@', '~']) {
                return None;
            }
            let path = join(&app, parent, src)?;
            let source = read(&project, &path)??;
            let pos = script::export(&source, name)?;
            Some(location(path, &source, pos, name))
        }
        Target::Template(name) => imports::template(&project, &app, doc, name),
        Target::Class(name) => imports::class(&project, &app, format!("{stem}.wxss"), name),
        Target::Method(_) | Target::Data(_) => {
            let method = matches!(target, Target::Method(_));
            let chain = match target {
                Target::Method(name) => vec![name],
                Target::Data(chain) => chain,
                _ => return None,
            };
            let name = *chain.last()?;
            let js = format!("{stem}.js");
            let ts = format!("{stem}.ts");
            let (path, source) = match (read(&project, &js)?, read(&project, &ts)?) {
                (Some(body), None) => (js, body),
                (None, Some(body)) => (ts, body),
                _ => return None,
            };
            let pos = script::find(&source, &chain, method, path.ends_with(".ts"), || {
                local.strip_suffix(".wxml").is_some_and(|id| {
                    read(&project, &format!("{app}app.json"))
                        .flatten()
                        .is_some_and(|json| config::registered(&json, id, None))
                })
            })?;
            match pos {
                script::Definition::Here(i) => Some(location(path, &source, i, name)),
                script::Definition::Import {
                    module,
                    name: ty,
                    skip,
                    component_contract,
                } => {
                    // One explicit TypeScript module; only a typed Component
                    // data/property contract may additionally use a simple project alias.
                    let base = if component_contract && module.starts_with('@') {
                        config::type_alias(&project, &app, parent, module)?
                    } else {
                        let file = module.strip_prefix("./")?;
                        if file.is_empty()
                            || !file
                                .chars()
                                .all(|c| c.is_alphanumeric() || matches!(c, '_' | '-'))
                        {
                            return None;
                        }
                        join(&app, parent, file)?
                    };
                    let ts = format!("{base}.ts");
                    let (path, source) = if component_contract {
                        let declaration = format!("{base}.d.ts");
                        match (read(&project, &ts)?, read(&project, &declaration)?) {
                            (Some(body), None) => (ts, body),
                            (None, Some(body)) => (declaration, body),
                            _ => return None,
                        }
                    } else {
                        let source = read(&project, &ts)??;
                        (ts, source)
                    };
                    let i = script::imported_field(
                        &source,
                        ty,
                        chain.get(skip..)?,
                        component_contract,
                    )?;
                    Some(location(path, &source, i, name))
                }
            }
        }
    }
}
fn location(path: String, source: &str, i: usize, name: &str) -> Location {
    Location {
        path,
        range: Range {
            start: text::position(source, i),
            end: text::position(source, i + name.len()),
        },
    }
}

fn explicit(s: &str) -> bool {
    s.starts_with('/') || s.starts_with("./") || s.starts_with("../")
}

// Never forward raw references to the host. Resolve .. within the mini program,
// even when the editor has opened a larger repository as its project.
fn join(root: &str, dir: &str, src: &str) -> Option<String> {
    let mut parts = Vec::new();
    if !src.starts_with('/') && !dir.is_empty() {
        parts.extend(dir.split('/'))
    }
    if !src.is_empty() {
        for part in src.strip_prefix('/').unwrap_or(src).split('/') {
            match part {
                "." => continue,
                ".." => {
                    parts.pop()?;
                }
                "" => return None,
                s if s.starts_with('.')
                    || s.ends_with(['.', ' '])
                    || s.chars()
                        .any(|c| c.is_control() || "\\:%?#{}*<>|\"".contains(c)) =>
                {
                    return None;
                }
                _ => parts.push(part),
            }
        }
    }
    Some(format!("{root}{}", parts.join("/")))
}

// Only absence permits fallback. Permission, size, sandbox or parse errors stop lookup.
fn read(project: &Project, path: &str) -> Option<Option<String>> {
    match project.stat(path) {
        Err(Error::NotFound(_)) => Some(None),
        Ok(stat) if stat.kind == FileKind::File && stat.size <= MAX as u64 => {
            let source = project.read_file(path).ok()?;
            (source.len() <= MAX).then_some(Some(source))
        }
        _ => None,
    }
}

fn component_path(app: &str, parent: &str, src: &str) -> Option<String> {
    if !explicit(src) || matches!(src.rsplit('/').next()?, "" | "." | "..") {
        return None;
    }
    let path = join(app, parent, src)?;
    Some(if path.ends_with(".wxml") {
        path
    } else {
        format!("{path}.wxml")
    })
}

// Only the literal route is a reference. Query arguments are not page names.
fn route_path(url: &str, offset: usize) -> Option<&str> {
    let path = url.split('?').next()?;
    (offset < path.len() && !url.contains(['\\', '{', '}', '#'])).then_some(path)
}
