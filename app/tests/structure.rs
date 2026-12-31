//! How the code hangs together, read from the source: what clippy has no lint for.

#![expect(clippy::unwrap_used, reason = "all of it is tests")]

use std::collections::{BTreeMap, BTreeSet, HashSet};
use std::fs;
use std::path::{Path, PathBuf};

use proc_macro2::{TokenStream, TokenTree};
use quote::ToTokens as _;
use syn::{Attribute, ImplItem, Item, Type, Visibility};

/// Modules of the app that need each other, and why they may.
const CYCLES: &[(&[&str], &str)] = &[
    // An event in between would have one listener. Look again if the window gets a module of its own.
    (
        &["actions", "onboarding"],
        "onboarding is told of each key and move, and puts its own window back like any other",
    ),
    (
        &["hyper", "readiness"],
        "the poll in `hyper` starts what `readiness` says may run, and tells it how that went",
    ),
];

/// The crates that others are built on.
const LIBRARIES: &[&str] = &["crates/geometry", "crates/platform", "crates/kit"];

#[test]
fn modules_of_the_app_need_each_other_one_way() {
    let app = Source::read("app/src/main.rs");
    none(&cycle_problems(&app.needs(), CYCLES));
}

#[test]
fn what_a_library_makes_public_is_used_outside_it() {
    let files = rust_files();
    let mut problems = Vec::new();
    for library in LIBRARIES {
        let inside = format!("{library}/src");
        let mut used = HashSet::new();
        for (path, text) in &files {
            if !path.starts_with(&inside) {
                names(tokens(path, text), &mut used);
            }
        }
        let library = Source::read(&format!("{inside}/lib.rs"));
        for (name, file) in library.public_values() {
            if !used.contains(&name) {
                problems.push(format!(
                    "`{name}` ({}) is `pub`, and no other crate uses it. Make it `pub(crate)` or \
                     private, or delete it.",
                    file.display()
                ));
            }
        }
    }
    none(&problems);
}

/// `cargo test --workspace` would leave them out without a word.
#[test]
fn no_test_of_the_app_is_behind_a_feature() {
    none(&Source::read("app/src/main.rs").gated_tests());
}

/// The reason belongs in the comment; the issue is in the commit.
#[test]
fn comments_name_no_issues() {
    let mut problems = Vec::new();
    for (path, text) in rust_files() {
        for (line, text) in (1..).zip(text.lines()) {
            if names_an_issue(text) {
                problems.push(format!("{}:{line} names an issue", path.display()));
            }
        }
    }
    none(&problems);
}

#[track_caller]
fn none(problems: &[String]) {
    assert!(problems.is_empty(), "\n\n{}\n", problems.join("\n"));
}

fn workspace() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("..")
}

/// Every source file, from the workspace's folder.
fn rust_files() -> Vec<(PathBuf, String)> {
    fn add(folder: &Path, files: &mut Vec<(PathBuf, String)>) {
        let root = workspace();
        for entry in fs::read_dir(root.join(folder)).unwrap() {
            let entry = entry.unwrap();
            let path = folder.join(entry.file_name());
            if entry.file_type().unwrap().is_dir() {
                add(&path, files);
            } else if path.extension().is_some_and(|it| it == "rs") {
                let text = fs::read_to_string(root.join(&path)).unwrap();
                files.push((path, text));
            }
        }
    }
    let mut files = Vec::new();
    add(Path::new("app"), &mut files);
    add(Path::new("crates"), &mut files);
    files
}

fn tokens(path: &Path, text: &str) -> TokenStream {
    text.parse()
        .unwrap_or_else(|err| panic!("{}: {err}", path.display()))
}

/// Every name in it, also in macros.
fn names(tokens: TokenStream, into: &mut HashSet<String>) {
    for token in tokens {
        match token {
            TokenTree::Ident(name) => {
                into.insert(name.to_string());
            }
            TokenTree::Group(group) => names(group.stream(), into),
            TokenTree::Punct(_) | TokenTree::Literal(_) => {}
        }
    }
}

