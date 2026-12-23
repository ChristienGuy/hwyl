//! What each token is for, read from `DESIGN.md` so it is written once.

const DESIGN: &str = include_str!("../../../../DESIGN.md");

/// The job of a token named as in code: `colors.violet`.
pub(super) fn job(token: &str) -> &'static str {
    jobs()
        .find(|(name, _)| *name == token)
        .map_or("Missing from DESIGN.md", |(_, job)| job)
}

/// Each "- `colors.violet`: What it is for" line.
fn jobs() -> impl Iterator<Item = (&'static str, &'static str)> {
    DESIGN
        .lines()
        .filter_map(|line| line.strip_prefix("- `")?.split_once("`: "))
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeSet;

    use syn::{Fields, Item, Type};

    use super::*;

    /// `colors.violet` and so on: the fields of each group in `Theme`.
    fn tokens() -> BTreeSet<String> {
        let theme = syn::parse_file(include_str!("../theme.rs")).unwrap();
        let fields = |of: &str| {
            theme.items.iter().find_map(|item| match item {
                Item::Struct(item) if item.ident == of => match &item.fields {
                    Fields::Named(fields) => Some(&fields.named),
                    _ => None,
                },
                _ => None,
            })
        };
        let mut tokens = BTreeSet::new();
        for group in fields("Theme").expect("theme.rs has a Theme") {
            let Type::Path(ty) = &group.ty else { continue };
            let ty = ty.path.segments.last().unwrap().ident.to_string();
            // `mode` holds no tokens.
            for token in fields(&ty).into_iter().flatten() {
                let [group, token] = [group, token].map(|f| f.ident.as_ref().unwrap());
                tokens.insert(format!("{group}.{token}"));
            }
        }
        tokens
    }

    #[test]
    fn design_md_and_theme_have_the_same_tokens() {
        let tokens = tokens();
        assert!(tokens.contains("colors.violet") && tokens.contains("motion.fade"));
        let groups: BTreeSet<&str> = tokens.iter().filter_map(|t| t.split('.').next()).collect();

        let mut problems = Vec::new();
        for token in &tokens {
            match jobs().filter(|(name, _)| name == token).count() {
                1 => {}
                0 => problems.push(format!(
                    "`{token}` isn't in DESIGN.md. Add \"- `{token}`: what it is for\" under Tokens."
                )),
                _ => problems.push(format!("`{token}` is in DESIGN.md twice. Keep one.")),
            }
        }
        // Everything in backticks, so the prose can't go stale either.
        for name in DESIGN.split('`').skip(1).step_by(2) {
            let is_token = name
                .split_once('.')
                .is_some_and(|(g, _)| groups.contains(g));
            if is_token && !tokens.contains(name) {
                problems.push(format!(
                    "DESIGN.md mentions `{name}`, which isn't in crates/kit/src/theme.rs."
                ));
            }
        }
        assert!(problems.is_empty(), "\n\n{}\n", problems.join("\n"));
    }
}
