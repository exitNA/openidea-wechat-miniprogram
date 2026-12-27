#![allow(unused_variables, unused_imports)]
use ide_core::{CancellationToken, Pos};
use ide_plugin::*;
use std::{
    fs,
    path::{Path, PathBuf},
    sync::Arc,
    time::{Duration, Instant},
};
struct Synthetic(PathBuf);
impl HostApi for Synthetic {
    fn projects(&self) -> Vec<PathBuf> {
        vec![self.0.clone()]
    }
    fn member_roots(&self, _: &Path) -> Vec<PathBuf> {
        vec![]
    }
    fn buffer_text(&self, path: &Path) -> Option<String> {
        path.ends_with("demo.ts")
            .then(|| "Component({methods:{\n/*😀*/tap(){}},data:{count:1}})".to_string())
    }
    fn require_api(&self, _: &str, _: u64) -> Result<(), HostError> {
        Ok(())
    }
    fn project_generation(&self, _: &Path) -> Result<u64, HostError> {
        Ok(1)
    }
    //STUBS
}
fn main() {
    let temp = tempfile::tempdir().unwrap();
    let base = temp.path().canonicalize().unwrap();
    let root = base.join("wx");
    fs::create_dir(&root).unwrap();
    fs::write(
        base.join("project.config.json"),
        r#"{"miniprogramRoot":"wx/"}"#,
    )
    .unwrap();
    fs::create_dir_all(root.join("sub/mp")).unwrap();
    let other_js = "Page({data:{item:{name:1},name:3,row:1,ok:1}})";
    for (name, body) in [
        ("other.js", other_js),
        ("sub/project.config.json", r#"{"miniprogramRoot":"mp/"}"#),
        ("sub/mp/demo.wxml", ""),
        (
            "sub/mp/app.json",
            r#"{"usingComponents":{"x-nav":"/other"}}"#,
        ),
        ("sub/mp/other.wxml", ""),
        (
            "cards.wxml",
            "😀<template name='summary'><view/></template>",
        ),
        ("library.wxs", "module.exports={label:f};"),
        ("nested.js", "Page({data:{ok:true,user:{name:'abc'}}})"),
        ("nested.wxml", ""),
        ("page.js", "Page({save(){}})"),
        ("page.wxml", ""),
        ("dynamic.js", "Page({data:{save:1}})"),
        ("invoked.js", "Page({save:function(){return 0}()})"),
        ("duplicate.js", "Page({save(){}, *save(){}})"),
        ("dynamic.wxml", ""),
        ("invoked.wxml", ""),
        ("duplicate.wxml", ""),
        ("demo.ts", "Page({stale(){}})"),
        ("demo.wxml", ""),
        ("demo.wxss", "@import './base.wxss'; .card{}"),
        ("other.wxml", ""),
        ("base.wxss", ".shared{}"),
        ("lib.wxs", ""),
        ("app.json", r#"{"usingComponents":{"x-nav":"/other"}}"#),
    ] {
        fs::write(root.join(name), body).unwrap();
    }
    fs::write(base.join("outside.wxml"), "").unwrap();
    // Host 1.26 stat follows symlinks before exposing metadata. A link
    // inside the project remains accessible even outside miniprogramRoot.
    std::os::unix::fs::symlink(base.join("outside.wxml"), root.join("alias.wxml")).unwrap();
    let beyond = tempfile::tempdir().unwrap();
    fs::write(beyond.path().join("escape.wxml"), "").unwrap();
    std::os::unix::fs::symlink(beyond.path().join("escape.wxml"), root.join("escape.wxml"))
        .unwrap();
    let engine = PluginEngine::new().unwrap();
    let component = engine
        .compile_bytes(&fs::read(std::env::args().nth(1).unwrap()).unwrap())
        .unwrap();
    println!("linked {:?}", engine.check_component(&component).unwrap());
    for allowed in [true, false] {
        let id = std::env::args().nth(2).unwrap();
        let mut rt = Runtime::instantiate(
            &engine,
            &component,
            RuntimeSetup {
                plugin_id: id.clone(),
                version: std::env::args().nth(3).unwrap(),
                subject: ide_extension::ledger::Subject::Installed(id),
                host: Arc::new(Synthetic(base.clone())),
                limits: Limits::default(),
                granted: if allowed {
                    vec![ide_extension::Capability::ProjectRead]
                } else {
                    vec![]
                },
            },
        )
        .unwrap();
        let timeout = Duration::from_millis(500);
        assert!(
            !rt.syntax_highlights("wxml", "<view>{{count}}</view>", timeout)
                .unwrap()
                .is_empty()
        );
        for (i, (stem, line, needle, dest)) in [
            ("demo", "😀<view catch:tap='tap'/>", "tap'", "demo.ts"),
            ("page", "<view bindtap='save'/>", "save", "page.js"),
            ("demo", "{{count}}", "count", "demo.ts"),
            ("demo", "<x-nav/>", "x-nav", "other.wxml"),
            ("demo", "<view class='card'/>", "card", "demo.wxss"),
            (
                "demo",
                "<view class='{{ok}} shared'/>",
                "shared",
                "base.wxss",
            ),
            ("demo", "<view class='shared{{suffix}}'/>", "shared", ""),
            (
                "demo",
                "<include src='/other.wxml'/>",
                "other",
                "other.wxml",
            ),
            ("demo", "<wxs src='./lib.wxs'/>", "lib", "lib.wxs"),
            ("demo", "@import 'base.wxss';", "base", "base.wxss"),
            ("demo", "<include src='../outside.wxml'/>", "outside", ""),
            ("demo", "<include src='escape.wxml'/>", "escape", ""),
            ("demo", "<view bindtap='stale'/>", "stale", ""),
            ("demo", "<include src='alias.wxml'/>", "alias", "alias.wxml"),
            ("dynamic", "<view bindtap='{{foo}}{{save}}'/>", "save", ""),
            ("invoked", "<view bindtap='save'/>", "save", ""),
            ("duplicate", "<view bindtap='save'/>", "save", ""),
            (
                "demo",
                "<import src='./cards.wxml'/><template is='summary'/>",
                "summary",
                "cards.wxml",
            ),
            (
                "demo",
                "<include src='./cards.wxml'/><template is='summary'/>",
                "summary",
                "",
            ),
            (
                "demo",
                "<import src='./escape.wxml'/><template is='summary'/>",
                "summary",
                "",
            ),
            ("demo", "<view class='shared'/>", "shared", "base.wxss"),
            ("nested", "{{ok && user.name}}", "name", "nested.js"),
            ("nested", "{{user[name]}}", "name", ""),
            (
                "demo",
                "<wxs module='fmt' src='./library.wxs'/>{{fmt.label(user)}}",
                "label",
                "library.wxs",
            ),
            ("lib", "require('./library.wxs')", "library", "library.wxs"),
            ("lib", "require('./library.wxs'+suffix)", "library", ""),
            ("lib", "require('../library.wxs')", "library", ""),
            ("sub/mp/demo", "<x-nav/>", "x-nav", "sub/mp/other.wxml"),
            (
                "sub/mp/demo",
                "<include src='../../other.wxml'/>",
                "other",
                "",
            ),
        ]
        .into_iter()
        .enumerate()
        {
            let language = if stem == "lib" {
                "wxs"
            } else if line.starts_with('@') {
                "wxss"
            } else {
                "wxml"
            };
            let doc = ProviderDocument {
                path: root.join(format!("{stem}.{language}")),
                language: language.into(),
                version: i as u64,
                text: line.into(),
            };
            let pos = Pos::new(
                0,
                line[..line.find(needle).unwrap()].encode_utf16().count() as u32,
            );
            let result = rt.provide_definition(&doc, pos, timeout).unwrap();
            println!(
                "project.read={allowed} {stem} {needle} => {} targets",
                result.len()
            );
            if allowed && !dest.is_empty() {
                assert_eq!(result.len(), 1);
                assert_eq!(result[0].path, root.join(dest));
                if matches!(needle, "summary" | "name" | "label" | "shared") {
                    let body = fs::read_to_string(root.join(dest)).unwrap();
                    let col = body[..body.find(needle).unwrap()].encode_utf16().count() as u32;
                    assert_eq!(result[0].range.start, Pos::new(0, col));
                    assert_eq!(result[0].range.end, Pos::new(0, col + needle.len() as u32));
                }
                if i == 0 {
                    assert_eq!(result[0].range.start, Pos::new(1, 6));
                    assert_eq!(result[0].range.end, Pos::new(1, 9))
                }
            } else {
                assert!(result.is_empty())
            }
        }
        // Cursor markers distinguish identical key and value tokens in one binding.
        let mut mismatches = Vec::new();
        let cases = [
            ("<template is='row' data='{{|name: item.name}}'/>", None),
            (
                "<template is='row' data='{{name: item.|name}}'/>",
                Some("name:1"),
            ),
            (
                "<template is='row' data='{{name: ok ? |name : row}}'/>",
                Some("name:3"),
            ),
            ("<template is='row' data='{{{row:{|name:ok}}}}'/>", None),
            (
                "<template is='row' data='{{{row:{|name}}}}'/>",
                Some("name:3"),
            ),
            ("<view wx:for-items='{{list}}'>{{item.|name}}</view>", None),
            (
                "<view wx:for-items='{{list}}' wx:for-item='row'><view wx:for='{{list}}'>{{|row}}</view></view>",
                Some("local:row"),
            ),
            (
                "<view wx:for-items='{{list}}'/>{{item.|name}}",
                Some("name:1"),
            ),
            ("<image src='{{|name}}'/>", Some("name:3")),
            ("<image src='{{ok?item.|name:row}}'/>", Some("name:1")),
            ("<include src='{{|name}}'/>", None),
            ("<import src='{{|name}}'/>", None),
            ("<wxs src='{{|name}}'/>", None),
        ];
        for (n, (marked, expected)) in cases.into_iter().enumerate() {
            let (before, after) = marked.split_once('|').unwrap();
            let doc = ProviderDocument {
                path: root.join("other.wxml"),
                language: "wxml".into(),
                version: n as u64 + 100,
                text: format!("{before}{after}"),
            };
            let result = rt
                .provide_definition(
                    &doc,
                    Pos::new(0, before.encode_utf16().count() as u32),
                    timeout,
                )
                .unwrap();
            let ok = match expected.filter(|_| allowed) {
                None => result.is_empty(),
                Some("local:row") => {
                    let col=before.find("'row'").unwrap() as u32+1;
                    result.len()==1 && result[0].path==doc.path && result[0].range.start==Pos::new(0,col) && result[0].range.end==Pos::new(0,col+3)
                }
                Some(key) => {
                    let col = other_js.find(key).unwrap() as u32;
                    result.len() == 1
                        && result[0].path == root.join("other.js")
                        && result[0].range.start == Pos::new(0, col)
                        && result[0].range.end
                            == Pos::new(0, col + key.split_once(':').unwrap().0.len() as u32)
                }
            };
            println!(
                "project.read={allowed} {marked} => {} targets",
                result.len()
            );
            if !ok {
                mismatches.push(marked)
            }
        }
        assert!(mismatches.is_empty(), "{mismatches:?}");
    }
}
