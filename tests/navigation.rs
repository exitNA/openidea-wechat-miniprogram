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
        "{{user.|missing}}",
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

#[test]
fn nested_expression_ranges_and_ambiguity() {
    let h = MockHost::install().with_capabilities(&["project.read"]);
    let js = "Component({properties:{profile:{type:Object}},data:{\n/*😀*/user:{address:{'城市':'城'}},ok:true,城市:1}})";
    h.add_file("p/index.ts", js);
    for expr in [
        "{{user.address.|城市}}",
        "<view wx:if='{{ok && user.address.城|市}}'/>",
        "{{ok ? user.address.|城市 : ''}}",
    ] {
        let loc = page(expr).unwrap();
        assert_eq!(
            loc.range.start,
            text::position(js, js.find("城市").unwrap())
        );
        assert_eq!(loc.range.end.character, loc.range.start.character + 2);
    }
    for expr in [
        "{{profile.|type}}",
        "{{user[|城市]}}",
        "{{foo().|城市}}",
        "<view bindtap='{{user.address.|城市}}'/>",
        "{{user.address.|城市",
        "<view wx:for-item='user'>{{user.address.|城市}}</view>",
    ] {
        assert!(page(expr).is_none(), "{expr}");
    }
    for bad in [
        "{name:1, name:2}",
        "{...item,name:1}",
        "{name:1} || fallback",
        "{[k]:1,name:2}",
    ] {
        h.add_file("p/index.ts", &format!("Page({{data:{{user:{bad}}}}})"));
        assert!(page("{{user.|name}}").is_none(), "{bad}");
    }
}
#[test]
fn direct_template_scope_and_edits() {
    let h = MockHost::install();
    let decl = "<!-- <template name='row'/> -->\n😀<template name='row'><view/></template>";
    h.add_file("shared.wxml", decl);
    let source = "<import src='../shared.wxml'/><template is='r|ow'/>";
    let loc = page(source).unwrap();
    assert_eq!(loc.path, "/project/shared.wxml");
    assert_eq!(
        loc.range.start,
        text::position(decl, decl.rfind("row").unwrap())
    );
    assert_eq!(
        page("<template is='|row'/><template name='row'/>")
            .unwrap()
            .path,
        "/project/p/index.wxml"
    );
    assert!(page("<include src='../shared.wxml'/><template is='|row'/>").is_none());
    assert!(page("<import src='../shared.wxml'/><template is='{{|row}}'/>").is_none());
    assert!(page(&format!("{source}<template name='row'/>")).is_none());
    h.add_file("nested.wxml", decl);
    h.add_file("shared.wxml", "<import src='./nested.wxml'/>");
    assert!(page(source).is_none());
    h.add_file(
        "shared.wxml",
        "<template name='row'/><template name='row'/>",
    );
    assert!(page(source).is_none());
}
#[test]
fn imported_classes_cycle_duplicates_and_budget() {
    let h = MockHost::install();
    let source = "<view class='|card'/>";
    h.add_file("p/index.wxss", "@import '../theme.wxss';");
    h.add_file("theme.wxss", "@import url('/styles/base.wxss');");
    h.add_file(
        "styles/base.wxss",
        "@import '../theme.wxss'; /*.card{}*/\n.card:hover{}",
    );
    let loc = page(source).unwrap();
    assert_eq!(loc.path, "/project/styles/base.wxss");
    assert_eq!(loc.range.start, Position::new(1, 1));
    h.add_file("theme.wxss", "@import '/styles/base.wxss'; .card{}");
    assert!(page(source).is_none());
    h.add_file("theme.wxss", "@import 'missing.wxss'; .card{}");
    assert!(page(source).is_none());
    h.add_file("theme.wxss", "@import '/0.wxss'; .card{}");
    for i in 0..14 {
        h.add_file(&format!("{i}.wxss"), &format!("@import '/{}.wxss';", i + 1));
    }
    h.add_file("14.wxss", "");
    assert!(page(source).is_none());
}
#[test]
fn wxs_alias_export_and_require() {
    let h = MockHost::install();
    let lib = "function f(){}\nmodule.exports = { 'label': f };";
    h.add_file("lib.wxs", lib);
    let decl = "<wxs module='fmt' src='../lib.wxs'/>";
    assert_eq!(
        page(&format!("{decl}{}", "{{|fmt.label(name)}}"))
            .unwrap()
            .path,
        "/project/lib.wxs"
    );
    let export = format!("{decl}{}", "{{fmt.|label(name)}}");
    assert_eq!(
        page(&export).unwrap().range.start,
        text::position(lib, lib.find("label").unwrap())
    );
    assert!(page(&format!("{decl}{export}")).is_none());
    h.add_file("lib.wxs", "module.exports = { label: f, label: g };");
    assert!(page(&export).is_none());
    h.add_file(
        "lib.wxs",
        "module.exports = { label: f }; module.exports.label=g;",
    );
    assert!(page(&export).is_none());
    assert_eq!(
        go("p/a.wxs", "var lib=require('../|lib.wxs');")
            .unwrap()
            .path,
        "/project/lib.wxs"
    );
    for expr in [
        "// require('../|lib.wxs')",
        "obj.require('../|lib.wxs')",
        "require('../|lib.wxs'+suffix)",
        "require('/|lib.wxs')",
        "var require=f; require('../|lib.wxs')",
        "require('../../|lib.wxs')",
        "require('../|lib')",
        "require('|lib.wxs')",
        "require('../|missing.wxs')",
    ] {
        assert!(go("p/a.wxs", expr).is_none(), "{expr}")
    }
    assert!(go("p/a.js", "require('../|lib.wxs')").is_none());
}
#[test]
fn nested_project_roots_and_component_paths() {
    let h = MockHost::install();
    h.add_file("project.config.json", r#"{"miniprogramRoot":"outer"}"#);
    for dir in ["a", "b"] {
        h.add_file(
            &format!("{dir}/project.config.json"),
            r#"{"miniprogramRoot":"src/"}"#,
        );
        h.add_file(
            &format!("{dir}/src/app.json"),
            r#"{"usingComponents":{"x-btn":"/ui/button"}}"#,
        );
        h.add_file(&format!("{dir}/src/ui/button.wxml"), "");
        let file = format!("{dir}/src/p/home.wxml");
        assert_eq!(
            go(&file, "<x-|btn/>").unwrap().path,
            format!("/project/{dir}/src/ui/button.wxml")
        );
        assert!(go(&file, "<include src='../../../b/src/ui/|button.wxml'/>").is_none());
    }
    for path in [
        "@/button",
        "~lib/button",
        "pkg/button",
        "plugin://lib/button",
        "/ui/",
        "/ui",
        "../ui/../..//button",
    ] {
        h.add_file(
            "a/src/p/home.json",
            &format!(r#"{{"usingComponents":{{"x-btn":"{path}"}}}}"#),
        );
        h.add_file(&format!("a/src/p/{path}.wxml"), "");
        h.add_file("a/src/ui/index.wxml", "");
        assert!(go("a/src/p/home.wxml", "<x-|btn/>").is_none(), "{path}");
    }
    h.add_file("a/project.config.json", r#"{"miniprogramRoot":"../b/src"}"#);
    assert!(go("a/src/p/home.wxml", "<include src='/ui/|button.wxml'/>").is_none());
}

#[test]
fn static_class_fragments_and_unconfigured_roots() {
    let h = MockHost::install();
    h.add_file("a/app.json", "{}");
    h.add_file("a/p/home.wxss", ".btn{} .active{}");
    h.add_file("a/lib.wxml", "");
    h.add_file("b/lib.wxml", "");
    let go_home = |s| go("a/p/home.wxml", s);
    for src in [
        "<view class='|btn {{enabled}}'/>",
        "<view class='{{enabled}} |active'/>",
        "<view class='{{enabled}} |btn {{more}}'/>",
    ] {
        assert!(go_home(src).is_some(), "{src}");
    }
    for src in [
        "<view class='|btn{{size}}'/>",
        "<view class='{{prefix}}|btn'/>",
        "<view class=\"{{ok?'|btn':'other'}}\"/>",
        "<view title='|btn'/>",
    ] {
        assert!(go_home(src).is_none(), "{src}");
    }
    assert_eq!(
        go_home("<include src='/|lib.wxml'/>").unwrap().path,
        "/project/a/lib.wxml"
    );
    assert!(go_home("<include src='../../b/|lib.wxml'/>").is_none());
}

const REVIEW_JS: &str = "Page({data:{item:{name:1},name:3,row:1,ok:1}})";

#[test]
fn binding_keys_and_values() {
    let h = MockHost::install();
    h.add_file("p/index.js", REVIEW_JS);
    for expr in [
        "|name: item.name",
        "row: ok, |name: item.name",
        "{|name:row}",
        "{row:{|name /* key */ :item.name}}",
        "row:{|name:ok?name:row}",
    ] {
        assert!(
            page(&format!("<template is='row' data='{{{{{expr}}}}}'/>")).is_none(),
            "{expr}"
        );
    }
    for (expr, target) in [
        ("name:item.|name", "name:1"),
        ("name: |row", "row:1"),
        ("|name, row", "name:3"),
        ("{row:{name:item.|name}}", "name:1"),
        ("{row:{|name}}", "name:3"),
        ("row:ok ? |name : row", "name:3"),
        ("ok?item.|name:row", "name:1"),
        ("ok?name:|row", "row:1"),
        ("ok ? row ? |name : row : ok", "name:3"),
    ] {
        let loc = page(&format!("<template is='row' data='{{{{{expr}}}}}'/>"))
            .unwrap_or_else(|| panic!("{expr}"));
        assert_eq!(
            loc.range.start.character,
            REVIEW_JS.find(target).unwrap() as u32,
            "{expr}"
        );
    }
}

#[test]
fn loop_locals_only_shadow_their_scope() {
    let h = MockHost::install();
    h.add_file(
        "p/index.js",
        "Page({data:{item:{name:1},index:1,row:{name:2},i:0,list:[]}})",
    );
    for directive in ["wx:for-items", "wx:for"] {
        let open = format!("<view {directive}='{{{{list}}}}'>");
        for body in [
            "{{item.|name}}",
            "{{|index}}",
            "<view wx:for='{{list}}' wx:for-item='row'>{{item.|name}}</view>",
        ] {
            assert!(page(&format!("{open}{body}</view>")).is_none(), "{body}");
        }
        for body in [
            "{{row.|name}}",
            "{{|i}}",
            "<view wx:for-items='{{list}}' wx:for-item='row'/>{{row.|name}}",
        ] {
            assert!(page(&format!("{open}{body}</view>")).is_some(), "{body}");
        }
        let custom =
            format!("<view {directive}='{{{{list}}}}' wx:for-item='row' wx:for-index='i'>");
        for markup in [
            format!("{custom}{{{{|i}}}}</view>"),
            format!(
                "{open}<view wx:for-items='{{{{list}}}}' wx:for-index='i'>{{{{|i}}}}</view></view>"
            ),
        ] {
            let hit = page(&markup).unwrap();
            assert_eq!(hit.path, "/project/p/index.wxml");
            assert_eq!(
                hit.range.start.character,
                markup.find("'i'").unwrap() as u32 + 1
            );
        }
        for body in ["{{row.|name}}", "<view>{{row.|name}}</view>"] {
            assert!(page(&format!("{custom}{body}</view>")).is_none());
        }
        for body in ["{{item.|name}}", "{{|index}}"] {
            assert!(page(&format!("{custom}{body}</view>")).is_some());
        }
        assert!(page(&format!("{open}</view>{{{{item.|name}}}}")).is_some());
        assert!(page(&format!("<view {directive}='{{{{|item}}}}'/>")).is_some());
        assert!(
            page(&format!(
                "<view src='{{{{item.|name}}}}' {directive}='{{{{list}}}}'/>"
            ))
            .is_none()
        );
    }
}

#[test]
fn src_data_is_distinct_from_file_imports() {
    let h = MockHost::install();
    h.add_file("p/index.js", REVIEW_JS);
    h.add_file("p/a.wxml", "");
    for tag in ["image", "video", "custom-card"] {
        let loc = page(&format!("<{tag} src='{{{{|name}}}}'/>")).unwrap();
        assert_eq!(
            loc.range.start.character,
            REVIEW_JS.find("name:3").unwrap() as u32
        );
    }
    assert!(page("<image src='/prefix/{{item.|name}}.jpg'/>").is_some());
    for tag in ["include", "import", "wxs"] {
        assert!(page(&format!("<{tag} src='{{{{|name}}}}'/>")).is_none());
    }
    assert!(page("<include src='./|a.wxml'/>").is_some());
    assert!(page("<image src='./|a.wxml'/>").is_none());
}

#[test]
fn native_static_image_paths() {
    let h = MockHost::install().with_capabilities(&["project.read"]);
    h.add_file("project.config.json", r#"{"miniprogramRoot":"weapp/"}"#);
    h.add_file("weapp/app.json", "{}");
    h.add_file("weapp/images/icons/forecast.svg", "<svg/>");
    h.add_file("weapp/p/photo.PNG", "image");
    h.add_file("weapp/p/data.txt", "text");
    h.add_file("outside.png", "outside");
    for (source, expected) in [
        (
            "<image src='/images/icons/fore|cast.svg'/>",
            "/project/weapp/images/icons/forecast.svg",
        ),
        (
            "<cover-image src='../images/icons/fore|cast.svg'/>",
            "/project/weapp/images/icons/forecast.svg",
        ),
        (
            "<video poster='./pho|to.PNG'/>",
            "/project/weapp/p/photo.PNG",
        ),
        ("<image src='pho|to.PNG'/>", "/project/weapp/p/photo.PNG"),
    ] {
        assert_eq!(go("weapp/p/index.wxml", source).unwrap().path, expected);
    }
    for source in [
        "<other src='./pho|to.PNG'/>",
        "<image src='./data|.txt'/>",
        "<image src='https://example.org/pho|to.PNG'/>",
        "<image src='//example.org/pho|to.PNG'/>",
        "<image src='data:image/png;base64,pho|to.PNG'/>",
        "<image src='./{{foo}}pho|to.PNG'/>",
        "<image src='../../outside|.png'/>",
        "<image src='./no|ne.png'/>",
        "<image src='./pho|to.PNG?test'/>",
        "<image src='./pho|to.PNG' src='./photo.PNG'/>",
    ] {
        assert!(go("weapp/p/index.wxml", source).is_none(), "{source}");
    }
}

#[test]
fn css_non_ascii_identifier_is_not_a_partial_match() {
    let h = MockHost::install();
    for suffix in ["😀", "\u{0301}"] {
        h.add_file("p/index.wxss", &format!(".a{suffix}{{}}"));
        assert!(
            page("<view class='|a'/>").is_none(),
            "must not resolve prefix a of CSS identifier a{suffix}"
        );
        let complete = page(&format!("<view class='|a{suffix}'/>")).unwrap();
        assert_eq!(
            complete.range.end.character,
            1 + format!("a{suffix}").encode_utf16().count() as u32
        );
    }
}

#[test]
fn opposite_quotes_inside_class_value_are_not_delimiters() {
    let h = MockHost::install();
    h.add_file("p/index.wxss", ".foo{} .bar{} .real{}");
    for source in [
        r#"<view class='|foo"bar real'/>"#,
        r#"<view class='foo"|bar real'/>"#,
        r#"<view class="|foo'bar real"/>"#,
        r#"<view class="foo'|bar real"/>"#,
        r#"<view class='{{x}} |foo"bar real'/>"#,
    ] {
        assert!(
            page(source).is_none(),
            "must not split class token: {source}"
        );
    }
    assert!(page(r#"<view class='foo"bar |real'/>"#).is_some());
    assert!(page(r#"<view class='{{x}} |real foo"bar'/>"#).is_some());
}
