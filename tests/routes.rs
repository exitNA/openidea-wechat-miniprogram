use openidea_plugin::{
    mock::MockHost,
    providers::{Document, Providers},
    text,
};
use std::fs;
use wechat_miniprogram::Wechat;

fn fixture() -> MockHost {
    let h = MockHost::install().with_capabilities(&["project.read"]);
    for path in [
        "project.config.json",
        "mini/app.json",
        "mini/pages/home.wxml",
        "mini/pages/home.ts",
        "mini/pages/cart.wxml",
        "mini/pages/cart.js",
        "mini/pages/cart.json",
        "mini/ui/item.wxml",
        "mini/ui/item.json",
        "mini/ui/item.js",
    ] {
        h.add_file(
            path,
            &fs::read_to_string(format!("fixtures/shop/{path}")).unwrap(),
        );
    }
    h
}
fn go(file: &str, source: &str) -> Option<String> {
    let cursor = source.find('|').unwrap();
    let language = match file.rsplit_once('.').unwrap().1 {
        "js" => "javascript",
        "ts" => "typescript",
        x => x,
    };
    let d = Document {
        path: format!("/project/mini/{file}"),
        language: language.into(),
        text: source.replacen('|', "", 1),
        version: 1,
    };
    let results = Wechat.definition(&d, text::position(&d.text, cursor));
    assert!(results.len() <= 1);
    results
        .first()
        .map(|l| l.path.strip_prefix("/project/mini/").unwrap().to_string())
}
#[test]
fn shop() {
    let _h = fixture();
    for (file, word, target) in [
        ("app.json", "pages/cart", "pages/cart.wxml"),
        ("app.json", "/ui/item", "ui/item.wxml"),
        ("pages/cart.json", "../ui/item", "ui/item.wxml"),
        ("pages/home.wxml", "./cart", "pages/cart.wxml"),
        ("pages/home.wxml", "submit", "pages/home.ts"),
        ("pages/home.wxml", "name", "pages/home.ts"),
        ("pages/home.wxml", "x-item", "ui/item.wxml"),
        ("pages/home.ts", "/pages/cart", "pages/cart.wxml"),
        ("pages/cart.js", "./home", "pages/home.wxml"),
        ("pages/cart.wxml", "back", "pages/cart.js"),
        ("ui/item.wxml", "select", "ui/item.js"),
    ] {
        let s = fs::read_to_string(format!("fixtures/shop/mini/{file}")).unwrap();
        assert_eq!(
            go(file, &s.replacen(word, &format!("|{word}"), 1)).as_deref(),
            Some(target),
            "{file} {word}"
        );
    }
}
#[test]
fn json_cursor_and_unsaved_declarations() {
    let _h = fixture();
    assert_eq!(
        go("app.json", r#"{"title":"😀","pages":["pages/|home"]}"#).as_deref(),
        Some("pages/home.wxml")
    );
    assert_eq!(
        go(
            "pages/cart.json",
            r#"{"usingComponents":{"x":"../ui/|item"}}"#
        )
        .as_deref(),
        Some("ui/item.wxml")
    );
    for json in [
        r#"{"pages":["pages/home"],"title":"pages/|home"}"#,
        r#"{"pages":["|pages/home","pages/home"]}"#,
        r#"{"pages":["|pages/home"],"pages":[]}"#,
        r#"{"usingComponents":{"x":"/ui/item","x":"/ui/|item"}}"#,
        r#"{"usingComponents":{"x":"@/ui/|item"}}"#,
        r#"{"usingComponents":{"x":"../../ui/|item"}}"#,
        r#"{"usingComponents":{"x":"plugin://ui/|item"}}"#,
        r#"{"usingComponents":{"|x":"/ui/item"}}"#,
        r#"{"pages":["|pages/home"]"#,
    ] {
        assert!(go("app.json", json).is_none(), "{json}")
    }
    assert!(go("package.json", r#"{"usingComponents":{"x":"/ui/|item"}}"#).is_none());
    assert!(go("pages/home.json", r#"{"pages":["pages/|home"]}"#).is_none());
}
#[test]
fn routes_must_be_static_and_registered() {
    let h = fixture();
    for method in ["navigateTo", "redirectTo", "switchTab", "reLaunch"] {
        assert_eq!(
            go(
                "pages/home.ts",
                &format!("wx.{method}({{url:'./|cart?from=nav'}})")
            )
            .as_deref(),
            Some("pages/cart.wxml")
        )
    }
    for source in [
        "wx.navigateTo({url:'./cart?|from=nav'})",
        "wx.navigateTo({url:'./|cart'+q})",
        "wx.navigateTo({url:'./|cart',...extra})",
        "wx.navigateTo({url:'./|cart',url:'./home'})",
        "obj.wx.navigateTo({url:'./|cart'})",
        "function f(wx){wx.navigateTo({url:'./|cart'})}",
        "wx.navigateTo({url:'../../pages/|cart'})",
        "wx.navigateTo({url:'//pages/|cart'})",
        "wx.navigateTo({url:'/ui/|item'})",
        "wx.navigateTo({url:'|cart'})",
        "// wx.navigateTo({url:'./|cart'})",
    ] {
        assert!(go("pages/home.ts", source).is_none(), "{source}")
    }
    assert!(go("utils.ts", "wx.navigateTo({url:'/pages/|cart'})").is_none());
    for s in [
        "<navigator url='./|cart{{suffix}}'/>",
        "<navigator target='miniProgram' url='./|cart'/>",
        "<navigator open-type='navigateBack' url='./|cart'/>",
        "<view url='./|cart'/>",
    ] {
        assert!(go("pages/home.wxml", s).is_none(), "{s}")
    }
    h.add_file("mini/app.json", r#"{"pages":["pages/cart","pages/cart"]}"#);
    assert!(go("pages/home.ts", "wx.navigateTo({url:'./|cart'})").is_none());
}

#[test]
fn relative_routes_require_a_page_context() {
    let h = fixture();
    h.add_file(
        "mini/app.json",
        r#"{"pages":["pages/home","pages/cart","ui/cart"]}"#,
    );
    h.add_file("mini/ui/cart.wxml", "");
    assert!(go("ui/item.js", "wx.navigateTo({url:'./|cart'})").is_none());
    assert!(go("ui/item.wxml", "<navigator url='./|cart'/>").is_none());
    assert_eq!(
        go("ui/item.js", "wx.navigateTo({url:'/pages/|cart'})").as_deref(),
        Some("pages/cart.wxml")
    );
}
#[test]
fn escaped_json_and_guarded_navigation() {
    let h = fixture();
    let app = r#"{"pages":["pages/home","pages/cart"],"usingComponents":{"x":"\/ui\/item"}}"#;
    h.add_file("mini/app.json", app);
    assert_eq!(
        go("app.json", &app.replace("cart", "|cart")).as_deref(),
        Some("pages/cart.wxml")
    );
    assert_eq!(
        go("app.json", &app.replace("item", "|item")).as_deref(),
        Some("ui/item.wxml")
    );
    for guard in [
        "if(typeof wx !== 'undefined') ",
        "wx?.showToast({});",
        "const x = wx;",
        "const obj={wx:3};",
    ] {
        assert_eq!(
            go(
                "pages/home.ts",
                &format!("{guard}wx.navigateTo({{url:'/pages/|cart'}})")
            )
            .as_deref(),
            Some("pages/cart.wxml")
        );
    }
    assert!(
        go(
            "pages/home.ts",
            "wx.navigateTo=f;wx.navigateTo({url:'/pages/|cart'})"
        )
        .is_none()
    );
}