/// `x` and `y` of each `crate::x` and `crate::{x, y::z}`, also in macros.
fn crate_paths(tokens: TokenStream, into: &mut BTreeSet<String>) {
    let tokens: Vec<TokenTree> = tokens.into_iter().collect();
    let is = |at: usize, c: char| matches!(tokens.get(at), Some(TokenTree::Punct(p)) if p.as_char() == c);
    for (at, token) in tokens.iter().enumerate() {
        match token {
            TokenTree::Ident(name) if name == "crate" && is(at + 1, ':') && is(at + 2, ':') => {
                match tokens.get(at + 3) {
                    Some(TokenTree::Ident(module)) => {
                        into.insert(module.to_string());
                    }
                    Some(TokenTree::Group(list)) => {
                        let mut first = true;
                        for token in list.stream() {
                            match token {
                                TokenTree::Ident(module) if first => {
                                    into.insert(module.to_string());
                                    first = false;
                                }
                                TokenTree::Punct(p) if p.as_char() == ',' => first = true,
                                _ => {}
                            }
                        }
                    }
                    _ => {}
                }
            }
            TokenTree::Group(group) => crate_paths(group.stream(), into),
            _ => {}
        }
    }
}

/// Issues are `HELM-` and a number, whatever the app is called by now.
fn names_an_issue(line: &str) -> bool {
    line.split("HELM-")
        .skip(1)
        .any(|rest| rest.starts_with(|c: char| c.is_ascii_digit()))
}

/// The modules that can be reached from each, itself only if it is in a cycle.
fn reached(needs: &BTreeMap<String, BTreeSet<String>>, from: &str) -> BTreeSet<String> {
    let mut reached = BTreeSet::new();
    let mut next = vec![from];
    while let Some(module) = next.pop() {
        for needed in needs.get(module).into_iter().flatten() {
            if reached.insert(needed.clone()) {
                next.push(needed);
            }
        }
    }
    reached
}

fn cycle_problems(
    needs: &BTreeMap<String, BTreeSet<String>>,
    allowed: &[(&[&str], &str)],
) -> Vec<String> {
    let mut cycles = BTreeSet::new();
    for module in needs.keys() {
        let there = reached(needs, module);
        if there.contains(module) {
            let back = |other: &String| reached(needs, other).contains(module);
            cycles.insert(there.into_iter().filter(back).collect::<Vec<_>>());
        }
    }
    let is_allowed = |cycle: &Vec<String>| allowed.iter().any(|(modules, _)| cycle == modules);
    let mut problems: Vec<String> = cycles
        .iter()
        .filter(|cycle| !is_allowed(cycle))
        .map(|cycle| {
            format!(
                "These need each other: {}. Move what they share to the one below, or to a module \
                 of its own.",
                cycle.join(", ")
            )
        })
        .collect();
    for (modules, _) in allowed {
        if !cycles.iter().any(|cycle| cycle == modules) {
            problems.push(format!(
                "CYCLES in app/tests/structure.rs allows {}, which isn't one any more. Remove it.",
                modules.join(", ")
            ));
        }
    }
    problems
}

/// One crate's items.
#[derive(Default)]
struct Source {
    items: Vec<Found>,
}

struct Found {
    item: Item,
    file: PathBuf,
    /// The module of the crate's root that it is in. `None`: the root itself.
    module: Option<String>,
    /// Another crate can name what is in its module.
    public: bool,
    test: bool,
    /// Not there without some feature, even in a test.
    gated: bool,
}

impl Source {
    /// Follows `mod` lines from the crate's root file, given from the workspace's folder.
    fn read(root: &str) -> Self {
        let root = Path::new(root);
        let text = fs::read_to_string(workspace().join(root)).unwrap();
        Self::parse(&text, root)
    }

    fn parse(text: &str, root: &Path) -> Self {
        let mut source = Self::default();
        let items = syn::parse_file(text).unwrap().items;
        let top = Place {
            file: root.to_owned(),
            folder: root.parent().unwrap().to_owned(),
            module: None,
            public: true,
            test: false,
            gated: false,
        };
        source.add(items, &top);
        source
    }

