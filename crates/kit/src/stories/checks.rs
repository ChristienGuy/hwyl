//! Every component has a page that shows all of it, and every control is tested.
//!
//! These read the source, so a component nobody wrote a page for still fails.
//! They can't tell a good story from a lazy one.

use std::{
    collections::{HashMap, HashSet},
    fs,
    path::{Path, PathBuf},
};

use syn::{
    Attribute, Expr, ImplItem, Item, Lit, Token, Type, Visibility,
    parse::Parser as _,
    punctuated::Punctuated,
    visit::{self, Visit},
};

use super::{Page, pages};
use crate::{Mode, control_tests::CONTROLS};

/// Public elements with no page of their own: the page that covers each, and
/// why it is only a part.
const PARTS: &[(&str, &str, &str)] = &[
    (
        "Trigger",
        "Tooltip",
        "`with_tooltip` returns it, and it draws only the element it is given",
    ),
    (
        "Icon",
        "Button",
        "it is what `Button::icon` draws, and has no name of its own",
    ),
];

const PAGES: &str = "`pages()` in crates/kit/src/stories.rs";
const THIS_FILE: &str = "crates/kit/src/stories/checks.rs";

#[test]
fn every_component_has_a_full_page() {
    let kit = Source::read("crates/kit/src/lib.rs");
    none(page_problems(&kit, &pages(), PARTS));
}

#[test]
fn every_control_is_tested() {
    let kit = Source::read("crates/kit/src/lib.rs");
    let tested: Vec<&str> = CONTROLS.iter().map(|(name, ..)| *name).collect();
    none(untested_controls(&kit, &tested));
}

#[test]
fn components_live_in_the_kit() {
    none(stray_components(&Source::read("app/src/main.rs")));
}

#[test]
fn every_story_has_its_pictures() {
    let folder = Path::new(env!("CARGO_MANIFEST_DIR")).join("screenshots");
    let mut problems = Vec::new();
    for page in pages() {
        for story in page.stories() {
            for mode in [Mode::Light, Mode::Dark] {
                let picture = page.picture(story, mode);
                if !folder.join(&picture).exists() {
                    problems.push(format!(
                        "crates/kit/screenshots/{picture} is missing. Run `just stories-accept`, \
                         then look at it."
                    ));
                }
            }
        }
    }
    none(problems);
}

#[track_caller]
fn none(problems: Vec<String>) {
    assert!(problems.is_empty(), "\n\n{}\n", problems.join("\n"));
}

