use openidea_plugin::{
    Location,
    mock::MockHost,
    providers::{Document, Providers},
    text,
};
use wechat_miniprogram::Wechat;

fn resolve(markup: &str, script: &str, needle: &str, registered: bool) -> Option<Location> {
    let h = MockHost::install().with_capabilities(&["project.read"]);
    h.add_file("mini/project.config.json", "{}");
    if registered {
        h.add_file("mini/app.json", r#"{"pages":["pages/chart/chart"]}"#);
    }
    h.add_file("mini/pages/chart/chart.ts", script);
    let doc = Document {
        language: "wxml".into(),
        path: "/project/mini/pages/chart/chart.wxml".into(),
        text: markup.into(),
        version: 1,
    };
    let pos = text::position(markup, markup.find(needle).unwrap() + 1);
    let mut hits = Wechat.definition(&doc, pos);
    assert!(hits.len() <= 1);
    hits.pop()
}
const MARKUP: &str =
    r#"<view class="cell {{selectedKey === 'active' ? 'is-selected' : ''}}" bindtap="choose"/>"#;
const FACTORY: &str = r#"import { createPage } from "@utils/create-page";
createPage<State, Actions>({data:{...snapshot, selectedKey: DEFAULT}, choose(){}})"#;
#[test]
fn registered_page_factory() {
    for name in ["selectedKey", "choose"] {
        let target = resolve(MARKUP, FACTORY, name, true).unwrap();
        assert_eq!(
            target.range.start,
            text::position(FACTORY, FACTORY.find(name).unwrap())
        );
    }
    for wrong in [
        FACTORY.replace("/create-page", "/other"),
        FACTORY.replace("createPage<", "false && createPage<"),
        FACTORY.replace("createPage<", "if (false) createPage<"),
        FACTORY.replace("createPage<", "if (false)\ncreatePage<"),
        FACTORY.replace("import {", "import type {"),
        FACTORY.replace(
            "...snapshot, selectedKey: DEFAULT",
            "selectedKey: DEFAULT, ...snapshot",
        ),
        FACTORY.replace("...snapshot", "selectedKey: 2"),
        format!("{FACTORY}; Page({{}})"),
    ] {
        assert!(resolve(MARKUP, &wrong, "selectedKey", true).is_none());
    }
    assert!(resolve(MARKUP, FACTORY, "selectedKey", false).is_none());
}
#[test]
fn earlier_spreads_never_supply_inferred_definitions() {
    for (fields, found) in [
        ("...a,...b,selectedKey:1", true),
        ("...a", false),
        ("...a,selectedKey:1,...b", false),
        ("selectedKey:0,...a,selectedKey:1", false),
    ] {
        let src = format!("Page({{data:{{{fields}}}}})");
        assert_eq!(resolve(MARKUP, &src, "selectedKey", false).is_some(), found);
    }
}

#[test]
fn unrelated_helper_does_not_hide_native_page() {
    let script = r#"import {createPage} from "./helper";createPage();Page({data:{selectedKey:1}})"#;
    assert!(resolve(MARKUP, script, "selectedKey", true).is_some());
    assert!(resolve(MARKUP, &FACTORY.replace(";\n", "\n"), "selectedKey", true).is_some());
}

#[test]
fn page_after_semicolon_free_initializer() {
    let script = FACTORY.replace(";\n", "\nconst snapshot = makeSnapshot()\n");
    assert!(resolve(MARKUP, &script, "selectedKey", true).is_some());
    assert!(
        resolve(
            MARKUP,
            &script.replace("createPage<", "if (ready())\ncreatePage<"),
            "selectedKey",
            true
        )
        .is_none()
    );
}

#[test]
fn typed_page_fields_follow_the_bound_contract() {
    let src = r#"
interface Unrelated { counts: string }
interface State extends Base {
  readonly counts?: Model["counts"];
  loading:boolean;
  selectedKey: number;
  card: Card;
  caption: { title: string }
}
type Card = { price:number, qty:number };
import { createPage } from "./create-page";
createPage<State,Handlers>({data:{loading:false,...snapshot,selectedKey:1}})"#;
    for (expr, key) in [
        ("counts", "counts?"),
        ("loading", "loading:boolean"),
        ("selectedKey", "selectedKey:1"),
        ("card.price", "price:"),
        ("caption.title", "title:"),
    ] {
        let field = expr.split('.').next_back().unwrap();
        let markup = format!("<view wx:if=\"{{{{{expr}}}}}\"/>");
        let hit = resolve(&markup, src, field, true).unwrap();
        assert_eq!(
            hit.range.start,
            text::position(src, src.find(key).unwrap()),
            "{expr}"
        );
    }
    for key in ["missing", "total"] {
        assert!(resolve("{{counts.total + missing}}", src, key, true).is_none());
    }
    let markup = "<view wx:for='{{list}}' wx:for-item='counts'>{{counts}}</view>";
    let hit = resolve(markup, src, "counts}}", true).unwrap();
    assert_eq!(hit.path, "/project/mini/pages/chart/chart.wxml");
    assert_eq!(
        hit.range.start,
        text::position(markup, markup.find("counts").unwrap())
    );
    assert!(
        resolve(
            "<template name='row'>{{counts}}</template>",
            src,
            "counts",
            true
        )
        .is_none()
    );
    for markup in [
        "{{counts}}<template name='row'/>",
        "<template name='row'><view/></template>{{counts}}",
    ] {
        assert!(resolve(markup, src, "counts", true).is_some());
    }
}

#[test]
fn typed_lookup_rejects_ambiguous_or_unrelated_declarations() {
    for body in [
        "interface Other {key:number}",
        "interface State {key:number; key:string}",
        "interface State {key:number} interface State {key:string}",
        "interface State { [key:string]:number }",
        "interface State { nested:{key:string} }",
        "interface State {key():string}",
        "type State={key:string}|Other;",
        "type State={key:string}[];",
        "function f(){interface State {key:string}}",
    ] {
        let script = format!("{body}\nPage<State, Other>({{data:{{...values}}}})");
        assert!(
            resolve("{{key}}", &script, "key", false).is_none(),
            "{body}"
        );
    }
    for data in ["key:1,key:2", "[key]:1", "key:1,...more,key:2"] {
        let script = format!("interface State {{key:string}} Page<State>({{data:{{{data}}}}})");
        assert!(resolve("{{key}}", &script, "key", false).is_none());
    }
}

#[test]
fn type_import_is_bounded_to_a_sibling_and_subpackage_is_checked() {
    let h = MockHost::install().with_capabilities(&["project.read"]);
    h.add_file(
        "app.json",
        r#"{"pages":["home"],"subPackages":[{"root":"pkg/","pages":["chart"]}]}"#,
    );
    h.add_file("pkg/helpers.ts", "export interface State { score: number }");
    let doc = Document {
        language: "wxml".into(),
        path: "/project/pkg/chart.wxml".into(),
        text: "{{score}}".into(),
        version: 1,
    };
    let test = |module: &str| {
        let script = format!(
            r#"import {{createPage}} from "./create-page"; import {{f,type State}} from "{module}";createPage<State>({{data:{{...snapshot}}}})"#
        );
        h.add_file("pkg/chart.ts", &script);
        Wechat.definition(&doc, text::position(&doc.text, 3))
    };
    let hits = test("./helpers");
    assert_eq!(hits.len(), 1);
    assert_eq!(hits[0].path, "/project/pkg/helpers.ts");
    for module in [
        "../helpers",
        "./.hidden",
        "./../helpers",
        "@alias/helpers",
        "./helpers.ts",
        "/pkg/helpers",
        "./chart",
    ] {
        assert!(test(module).is_empty());
    }
    h.add_file("pkg/helpers.ts", "interface State { score: number }");
    assert!(test("./helpers").is_empty());
    h.add_file("pkg/helpers.ts", "export interface State { score: number }");
    h.add_file(
        "app.json",
        r#"{"pages":["pkg/chart"],"subpackages":[{"root":"pkg","pages":["chart"]}]}"#,
    );
    assert!(test("./helpers").is_empty());
}
#[test]
fn multiline_types_and_template_headers() {
    let script = "type key=string; interface State { other:number extends number ?\n key : never; } Page<State>({data:{...snapshot}})";
    assert!(resolve("{{key}}", script, "key", false).is_none());
    let script = "interface State { cache:Record<string,Array<string>>; key:number; card:Card\n other:string } interface Card { price:number } Page<State>({data:{...snapshot}})";
    assert!(resolve("{{key}}", script, "key", false).is_some());
    assert!(resolve("{{card.price}}", script, "price", false).is_some());
    assert!(
        resolve(
            "<template name='row' wx:for='{{key}}'></template>",
            script,
            "key",
            false
        )
        .is_none()
    );
}

#[test]
fn loop_declarations_and_typed_elements() {
    let src = "interface State{rows: Row[]; item:string; price:string} interface Row{children:{price:number}[]} Page<State>({data:{rows:[]}})";
    let markup = "<view wx:for='{{rows}}' wx:for-item='row'><view wx:for='{{row.children}}' wx:for-item='entry'>{{entry.price}}</view></view>";
    let hit = resolve(markup, src, "price", false).unwrap();
    assert_eq!(
        hit.range.start,
        text::position(src, src.find("price:number").unwrap())
    );
    assert!(resolve(markup, &src.replace("Row[]", "Row"), "price", false).is_none());
    let hit = resolve(
        "<x wx:for='{{rows}}'>{{item.label}}</x>",
        src,
        "item",
        false,
    )
    .unwrap();
    assert_eq!(
        hit.range.start,
        text::position(src, src.find("rows:[]").unwrap())
    );
    let nested = "😀<x wx:for='{{rows}}' wx:for-item='row'><x wx:for='{{row.children}}' wx:for-item='row'>{{table[row]}}</x></x>";
    let hit = resolve(nested, src, "row]", false).unwrap();
    assert!(hit.path.ends_with("chart.wxml"));
    assert_eq!(
        hit.range.start,
        text::position(nested, nested.rfind("'row'").unwrap() + 1)
    );
    for markup in [
        "<x wx:for='rows'>{{item}}</x>",
        "<x wx:for='{{rows + extra}}'>{{item}}</x>",
        "<x wx:for='{{rows}}' wx:for-items='{{rows}}'>{{item}}</x>",
        "<x wx:for='{{rows}}' wx:for-item='item' wx:for-index='item'>{{item}}</x>",
        "<x wx:for='{{rows}}' wx:for-item='{{alias}}'>{{item}}</x>",
        "<x wx:for='{{rows}}'>{{table[item]}}</x>",
        "<x wx:for='{{rows}}'>{{item.missing}}</x>",
    ] {
        let key = if markup.contains("missing") {
            "missing"
        } else if markup.contains("[item]") {
            "item]"
        } else {
            "item}}"
        };
        assert!(resolve(markup, src, key, false).is_none(), "{markup}");
    }
}
#[test]
fn nested_type_may_cross_one_explicit_import() {
    let h = MockHost::install().with_capabilities(&["project.read"]);
    h.add_file("chart.ts","import type {Row} from './model'; interface State{rows: Row[]} Page<State>({data:{rows:[]}})");
    let text = "<view wx:for='{{rows}}'>{{item.price}}</view>";
    let doc = Document {
        language: "wxml".into(),
        path: "/project/chart.wxml".into(),
        text: text.into(),
        version: 1,
    };
    let query = || Wechat.definition(&doc, text::position(text, text.find("price").unwrap() + 1));
    h.add_file("model.ts", "export interface Row {price:number}");
    let hits = query();
    assert_eq!(hits.len(), 1);
    assert_eq!(hits[0].path, "/project/model.ts");
    assert_eq!(hits[0].range.start.character, 22);
    h.add_file("model.ts", "interface Row {price:number}");
    assert!(query().is_empty());
    h.add_file("model.ts", "export {Row} from './other'");
    h.add_file("other.ts", "export interface Row {price:number}");
    assert!(query().is_empty());
}
#[test]
fn literal_loop_sources_never_identify_page_variables() {
    let src = "Page({data:{true:[],false:[],null:[],undefined:[],NaN:[],rows:{true:[]}}})";
    for lit in ["true", "false", "null", "undefined", "NaN"] {
        let markup = format!("<x wx:for='{{{{{lit}}}}}'>{{{{item}}}}</x>");
        assert!(resolve(&markup, src, "item", false).is_none(), "{lit}");
    }
    assert!(resolve("<x wx:for='{{rows.true}}'>{{item}}</x>", src, "item", false).is_some());
}

#[test]
fn dynamic_service_return_types_do_not_select_unrelated_fields() {
    let markup = "<text>{{stats.segment.ratio}}</text>";
    let source = r#"
import { manager } from "@services/data";
type Snapshot = ReturnType<typeof manager.read>;
interface Row { ratio: number }
interface State { stats: Snapshot["stats"]; segment: Row; ratio: number }
Page<State>({ data: { ...snapshot } });
"#;
    let root = resolve(markup, source, "stats", true).unwrap();
    assert_eq!(
        root.range.start,
        text::position(source, source.find("stats:").unwrap())
    );
    for name in ["segment", "ratio"] {
        assert!(resolve(markup, source, name, true).is_none());
    }
    let direct = source.replace("Snapshot[\"stats\"]", "{ segment: Row }");
    for key in ["segment", "ratio"] {
        let target = resolve(markup, &direct, key, true).unwrap();
        assert_eq!(
            target.range.start,
            text::position(&direct, direct.find(key).unwrap())
        );
    }
}