    fn add(&mut self, items: Vec<Item>, place: &Place) {
        for item in items {
            let attrs = attributes(&item);
            let test = place.test || attrs.iter().any(is_test);
            let gated = place.gated || attrs.iter().any(is_gated);
            let Item::Mod(module) = item else {
                self.items.push(Found {
                    item,
                    file: place.file.clone(),
                    module: place.module.clone(),
                    public: place.public,
                    test,
                    gated,
                });
                continue;
            };
            let name = module.ident.to_string();
            let folder = place.folder.join(&name);
            let mut inner = Place {
                file: place.file.clone(),
                module: place.module.clone().or(Some(name)),
                public: place.public && is_public(&module.vis),
                test,
                gated,
                folder,
            };
            let items = if let Some((_, items)) = module.content {
                items
            } else {
                inner.file = inner.folder.with_extension("rs");
                let text = fs::read_to_string(workspace().join(&inner.file))
                    .unwrap_or_else(|err| panic!("{}: {err}", inner.file.display()));
                syn::parse_file(&text).unwrap().items
            };
            self.add(items, &inner);
        }
    }

    /// Which modules of the crate's root each of them uses, apart from in tests.
    fn needs(&self) -> BTreeMap<String, BTreeSet<String>> {
        let mut needs: BTreeMap<String, BTreeSet<String>> = BTreeMap::new();
        for found in self.items.iter().filter(|found| !found.test) {
            if let Some(module) = &found.module {
                let needs = needs.entry(module.clone()).or_default();
                crate_paths(found.item.to_token_stream(), needs);
            }
        }
        let modules: Vec<String> = needs.keys().cloned().collect();
        for (module, needs) in &mut needs {
            needs.retain(|needed| needed != module && modules.contains(needed));
        }
        needs
    }

    /// The functions, methods and constants that another crate can use. Not types: a signature may
    /// need one that nobody names.
    fn public_values(&self) -> Vec<(String, &Path)> {
        let mut exported = HashSet::new();
        for Found { item, public, .. } in &self.items {
            if let Item::Use(item) = item
                && *public
                && is_public(&item.vis)
            {
                names(item.tree.to_token_stream(), &mut exported);
            }
        }
        let named_here = |of: &syn::Ident, file: &Path| {
            self.items.iter().any(|found| {
                let (Item::Struct(syn::ItemStruct { ident, vis, .. })
                | Item::Enum(syn::ItemEnum { ident, vis, .. })) = &found.item
                else {
                    return false;
                };
                found.public && found.file == file && is_public(vis) && ident == of
            })
        };
        let mut values = Vec::new();
        for found in self.items.iter().filter(|found| !found.test) {
            let mut add = |name: &syn::Ident| values.push((name.to_string(), &*found.file));
            let reachable =
                |name: &syn::Ident| found.public || exported.contains(&name.to_string());
            match &found.item {
                Item::Fn(f) if is_public(&f.vis) && reachable(&f.sig.ident) => add(&f.sig.ident),
                Item::Const(it) if is_public(&it.vis) && reachable(&it.ident) => add(&it.ident),
                Item::Impl(it) if it.trait_.is_none() => {
                    let Type::Path(of) = &*it.self_ty else {
                        continue;
                    };
                    let of = &of.path.segments.last().unwrap().ident;
                    if !exported.contains(&of.to_string()) && !named_here(of, &found.file) {
                        continue;
                    }
                    for item in &it.items {
                        match item {
                            ImplItem::Fn(f)
                                if is_public(&f.vis) && !f.attrs.iter().any(is_test) =>
                            {
                                add(&f.sig.ident);
                            }
                            ImplItem::Const(it) if is_public(&it.vis) => add(&it.ident),
                            _ => {}
                        }
                    }
                }
                _ => {}
            }
        }
        values
    }

    fn gated_tests(&self) -> Vec<String> {
        let gated = self.items.iter().filter(|found| found.gated);
        gated
            .filter_map(|Found { item, file, .. }| match item {
                Item::Fn(f) if f.attrs.iter().any(is_test_function) => Some(format!(
                    "`{}` ({}) only runs with a feature on. Put what it needs behind \
                     `any(test, feature = …)` instead.",
                    f.sig.ident,
                    file.display()
                )),
                _ => None,
            })
            .collect()
    }
}