fn page_problems(kit: &Source, pages: &[Page], parts: &[(&str, &str, &str)]) -> Vec<String> {
    let mut problems = Vec::new();
    let components = kit.components();
    let used = kit.used_on_pages();
    let pages: HashMap<&str, &Page> = pages
        .iter()
        .filter(|page| page.group() == "Components")
        .map(|page| (page.name(), page))
        .collect();

    for component in components.iter().filter(|c| c.public) {
        let Component { name, file, .. } = component;
        if parts.iter().any(|(part, ..)| part == name) {
            continue;
        }
        let stories = file.with_extension("").join("stories.rs");
        let stories = stories.display();
        let Some(page) = pages.get(name.as_str()) else {
            problems.push(format!(
                "{name} ({}) has no page. Write one named \"{name}\" in {stories} and list it \
                 under Components in {PAGES}. If it is only a part of another component, add it \
                 to PARTS in {THIS_FILE} with the reason.",
                file.display()
            ));
            continue;
        };
        if page.stories().is_empty() {
            problems.push(format!(
                "{name}'s page has no stories. Add them in {stories}."
            ));
        }
        if page.not_for.is_empty() {
            problems.push(format!(
                "{name}'s page doesn't say when to use something else. Add \
                 `.not_for(\"a case\", \"what to use instead\")` in {stories}."
            ));
        }
        for (_, instead) in &page.not_for {
            let is_name = instead.starts_with(char::is_uppercase)
                && instead.chars().all(char::is_alphanumeric);
            if is_name && !pages.contains_key(instead) {
                problems.push(format!(
                    "{name}'s page says to use {instead} instead, which has no page. Change it in \
                     {stories}."
                ));
            }
        }
        for option in &component.options {
            let shown = used
                .get(name.as_str())
                .is_some_and(|used| used.contains(&(name.clone(), option.clone())));
            if !shown {
                problems.push(format!(
                    "`{name}::{option}` is in none of {name}'s stories. Use it in {stories}, \
                     chained straight onto the constructor."
                ));
            }
        }
        for (of, value) in &component.values {
            let shown = used
                .get(name.as_str())
                .is_some_and(|used| used.contains(&(of.clone(), value.clone())));
            if !shown {
                problems.push(format!(
                    "`{of}::{value}` is in none of {name}'s stories. Use it in {stories}."
                ));
            }
        }
        if component.interactive && !page.stories().iter().any(|s| s.name() == "States") {
            problems.push(format!(
                "{name} is interactive but shows no states. Add `.child(States::new(…))` in \
                 {stories}."
            ));
        }
    }

    let public = |name: &str| components.iter().any(|c| c.public && c.name == name);
    for name in pages.keys().filter(|name| !public(name)) {
        problems.push(format!(
            "The page \"{name}\" has no component of that name. Rename it, or move it out of \
             Components in {PAGES}."
        ));
    }
    for (part, whole, _) in parts {
        if !public(part) || !pages.contains_key(whole) {
            problems.push(format!(
                "PARTS in {THIS_FILE} says {part} is part of {whole}, and one of them is gone."
            ));
        }
    }
    for (name, file) in kit.element_functions() {
        problems.push(format!(
            "`{name}` ({}) is a public function that returns an element. Make it a component: a \
             struct with `#[derive(IntoElement)]` and `RenderOnce`.",
            file.display()
        ));
    }
    problems.sort();
    problems
}

fn untested_controls(kit: &Source, tested: &[&str]) -> Vec<String> {
    kit.components()
        .into_iter()
        .filter(|c| c.public && c.interactive && !tested.contains(&c.name.as_str()))
        .map(|Component { name, .. }| {
            format!(
                "{name} is interactive but its focus ring and screen-reader name are untested. \
                 Add it to CONTROLS in crates/kit/src/control_tests.rs."
            )
        })
        .collect()
}

fn stray_components(app: &Source) -> Vec<String> {
    app.components()
        .into_iter()
        .filter(|c| !c.is_view)
        .map(|Component { name, file, .. }| {
            format!(
                "{name} ({}) is a component outside the kit. Move it to crates/kit and give it a \
                 page, or draw it in the view that needs it.",
                file.display()
            )
        })
        .collect()
}

/// One crate's items, apart from its tests.
#[derive(Default)]
struct Source {
    items: Vec<(PathBuf, Item)>,
}

struct Component {
    name: String,
    file: PathBuf,
    public: bool,
    /// Implements `Render`: it keeps its own state, as a text field would.
    is_view: bool,
    /// Has an `on_*` option, or takes GPUI's own handlers.
    interactive: bool,
    /// Constructors and builder methods, and `child` if it takes children.
    options: Vec<String>,
    /// `ButtonSize::Small`: each value of the public enums its options take,
    /// apart from the default.
    values: Vec<(String, String)>,
}

impl Source {
    /// Follows `mod` lines from the crate's root file, given from the
    /// workspace's folder.
    fn read(root: &str) -> Self {
        let root = Path::new(root);
        let mut source = Self::default();
        source.add_file(root, root.parent().unwrap());
        source
    }

    /// `folder` is where the file's own modules are.
    fn add_file(&mut self, file: &Path, folder: &Path) {
        let workspace = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
        let text = fs::read_to_string(workspace.join(file))
            .unwrap_or_else(|err| panic!("{}: {err}", file.display()));
        self.add_text(&text, file, folder);
    }

