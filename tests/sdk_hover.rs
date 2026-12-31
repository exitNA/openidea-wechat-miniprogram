use openidea_plugin::{
    hover::{Hover, HoverProvider},
    mock::MockHost,
    providers::Document,
    text,
};
use wechat_miniprogram::Wechat;

fn hover(source: &str) -> Option<Hover> {
    let byte = source.find('|').unwrap();
    let doc = Document {
        path: "/project/weapp/pages/index.ts".into(),
        language: "typescript".into(),
        version: 1,
        text: source.replacen('|', "", 1),
    };
    Wechat.hover(&doc, text::position(&doc.text, byte))
}

#[test]
fn bundled_docs_including_deprecation() {
    let _h = MockHost::install().with_capabilities(&[]);
    let h = hover("wx.getSystem|InfoSync()").unwrap();
    assert!(h.markdown.contains("5.3.2"), "{}", h.markdown);
    assert!(h.markdown.contains("deprecated") || h.markdown.contains("已废弃"));
    assert!(h.markdown.contains("wx.getDeviceInfo"));
    assert!(h.markdown.contains("https://developers.weixin.qq.com/"));
    assert!(h.range.is_some());
}

#[test]
fn uses_installed_sdk_not_bundled_version() {
    let h = MockHost::install().with_capabilities(&["project.read"]);
    let prefix = "weapp/node_modules/miniprogram-api-typings";
    h.add_file(
        &format!("{prefix}/package.json"),
        r#"{"name":"miniprogram-api-typings","version":"5.1.2"}"#,
    );
    h.add_file(&format!("{prefix}/types/wx/lib.wx.api.d.ts"), r#"declare namespace WechatMiniprogram {
    interface Wx {
        /** [void wx.request()](https://developers.weixin.qq.com/miniprogram/dev/api/network/request/wx.request.html)
         *
         * 需要基础库： `1.2.0`
         *
         * 本地版本特有说明 */
        request(): void
    }
}"#);
    let doc = hover("wx.re|quest()").unwrap();
    assert!(doc.markdown.contains("5.1.2"), "{}", doc.markdown);
    assert!(doc.markdown.contains("本地版本特有说明"));
    assert!(doc.markdown.contains("1.2.0"));
    assert!(!doc.markdown.contains("5.3.2"));
}

#[test]
fn does_not_hover_wrong_receiver_or_lexical_noise() {
    let _h = MockHost::install();
    for source in [
        "custom.re|quest()",
        "obj.wx.re|quest()",
        "obj?.wx.re|quest()",
        "// wx.re|quest()",
        "const s='wx.re|quest()'",
        "const r=/wx.re|quest()/",
        "const wx = custom; wx.re|quest()",
        "function f(wx: any) { wx.re|quest() }",
        "const {wx} = foo; wx.re|quest()",
        "import wx from './custom'; wx.re|quest()",
        "wx.nonexistent|Method()",
    ] {
        assert!(hover(source).is_none(), "{source}");
    }
}

#[test]
fn source_boundaries_and_provenance() {
    let h = MockHost::install().with_capabilities(&["project.read"]);
    let prefix = "weapp/node_modules/miniprogram-api-typings";
    h.add_file(
        &format!("{prefix}/package.json"),
        r#"{"name":"miniprogram-api-typings","version":"5.1.2"}"#,
    );
    let fallback = hover("wx.re|quest()").unwrap().markdown;
    assert!(fallback.contains("Bundled SDK"));
    assert!(fallback.contains("5.1.2"));
    h.add_file(&format!("{prefix}/types/wx/lib.wx.api.d.ts"), r#"declare namespace WechatMiniprogram {
    interface Wx {
        /** [void wx.request()](https://developers.weixin.qq.com/miniprogram/dev/api/network/request/wx.request.html)
         * 请求说明 ![evil](https://evil.example/image) <img src=x> [bad](file:///a)
         * @deprecated 请使用 [wx.request2](https://developers.weixin.qq.com/miniprogram/dev/api/request2.html) */
        request(): void
    }
}"#);
    let h = hover("/*😀*/ wx?.re|quest()").unwrap();
    assert_eq!(h.range.unwrap().start.character, 11);
    assert!(h.markdown.contains("Not specified"));
    assert!(h.markdown.contains("wx.request2"));
    assert!(!h.markdown.contains("https://evil.example"));
    assert!(!h.markdown.contains("<img"));
    assert!(!h.markdown.contains("file:///"));
}

#[test]
fn bounds_and_invalid_context() {
    let _h = MockHost::install();
    assert!(hover("const \\u0077x = foo; wx.re|quest()").is_none());
    assert!(hover(&format!("{}wx.re|quest()", " ".repeat(1024 * 1024))).is_none());
    assert!(hover("const value = `${wx.re|quest()").is_none());
    let nested = format!("{}wx.re|quest(){}", "`${".repeat(40), "}`".repeat(40));
    assert!(hover(&nested).is_none());
}

