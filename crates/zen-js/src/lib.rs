#![forbid(unsafe_code)]

//! Pure Rust sandboxed JavaScript engine (`boa_engine`) with a safe two-phase DOM bridge.

use std::cell::RefCell;
use std::collections::HashMap;

use blitz_dom::{BaseDocument, NodeData};
use boa_engine::object::ObjectInitializer;
use boa_engine::property::Attribute;
use boa_engine::{Context, JsArgs, JsResult, JsValue, NativeFunction, Source, js_string};
use markup5ever::{LocalName, QualName, ns};

const DEFAULT_LOOP_LIMIT: u64 = 100_000;
const DEFAULT_RECURSION_LIMIT: usize = 128;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ConsoleLevel {
    Log,
    Info,
    Warn,
    Error,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ConsoleEntry {
    pub level: ConsoleLevel,
    pub message: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DomMutation {
    SetTitle(String),
    SetTextContent {
        node_id: usize,
        text: String,
    },
    SetInnerHtml {
        node_id: usize,
        html: String,
    },
    SetAttribute {
        node_id: usize,
        name: String,
        value: String,
    },
    RemoveAttribute {
        node_id: usize,
        name: String,
    },
    SetStyleProperty {
        node_id: usize,
        property: String,
        value: String,
    },
    Navigate(String),
}

#[derive(Debug, Clone, Default)]
pub struct ScriptRunReport {
    pub mutations: Vec<DomMutation>,
    pub console: Vec<ConsoleEntry>,
    pub errors: Vec<String>,
    pub scripts_executed: usize,
    pub final_title: Option<String>,
    pub navigation_target: Option<String>,
}

#[derive(Debug, Clone)]
pub struct DomElementSnapshot {
    pub node_id: usize,
    pub parent_id: Option<usize>,
    pub tag: String,
    pub id: Option<String>,
    pub classes: Vec<String>,
    pub attrs: HashMap<String, String>,
    pub text_content: String,
}

/// Safe read-only snapshot of a `BaseDocument` for synchronous JS execution.
#[derive(Debug, Clone, Default)]
pub struct DomSnapshot {
    pub url: String,
    pub title: String,
    pub elements: HashMap<usize, DomElementSnapshot>,
    pub order: Vec<usize>,
    pub id_index: HashMap<String, usize>,
}

impl DomSnapshot {
    pub fn from_document(doc: &BaseDocument, url: impl Into<String>) -> Self {
        let mut snap = Self {
            url: url.into(),
            title: extract_title_text(doc).unwrap_or_default(),
            elements: HashMap::new(),
            order: Vec::new(),
            id_index: HashMap::new(),
        };

        let root_id = doc.root_node().id;
        collect_elements(doc, root_id, None, &mut snap);
        snap
    }

    pub fn get_by_id(&self, id: &str) -> Option<usize> {
        self.id_index.get(id).copied()
    }

    pub fn query_selector(&self, selector: &str) -> Option<usize> {
        self.query_selector_all(selector).into_iter().next()
    }

    pub fn query_selector_all(&self, selector: &str) -> Vec<usize> {
        let parts: Vec<&str> = selector
            .split(',')
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .collect();
        if parts.is_empty() {
            return Vec::new();
        }

        let mut results = Vec::new();
        for &node_id in &self.order {
            if parts
                .iter()
                .any(|sel| matches_complex_selector(self, node_id, sel))
            {
                results.push(node_id);
            }
        }
        results
    }
}

fn collect_elements(
    doc: &BaseDocument,
    node_id: usize,
    parent_el_id: Option<usize>,
    snap: &mut DomSnapshot,
) {
    let Some(node) = doc.get_node(node_id) else {
        return;
    };

    let current_parent = match &node.data {
        NodeData::Element(el) => {
            let tag = el.name.local.as_ref().to_ascii_lowercase();
            let mut attrs = HashMap::new();
            let mut id = el.id.as_ref().map(ToString::to_string);
            let mut classes = Vec::new();

            for attr in el.attrs.iter() {
                let k = attr.name.local.as_ref().to_ascii_lowercase();
                if k == "id" && id.is_none() {
                    id = Some(attr.value.clone());
                }
                if k == "class" {
                    classes = attr.value.split_whitespace().map(str::to_string).collect();
                }
                attrs.insert(k, attr.value.clone());
            }

            if let Some(ref id_val) = id {
                snap.id_index.entry(id_val.clone()).or_insert(node_id);
            }

            let text_content = collect_text_content(doc, node_id);
            snap.order.push(node_id);
            snap.elements.insert(
                node_id,
                DomElementSnapshot {
                    node_id,
                    parent_id: parent_el_id,
                    tag,
                    id,
                    classes,
                    attrs,
                    text_content,
                },
            );
            Some(node_id)
        }
        _ => parent_el_id,
    };

    for &child_id in &node.children {
        collect_elements(doc, child_id, current_parent, snap);
    }
}

fn collect_text_content(doc: &BaseDocument, node_id: usize) -> String {
    let mut out = String::new();
    collect_text_recursive(doc, node_id, &mut out);
    out
}

fn collect_text_recursive(doc: &BaseDocument, node_id: usize, out: &mut String) {
    let Some(node) = doc.get_node(node_id) else {
        return;
    };
    match &node.data {
        NodeData::Text(t) => out.push_str(&t.content),
        _ => {
            for &c in &node.children {
                collect_text_recursive(doc, c, out);
            }
        }
    }
}

fn extract_title_text(doc: &BaseDocument) -> Option<String> {
    let title_node = doc.find_title_node()?;
    let txt = collect_text_content(doc, title_node.id);
    let trimmed = txt.trim();
    if trimmed.is_empty() {
        None
    } else {
        Some(trimmed.to_string())
    }
}

fn matches_complex_selector(snap: &DomSnapshot, node_id: usize, selector: &str) -> bool {
    let tokens: Vec<&str> = selector.split_whitespace().filter(|s| *s != ">").collect();
    if tokens.is_empty() {
        return false;
    }

    let Some(last) = tokens.last() else {
        return false;
    };
    if !matches_compound_selector(snap, node_id, last) {
        return false;
    }
    if tokens.len() == 1 {
        return true;
    }

    let mut cur = snap.elements.get(&node_id).and_then(|e| e.parent_id);
    for &ancestor_sel in tokens[..tokens.len() - 1].iter().rev() {
        let mut matched = false;
        while let Some(anc_id) = cur {
            let next_parent = snap.elements.get(&anc_id).and_then(|e| e.parent_id);
            if matches_compound_selector(snap, anc_id, ancestor_sel) {
                cur = next_parent;
                matched = true;
                break;
            }
            cur = next_parent;
        }
        if !matched {
            return false;
        }
    }
    true
}

fn matches_compound_selector(snap: &DomSnapshot, node_id: usize, compound: &str) -> bool {
    let Some(el) = snap.elements.get(&node_id) else {
        return false;
    };

    let rest = compound.trim();
    if rest.is_empty() {
        return false;
    }
    if rest == "*" {
        return true;
    }

    // Handle optional attribute selector `[k]` or `[k=v]`
    if let Some(start) = rest.find('[') {
        let Some(end_rel) = rest[start..].find(']') else {
            return false;
        };
        let end = start + end_rel;
        let attr_expr = &rest[start + 1..end];
        if let Some((k, v)) = attr_expr.split_once('=') {
            let key = k.trim().to_ascii_lowercase();
            let val = v.trim().trim_matches('"').trim_matches('\'');
            if el.attrs.get(&key).map(String::as_str) != Some(val) {
                return false;
            }
        } else {
            let key = attr_expr.trim().to_ascii_lowercase();
            if !el.attrs.contains_key(&key) {
                return false;
            }
        }
        let combined = format!("{}{}", &rest[..start], &rest[end + 1..]);
        return if combined.is_empty() {
            true
        } else {
            matches_compound_selector(snap, node_id, &combined)
        };
    }

    // Split tag, #id, .class parts
    let bytes = rest.as_bytes();
    let mut i = 0;
    let mut tag_part: Option<&str> = None;
    let first_delim = rest.find(['.', '#']).unwrap_or(rest.len());
    if first_delim > 0 {
        tag_part = Some(&rest[..first_delim]);
        i = first_delim;
    }
    if let Some(tag) = tag_part
        && tag != "*"
        && el.tag != tag.to_ascii_lowercase()
    {
        return false;
    }

    while i < bytes.len() {
        let marker = bytes[i] as char;
        i += 1;
        let next = rest[i..]
            .find(['.', '#'])
            .map(|rel| i + rel)
            .unwrap_or(rest.len());
        let token = &rest[i..next];
        if token.is_empty() {
            return false;
        }
        match marker {
            '#' => {
                if el.id.as_deref() != Some(token) {
                    return false;
                }
            }
            '.' => {
                if !el.classes.iter().any(|c| c == token) {
                    return false;
                }
            }
            _ => return false,
        }
        i = next;
    }

    true
}

/// Extracts executable inline `<script>` source blocks from a `BaseDocument`.
pub fn extract_inline_scripts(doc: &BaseDocument) -> Vec<String> {
    let mut scripts = Vec::new();
    collect_scripts_recursive(doc, doc.root_node().id, &mut scripts);
    scripts
}

fn collect_scripts_recursive(doc: &BaseDocument, node_id: usize, scripts: &mut Vec<String>) {
    let Some(node) = doc.get_node(node_id) else {
        return;
    };

    if let NodeData::Element(el) = &node.data
        && el.name.local.as_ref().eq_ignore_ascii_case("script")
    {
        let has_src = el
            .attrs
            .iter()
            .any(|a| a.name.local.as_ref().eq_ignore_ascii_case("src"));
        let script_type = el
            .attrs
            .iter()
            .find(|a| a.name.local.as_ref().eq_ignore_ascii_case("type"))
            .map(|a| a.value.trim().to_ascii_lowercase());

        let is_executable_type = match script_type.as_deref() {
            None | Some("") | Some("text/javascript") | Some("application/javascript") => true,
            Some(other) if other.contains("javascript") || other == "module" => true,
            _ => false,
        };

        if !has_src && is_executable_type {
            let code = collect_text_content(doc, node_id);
            if !code.trim().is_empty() {
                scripts.push(code);
            }
        }
        return;
    }

    for &child in &node.children {
        collect_scripts_recursive(doc, child, scripts);
    }
}

struct BridgeState {
    snapshot: DomSnapshot,
    report: ScriptRunReport,
}

impl BridgeState {
    fn new(snapshot: DomSnapshot) -> Self {
        Self {
            snapshot,
            report: ScriptRunReport::default(),
        }
    }
}

/// Executes inline scripts against a [`DomSnapshot`] in a hard-capped pure Rust Boa sandbox.
pub fn run_scripts(snapshot: DomSnapshot, scripts: &[String]) -> ScriptRunReport {
    if scripts.is_empty() {
        return ScriptRunReport::default();
    }

    let mut context = Context::default();
    context
        .runtime_limits_mut()
        .set_loop_iteration_limit(DEFAULT_LOOP_LIMIT);
    context
        .runtime_limits_mut()
        .set_recursion_limit(DEFAULT_RECURSION_LIMIT);
    context.runtime_limits_mut().set_backtrace_limit(32);

    context.insert_data(RefCell::new(BridgeState::new(snapshot)));

    if let Err(err) = install_dom_globals(&mut context) {
        let mut report = ScriptRunReport::default();
        report.errors.push(format!("DOM bridge init error: {err}"));
        return report;
    }

    for code in scripts {
        if let Some(state_cell) = context.get_data::<RefCell<BridgeState>>() {
            state_cell.borrow_mut().report.scripts_executed += 1;
        }
        match context.eval(Source::from_bytes(code.as_bytes())) {
            Ok(_) => {
                if let Err(err) = context.run_jobs()
                    && let Some(state_cell) = context.get_data::<RefCell<BridgeState>>()
                {
                    state_cell.borrow_mut().report.errors.push(err.to_string());
                }
            }
            Err(err) => {
                if let Some(state_cell) = context.get_data::<RefCell<BridgeState>>() {
                    state_cell.borrow_mut().report.errors.push(err.to_string());
                }
            }
        }
    }

    context
        .remove_data::<RefCell<BridgeState>>()
        .map(|b| b.into_inner().report)
        .unwrap_or_default()
}

/// Applies recorded [`DomMutation`] operations back to a live `blitz_dom::BaseDocument`.
pub fn apply_mutations(doc: &mut BaseDocument, mutations: &[DomMutation]) {
    for mutation in mutations {
        match mutation {
            DomMutation::SetTitle(new_title) => {
                if let Some(title_id) = doc.find_title_node().map(|n| n.id) {
                    let mut mutr = doc.mutate();
                    mutr.remove_and_drop_all_children(title_id);
                    let txt = mutr.create_text_node(new_title);
                    mutr.append_children(title_id, &[txt]);
                }
            }
            DomMutation::SetTextContent { node_id, text } => {
                if doc.get_node(*node_id).is_some() {
                    let mut mutr = doc.mutate();
                    mutr.remove_and_drop_all_children(*node_id);
                    let txt = mutr.create_text_node(text);
                    mutr.append_children(*node_id, &[txt]);
                }
            }
            DomMutation::SetInnerHtml { node_id, html } => {
                if doc.get_node(*node_id).is_some() {
                    let mut mutr = doc.mutate();
                    mutr.set_inner_html(*node_id, html);
                }
            }
            DomMutation::SetAttribute {
                node_id,
                name,
                value,
            } => {
                if doc.get_node(*node_id).is_some() {
                    let qname = QualName::new(None, ns!(), LocalName::from(name.as_str()));
                    let mut mutr = doc.mutate();
                    mutr.set_attribute(*node_id, qname, value);
                }
            }
            DomMutation::RemoveAttribute { node_id, name } => {
                if doc.get_node(*node_id).is_some() {
                    let qname = QualName::new(None, ns!(), LocalName::from(name.as_str()));
                    let mut mutr = doc.mutate();
                    mutr.clear_attribute(*node_id, qname);
                }
            }
            DomMutation::SetStyleProperty {
                node_id,
                property,
                value,
            } => {
                if doc.get_node(*node_id).is_some() {
                    let mut mutr = doc.mutate();
                    mutr.set_style_property(*node_id, property, value);
                }
            }
            DomMutation::Navigate(_) => {}
        }
    }
}

fn install_dom_globals(context: &mut Context) -> JsResult<()> {
    let console = ObjectInitializer::new(context)
        .function(
            NativeFunction::from_fn_ptr(|_, args, ctx| log_console(ConsoleLevel::Log, args, ctx)),
            js_string!("log"),
            1,
        )
        .function(
            NativeFunction::from_fn_ptr(|_, args, ctx| log_console(ConsoleLevel::Info, args, ctx)),
            js_string!("info"),
            1,
        )
        .function(
            NativeFunction::from_fn_ptr(|_, args, ctx| log_console(ConsoleLevel::Warn, args, ctx)),
            js_string!("warn"),
            1,
        )
        .function(
            NativeFunction::from_fn_ptr(|_, args, ctx| log_console(ConsoleLevel::Error, args, ctx)),
            js_string!("error"),
            1,
        )
        .build();

    context.register_global_property(js_string!("console"), console, Attribute::all())?;

    let alert_fn =
        NativeFunction::from_fn_ptr(|_, args, ctx| log_console(ConsoleLevel::Info, args, ctx))
            .to_js_function(context.realm());
    context.register_global_property(js_string!("alert"), alert_fn, Attribute::all())?;

    let get_title = NativeFunction::from_fn_ptr(|_, _, ctx| {
        let title = ctx
            .get_data::<RefCell<BridgeState>>()
            .map(|s| s.borrow().snapshot.title.clone())
            .unwrap_or_default();
        Ok(JsValue::from(js_string!(title)))
    })
    .to_js_function(context.realm());

    let set_title = NativeFunction::from_fn_ptr(|_, args, ctx| {
        let val = args
            .get_or_undefined(0)
            .to_string(ctx)?
            .to_std_string_escaped();
        if let Some(cell) = ctx.get_data::<RefCell<BridgeState>>() {
            let mut st = cell.borrow_mut();
            st.snapshot.title = val.clone();
            st.report.final_title = Some(val.clone());
            st.report.mutations.push(DomMutation::SetTitle(val));
        }
        Ok(JsValue::undefined())
    })
    .to_js_function(context.realm());

    let current_url = context
        .get_data::<RefCell<BridgeState>>()
        .map(|s| s.borrow().snapshot.url.clone())
        .unwrap_or_default();

    let document = ObjectInitializer::new(context)
        .accessor(
            js_string!("title"),
            Some(get_title),
            Some(set_title),
            Attribute::all(),
        )
        .property(
            js_string!("URL"),
            js_string!(current_url.clone()),
            Attribute::READONLY,
        )
        .function(
            NativeFunction::from_fn_ptr(js_get_element_by_id),
            js_string!("getElementById"),
            1,
        )
        .function(
            NativeFunction::from_fn_ptr(js_query_selector),
            js_string!("querySelector"),
            1,
        )
        .function(
            NativeFunction::from_fn_ptr(js_query_selector_all),
            js_string!("querySelectorAll"),
            1,
        )
        .build();

    let get_href = NativeFunction::from_fn_ptr(|_, _, ctx| {
        let url = ctx
            .get_data::<RefCell<BridgeState>>()
            .map(|s| s.borrow().snapshot.url.clone())
            .unwrap_or_default();
        Ok(JsValue::from(js_string!(url)))
    })
    .to_js_function(context.realm());

    let set_href = NativeFunction::from_fn_ptr(|_, args, ctx| {
        let target = args
            .get_or_undefined(0)
            .to_string(ctx)?
            .to_std_string_escaped();
        if let Some(cell) = ctx.get_data::<RefCell<BridgeState>>() {
            let mut st = cell.borrow_mut();
            st.snapshot.url = target.clone();
            st.report.navigation_target = Some(target.clone());
            st.report.mutations.push(DomMutation::Navigate(target));
        }
        Ok(JsValue::undefined())
    })
    .to_js_function(context.realm());

    let location = ObjectInitializer::new(context)
        .accessor(
            js_string!("href"),
            Some(get_href),
            Some(set_href),
            Attribute::all(),
        )
        .build();

    let navigator = ObjectInitializer::new(context)
        .property(
            js_string!("userAgent"),
            js_string!("ZenBrowserLite/0.1 PureRust"),
            Attribute::READONLY,
        )
        .build();

    let window = ObjectInitializer::new(context)
        .property(js_string!("document"), document.clone(), Attribute::all())
        .property(js_string!("location"), location.clone(), Attribute::all())
        .property(js_string!("navigator"), navigator.clone(), Attribute::all())
        .build();

    context.register_global_property(js_string!("document"), document, Attribute::all())?;
    context.register_global_property(js_string!("location"), location, Attribute::all())?;
    context.register_global_property(js_string!("navigator"), navigator, Attribute::all())?;
    context.register_global_property(js_string!("window"), window, Attribute::all())?;
    Ok(())
}

fn log_console(level: ConsoleLevel, args: &[JsValue], ctx: &mut Context) -> JsResult<JsValue> {
    let mut parts = Vec::with_capacity(args.len());
    for arg in args {
        parts.push(arg.to_string(ctx)?.to_std_string_escaped());
    }
    let message = parts.join(" ");
    if let Some(cell) = ctx.get_data::<RefCell<BridgeState>>() {
        cell.borrow_mut()
            .report
            .console
            .push(ConsoleEntry { level, message });
    }
    Ok(JsValue::undefined())
}

fn js_get_element_by_id(_: &JsValue, args: &[JsValue], ctx: &mut Context) -> JsResult<JsValue> {
    let id = args
        .get_or_undefined(0)
        .to_string(ctx)?
        .to_std_string_escaped();
    let found = ctx
        .get_data::<RefCell<BridgeState>>()
        .and_then(|cell| cell.borrow().snapshot.get_by_id(&id));
    match found {
        Some(node_id) => Ok(build_element_proxy(node_id, ctx).into()),
        None => Ok(JsValue::null()),
    }
}

fn js_query_selector(_: &JsValue, args: &[JsValue], ctx: &mut Context) -> JsResult<JsValue> {
    let sel = args
        .get_or_undefined(0)
        .to_string(ctx)?
        .to_std_string_escaped();
    let found = ctx
        .get_data::<RefCell<BridgeState>>()
        .and_then(|cell| cell.borrow().snapshot.query_selector(&sel));
    match found {
        Some(node_id) => Ok(build_element_proxy(node_id, ctx).into()),
        None => Ok(JsValue::null()),
    }
}

fn js_query_selector_all(_: &JsValue, args: &[JsValue], ctx: &mut Context) -> JsResult<JsValue> {
    let sel = args
        .get_or_undefined(0)
        .to_string(ctx)?
        .to_std_string_escaped();
    let ids = ctx
        .get_data::<RefCell<BridgeState>>()
        .map(|cell| cell.borrow().snapshot.query_selector_all(&sel))
        .unwrap_or_default();

    let elements: Vec<JsValue> = ids
        .into_iter()
        .map(|id| build_element_proxy(id, ctx).into())
        .collect();
    let arr = boa_engine::object::builtins::JsArray::from_iter(elements, ctx);
    Ok(arr.into())
}

fn build_element_proxy(node_id: usize, ctx: &mut Context) -> boa_engine::JsObject {
    let (id_val, tag_val) = ctx
        .get_data::<RefCell<BridgeState>>()
        .and_then(|cell| {
            cell.borrow().snapshot.elements.get(&node_id).map(|el| {
                (
                    el.id.clone().unwrap_or_default(),
                    el.tag.to_ascii_uppercase(),
                )
            })
        })
        .unwrap_or_default();

    let get_text = NativeFunction::from_fn_ptr(|this, _, ctx| {
        let Some(nid) = extract_proxy_node_id(this, ctx)? else {
            return Ok(JsValue::from(js_string!("")));
        };
        let text = ctx
            .get_data::<RefCell<BridgeState>>()
            .and_then(|cell| {
                cell.borrow()
                    .snapshot
                    .elements
                    .get(&nid)
                    .map(|e| e.text_content.clone())
            })
            .unwrap_or_default();
        Ok(JsValue::from(js_string!(text)))
    })
    .to_js_function(ctx.realm());

    let set_text = NativeFunction::from_fn_ptr(|this, args, ctx| {
        let Some(nid) = extract_proxy_node_id(this, ctx)? else {
            return Ok(JsValue::undefined());
        };
        let val = args
            .get_or_undefined(0)
            .to_string(ctx)?
            .to_std_string_escaped();
        if let Some(cell) = ctx.get_data::<RefCell<BridgeState>>() {
            let mut st = cell.borrow_mut();
            if let Some(el) = st.snapshot.elements.get_mut(&nid) {
                el.text_content = val.clone();
            }
            st.report.mutations.push(DomMutation::SetTextContent {
                node_id: nid,
                text: val,
            });
        }
        Ok(JsValue::undefined())
    })
    .to_js_function(ctx.realm());

    let get_inner_html = NativeFunction::from_fn_ptr(|this, _, ctx| {
        let Some(nid) = extract_proxy_node_id(this, ctx)? else {
            return Ok(JsValue::from(js_string!("")));
        };
        let text = ctx
            .get_data::<RefCell<BridgeState>>()
            .and_then(|cell| {
                cell.borrow()
                    .snapshot
                    .elements
                    .get(&nid)
                    .map(|e| e.text_content.clone())
            })
            .unwrap_or_default();
        Ok(JsValue::from(js_string!(text)))
    })
    .to_js_function(ctx.realm());

    let set_inner_html = NativeFunction::from_fn_ptr(|this, args, ctx| {
        let Some(nid) = extract_proxy_node_id(this, ctx)? else {
            return Ok(JsValue::undefined());
        };
        let html = args
            .get_or_undefined(0)
            .to_string(ctx)?
            .to_std_string_escaped();
        if let Some(cell) = ctx.get_data::<RefCell<BridgeState>>() {
            let mut st = cell.borrow_mut();
            if let Some(el) = st.snapshot.elements.get_mut(&nid) {
                el.text_content = html.clone();
            }
            st.report
                .mutations
                .push(DomMutation::SetInnerHtml { node_id: nid, html });
        }
        Ok(JsValue::undefined())
    })
    .to_js_function(ctx.realm());

    let get_class_name = NativeFunction::from_fn_ptr(|this, _, ctx| {
        let Some(nid) = extract_proxy_node_id(this, ctx)? else {
            return Ok(JsValue::from(js_string!("")));
        };
        let cls = ctx
            .get_data::<RefCell<BridgeState>>()
            .and_then(|cell| {
                cell.borrow()
                    .snapshot
                    .elements
                    .get(&nid)
                    .map(|e| e.classes.join(" "))
            })
            .unwrap_or_default();
        Ok(JsValue::from(js_string!(cls)))
    })
    .to_js_function(ctx.realm());

    let set_class_name = NativeFunction::from_fn_ptr(|this, args, ctx| {
        let Some(nid) = extract_proxy_node_id(this, ctx)? else {
            return Ok(JsValue::undefined());
        };
        let cls = args
            .get_or_undefined(0)
            .to_string(ctx)?
            .to_std_string_escaped();
        if let Some(cell) = ctx.get_data::<RefCell<BridgeState>>() {
            let mut st = cell.borrow_mut();
            if let Some(el) = st.snapshot.elements.get_mut(&nid) {
                el.classes = cls.split_whitespace().map(str::to_string).collect();
                el.attrs.insert("class".to_string(), cls.clone());
            }
            st.report.mutations.push(DomMutation::SetAttribute {
                node_id: nid,
                name: "class".to_string(),
                value: cls,
            });
        }
        Ok(JsValue::undefined())
    })
    .to_js_function(ctx.realm());

    let style_obj = ObjectInitializer::new(ctx)
        .property(
            js_string!("__zen_node_id"),
            JsValue::from(node_id as f64),
            Attribute::READONLY,
        )
        .function(
            NativeFunction::from_fn_ptr(|this, args, ctx| {
                let Some(nid) = extract_proxy_node_id(this, ctx)? else {
                    return Ok(JsValue::undefined());
                };
                let prop = args
                    .get_or_undefined(0)
                    .to_string(ctx)?
                    .to_std_string_escaped();
                let val = args
                    .get_or_undefined(1)
                    .to_string(ctx)?
                    .to_std_string_escaped();
                if let Some(cell) = ctx.get_data::<RefCell<BridgeState>>() {
                    cell.borrow_mut()
                        .report
                        .mutations
                        .push(DomMutation::SetStyleProperty {
                            node_id: nid,
                            property: prop,
                            value: val,
                        });
                }
                Ok(JsValue::undefined())
            }),
            js_string!("setProperty"),
            2,
        )
        .build();

    ObjectInitializer::new(ctx)
        .property(
            js_string!("__zen_node_id"),
            JsValue::from(node_id as f64),
            Attribute::READONLY,
        )
        .property(js_string!("id"), js_string!(id_val), Attribute::READONLY)
        .property(
            js_string!("tagName"),
            js_string!(tag_val),
            Attribute::READONLY,
        )
        .property(js_string!("style"), style_obj, Attribute::all())
        .accessor(
            js_string!("textContent"),
            Some(get_text),
            Some(set_text),
            Attribute::all(),
        )
        .accessor(
            js_string!("innerHTML"),
            Some(get_inner_html),
            Some(set_inner_html),
            Attribute::all(),
        )
        .accessor(
            js_string!("className"),
            Some(get_class_name),
            Some(set_class_name),
            Attribute::all(),
        )
        .function(
            NativeFunction::from_fn_ptr(js_el_get_attribute),
            js_string!("getAttribute"),
            1,
        )
        .function(
            NativeFunction::from_fn_ptr(js_el_set_attribute),
            js_string!("setAttribute"),
            2,
        )
        .function(
            NativeFunction::from_fn_ptr(js_el_remove_attribute),
            js_string!("removeAttribute"),
            1,
        )
        .build()
}

fn extract_proxy_node_id(this: &JsValue, ctx: &mut Context) -> JsResult<Option<usize>> {
    let Some(obj) = this.as_object() else {
        return Ok(None);
    };
    let val = obj.get(js_string!("__zen_node_id"), ctx)?;
    Ok(val.as_number().map(|n| n as usize))
}

fn js_el_get_attribute(this: &JsValue, args: &[JsValue], ctx: &mut Context) -> JsResult<JsValue> {
    let Some(nid) = extract_proxy_node_id(this, ctx)? else {
        return Ok(JsValue::null());
    };
    let name = args
        .get_or_undefined(0)
        .to_string(ctx)?
        .to_std_string_escaped()
        .to_ascii_lowercase();
    let val = ctx.get_data::<RefCell<BridgeState>>().and_then(|cell| {
        cell.borrow()
            .snapshot
            .elements
            .get(&nid)
            .and_then(|e| e.attrs.get(&name).cloned())
    });
    match val {
        Some(v) => Ok(JsValue::from(js_string!(v))),
        None => Ok(JsValue::null()),
    }
}

fn js_el_set_attribute(this: &JsValue, args: &[JsValue], ctx: &mut Context) -> JsResult<JsValue> {
    let Some(nid) = extract_proxy_node_id(this, ctx)? else {
        return Ok(JsValue::undefined());
    };
    let name = args
        .get_or_undefined(0)
        .to_string(ctx)?
        .to_std_string_escaped()
        .to_ascii_lowercase();
    let value = args
        .get_or_undefined(1)
        .to_string(ctx)?
        .to_std_string_escaped();

    if let Some(cell) = ctx.get_data::<RefCell<BridgeState>>() {
        let mut st = cell.borrow_mut();
        if let Some(el) = st.snapshot.elements.get_mut(&nid) {
            if name == "class" {
                el.classes = value.split_whitespace().map(str::to_string).collect();
            }
            el.attrs.insert(name.clone(), value.clone());
        }
        st.report.mutations.push(DomMutation::SetAttribute {
            node_id: nid,
            name,
            value,
        });
    }
    Ok(JsValue::undefined())
}

fn js_el_remove_attribute(
    this: &JsValue,
    args: &[JsValue],
    ctx: &mut Context,
) -> JsResult<JsValue> {
    let Some(nid) = extract_proxy_node_id(this, ctx)? else {
        return Ok(JsValue::undefined());
    };
    let name = args
        .get_or_undefined(0)
        .to_string(ctx)?
        .to_std_string_escaped()
        .to_ascii_lowercase();

    if let Some(cell) = ctx.get_data::<RefCell<BridgeState>>() {
        let mut st = cell.borrow_mut();
        if let Some(el) = st.snapshot.elements.get_mut(&nid) {
            el.attrs.remove(&name);
            if name == "class" {
                el.classes.clear();
            }
        }
        st.report
            .mutations
            .push(DomMutation::RemoveAttribute { node_id: nid, name });
    }
    Ok(JsValue::undefined())
}

#[cfg(test)]
mod tests {
    use super::*;
    use blitz_dom::DocumentConfig;
    use blitz_html::HtmlDocument;
    use blitz_traits::shell::Viewport;

    fn parse_doc(html: &str) -> HtmlDocument {
        HtmlDocument::from_html(
            html,
            DocumentConfig {
                viewport: Some(Viewport::new(800, 600, 1.0, Default::default())),
                base_url: Some("https://example.com".to_string()),
                ..Default::default()
            },
        )
    }

    #[test]
    fn executes_dom_mutations_and_console_log() {
        let mut doc = parse_doc(
            r#"<!doctype html><html><head><title>Eski</title></head><body>
            <p id="msg">Once</p>
            <div class="box">bos</div>
            <script>
              console.log("merhaba", 42);
              document.title = "Yeni Baslik";
              const p = document.getElementById("msg");
              p.textContent = "Merhaba Rust";
              const box = document.querySelector(".box");
              box.setAttribute("data-ok", "1");
              box.innerHTML = "<span>icerik</span>";
            </script>
            </body></html>"#,
        );

        let scripts = extract_inline_scripts(&doc);
        assert_eq!(scripts.len(), 1);
        let snap = DomSnapshot::from_document(&doc, "https://example.com");
        let report = run_scripts(snap, &scripts);
        assert!(report.errors.is_empty(), "errors: {:?}", report.errors);
        assert_eq!(report.console.len(), 1);
        assert_eq!(report.console[0].message, "merhaba 42");
        assert_eq!(report.final_title.as_deref(), Some("Yeni Baslik"));

        apply_mutations(&mut doc, &report.mutations);
        let after = DomSnapshot::from_document(&doc, "https://example.com");
        assert_eq!(after.title, "Yeni Baslik");
        let p_id = after.get_by_id("msg").unwrap();
        assert_eq!(after.elements[&p_id].text_content, "Merhaba Rust");
        let box_id = after.query_selector(".box").unwrap();
        assert_eq!(
            after.elements[&box_id]
                .attrs
                .get("data-ok")
                .map(String::as_str),
            Some("1")
        );
    }

    #[test]
    fn loop_limit_stops_infinite_loop_safely() {
        let doc = parse_doc("<html><body><script>while (true) {}</script></body></html>");
        let scripts = extract_inline_scripts(&doc);
        let snap = DomSnapshot::from_document(&doc, "https://example.com");
        let report = run_scripts(snap, &scripts);
        assert_eq!(report.scripts_executed, 1);
        assert!(!report.errors.is_empty());
    }
}
