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
    fs::create_dir_all(root.join("typings")).unwrap();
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
        ("component-local.ts", "/*😀*/type Word={formattedStability?:number,detail:{score:number}}; Component({properties:{word:{type:Object,value:{}}},observers:{word:function(word:Word){}}})"),
        ("component-alias.ts", "import type {ExtendedWord} from '@typings/word'; Component({properties:{word:{type:Object,value:{}}},observers:{word:function(word:ExtendedWord){}}})"),
        ("component-data.ts", "/*😀*/type Base={inherited:number}; type View=Base & {displayPhoneticUk?:string; detail:{score:number}; definitions:number[]}; Component({data:{processedWord:{} as View}})"),
        ("component-data-ambiguous.ts", "type Base={score:string}; type View=Base & {score:number}; Component({data:{processedWord:{} as View}})"),
        ("component-data-base-composite.ts", "type Base={other:number}&{score:number}; type View=Base & {score:string}; Component({data:{processedWord:{} as View}})"),
        ("component-data-base-index.ts", "type Base={[key:string]:number}; type View=Base & {score:string}; Component({data:{processedWord:{} as View}})"),
        ("component-data-base-extends.ts", "interface Parent{score:number} interface Base extends Parent{other:number} type View=Base & {score:string}; Component({data:{processedWord:{} as View}})"),
        ("component-data-base-unknown.ts", "type View=Base & {score:string}; Component({data:{processedWord:{} as View}})"),
        ("component-data-base-import.ts", "import type {ExtendedWord} from '@typings/word'; type View=ExtendedWord & {score:string}; Component({data:{processedWord:{} as View}})"),
        ("component-data-union.ts", "type View={score:number}|{other:number}; Component({data:{processedWord:{} as View}})"),
        ("component-data-import.ts", "import type {ExtendedWord} from '@typings/word'; Component({data:{word:{} as ExtendedWord}})"),
        ("component-ambiguous.ts", "import type {ExtendedWord} from '@typings/word'; Component({properties:{word:{type:Object}},observers:{word:function(word:ExtendedWord){},'word,mode':function(word:ExtendedWord){}}})"),
        ("component-escape.ts", "import type {ExtendedWord} from '@escape/word'; Component({properties:{word:{type:Object}},observers:{word:function(word:ExtendedWord){}}})"),
        ("component-symlink.ts", "import type {ExtendedWord} from '@typings/escape'; Component({properties:{word:{type:Object}},observers:{word:function(word:ExtendedWord){}}})"),
        ("component-multiple.ts", "import type {ExtendedWord} from '@typings/multiple'; Component({properties:{word:{type:Object}},observers:{word:function(word:ExtendedWord){}}})"),
        ("typings/word.d.ts", "/*😀*/export interface ExtendedWord extends Omit<Partial<UserWordProgress>, 'collocations' | 'sentences'>, Partial<WordDetail> {formattedStability?:number; detail:{score:number}}"),
        ("typings/multiple.ts", "export interface ExtendedWord{formattedStability:number}"),
        ("typings/multiple.d.ts", "export interface ExtendedWord{formattedStability:number}"),
        ("literal-component.ts", "Component({data:{word:{formattedStability:1}}})"),
        ("tsconfig.json", r#"{"compilerOptions":{"baseUrl":".","paths":{"@typings/*":["./typings/*"],"@escape/*":["../outside/*"]}}}"#),
        ("demo.ts", "Page({stale(){}})"),
        ("demo.wxml", ""),
        ("demo.wxss", "@import './base.wxss'; .card{} .a😀{} .a\u{0301}{} .foo{} .bar{}"),
        ("other.wxml", ""),
        ("forecast.svg", "<svg/>"),
        ("base.wxss", ".shared{}"),
        ("lib.wxs", ""),
        ("app.json", r#"{"usingComponents":{"x-nav":"/other"}}"#),
    ] {
        fs::write(root.join(name), body).unwrap();
    }
    fs::write(base.join("outside.wxml"), "").unwrap();
    let sdk = root.join("node_modules/miniprogram-api-typings");
    fs::create_dir_all(sdk.join("types/wx")).unwrap();
    fs::write(sdk.join("package.json"), r#"{"name":"miniprogram-api-typings","version":"5.1.2"}"#).unwrap();
    fs::write(sdk.join("types/wx/lib.wx.api.d.ts"), format!("/*{}*/\n    interface Wx {{\n        /** [void wx.request()](https://developers.weixin.qq.com/miniprogram/dev/api/network/request/wx.request.html)\n         * 需要基础库： `1.2.0`\n         * Local SDK version */\n        request(): void\n        /** [Object wx.getSystemInfoSync()](https://developers.weixin.qq.com/miniprogram/dev/api/base/system/wx.getSystemInfoSync.html)\n         * @deprecated 基础库版本 [2.20.1](https://developers.weixin.qq.com/miniprogram/dev/framework/compatibility.html) 起已废弃，请使用 [wx.getDeviceInfo](https://developers.weixin.qq.com/miniprogram/dev/api/base/system/wx.getDeviceInfo.html) 替换 */\n        getSystemInfoSync(): Object\n    }}\n", "x".repeat(1_600_000))).unwrap();
    // Host 1.26 stat follows symlinks before exposing metadata. A link
    // inside the project remains accessible even outside miniprogramRoot.
    std::os::unix::fs::symlink(base.join("outside.wxml"), root.join("alias.wxml")).unwrap();
    let beyond = tempfile::tempdir().unwrap();
    fs::write(beyond.path().join("escape.wxml"), "").unwrap();
    std::os::unix::fs::symlink(beyond.path().join("escape.wxml"), root.join("escape.wxml"))
        .unwrap();
    fs::write(beyond.path().join("escape.d.ts"), "export interface ExtendedWord{formattedStability:number}").unwrap();
    std::os::unix::fs::symlink(beyond.path().join("escape.d.ts"), root.join("typings/escape.d.ts")).unwrap();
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
        let doc = ProviderDocument {
            path: root.join("demo.ts"),
            language: "typescript".into(),
            version: 1,
            text: "if (typeof wx !== 'undefined') wx.request()".into(),
        };
        let start = Instant::now();
        let api = doc.text.find("request").unwrap() as u32;
        let hover = rt.provide_hover(&doc, Pos::new(0, api + 2), timeout).unwrap().unwrap();
        assert!(hover.markdown.contains(if allowed { "5.1.2" } else { "5.3.2" }), "{}", hover.markdown);
        assert_eq!(hover.range.unwrap().start, Pos::new(0, api));
        println!("project.read={allowed} SDK hover: {:?}", start.elapsed());
        let shadowed = ProviderDocument {
            text: "function request(wx) { wx.request() }".into(),
            ..doc
        };
        let at = shadowed.text.rfind("request").unwrap() as u32 + 2;
        assert!(rt.provide_hover(&shadowed, Pos::new(0, at), timeout).unwrap().is_none());
        println!("project.read={allowed} local wx: no SDK hover");
        let deprecated = ProviderDocument {
            path: root.join("demo.ts"),
            language: "typescript".into(),
            version: 6,
            text: "/*😀*/ wx.getSystemInfoSync(); wx.request(); obj.wx.getSystemInfoSync();".into(),
        };
        let start=Instant::now();
        let items=rt.provide_diagnostics(&deprecated, timeout).unwrap();
        assert_eq!(items.len(),1);
        assert_eq!(items[0].severity,ide_core::Severity::Warning);
        assert!(!items[0].deprecated && !items[0].unnecessary);
        assert!(items[0].message.contains("不代表已移除") && items[0].message.contains("2.20.1") && items[0].message.contains("wx.getDeviceInfo"));
        assert!(items[0].message.contains(if allowed { "5.1.2" } else { "5.3.2" }));
        let pos=deprecated.text.find("getSystemInfoSync").unwrap();
        assert_eq!(items[0].range.start,Pos::new(0,deprecated.text[..pos].encode_utf16().count() as u32));
        assert_eq!(items[0].range.end,Pos::new(0,deprecated.text[..pos+"getSystemInfoSync".len()].encode_utf16().count() as u32));
        println!("project.read={allowed} SDK Warning no strike-through: {:?}",start.elapsed());
        let local_wx=ProviderDocument { text:"const wx = custom; wx.getSystemInfoSync()".into(), ..deprecated };
        assert!(rt.provide_diagnostics(&local_wx,timeout).unwrap().is_empty());

        for (source, expected) in [
            ("const t = `${wx.request()}`", true),
            ("import {wx as local} from 'custom'; wx.request()", true),
            ("const t = `${wx = custom}`; wx.request()", false),
            ("wx **= custom; wx.request()", false),
            ("(wx) = custom; wx.request()", false),
            ("if (ok) {} /wx.request/.test(text)", false),
            ("function f() {} /wx.request/.test(text)", false),
            ("class C {} /wx.request/.test(text)", false),
            ("const obj = {value: 1} / wx.request()", true),
            ("const fn = function f() {} / wx.request()", true),
            ("const Cls = class C {} / wx.request()", true),
        ] {
            let document = ProviderDocument {
                path: root.join("demo.ts"),
                language: "typescript".into(),
                version: 2,
                text: source.into(),
            };
            let at = document.text.rfind("request").unwrap() as u32 + 2;
            assert_eq!(rt.provide_hover(&document, Pos::new(0, at), timeout).unwrap().is_some(), expected, "{source}");
            println!("project.read={allowed} SDK context: {expected}");
        }
        let large = ProviderDocument {
            path: root.join("demo.ts"),
            language: "typescript".into(),
            version: 3,
            text: format!("{}wx.request()", "if (typeof wx !== 'undefined') consume(wx); ".repeat(3000)),
        };
        let at = large.text.rfind("request").unwrap() as u32 + 2;
        let start = Instant::now();
        assert!(rt.provide_hover(&large, Pos::new(0, at), timeout).unwrap().is_some());
        println!("project.read={allowed} {}-byte SDK hover: {:?}", large.text.len(), start.elapsed());
        let warning_large=ProviderDocument {
            path: root.join("demo.ts"),language:"typescript".into(),version:7,
            text:large.text.replace("wx.request()", "wx.getSystemInfoSync()"),
        };
        let start=Instant::now();
        let items=rt.provide_diagnostics(&warning_large,timeout).unwrap();
        assert_eq!(items.len(),1);
        assert_eq!(items[0].severity,ide_core::Severity::Warning);
        println!("project.read={allowed} {}-byte SDK Warning: {:?}",warning_large.text.len(),start.elapsed());

        let division = ProviderDocument {
            path: root.join("demo.ts"),
            language: "typescript".into(),
            version: 4,
            text: format!("{}wx.request()", "consume(wx) / 2; ".repeat(3000)),
        };
        let start = Instant::now();
        let at = division.text.rfind("request").unwrap() as u32 + 2;
        assert!(rt.provide_hover(&division, Pos::new(0, at), timeout).unwrap().is_some());
        println!("project.read={allowed} {}-byte division-heavy SDK hover: {:?}", division.text.len(), start.elapsed());
        for count in [100usize, 500, 2000, 4000] {
            let source = format!("const s = `{}`; wx.request()", "${({}) / 1}${ /* gap */ /wx.request/ }".repeat(count));
            let at = source.rfind("request").unwrap();
            let literal_at = source[..at].rfind("request").unwrap();
            let template = ProviderDocument {
                path: root.join("demo.ts"),
                language: "typescript".into(),
                version: 5,
                text: source,
            };
            let start = Instant::now();
            assert!(rt.provide_hover(&template, Pos::new(0, at as u32 + 2), timeout).unwrap().is_some());
            let positive = start.elapsed();
            let start = Instant::now();
            assert!(rt.provide_hover(&template, Pos::new(0, literal_at as u32 + 2), timeout).unwrap().is_none());
            println!("project.read={allowed} templates={count}, bytes={} SDK hover: {:?}, regex rejected: {:?}", template.text.len(), positive, start.elapsed());
            let warning_template=ProviderDocument {
                path: root.join("demo.ts"),language:"typescript".into(),version:8,
                text:template.text.replace("wx.request", "wx.getSystemInfoSync"),
            };
            let start=Instant::now();
            let items=rt.provide_diagnostics(&warning_template,timeout).unwrap();
            assert_eq!(items.len(),1, "regex bodies must not generate deprecation warnings");
            assert_eq!(items[0].severity,ide_core::Severity::Warning);
            assert!(!items[0].deprecated);
            println!("project.read={allowed} templates={count}, bytes={} SDK Warning: {:?}",warning_template.text.len(),start.elapsed());

        }


        for (i, (stem, line, needle, dest)) in [
            ("demo", "<image src='/forecast.svg'/>", "forecast", "forecast.svg"),
            ("demo", "<image src='https://example.com/forecast.svg'/>", "forecast", ""),
            ("demo", "😀<view catch:tap='tap'/>", "tap'", "demo.ts"),
            ("page", "<view bindtap='save'/>", "save", "page.js"),
            ("component-local", "😀{{word.formattedStability}}", "formattedStability", "component-local.ts"),
            ("component-local", "{{word.detail.score}}", "score", "component-local.ts"),
            ("component-alias", "{{word.formattedStability}}", "formattedStability", "typings/word.d.ts"),
            ("component-alias", "{{word.detail.score}}", "score", "typings/word.d.ts"),
            ("component-alias", "{{word.formattedStrength}}", "formattedStrength", ""),
            ("component-data", "😀{{processedWord.displayPhoneticUk || word.ipa.uk || ''}}", "displayPhoneticUk", "component-data.ts"),
            ("component-data", "{{processedWord.detail.score}}", "score", "component-data.ts"),
            ("component-data", "{{processedWord.inherited}}", "inherited", ""),
            ("component-data", "{{processedWord.missing}}", "missing", ""),
            ("component-data", r#"<view wx:for="{{processedWord.definitions || []}}" wx:key="index"/>"#, "definitions", "component-data.ts"),
            ("component-data", "{{processedWord.definitions[0]}}", "definitions", ""),
            ("component-data", "{{processedWord.definitions || [item]}}", "definitions", ""),
            ("component-data", "{{processedWord.definitions || items[key] || []}}", "definitions", ""),
            ("component-data-ambiguous", "{{processedWord.score}}", "score", ""),
            ("component-data-base-composite", "{{processedWord.score}}", "score", ""),
            ("component-data-base-index", "{{processedWord.score}}", "score", ""),
            ("component-data-base-extends", "{{processedWord.score}}", "score", ""),
            ("component-data-base-unknown", "{{processedWord.score}}", "score", ""),
            ("component-data-base-import", "{{processedWord.score}}", "score", "component-data-base-import.ts"),
            ("component-data-union", "{{processedWord.score}}", "score", ""),
            ("component-data-import", "{{word.formattedStability}}", "formattedStability", "typings/word.d.ts"),
            ("component-ambiguous", "{{word.formattedStability}}", "formattedStability", ""),
            ("component-escape", "{{word.formattedStability}}", "formattedStability", ""),
            ("component-symlink", "{{word.formattedStability}}", "formattedStability", ""),
            ("component-multiple", "{{word.formattedStability}}", "formattedStability", ""),
            ("literal-component", "{{word.formattedStability}}", "formattedStability", "literal-component.ts"),
            ("demo", "{{count}}", "count", "demo.ts"),
            ("demo", "<x-nav/>", "x-nav", "other.wxml"),
            ("demo", "<view class='card'/>", "card", "demo.wxss"),
            ("demo", "<view class='a'/>", "a'/", ""),
            ("demo", "<view class='a😀'/>", "a😀", "demo.wxss"),
            ("demo", "<view class='a\u{0301}'/>", "a\u{0301}", "demo.wxss"),
            ("demo", r#"<view class='foo"bar'/>"#, "foo", ""),
            ("demo", r#"<view class="foo'bar"/>"#, "bar", ""),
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
                if matches!(needle, "summary" | "name" | "label" | "shared" | "a😀" | "a\u{0301}" | "formattedStability" | "score") {
                    let body = fs::read_to_string(root.join(dest)).unwrap();
                    let col = body[..body.find(needle).unwrap()].encode_utf16().count() as u32;
                    assert_eq!(result[0].range.start, Pos::new(0, col));
                    assert_eq!(result[0].range.end, Pos::new(0, col + needle.encode_utf16().count() as u32));
                }
                if stem == "demo" && needle == "tap'" {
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
