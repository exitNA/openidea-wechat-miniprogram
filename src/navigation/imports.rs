// WXML only exposes direct imports. WXSS cascades through transitive imports.
// Never resolve a partial graph if an edge is unsafe, missing or over budget.
use super::{Document, Location, MAX, Project, join, location, markup, read, style};

const LIMIT: usize = 12;
#[derive(Default)]
pub(super) struct Symbols<'a> {
    pos: Option<usize>,
    imports: Vec<&'a str>,
}
impl<'a> Symbols<'a> {
    pub fn record(&mut self, pos: usize) -> Option<()> {
        self.pos.replace(pos).is_none().then_some(())
    }
    pub fn add(&mut self, src: &'a str) -> Option<()> {
        if self.imports.len() >= LIMIT {
            return None;
        }
        self.imports.push(src);
        Some(())
    }
}

pub(super) fn template(
    project: &Project,
    app: &str,
    doc: &Document,
    name: &str,
) -> Option<Location> {
    search(project, app, doc.path.clone(), Some(&doc.text), name)
}
pub(super) fn class(project: &Project, app: &str, path: String, name: &str) -> Option<Location> {
    search(project, app, path, None, name)
}

fn search(
    project: &Project,
    app: &str,
    path: String,
    current: Option<&str>,
    name: &str,
) -> Option<Location> {
    let ext = if current.is_some() { ".wxml" } else { ".wxss" };
    let mut paths = vec![path];
    let mut i = 0;
    let mut bytes = 0;
    let mut found = None;
    while i < paths.len() {
        let path = paths[i].clone();
        let source;
        let text = if let Some(doc) = current.filter(|_| i == 0) {
            doc
        } else {
            source = read(project, &path)??;
            &source
        };
        bytes += text.len();
        if bytes > 2 * MAX {
            return None;
        }
        let symbols = if current.is_some() {
            markup::templates(text, name, i == 0)?
        } else {
            style::class(text, name)?
        };
        if let Some(pos) = symbols.pos {
            if found.is_some() {
                return None;
            }
            found = Some(location(path.clone(), text, pos, name))
        }
        let dir = path.strip_prefix(app)?.rsplit_once('/').map_or("", |p| p.0);
        for src in symbols.imports {
            if !src.ends_with(ext) || src.starts_with(['@', '~']) {
                return None;
            }
            let next = join(app, dir, src)?;
            if paths.contains(&next) {
                continue;
            }
            if paths.len() >= LIMIT {
                return None;
            }
            paths.push(next)
        }
        i += 1;
    }
    found
}
