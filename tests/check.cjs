const assert = require("node:assert/strict");
const fs = require("node:fs");
const { execFileSync } = require("node:child_process");
const { parse } = require("smol-toml");
const { highlightTree, classHighlighter, styleTags } = require("@lezer/highlight");
const { cssLanguage } = require("@codemirror/lang-css");
const { javascript } = require("@codemirror/lang-javascript");
const { Marked } = require("marked");
const marked = new Marked({gfm: true, breaks: false});
const safeHover = marked.parse("www&#46;example&#46;com bad&#64;example&#46;com https&#58;//external&#46;example [official](https://developers.weixin.qq.com/miniprogram/dev/api/request.html)");
assert.equal((safeHover.match(/<a /g)||[]).length, 1);
assert.match(safeHover, /href="https:\/\/developers\.weixin\.qq\.com\/miniprogram\/dev\/api\/request\.html"/);
assert.doesNotMatch(safeHover, /href="[^"]*(?:example\.com|external\.example)/);
const read = file => fs.readFileSync(process.argv[2] + "/" + file, "utf8");
const manifest = parse(read("plugin.toml"));
assert.equal(manifest.engines.openidea, "^1.26");
assert.deepEqual(Object.keys(manifest.contributes), ["languages","providers"]);
assert.equal(manifest.wasm,"dist/plugin.wasm");
assert.deepEqual(manifest.activation,["on-language:wxml","on-language:javascript","on-language:typescript"]);
assert.deepEqual(manifest.capabilities.optional, ["project.read"]);
assert(!manifest.capabilities.required);
assert.deepEqual(manifest.contributes.providers,[{kinds:["definition"],languages:["wxml","wxss","wxs","json","javascript","typescript"]},{kinds:["hover","diagnostics"],languages:["javascript","typescript"]}]);
const modes = { wxml: "syntax-provider", wxss: "CSS", wxs: "JavaScript" };
const reason = manifest.capabilities.reasons["project.read"];
const zh = JSON.parse(read("locales/zh-CN.json"));
assert.equal(manifest.name, "WeChat Mini Program");
// Marketplace search ignores descriptionLocales, so keep the Chinese alias in the base description.
assert.match(manifest.description, /微信小程序插件/);
for (const text of [manifest.description, manifest["change-notes"], reason]) {
  assert.match(text, /[A-Za-z]/);
  assert.doesNotMatch(text.replace("(微信小程序插件)", ""), /\p{Script=Han}/u);
  assert.match(zh[text], /\p{Script=Han}/u, "Missing Chinese translation for " + text);
}
for (const text of [manifest["change-notes"], zh[manifest["change-notes"]]])
  assert.equal(text.split("\n")[0], "### " + manifest.version);
for (const text of [manifest.description, zh[manifest.description]])
  for (const ext of Object.keys(modes)) assert(text.includes(ext.toUpperCase()));
const files = ["locales/zh-CN.json", "plugin.toml", "README.md","NOTICE","LICENSE",manifest.wasm];
assert(!("icon-dark" in manifest) || "icon" in manifest, "icon-dark needs icon");
for (const key of ["icon", "icon-dark"]) {
  if (!(key in manifest)) continue;
  const icon = manifest[key];
  assert.equal(typeof icon, "string");
  assert.match(icon, /^(?:[A-Za-z0-9_-][A-Za-z0-9_.-]*\/)*[A-Za-z0-9_-][A-Za-z0-9_.-]*\.svg$/);
  const root = fs.realpathSync(process.argv[2]);
  const source = root + "/" + icon;
  assert.equal(fs.realpathSync(source), source);
  assert(fs.statSync(source).size <= 16 * 1024);
  if (!files.includes(icon)) files.push(icon);
}
const extensions = new Map();
for (const { path } of manifest.contributes.languages) {
  const def = parse(read(path));
  assert.equal(path, "languages/" + def.id + ".toml");
  if (def.id === "wxml") {
    assert(!def["ui-mode"] && !def["tree-sitter"]);
    assert.deepEqual(def["block-comment"], ["<!--","-->"]);
  } else assert.equal(def["ui-mode"], modes[def.id]);
  assert.deepEqual(def.extensions, [def.id]);
  assert(!def.filenames && !def["first-line"]);
  extensions.set(def.id, modes[def.id]);
  files.push(path);
}
assert.equal(extensions.size, 3);
const archive = process.argv[2] + "/dist/" + manifest.id + "-" + manifest.version + ".oiplugin";
const unzip = (...args) => execFileSync("unzip", args, {encoding:"utf8"});
assert.deepEqual(unzip("-Z1", archive).split("\n").slice(0, -1).sort(), files.sort());
for (const file of files) assert.deepEqual(execFileSync("unzip",["-p",archive,file]),fs.readFileSync(process.argv[2]+"/"+file));
console.log("Package matches source. Only WXML / WXSS / WXS registered.");