    fn add_text(&mut self, text: &str, file: &Path, folder: &Path) {
        let parsed =
            syn::parse_file(text).unwrap_or_else(|err| panic!("{}: {err}", file.display()));
        self.add_items(parsed.items, file, folder);
    }

    fn add_items(&mut self, items: Vec<Item>, file: &Path, folder: &Path) {
        for item in items {
            let Item::Mod(module) = item else {
                self.items.push((file.into(), item));
                continue;
            };
            if is_test(&module.attrs) {
                continue;
            }
            let inner = folder.join(module.ident.to_string());
            match module.content {
                Some((_, items)) => self.add_items(items, file, &inner),
                None => self.add_file(&inner.with_extension("rs"), &inner),
            }
        }
    }

    /// Every struct or enum that is an element or a view.
    fn components(&self) -> Vec<Component> {
        let enums = self.public_enums();
        let mut elements = HashSet::new();
        let mut views = HashSet::new();
        let mut interactive = HashSet::new();
        let mut options: HashMap<String, Vec<String>> = HashMap::new();
        let mut values: HashMap<String, Vec<(String, String)>> = HashMap::new();
        for (_, item) in &self.items {
            let Item::Impl(item) = item else { continue };
            let Some(name) = type_name(&item.self_ty) else {
                continue;
            };
            let Some((_, of, _)) = &item.trait_ else {
                if is_test(&item.attrs) {
                    continue;
                }
                for item in &item.items {
                    let ImplItem::Fn(f) = item else { continue };
                    if !is_public(&f.vis) || is_test(&f.attrs) {
                        continue;
                    }
                    let option = f.sig.ident.to_string();
                    if option.starts_with("on_") {
                        interactive.insert(name.clone());
                    }
                    options.entry(name.clone()).or_default().push(option);
                    let mut taken = Names::default();
                    f.sig.inputs.iter().for_each(|arg| taken.visit_fn_arg(arg));
                    for (of, variants) in enums.iter().filter(|(of, _)| taken.0.contains(*of)) {
                        let all = variants.iter().map(|v| (of.clone(), v.clone()));
                        values.entry(name.clone()).or_default().extend(all);
                    }
                }
                continue;
            };
            match last(of).as_str() {
                "IntoElement" | "RenderOnce" | "Element" => {
                    elements.insert(name);
                }
                "Render" => {
                    views.insert(name);
                }
                "InteractiveElement" | "StatefulInteractiveElement" => {
                    interactive.insert(name);
                }
                "ParentElement" => options.entry(name).or_default().push("child".into()),
                _ => {}
            }
        }
        let mut components = Vec::new();
        for (file, item) in &self.items {
            let (name, vis, attrs) = match item {
                Item::Struct(item) => (&item.ident, &item.vis, &item.attrs),
                Item::Enum(item) => (&item.ident, &item.vis, &item.attrs),
                _ => continue,
            };
            let name = name.to_string();
            let is_element = elements.contains(&name) || derives(attrs, "IntoElement");
            if is_element || views.contains(&name) {
                components.push(Component {
                    is_view: !is_element,
                    interactive: interactive.contains(&name),
                    values: values.remove(&name).unwrap_or_default(),
                    options: options.remove(&name).unwrap_or_default(),
                    name,
                    file: file.clone(),
                    public: is_public(vis),
                });
            }
        }
        components
    }

    /// Each public enum's values, apart from its default.
    fn public_enums(&self) -> HashMap<String, Vec<String>> {
        let enums = self.items.iter().filter_map(|(_, item)| match item {
            Item::Enum(item) if is_public(&item.vis) => Some(item),
            _ => None,
        });
        enums
            .map(|item| {
                let values = item
                    .variants
                    .iter()
                    .filter(|v| !v.attrs.iter().any(|a| a.path().is_ident("default")))
                    .map(|v| v.ident.to_string())
                    .collect();
                (item.ident.to_string(), values)
            })
            .collect()
    }

