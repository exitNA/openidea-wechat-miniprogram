use openidea_plugin::syntax::{Highlight as H, SyntaxProvider, Token};
use wechat_miniprogram::Wechat;

fn scan(s: &str) -> Vec<Token> {
    let tokens = Wechat.highlights("wxml", s);
    let mut end = 0;
    for t in &tokens {
        assert!(end <= t.range.start && !t.range.is_empty() && s.get(t.range.clone()).is_some());
        end = t.range.end;
    }
    tokens
}
fn has(s: &str, word: &str, kind: H) {
    assert!(
        scan(s)
            .iter()
            .any(|t| &s[t.range.clone()] == word && t.kind == kind),
        "{word} {kind:?} in {s}"
    );
}
#[test]
fn other_languages() {
    for id in [
        "typescript",
        "javascript",
        "json",
        "wxss",
        "wxs",
        "html",
        "xml",
        "",
    ] {
        assert!(Wechat.highlights(id, "<view/>").is_empty());
    }
}
#[test]
fn partial_input() {
    for sample in [
        include_str!("../fixtures/expressions.wxml"),
        include_str!("../fixtures/index.wxml"),
        "中文🪐<view disabled a={{true}} b='{{a<b}}'>{{ {value:{n:1}}}}</view>",
    ] {
        for (i, _) in sample.char_indices() {
            scan(&sample[..i]);
        }
        scan(sample);
    }
    for s in [
        r#"<view wx:if="{{a"><button/>"#,
        r#"<view wx:if="{{a}}><button/>"#,
        r#"<view wx:if="{{a><button/>"#,
        "{{bad <button/>",
        "<a value='oops\n<button/>",
    ] {
        has(s, "button", H::Tag);
    }
}
#[test]
fn quoted_delimiters() {
    for (s, value) in [
        (r#"{{"a\"}}b"}}"#, r#""a\"}}b""#),
        ("{{'<!--'}}", "'<!--'"),
        ("<wxs>'</wxs>'</wxs>", "'</wxs>'"),
    ] {
        has(s, value, H::String);
    }
    has("{{ {nested:{value:1}}}}", "}}", H::Punctuation);
    has("{{a<b && c>=1}}", "b", H::Variable);
    has("{{a?.b(1.2e-3)}}", "b", H::FunctionCall);
    has("{{a?.b(1.2e-3)}}", "1.2e-3", H::Number);
    has("<wxs src='mod.wxs'/><view/>", "view", H::Tag);
    has("<!-- {{hidden}} -->", "<!-- {{hidden}} -->", H::Comment);
}
#[test]
fn malformed_stress() {
    let mut n = 123u32;
    let mut s = String::new();
    let alphabet: Vec<_> = "😀汉a!\n\t/>={}'\"<.\\[]&*".chars().collect();
    for _ in 0..1000 {
        for _ in 0..80 {
            n = n.wrapping_mul(1664525).wrapping_add(1013904223);
            s.push(alphabet[n as usize % alphabet.len()]);
        }
        scan(&s);
        s.clear();
    }
    assert_eq!(scan(&format!("{{{{{}", "!".repeat(210_000))).len(), 200_000);
}

#[test]
fn compact_comparisons() {
    for expr in [
        "a<b?x==1:y>0",
        "a<b && x===1 && y>0",
        "a<b?x!=1:y>=0",
        "a<b && x<=1 && y>0",
    ] {
        let s = format!(r#"<view wx:if="{{{{{expr}}}}}" title='你好🙂' bindtap="go"/>"#);
        for name in ["a", "b", "x", "y"] {
            has(&s, name, H::Variable);
        }
        has(&s, "<", H::Operator);
        has(&s, "}}", H::Punctuation);
        has(&s, "bindtap", H::Attribute);
        has(&s, "'你好🙂'", H::String);
    }
    for s in [
        "{{a<b <button bindtap='继续'>",
        "{{oops<button/>",
        "{{a<b?x==1:y>0 <button\n id=\"🪐\">",
        "{{oops <button>继续</button>",
    ] {
        has(s, "button", H::Tag);
        assert!(
            scan(s)
                .iter()
                .any(|t| t.kind == H::Tag && t.range.start == s.find("button").unwrap())
        );
    }
}
#[test]
fn raw_script_end() {
    for body in [
        "var a=1; //foo",
        "/* 未闭合",
        "// </wxs-other>继续",
        "/*x*/ //🙂",
        "// <foo>\nvar x=1; //ok",
    ] {
        let s = format!("<wxs module=\"f\">{body}</wxs><button bindtap='go'>{{{{next}}}}</button>");
        has(&s, "bindtap", H::Attribute);
        has(&s, "next", H::Variable);
        assert_eq!(
            scan(&s)
                .iter()
                .filter(|t| t.kind == H::Tag && &s[t.range.clone()] == "wxs")
                .count(),
            2
        );
    }
}
#[test]
fn script_literals_and_division() {
    let s = include_str!("../fixtures/boundaries.wxml");
    has(s, r#"/["'\/]/g"#, H::Regexp);
    has(s, "`中文 ${name} </wxs>`", H::String);
    has(s, "/", H::Operator);
    has(s, "image", H::Tag);
    for body in [
        "var re=/['\"]/;",
        "var re=/unfinished",
        "var s=`oops",
        "var s='oops",
        r#"var s="oops"#,
        r#"var s="</wxs>";"#,
    ] {
        let sample = format!(r#"<wxs>{body}</wxs><button id="ok"/>"#);
        has(&sample, "button", H::Tag);
    }
    for (i, _) in s.char_indices() {
        scan(&s[..i]);
    }
}

#[test]
fn chained_comparisons_and_recovery() {
    has("{{a<b>c && d<e}}", "b", H::Variable);
    has("{{oops <button>{{next}}</button>", "next", H::Variable);
    has(
        r#"<wxs>var s="oops</wxs><button id="ok"/>"#,
        "button",
        H::Tag,
    );
    has(
        r#"<wxs>var s='</wxs><i/>';</wxs><view/>"#,
        "'</wxs><i/>'",
        H::String,
    );
}