// Exercise the declared extension mapping, without starting the desktop registry.
const detect = name => extensions.get(name.split(".").pop().toLowerCase());
for (const name of ["app.json", "app.js", "app.ts", "page.wxml.bak", "styles.css", "page.html"])
  assert.equal(detect(name), undefined);
assert.equal(detect("a.component.WXML"), modes.wxml);
const parsers = {
  CSS: cssLanguage.parser.configure({props:[styleTags(require("./build/cssTags").CSS_TAGS)]}),
  JavaScript: javascript({jsx:true}).language.parser.configure({props:[styleTags(require("./build/jsTags").JS_TAGS)]}),
};
function check(file, expected, broken) {
  const parser = parsers[detect(file)];
  const source = read("fixtures/" + file);
  const tree = parser.parse(source);
  assert(!String(tree).includes("⚠"), file);
  const spans = new Map();
  highlightTree(tree, classHighlighter, (a,b,c) => spans.set(source.slice(a,b), c));
  for (const [text, kind] of Object.entries(expected))
    assert(spans.get(text)?.includes("tok-" + kind), text + " -> " + spans.get(text));
  for (const sample of ["", broken, source.slice(0, source.length/2)]) {
    const partial = parser.parse(sample);
    assert.equal(partial.length, sample.length);
    highlightTree(partial, classHighlighter, (a,b) => assert(a >= 0 && b > a && b <= sample.length));
    assert.equal(String(parser.parse(source)), String(tree));
  }
  console.log(file, spans.size, "unique tokens, incomplete input OK");
}
check("index.wxss", {"@import":"keyword", '"./base.wxss"':"string", padding:"propertyName",
  "24":"number", "-1.5":"number", rpx:"string", "/* 卡片 */":"comment"}, ".bad { width: calc(");
check("format.wxs", {module:"variableName", exports:"propertyName", function:"keyword", return:"keyword",
  '"昵称："':"string", "// 显示名称":"comment", "/* 默认名称 */":"comment"}, "function f(){ return '");

// Compare built-in palette samples, not rendered pixels or custom overrides.
const css = fs.readFileSync("tokens.css", "utf8");
function luminance(name, index) {
  const hex = [...css.matchAll(new RegExp("--"+name+": #([a-f0-9]{6});","gi"))][index][1];
  return hex.match(/../g).reduce((sum,x,i)=>{
    const v = parseInt(x,16)/255;
    return sum + [0.2126,0.7152,0.0722][i]*(v<=0.04045?v/12.92:((v+0.055)/1.055)**2.4);
  },0);
}
for (const i of [0,1]) {
  const bg = luminance("bg-island",i);
  for (const name of ["tag","attribute","keyword","string","number","variable","property","comment","punct","decorator"]) {
    const fg = luminance("syn-"+name,i);
    const ratio = (Math.max(bg,fg)+0.05)/(Math.min(bg,fg)+0.05);
    assert(ratio >= 3, name);
    if (ratio < 4.5) console.warn(i ? "light" : "dark", name, ratio.toFixed(2), "below 4.5");
  }
}