    /// Public functions that return an element, which have no name to look up a
    /// page by.
    fn element_functions(&self) -> Vec<(String, &Path)> {
        let functions = self.items.iter().filter_map(|(file, item)| match item {
            Item::Fn(f) if is_public(&f.vis) => Some((f, file.as_path())),
            _ => None,
        });
        functions
            .filter(|(f, _)| match &f.sig.output {
                syn::ReturnType::Type(_, returned) => match &**returned {
                    Type::ImplTrait(it) => it.bounds.iter().any(|bound| {
                        matches!(bound, syn::TypeParamBound::Trait(of)
                            if last(&of.path) == "IntoElement")
                    }),
                    returned => type_name(returned)
                        .is_some_and(|name| ["AnyElement", "Div", "Stateful"].contains(&&*name)),
                },
                syn::ReturnType::Default => false,
            })
            .map(|(f, file)| (f.sig.ident.to_string(), file))
            .collect()
    }

    /// What each page uses, by its name: in the function that makes the page,
    /// and in the helpers beside it that make none.
    fn used_on_pages(&self) -> HashMap<String, HashSet<(String, String)>> {
        let mut files: HashMap<&Path, Vec<Used>> = HashMap::new();
        for (file, item) in &self.items {
            let mut used = Used::default();
            used.visit_item(item);
            files.entry(file).or_default().push(used);
        }
        let mut used: HashMap<String, HashSet<_>> = HashMap::new();
        for items in files.into_values() {
            let (makers, helpers): (Vec<_>, Vec<_>) =
                items.into_iter().partition(|item| !item.pages.is_empty());
            let shared: HashSet<_> = helpers.into_iter().flat_map(|item| item.options).collect();
            for maker in makers {
                for page in maker.pages {
                    let used = used.entry(page).or_default();
                    used.extend(maker.options.iter().chain(&shared).cloned());
                }
            }
        }
        used
    }
}

/// Every name in a type: `Option<ButtonSize>` → `Option`, `ButtonSize`.
#[derive(Default)]
struct Names(HashSet<String>);

impl<'ast> Visit<'ast> for Names {
    fn visit_path_segment(&mut self, segment: &'ast syn::PathSegment) {
        self.0.insert(segment.ident.to_string());
        visit::visit_path_segment(self, segment);
    }
}

/// Pages made, and each `Type::constructor` and the methods chained onto it.
#[derive(Default)]
struct Used {
    pages: Vec<String>,
    options: HashSet<(String, String)>,
}

impl<'ast> Visit<'ast> for Used {
    fn visit_expr_call(&mut self, call: &'ast syn::ExprCall) {
        if made(&call.func).is_some_and(|(of, f)| of == "Page" && f == "new")
            && let Some(Expr::Lit(name)) = call.args.first()
            && let Lit::Str(name) = &name.lit
        {
            self.pages.push(name.value());
        }
        visit::visit_expr_call(self, call);
    }

    fn visit_expr_path(&mut self, path: &'ast syn::ExprPath) {
        self.options.extend(path_ends(&path.path));
        visit::visit_expr_path(self, path);
    }

    fn visit_expr_method_call(&mut self, call: &'ast syn::ExprMethodCall) {
        let mut root = &*call.receiver;
        while let Expr::MethodCall(inner) = root {
            root = &inner.receiver;
        }
        if let Expr::Call(root) = root
            && let Some((of, _)) = made(&root.func)
        {
            let method = match call.method.to_string().as_str() {
                "children" => "child".into(),
                method => method.into(),
            };
            self.options.insert((of, method));
        }
        visit::visit_expr_method_call(self, call);
    }

