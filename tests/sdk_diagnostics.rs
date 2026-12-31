use openidea_plugin::{
    Diagnostic, Severity, diagnostics::DiagnosticsProvider, mock::MockHost, providers::Document,
    text,
};
use wechat_miniprogram::Wechat;

fn check(source: &str, language: &str) -> Vec<Diagnostic> {
    let ext = if language == "typescript" { "ts" } else { "js" };
    let doc = Document {
        language: language.into(),
        path: format!("/project/weapp/pages/index.{ext}"),
        text: source.into(),
        version: 1,
    };
    let items = Wechat.diagnostics(&doc);
    for item in &items {
        assert_eq!(item.severity, Severity::Warning);
        assert!(!item.deprecated, "must not add a strike-through tag");
        assert!(!item.unnecessary);
        assert_eq!(item.code.as_deref(), Some("wechat-sdk-deprecated"));
    }
    items
}
fn names<'a>(source: &'a str, items: &[Diagnostic]) -> Vec<&'a str> {
    items
        .iter()
        .map(|d| {
            let from = text::offset(source, d.range.start).unwrap();
            let to = text::offset(source, d.range.end).unwrap();
            &source[from..to]
        })
        .collect()
}

#[test]
fn official_deprecations_are_visible_warnings_not_errors() {
    let _h = MockHost::install().with_capabilities(&[]);
    let source = "/*😀*/ wx.getSystemInfoSync(); wx.request();\nwx?.chooseImage({});";
    let items = check(source, "typescript");
    assert_eq!(names(source, &items), ["getSystemInfoSync", "chooseImage"]);
    assert_eq!(
        items[0].range.start,
        text::position(source, source.find("getSystemInfoSync").unwrap())
    );
    assert!(items[0].message.contains("不代表已移除"));
    assert!(items[0].message.contains("Deprecated"));
    assert!(items[0].message.contains("2.20.1"));
    assert!(items[0].message.contains("wx.getDeviceInfo"));
    assert!(items[0].message.contains("5.3.2"));
    assert!(!items[0].message.contains("https://"));
    assert!(items[1].message.contains("wx.chooseMedia"));
}

#[test]
fn same_version_sdk_is_authoritative() {
    let h = MockHost::install().with_capabilities(&["project.read"]);
    let prefix = "weapp/node_modules/miniprogram-api-typings";
    h.add_file(
        &format!("{prefix}/package.json"),
        r#"{"name":"miniprogram-api-typings","version":"5.1.2"}"#,
    );
    h.add_file(&format!("{prefix}/types/wx/lib.wx.api.d.ts"), r#"declare namespace WechatMiniprogram {
    interface Wx {
        /** [void wx.request()](https://developers.weixin.qq.com/miniprogram/dev/api/request.html)
         * @deprecated 基础库版本 [1.2.3](https://developers.weixin.qq.com/miniprogram/dev/framework/compatibility.html) 起已废弃，请使用 [wx.chooseMedia](https://developers.weixin.qq.com/miniprogram/dev/api/chooseMedia.html) 替换 */
        request(): void
        /** [void wx.getSystemInfoSync()](https://developers.weixin.qq.com/miniprogram/dev/api/system.html)
         * 本地版本未废弃 */
        getSystemInfoSync(): void
        /** [void wx.chooseVideo()](https://developers.weixin.qq.com/miniprogram/dev/api/media.html)
         * 示例
         * ```js
         * @deprecated this is an example, not JSDoc metadata
         * ```
         */
        chooseVideo(): void
    }
}"#);
    let source = "wx.request(); wx.getSystemInfoSync(); wx.chooseImage(); wx.chooseVideo();";
    let items = check(source, "javascript");
    assert_eq!(names(source, &items), ["request"]);
    assert!(items[0].message.contains("5.1.2"));
    assert!(items[0].message.contains("1.2.3"));
    assert!(items[0].message.contains("wx.chooseMedia"));
    assert!(!items[0].message.contains("5.3.2"));
}

#[test]
fn no_project_read_uses_bundled_only() {
    let h = MockHost::install().with_capabilities(&[]);
    h.add_file(
        "weapp/node_modules/miniprogram-api-typings/package.json",
        r#"{"name":"miniprogram-api-typings","version":"5.1.2"}"#,
    );
    h.add_file(
        "weapp/node_modules/miniprogram-api-typings/types/wx/lib.wx.api.d.ts",
        r#"declare namespace WechatMiniprogram {
    interface Wx {
        /** [void wx.request()](https://developers.weixin.qq.com/miniprogram/dev/api/request.html)
         * @deprecated Local only */
        request(): void
    }
}"#,
    );
    let source = "wx.request(); wx.getSystemInfoSync();";
    let items = check(source, "typescript");
    assert_eq!(names(source, &items), ["getSystemInfoSync"]);
    assert!(items[0].message.contains("5.3.2"));
}

#[test]
fn only_unambiguous_executable_global_wx_is_checked() {
    let _h = MockHost::install();
    let source = r#"// wx.getSystemInfoSync()
const literal="wx.getSystemInfoSync()";
if (ok) {} /wx.getSystemInfoSync/.test(literal);
obj.wx.getSystemInfoSync(); custom.getSystemInfoSync();
const s = `literal wx.getSystemInfoSync()`;
const t = `${wx.getSystemInfoSync()}`;
consume(wx); if (typeof wx !== "undefined") wx.chooseImage({});"#;
    assert_eq!(
        names(source, &check(source, "typescript")),
        ["getSystemInfoSync", "chooseImage"]
    );
    for source in [
        "function f(wx) { wx.getSystemInfoSync() }",
        "const wx = custom; wx.getSystemInfoSync()",
        "wx **= custom; wx.getSystemInfoSync()",
        "(wx) = custom; wx.getSystemInfoSync()",
        "const s = `${wx = custom}`; wx.getSystemInfoSync()",
        "import {custom as wx} from 'custom'; wx.getSystemInfoSync()",
    ] {
        assert!(check(source, "typescript").is_empty(), "{source}");
    }
    assert!(check("wx.getSystemInfoSync()", "wxml").is_empty());
    assert!(check("wx.getSystemInfoSync()", "wxs").is_empty());
}

#[test]
fn preserves_many_ranges_and_provider_budget_cap() {
    let _h = MockHost::install();
    let source = "/*😀*/ wx.getSystemInfoSync();\n".repeat(5500);
    let items = check(&source, "typescript");
    assert_eq!(items.len(), 5000);
    assert_eq!(items[4999].range.start.line, 4999);
    assert_eq!(names(&source, &items[4999..]), ["getSystemInfoSync"]);
}