// The CLI validates the full component. Exercise its compiled core via the
// canonical ABI here. Fail on any request to use a host import.
const wasm = execFileSync("unzip",["-p",archive,manifest.wasm]);
const provider = "openidea:plugin/syntax-provider@1.26.0#highlights";
function loadCore() {
  for (let i=8; i<wasm.length;) {
    const type=wasm[i++];
    let size=0,shift=0;
    do { size|=(wasm[i]&127)<<shift; shift+=7; } while (wasm[i++]&128);
    if (type===1) {
      const mod = new WebAssembly.Module(wasm.subarray(i,i+size));
      if (WebAssembly.Module.exports(mod).some(e=>e.name===provider)) {
        const imports = Object.create(null);
        for (const {module,name} of WebAssembly.Module.imports(mod)) {
          (imports[module]??=Object.create(null))[name]=()=>assert.fail(module+" "+name);
        }
        return new WebAssembly.Instance(mod,imports).exports;
      }
    }
    i+=size;
  }
  assert.fail("missing syntax-provider");
}
const core=loadCore();
function alloc(value) {
  const bytes=Buffer.from(value);
  const p=core.cabi_realloc(0,0,1,bytes.length);
  new Uint8Array(core.memory.buffer,p,bytes.length).set(bytes);
  return [p,bytes.length];
}
const activate="openidea:plugin/lifecycle@1.26.0#activate";
const result=core[activate](...alloc(manifest.id),...alloc(manifest.version),...alloc("1.26.0"),1,0);
assert.equal(new Uint8Array(core.memory.buffer)[result],0);
core["cabi_post_"+activate](result);
function run(text,lang="wxml"){
  const ret=core[provider](...alloc(lang),...alloc(text));
  const mem=Buffer.from(core.memory.buffer);
  const p=mem.readUInt32LE(ret), n=mem.readUInt32LE(ret+4);
  const bytes=Buffer.from(text);
  const decode=new TextDecoder("utf-8",{fatal:true,ignoreBOM:true});
  let last=0,offset=0;
  const spans=[];
  for(let i=p;i<p+16*n;i+=16) {
    const [a,b,k,len]=[0,4,8,12].map(j=>mem.readUInt32LE(i+j));
    assert(last<=a && a<b && b<=bytes.length);
    const kind=mem.toString("utf8",k,k+len).replace(/-([a-z])/g,(_,s)=>s.toUpperCase());
    const from=offset+decode.decode(bytes.subarray(last,a)).length;
    const token=decode.decode(bytes.subarray(a,b));
    const to=from+token.length;
    assert.equal(text.slice(from,to),token);
    spans.push({from,to,token,kind});
    last=b; offset=to;
  }
  core["cabi_post_"+provider](ret);
  return spans;
}
for(const lang of ["typescript","javascript","json","wxss","wxs","html"]) assert.deepEqual(run("<view/>",lang),[]);
const {EditorState}=require("@codemirror/state");
const {syntaxHighlighting}=require("@codemirror/language");
const {tags}=require("@lezer/highlight");
const {openideaHighlightStyle:style}=require("./build/highlight");
const {syntaxHighlightField:field,setSyntaxHighlights:set}=require("./build/syntaxHighlight");
function render(state) {
  const spans=run(state.doc.toString());
  const kinds=[...new Set(spans.map(s=>s.kind))];
  const data=spans.flatMap(s=>[s.from,s.to,kinds.indexOf(s.kind)]);
  state=state.update({effects:set.of({kinds,data})}).state;
  const marks=new Map();
  state.field(field).between(0,state.doc.length,(a,b,v)=>{marks.set(a+":"+b,v.spec.class)});
  for(const s of spans) {
    s.cls=marks.get(s.from+":"+s.to);
    assert(s.cls,JSON.stringify(s));
  }
  return {state,spans};
}
function editor(doc) {
  return EditorState.create({doc,extensions:[syntaxHighlighting(style),field]});
}
function expect(spans,token,kind,tag) {
  const s=spans.find(s=>s.kind===kind && s.token===token);
  assert(s,token+" expected "+kind);
  if (tag) assert.equal(s.cls,style.style([tag]),token);
}
const original=read("fixtures/expressions.wxml");
const boundaryText=read("fixtures/boundaries.wxml");
const boundary=render(editor(boundaryText));
for(const key of ["wx:if","title","bindtap","id","src"]) expect(boundary.spans,key,"attribute",tags.annotation);
for(const v of ["a","b","x","y","left","right","next"]) expect(boundary.spans,v,"variable",tags.variableName);
for(const op of ["<",">","==","?",":","/"]) expect(boundary.spans,op,"operator",tags.operator);
for(const tag of ["button","text","image"]) expect(boundary.spans,tag,"tag",tags.tagName);
expect(boundary.spans,"//foo","comment",tags.comment);
expect(boundary.spans,"/* 未完成 🪐","comment",tags.comment);
expect(boundary.spans,'/["\'\\/]/g',"regexp",tags.regexp);
expect(boundary.spans,'`中文 ${name} </wxs>`',"string",tags.string);
assert.equal(boundary.spans.filter(s=>s.token==="wxs" && s.kind==="tag").length,6);
assert.equal(boundary.spans.filter(s=>s.token==="}}").length,3);
for(const removed of ["}}","//foo","*/"]) {
  const source=removed==="*/"?boundaryText.replace("🪐","🪐*/"):boundaryText;
  const before=render(editor(source));
  const at=source.indexOf(removed);
  assert(at>=0);
  const partial=render(before.state.update({changes:{from:at,to:at+removed.length}}).state);
  expect(partial.spans,"bindtap","attribute",tags.annotation);
  expect(partial.spans,"button","tag",tags.tagName);
  expect(partial.spans,"image","tag",tags.tagName);
  const after=render(partial.state.update({changes:{from:at,insert:removed}}).state);
  assert.deepEqual(after.spans,before.spans);
}
const {spans,state}=render(editor(original));
for(const a of ["wx:if","wx:for","wx:key","bindtap","catch:tap","data"])
  expect(spans,a,"attribute",tags.annotation);
