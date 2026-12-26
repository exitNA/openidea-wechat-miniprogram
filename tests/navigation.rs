use openidea_plugin::{
    Location, Position,
    mock::MockHost,
    providers::{Document, Providers},
    text,
};
use wechat_miniprogram::Wechat;

fn go(file: &str, source: &str) -> Option<Location> {
    let byte = source.find('|').unwrap();
    let doc = Document {
        language: file.rsplit('.').next().unwrap().into(),
        path: format!("/project/{file}"),
        text: source.replacen('|', "", 1),
        version: 1,
    };
    let mut results = Wechat.definition(&doc, text::position(&doc.text, byte));
    assert!(results.len() <= 1);
    results.pop()
}
fn page(source: &str) -> Option<Location> {
    go("p/index.wxml", source)
}

#[test]
fn page_events_and_updates() {
    let h = MockHost::install().with_capabilities(&["project.read"]);
    h.add_file("p/index.js",r#"// Page({tap(){}})
const str="Page({tap(){}})";
const r=/Page({tap(){}})/;
Page({data:{tap:1},
/*😀*/ async tap(e){}, 'click': function(){}, ok: e=>true, update: async (e)=>{}, other(){const x={tap(){}}}})"#);
    for attr in [
        "bindtap",
        "catch:tap",
        "bind:tap",
        "capture-bind:tap",
        "mut-bind:tap",
        "catchtouchstart",
    ] {
        let loc = page(&format!("😀\n<view {attr}='t|ap'/>")).unwrap();
        assert_eq!(loc.path, "/project/p/index.js");
        assert_eq!(loc.range.start, Position::new(4, 13));
        assert_eq!(loc.range.end, Position::new(4, 16));
    }
    for name in ["click", "ok", "update"] {
        assert!(page(&format!("<view bind:change='|{name}'/>")).is_some())
    }
    assert_eq!(page("{{|tap}}").unwrap().range.start.line, 3);
    h.add_file("p/index.js", "Page({next(){}})");
    assert!(page("<view bindtap='|tap'/>").is_none());
    assert!(page("<view bindtap='|next'/>").is_some());
}
#[test]
fn component_scopes() {
    let h = MockHost::install();
    h.add_file("p/index.ts","Component({tap(){},methods:{\n tap(e: Event):void{}},properties:{title:String,both:String},data:{user:{name:'n'},both:1,item:2,mod:3}})");
    assert_eq!(page("<x bind:change='|tap'/>").unwrap().range.start.line, 1);
    assert!(page("{{ |user.name }}").is_some());
    assert!(page("{{|title}}").is_some());
    for source in [
        "{{user.|name}}",
        "{{|both}}",
        "<view wx:for='{{list}}'>{{|item}}</view>",
        "<wxs module='mod'/>{{|mod}}",
        "<view wx:for-item='user'>{{|user}}</view>",
        "<template name='t'>{{|user}}</template>",
    ] {
        assert!(page(source).is_none(), "{source}")
    }
}
#[test]
fn ambiguity_and_lexical_noise() {
    let h = MockHost::install();
    for js in [
        "// Page({tap(){}})",
        "const x='Page({tap(){}})'",
        "const y=/Page({tap(){}})/",
        "other.Page({tap(){}})",
        "Page({x:{tap(){}}})",
        "Page({tap:1})",
        "Page({tap(){},tap(){}})",
        "Page({tap(){},...rest})",
        "Page({tap(){}});Page({})",
        "Component({tap(){},methods:{}})",
        "Page({tap(){",
    ] {
        h.add_file("p/index.js", js);
        assert!(page("<view bindtap='|tap'/>").is_none(), "{js}");
    }
    h.add_file("p/index.js", "Page({tap(){},data:{tap:1}})");
    for source in [
        "<!-- <view bindtap='|tap'/> -->",
        "<view title='|tap'/>",
        "<view bindtap='|tap{{suffix}}'/>",
        "<wxs>var text='{{|tap}}';</wxs>",
        "<view bindtap='|tap",
    ] {
        assert!(page(source).is_none(), "{source}")
    }
    h.add_file("p/index.ts", "Page({tap(){}})");
    assert!(page("<view bindtap='|tap'/>").is_none());
}
#[test]
fn paths_and_component_priority() {
    let h = MockHost::install();
    h.add_file("project.config.json", r#"{"miniprogramRoot":"./mini/"}"#);
    h.add_file(
        "mini/app.json",
        r#"{"usingComponents":{"x-card":"./global","x-title":"/global"}}"#,
    );
    h.add_file(
        "mini/p/home.json",
        r#"{"usingComponents":{"x-card":"../local"}}"#,
    );
    for path in ["global.wxml", "local.wxml", "p/mod.wxs", "base.wxss"] {
        h.add_file(&format!("mini/{path}"), "")
    }
    for (source, name) in [
        ("<x-|card/>", "local.wxml"),
        ("</x-|title>", "global.wxml"),
        ("<include src='../|local.wxml'/>", "local.wxml"),
        ("<import src='/|global.wxml'/>", "global.wxml"),
        ("<wxs src='./|mod.wxs'/>", "p/mod.wxs"),
    ] {
        assert_eq!(
            go("mini/p/home.wxml", source).unwrap().path,
            format!("/project/mini/{name}")
        );
    }
    for source in ["@import '../|base.wxss';", "@import url(\"/|base.wxss\");"] {
        assert_eq!(
            go("mini/p/home.wxss", source).unwrap().path,
            "/project/mini/base.wxss"
        )
    }
    h.add_file("mini/p/home.json", "{");
    assert!(go("mini/p/home.wxml", "<x-|card/>").is_none())
}
#[test]
fn safety_and_missing_files() {
    let h = MockHost::install();
    h.add_file("project.config.json", r#"{"miniprogramRoot":"mini"}"#);
    for file in [
        "a.wxml",
        "mini/a.wxml",
        "mini/.git/a.wxml",
        "mini/p/a.js",
        "mini/p/a.wxml",
    ] {
        h.add_file(file, "")
    }
    for path in [
        "../../a.wxml",
        "/.git/a.wxml",
        "//a.wxml",
        "%2e%2e/a.wxml",
        "..\\a.wxml",
        "file:///a.wxml",
        "https://a.wxml",
        "a.js",
        "missing.wxml",
        "./home.wxml",
        "/../a.wxml",
    ] {
        assert!(
            go("mini/p/home.wxml", &format!("<include src='|{path}'/>")).is_none(),
            "{path}"
        )
    }
    for file in [
        "p/home.wxml",
        "mini/p/home.html",
        "mini/p/home.js",
        "mini/p/home.ts",
    ] {
        assert!(go(file, "<include src='/|a.wxml'/>").is_none());
    }
    for source in [
        "/* @import '/|a.wxss'; */",
        "a{content:\"@import '/|a.wxss'\"}",
    ] {
        h.add_file("mini/a.wxss", "");
        assert!(go("mini/p/home.wxss", source).is_none())
    }
}
#[test]
fn class_selectors() {
    let h = MockHost::install();
    h.add_file(
        "p/index.wxss",
        "/* .hot {} */ .other{content:'.hot'}\n.card.hot:hover {}",
    );
    let loc = page("<view class='card  h|ot'/>").unwrap();
    assert_eq!(loc.range.start, Position::new(1, 6));
    h.add_file("p/index.wxss", ".hot{} .hot:hover{}");
    assert!(page("<view class='|hot'/>").is_none());
}
#[test]
fn permission_denied() {
    let h = MockHost::install().with_capabilities(&[]);
    h.add_file("p/index.js", "Page({tap(){}})");
    assert!(page("<view bindtap='|tap'/>").is_none());
}
#[test]
fn reject_ambiguous_declarations() {
    let h = MockHost::install();
    h.add_file(
        "p/index.ts",
        "Page<State, Actions>({data:{tap:0}, tap(e:TouchEvent){}})",
    );
    assert!(page("<x bindtap='|tap'/>").is_some());
    assert!(page("<x bindtap='{{|tap}}'/>").is_none());
    for source in [
        "Component({data:{x:1,x:2},properties:{x:String}})",
        "Component({data:{x:1},properties:{...more}})",
        "Page({data:{x:1}} || fallback)",
        "Page({data:{x:1}}); Page(opts)",
    ] {
        h.add_file("p/index.ts", source);
        assert!(page("{{|x}}").is_none(), "{source}");
    }
    h.add_file("p/card.wxml", "");
    h.add_file(
        "p/index.json",
        r#"{"usingComponents":{"x-card":"./old","x-card":"./card"}}"#,
    );
    assert!(page("<x-|card/>").is_none());
}

#[test]
fn malformed_and_incremental_unicode() {
    let h = MockHost::install();
    let js = "Page({data:{标题:'😀'}, '保存'(){}})";
    for (end, _) in js.char_indices() {
        h.add_file("p/index.js", &js[..end]);
        assert!(page("<view bindtap='|保存'/>").is_none());
    }
    h.add_file("p/index.js", js);
    for (source, key) in [
        ("😀\n<view bindtap='保|存'/>", "保存"),
        ("中文{{标|题}}", "标题"),
    ] {
        let loc = page(source).unwrap();
        let range =
            text::offset(js, loc.range.start).unwrap()..text::offset(js, loc.range.end).unwrap();
        assert_eq!(&js[range], key)
    }
    h.add_file("p/index.js", "const factory = () => Page({tap(){}})");
    assert!(page("<view bindtap='|tap'/>").is_none());
}

#[test]
fn event_binding_scope() {
    let h = MockHost::install();
    h.add_file("p/index.js", "Page({data:{save:1},save(){}})");
    for source in [
        "<view bindtap='{{foo}}{{|save}}'/>",
        "<view bindtap='{{foo > bar}} x {{|save}}'/>",
        "<view catch:tap='a{{b}}c{{|save}}'/>",
        "<view bind:change={{foo}}{{|save}} />",
    ] {
        assert!(page(source).is_none(), "{source}");
    }
    for source in [
        "<view bindtap='{{foo}}'>{{|save}}</view>",
        "<view bindtap='{{foo}}' title='{{x}}{{|save}}'/>",
        "<view bindtap='{{foo}}'/>{{|save}}",
    ] {
        assert!(page(source).is_some(), "{source}");
    }
}

#[test]
fn reject_invoked_function_values() {
    let h = MockHost::install();
    for value in [
        "function(){return 0}()",
        "async function f(){}()",
        "function(){}.bind(this)",
        "function(){} || fallback",
    ] {
        h.add_file("p/index.js", &format!("Page({{save:{value}}})"));
        assert!(page("<view bindtap='|save'/>").is_none(), "{value}");
    }
}

#[test]
fn duplicate_generator_keys() {
    let h = MockHost::install();
    for methods in [
        "save(){}, *save(){}",
        "*save(){}, save(){}",
        "save(){},async *'save'(){}",
    ] {
        h.add_file(
            "p/index.js",
            &format!("Component({{methods:{{{methods}}}}})"),
        );
        assert!(page("<view bindtap='|save'/>").is_none(), "{methods}");
    }
    h.add_file("p/index.js", "Page({save(){},*other(){}})");
    assert!(page("<view bindtap='|save'/>").is_some());
}