    /// `example!` holds expressions, the first perhaps behind `|window, cx|`,
    /// and `vec!` can be a list of children inside one.
    fn visit_macro(&mut self, call: &'ast syn::Macro) {
        let list = Punctuated::<Expr, Token![,]>::parse_terminated.parse2(call.tokens.clone());
        let elements = match last(&call.path).as_str() {
            "example" => list.expect("example! holds elements separated by commas"),
            // `vec![x; 3]` is no list.
            "vec" => list.unwrap_or_default(),
            _ => return,
        };
        for element in &elements {
            // The borrow ends with this call, unlike the visitor's own.
            let mut inner = Used::default();
            inner.visit_expr(element);
            self.options.extend(inner.options);
        }
    }
}

/// `Button::primary` → `("Button", "primary")`.
fn made(function: &Expr) -> Option<(String, String)> {
    match function {
        Expr::Path(path) => path_ends(&path.path),
        _ => None,
    }
}

fn path_ends(path: &syn::Path) -> Option<(String, String)> {
    let mut names = path.segments.iter().rev().map(|s| s.ident.to_string());
    let last = names.next()?;
    Some((names.next()?, last))
}

fn last(path: &syn::Path) -> String {
    path.segments
        .last()
        .map(|s| s.ident.to_string())
        .unwrap_or_default()
}

fn type_name(ty: &Type) -> Option<String> {
    match ty {
        Type::Path(path) => Some(last(&path.path)),
        _ => None,
    }
}

fn is_public(vis: &Visibility) -> bool {
    matches!(vis, Visibility::Public(_))
}

fn derives(attrs: &[Attribute], name: &str) -> bool {
    attrs.iter().any(|attr| {
        let mut found = false;
        if attr.path().is_ident("derive") {
            let _ = attr.parse_nested_meta(|derive| {
                found |= last(&derive.path) == name;
                Ok(())
            });
        }
        found
    })
}

/// `#[cfg(test)]`, on its own or inside `all(…)`.
fn is_test(attrs: &[Attribute]) -> bool {
    attrs.iter().any(|attr| {
        let mut found = false;
        if attr.path().is_ident("cfg") {
            let _ = attr.parse_nested_meta(|cfg| {
                found |= cfg.path.is_ident("test");
                if cfg.path.is_ident("all") {
                    cfg.parse_nested_meta(|cfg| {
                        found |= cfg.path.is_ident("test");
                        // `feature = "…"`
                        if cfg.input.peek(Token![=]) {
                            cfg.value()?.parse::<Lit>()?;
                        }
                        Ok(())
                    })?;
                }
                Ok(())
            });
        }
        found
    })
}

#[cfg(test)]
mod tests {
    use gpui_kit::{IntoElement as _, div};

    use super::*;
    use crate::stories::Story;

    const SLIDER: &str = "
        #[derive(Clone, IntoElement)]
        pub struct Slider;
        impl Slider {
            pub fn new() -> Self { Self }
            pub fn max(self, to: f32) -> Self { self }
            pub fn on_change(self) -> Self { self }
            fn hidden(self) -> Self { self }
        }
        impl ParentElement for Slider {}
    ";
    const FULL_PAGE: &str = r#"
        fn page() -> Page {
            Page::new("Slider", "").child(Story::new("One", example! { |window, cx|
                div().child(Slider::new().max(1.).on_change()),
                Slider::new().children([1, 2]),
            }))
        }
    "#;

    fn source(files: &[(&str, &str)]) -> Source {
        let mut source = Source::default();
        for (file, text) in files {
            source.add_text(text, Path::new(file), Path::new(""));
        }
        source
    }