for(const v of ["ok","list","fn","a","x","y","b","item","user"])
  expect(spans,v,"variable",tags.variableName);
for(const op of ["!","?",":","&&","&amp;&amp;","...","<"]) expect(spans,op,"operator",tags.operator);
for(const sep of ["{{","}}"]) assert.equal(spans.filter(s=>s.token===sep).length,10,sep);
expect(spans,"<!-- 中文🙂 {{ignored}} <button/> -->","comment",tags.comment);
assert(!spans.some(s=>s.token==="ignored"));
expect(spans,"button","tag",tags.tagName);
expect(spans,"label","functionCall",tags.function(tags.variableName));
expect(spans,"label","function");
expect(spans,"name","property",tags.propertyName);
expect(spans,"42","number",tags.number);
expect(spans,"'🦀'","string",tags.string);
expect(spans,"'}}'","string",tags.string);
expect(spans,'"</wxs>"',"string",tags.string);
expect(spans,"return","keyword",tags.keyword);
expect(spans,"exports","property");
expect(spans,"/* block */","comment");
for(const removed of ["}}",'"']) {
  const at=original.indexOf("!ok}}")+(removed==="}}"?3:5);
  let partial=render(state.update({changes:{from:at,to:at+removed.length}}).state);
  expect(partial.spans,"button","tag");
  for (const [i,insert] of [...removed].entries())
    partial=render(partial.state.update({changes:{from:at+i,insert}}).state);
  assert.deepEqual(partial.spans,spans);
}
for(const file of ["index.wxml","bindings.wxml","expressions.wxml","boundaries.wxml"]) {
  const text=read("fixtures/"+file);
  console.log(file,render(editor(text)).spans.length,"WASM ranges styled");
}
core["openidea:plugin/lifecycle@1.26.0#deactivate"]();
console.log("WASM activation, UTF-8, OpenIDEA decorations and incremental recovery OK");