#[test]
fn allows_global_wx_value_references() {
    let _h = MockHost::install();
    for source in [
        "if (typeof wx !== 'undefined') wx.re|quest()",
        "function getRuntime() { return wx; } wx.re|quest()",
        "consume(wx); wx.re|quest()",
        "const runtime = wx; wx.re|quest()",
        "(wx) in obj; wx.re|quest()",
        "if (condition) /wx = custom/.test(value); wx.re|quest()",
        "const fixture = `literal ${wx.request()}`; wx.re|quest()",
        "const {wx: runtime} = custom; wx.re|quest()",
        "if (wx in obj) wx.re|quest()",
        "const f = (runtime = wx) => runtime; wx.re|quest()",
        "const fixture = `wx.request()`; wx.re|quest()",
        "const fixture = `text ${wx.re|quest()}`",
        "const fixture = `outer ${`nested ${wx.re|quest()}`}`",
        "import {wx as local} from 'custom'; wx.re|quest()",
        "const fixture = `escaped \\${wx.request()}`; wx.re|quest()",
        "const escaped = '\\u0077x'; wx.re|quest()",
        "const \\u0061 = 1; wx.re|quest()",
    ] {
        assert!(hover(source).is_some(), "{source}");
    }
    for source in [
        "function foo(wx) { wx.re|quest() }",
        "const foo = (wx) => wx.re|quest()",
        "const foo = wx => wx.re|quest()",
        "const object = { method(wx) { wx.re|quest() } }",
        "wx = custom; wx.re|quest()",
        "const t = `${wx = custom}`; wx.re|quest()",
        "wx **= custom; wx.re|quest()",
        "(wx) = custom; wx.re|quest()",
        "((wx)) ??= custom; wx.re|quest()",
        "(wx)++; wx.re|quest()",
        "++(wx); wx.re|quest()",
        "wx! = custom; wx.re|quest()",
        "for await (wx of items) {} wx.re|quest()",
        "for ((wx) of items) {} wx.re|quest()",
        "if (condition) /wx.re|quest/.test(value)",
        "const s = `literal wx.re|quest()`",
        "const s = `\\${wx.re|quest()}`",
        "import {custom as wx} from 'custom'; wx.re|quest()",
        "let other, wx; wx.re|quest()",
        "function* wx() {} wx.re|quest()",
        "({wx} = custom); wx.re|quest()",
        "const { wx: local } = data; local.re|quest()",
        "let w\\u0078 = custom; wx.re|quest()",
    ] {
        assert!(hover(source).is_none(), "{source}");
    }
}

#[test]
fn untrusted_bare_autolinks_are_not_retained() {
    let h = MockHost::install().with_capabilities(&["project.read"]);
    let prefix = "weapp/node_modules/miniprogram-api-typings";
    h.add_file(
        &format!("{prefix}/package.json"),
        r#"{"name":"miniprogram-api-typings","version":"5.1.2"}"#,
    );
    h.add_file(&format!("{prefix}/types/wx/lib.wx.api.d.ts"), r#"declare namespace WechatMiniprogram {
    interface Wx {
        /** [void wx.request()](https://developers.weixin.qq.com/miniprogram/dev/api/network/request/wx.request.html)
         * www.example.com bad@example.com https://external.example [official](https://developers.weixin.qq.com/miniprogram/dev/api/request.html) */
        request(): void
    }
}"#);
    let content = hover("wx.re|quest()").unwrap().markdown;
    assert!(content.contains("www&#46;example&#46;com"));
    assert!(content.contains("bad&#64;example&#46;com"));
    assert!(content.contains("https&#58;//external&#46;example"));
    assert!(
        content.contains(
            "[official](https://developers.weixin.qq.com/miniprogram/dev/api/request.html)"
        )
    );
}

#[test]
fn regex_after_statements_and_division_after_values() {
    let _h = MockHost::install();
    for source in [
        "if (ok) {} /wx.re|quest/.test(text)",
        "function f() {} /wx.re|quest/.test(text)",
        "class C {} /wx.re|quest/.test(text)",
        "class C<T> {} /wx.re|quest/.test(text)",
        "class C<T,U> {} /wx.re|quest/.test(text)",
        "const f = function() {}\n{} /wx.re|quest/.test(text)",
        "const f = function() {}\nfoo()\n{} /wx.re|quest/.test(text)",
        "label: {} /wx.re|quest/.test(text)",
        "switch(ok) { case 1: {} /wx.re|quest/.test(text) }",
        "class C extends mixin(Base) {}\n/wx.re|quest/.test(text)",
        "export default async function f() {} /wx.re|quest/.test(text)",
        "const n = 1\nfunction f() {} /wx.re|quest/.test(text)",
        "try {} finally {} /wx.re|quest/.test(text)",
        "{ { } } /wx.re|quest/.test(text)",
        "if (ok) {}; /wx.re|quest/.test(text)",
        "if (ok) {} /wx.re|quest",
        "function f() { /wx.re|quest",
        "while (ok) { break\n /wx.re|quest/.test(value) }",
        "outer: while(ok) { continue outer\n /wx.re|quest/.test(value) }",
        "debugger\n/wx.re|quest/.test(value)",
        "const test = value instanceof /wx.re|quest/",
        "const test = await /wx.re|quest/",
    ] {
        assert!(hover(source).is_none(), "{source}");
    }
    for source in [
        "const obj = {} / wx.re|quest()",
        "const obj = {data: {value: 1}}\n/ wx.re|quest()",
        "const obj = ({}) / wx.re|quest()",
        "obj.if(ok) / wx.re|quest()",
        "obj.await / wx.re|quest()",
        "const Cls = class C<T> {} / wx.re|quest()",
        "const fn = function f() {} / wx.re|quest()",
        "const fn = async function* f() {} / wx.re|quest()",
        "const Cls = class C extends mixin(Base) {} / wx.re|quest()",
        "const fn = (() => {}) / wx.re|quest()",
        "const text = `${{} / wx.re|quest()}`",
        "function f() { return {} / wx.re|quest() }",
        "if (ok) {} /wx = custom/.test(text); wx.re|quest()",
        "class C {} /wx = custom/.test(text); wx.re|quest()",
    ] {
        assert!(hover(source).is_some(), "{source}");
    }
}