/// Where items are read from: as in [`Found`].
struct Place {
    file: PathBuf,
    /// Where the file's own modules are.
    folder: PathBuf,
    module: Option<String>,
    public: bool,
    test: bool,
    gated: bool,
}

fn attributes(item: &Item) -> &[Attribute] {
    match item {
        Item::Const(it) => &it.attrs,
        Item::Enum(it) => &it.attrs,
        Item::Fn(it) => &it.attrs,
        Item::Impl(it) => &it.attrs,
        Item::Macro(it) => &it.attrs,
        Item::Mod(it) => &it.attrs,
        Item::Static(it) => &it.attrs,
        Item::Struct(it) => &it.attrs,
        Item::Trait(it) => &it.attrs,
        Item::Type(it) => &it.attrs,
        Item::Use(it) => &it.attrs,
        _ => &[],
    }
}

fn is_public(vis: &Visibility) -> bool {
    matches!(vis, Visibility::Public(_))
}

/// What is in `#[cfg(…)]`, without spaces.
fn condition(attr: &Attribute) -> Option<String> {
    let list = attr.meta.require_list().ok()?;
    let text = || list.tokens.to_string().replace(' ', "");
    attr.path().is_ident("cfg").then(text)
}

/// Only there in tests, or one itself.
fn is_test(attr: &Attribute) -> bool {
    is_test_function(attr)
        || condition(attr).is_some_and(|it| it == "test" || it.starts_with("all(test,"))
}

/// `#[test]` or `#[gpui_kit::test]`.
fn is_test_function(attr: &Attribute) -> bool {
    let last = attr.path().segments.last();
    last.is_some_and(|last| last.ident == "test")
}

fn is_gated(attr: &Attribute) -> bool {
    condition(attr).is_some_and(|it| it.contains("feature=") && !it.starts_with("any(test,"))
}

fn crate_of(text: &str) -> Source {
    Source::parse(text, Path::new("a/src/lib.rs"))
}

#[test]
fn a_cycle_is_found_through_other_modules_and_macros() {
    let source = crate_of(
        "mod a { use crate::{b::X, d}; }
         mod b { fn f() { log!(\"{}\", crate::c::Y); } }
         mod c { mod inner { use crate::a; } }
         mod d { #[cfg(test)] mod tests { use crate::a; } }",
    );
    let abc: &[&str] = &["a", "b", "c"];
    assert_eq!(cycle_problems(&source.needs(), &[]).len(), 1);
    assert!(cycle_problems(&source.needs(), &[(abc, "")]).is_empty());
    // One that is no more.
    let gone: &[&str] = &["a", "d"];
    assert_eq!(
        cycle_problems(&source.needs(), &[(abc, ""), (gone, "")]).len(),
        1
    );
}

#[test]
fn only_what_others_can_reach_has_to_be_used() {
    let source = crate_of(
        "mod private { pub fn hidden() {} pub fn shown() {} pub struct T; pub struct U;
             impl T { pub fn method(&self) {} fn own(&self) {} } impl U { pub fn no(&self) {} } }
         pub use private::{T, shown};
         pub mod open { pub const C: u8 = 0; pub(crate) fn no() {} fn own() {} }",
    );
    let values = source.public_values();
    let names: Vec<&str> = values.iter().map(|(name, _)| &**name).collect();
    assert_eq!(names, ["shown", "method", "C"]);
}

#[test]
fn a_test_behind_a_feature_is_found() {
    let source = crate_of(
        "#[cfg(all(test, feature = \"x\"))] mod a { #[test] fn one() {} }
         #[cfg(feature = \"x\")] mod b { #[cfg(test)] mod tests { #[gpui_kit::test] fn two() {} } }
         #[cfg(any(test, feature = \"x\"))] mod c { #[test] fn fine() {} }
         #[cfg(test)] mod d { #[test] fn fine() {} }",
    );
    assert_eq!(source.gated_tests().len(), 2);
}

#[test]
fn an_issue_is_a_number() {
    assert!(names_an_issue(concat!("// See HELM", "-12.")));
    assert!(!names_an_issue("/// `HELM-` and a number."));
}
