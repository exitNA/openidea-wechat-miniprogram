use openidea_plugin::{
    Error, FileKind, Location, Position, Project, Range, host,
    providers::{Document, Providers},
    text,
};
mod config;
use config::Config;
mod markup;
mod script;
mod style;

enum Target<'a> {
    File(&'a str, &'static str),
    Tag(&'a str),
    Class(&'a str),
    Method(&'a str),
    Data(&'a str),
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
        _ => return None,
    };
    let project = host::project_of(&doc.path)?;
    let root = project.root().ok()?;
    let root = root.trim_end_matches('/');
    let rel = doc.path.strip_prefix(root)?.strip_prefix('/')?;
    if join("", "", rel)? != rel {
        return None;
    }
    let config = Config::load(&project, &format!("{root}/project.config.json"))?;
    if config.miniprogram_root.starts_with('/') {
        return None;
    }
    let base = join("", "", config.miniprogram_root.trim_end_matches('/'))?;
    let prefix = if base.is_empty() {
        String::new()
    } else {
        format!("{base}/")
    };
    let local = rel.strip_prefix(&prefix)?;
    let parent = local.rsplit_once('/').map_or("", |p| p.0);
    let stem = doc.path.rsplit_once('.')?.0;
    let app = format!("{root}/{prefix}");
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
        Target::File(src, ext) => {
            if !src.ends_with(ext) {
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
            let src = src.as_str();
            if src.ends_with('/') || matches!(src.rsplit('/').next()?, "" | "." | "..") {
                return None;
            }
            let path = join(&app, dir, src)?;
            file(if path.ends_with(".wxml") {
                path
            } else {
                format!("{path}.wxml")
            })
        }
        Target::Class(name) => {
            let path = format!("{stem}.wxss");
            let css = read(&project, &path)??;
            let pos = style::class(&css, name)?;
            Some(location(path, &css, pos, name))
        }
        Target::Method(name) | Target::Data(name) => {
            let js = format!("{stem}.js");
            let ts = format!("{stem}.ts");
            let (path, source) = match (read(&project, &js)?, read(&project, &ts)?) {
                (Some(body), None) => (js, body),
                (None, Some(body)) => (ts, body),
                _ => return None,
            };
            let pos = script::find(&source, name, matches!(target, Target::Method(_)))?;
            Some(location(path, &source, pos, name))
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