    fn page(name: &'static str, stories: &[&'static str]) -> Page {
        let page = Page {
            group: "Components",
            ..Page::new(name, "").not_for("a case", "some words")
        };
        stories.iter().fold(page, |page, story| {
            page.child(Story::drawn(story, |_, _| div().into_any_element()))
        })
    }

    #[track_caller]
    fn assert_problems(problems: Vec<String>, expected: &[&str]) {
        assert_eq!(problems.len(), expected.len(), "{problems:#?}");
        for (problem, expected) in problems.iter().zip(expected) {
            assert!(problem.contains(expected), "{problem}\nlacks {expected}");
        }
    }

    #[test]
    fn a_full_page_passes() {
        let kit = source(&[("slider.rs", SLIDER), ("slider/stories.rs", FULL_PAGE)]);
        let pages = [page("Slider", &["One", "States"])];
        assert_problems(page_problems(&kit, &pages, &[]), &[]);
    }

    #[test]
    fn a_component_needs_a_page() {
        let kit = source(&[("slider.rs", SLIDER)]);
        let problems = page_problems(&kit, &[], &[]);
        assert_problems(problems, &["Slider (slider.rs) has no page"]);
    }

    #[test]
    fn options_shown_elsewhere_do_not_count() {
        let own = r#"fn page() { Page::new("Slider", "").child(Slider::new().max(1.)) }"#;
        // Its own handler, another component's, and one on another page.
        let other = r#"fn page() { Page::new("Other", "").child(Slider::new().on_change()) }"#;
        let own = own.replace("max(1.)", "max(1.).child(Other::new().on_change())");
        let kit = source(&[
            ("slider.rs", SLIDER),
            ("slider/stories.rs", &own),
            ("other/stories.rs", other),
        ]);
        let pages = [page("Slider", &["States"])];
        assert_problems(
            page_problems(&kit, &pages, &[]),
            &["`Slider::on_change` is in none"],
        );
    }

    #[test]
    fn each_page_shows_its_own() {
        // Two pages in one file, and a helper either may call.
        let pages_file = r#"
            fn a() { Page::new("A", "").child(A::new()) }
            fn b() { Page::new("B", "").child(B::new().child(A::wide())) }
            fn row() { A::tall() }
        "#;
        let kit = source(&[
            (
                "a.rs",
                "#[derive(IntoElement)] pub struct A; #[derive(IntoElement)] pub struct B; \
                 impl A { pub fn new() {} pub fn wide() {} pub fn tall() {} } \
                 impl B { pub fn new() {} } impl ParentElement for B {}",
            ),
            ("a/stories.rs", pages_file),
        ]);
        let pages = [page("A", &["One"]), page("B", &["One"])];
        assert_problems(
            page_problems(&kit, &pages, &[]),
            &["`A::wide` is in none of A's"],
        );
    }

    #[test]
    fn every_value_of_an_option_is_shown() {
        let kit = source(&[
            (
                "dot.rs",
                "pub enum Size { #[default] Medium, Small, Large } enum Hidden { One } \
                 #[derive(IntoElement)] pub struct Dot; impl Dot { \
                 pub fn new() {} pub fn size(self, size: impl Into<Size>) {} \
                 fn hide(self, how: Hidden) {} }",
            ),
            (
                "dot/stories.rs",
                r#"fn page() { Page::new("Dot", "").child(example! {
                    div().children(vec![Dot::new().size(Size::Small)]),
                }) }"#,
            ),
        ]);
        assert_problems(
            page_problems(&kit, &[page("Dot", &["One"])], &[]),
            &["`Size::Large` is in none of Dot's stories"],
        );
    }

    #[test]
    fn views_and_wrappers_are_components() {
        let kit = source(&[(
            "field.rs",
            "pub struct Field; impl Render for Field {} impl Field { pub fn on_change() {} } \
             pub struct Area; impl Element for Area {} impl InteractiveElement for Area {}",
        )]);
        assert_problems(
            page_problems(&kit, &[], &[]),
            &[
                "Area (field.rs) has no page",
                "Field (field.rs) has no page",
            ],
        );
        assert_problems(
            untested_controls(&kit, &[]),
            &["Field is interactive", "Area is interactive"],
        );
    }

    #[test]
    fn interactive_components_need_states() {
        let kit = source(&[("slider.rs", SLIDER), ("slider/stories.rs", FULL_PAGE)]);
        let pages = [page("Slider", &["One"])];
        assert_problems(page_problems(&kit, &pages, &[]), &["shows no states"]);
    }

    #[test]
    fn interactive_components_need_control_tests() {
        let kit = source(&[
            ("slider.rs", SLIDER),
            ("dot.rs", "pub struct Dot; impl RenderOnce for Dot {}"),
        ]);
        assert_problems(untested_controls(&kit, &["Slider"]), &[]);
        assert_problems(untested_controls(&kit, &[]), &["Slider is interactive"]);
    }

    #[test]
    fn empty_and_leftover_pages_fail() {
        let kit = source(&[("dot.rs", "pub struct Dot; impl RenderOnce for Dot {}")]);
        let pages = [page("Dot", &[]), page("Gone", &["One"])];
        assert_problems(
            page_problems(&kit, &pages, &[]),
            &["Dot's page has no stories", "\"Gone\" has no component"],
        );
    }

    #[test]
    fn pages_name_an_alternative_that_exists() {
        let kit = source(&[("dot.rs", "pub struct Dot; impl RenderOnce for Dot {}")]);
        let silent = Page {
            not_for: Vec::new(),
            ..page("Dot", &["One"])
        };
        assert_problems(
            page_problems(&kit, &[silent], &[]),
            &["doesn't say when to use something else"],
        );
        let gone = page("Dot", &["One"]).not_for("a case", "Gone");
        assert_problems(page_problems(&kit, &[gone], &[]), &["to use Gone instead"]);
        let words = page("Dot", &["One"]).not_for("a case", "GPUI's own");
        assert_problems(page_problems(&kit, &[words], &[]), &[]);
    }

    #[test]
    fn parts_are_excused_until_they_go() {
        let kit = source(&[(
            "a.rs",
            "pub struct Part; impl gpui_kit::Element for Part {}",
        )]);
        assert_problems(page_problems(&kit, &[], &[]), &["Part (a.rs) has no page"]);
        let whole = source(&[(
            "a.rs",
            "#[derive(gpui_kit::IntoElement)] pub struct Whole; pub struct Part; \
             impl gpui_kit::Element for Part {}",
        )]);
        let pages = [page("Whole", &["One"])];
        let parts = [("Part", "Whole", "")];
        assert_problems(page_problems(&whole, &pages, &parts), &[]);
        assert_problems(
            page_problems(&whole, &pages, &[("Old", "Whole", "")]),
            &["PARTS", "Part (a.rs) has no page"],
        );
    }

    #[test]
    fn element_functions_fail() {
        let kit = source(&[(
            "a.rs",
            "pub fn row() -> impl IntoElement {} pub fn cell() -> gpui_kit::Div {} \
             pub fn width() -> Pixels {} fn private() -> Div {}",
        )]);
        assert_problems(
            page_problems(&kit, &[], &[]),
            &["`cell` (a.rs)", "`row` (a.rs)"],
        );
    }

    #[test]
    fn app_components_fail_and_views_do_not() {
        let app = source(&[(
            "app.rs",
            "struct Row; impl RenderOnce for Row {} struct View; impl Render for View {}",
        )]);
        assert_problems(stray_components(&app), &["Row (app.rs)"]);
    }

    #[test]
    fn tests_are_not_read() {
        let kit = source(&[(
            "a.rs",
            "#[cfg(test)] mod a { pub struct A; impl Element for A {} } \
             #[cfg(all(test, feature = \"x\"))] mod b { pub struct B; impl Element for B {} } \
             #[cfg(feature = \"test\")] mod c { pub struct C; impl Element for C {} \
             impl C { pub fn new() {} #[cfg(test)] pub fn peek() {} } \
             #[cfg(test)] impl C { pub fn poke() {} } }",
        )]);
        let components = kit.components();
        assert_eq!(components.len(), 1);
        assert_eq!(components[0].name, "C");
        assert_eq!(components[0].options, ["new"]);
    }
}
