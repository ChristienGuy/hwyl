//! `example!`: elements plus the source text that builds them.

use gpui_kit::{AnyElement, App, IntoElement as _, ParentElement as _, Styled as _, Window, div};

use crate::ActiveTheme as _;

/// Comma-separated elements, drawn in a row and shown as code. The code is read
/// from the calling file's source, so comments and line breaks survive.
/// Start with `|window, cx|` to use either; that part isn't shown.
macro_rules! example {
    // First: `|window, cx| …` is also an expression.
    (|$window:ident, $cx:ident| $($element:expr),+ $(,)?) => {
        $crate::stories::Example::new(
            // `file!()` is relative to the workspace root.
            include_str!(concat!(env!("CARGO_MANIFEST_DIR"), "/../../", file!())),
            (line!(), column!()),
            |$window, $cx| {
                let _ = (&$window, &$cx);
                vec![$(gpui_kit::IntoElement::into_any_element($element)),+]
            },
        )
    };
    ($($element:expr),+ $(,)?) => {
        $crate::stories::example! { |_window, _cx| $($element),+ }
    };
}
pub(crate) use example;

type Elements = fn(&mut Window, &mut App) -> Vec<AnyElement>;

pub(crate) struct Example {
    file: &'static str,
    /// Line and column of the `example!` call, from 1.
    at: (u32, u32),
    elements: Elements,
}

impl Example {
    pub fn new(file: &'static str, at: (u32, u32), elements: Elements) -> Self {
        Self { file, at, elements }
    }

    pub fn code(&self) -> String {
        let (line, column) = self.at;
        let call: usize = self
            .file
            .split_inclusive('\n')
            .take(line as usize - 1)
            .map(str::len)
            .sum();
        let code = braced(&self.file[call + column as usize - 1..]);
        // Drop a leading `|window, cx|`.
        let code = match code.trim_start().strip_prefix('|') {
            Some(rest) => rest.split_once('|').map_or(code, |(_, code)| code),
            None => code,
        };
        dedent(code)
    }

    pub fn render(&self, window: &mut Window, cx: &mut App) -> AnyElement {
        let elements = (self.elements)(window, cx);
        div()
            .flex()
            .flex_wrap()
            .items_center()
            .gap(cx.theme().space.md)
            .text_size(cx.theme().fonts.ui_size)
            .children(elements)
            .into_any_element()
    }
}

/// The text inside the first `{ … }`, skipping braces in strings, chars and
/// line comments.
fn braced(source: &str) -> &str {
    let open = source.find('{').expect("example! is called with braces");
    let bytes = source.as_bytes();
    let mut depth = 0;
    let mut i = open;
    while i < bytes.len() {
        match bytes[i] {
            b'{' => depth += 1,
            b'}' => {
                depth -= 1;
                if depth == 0 {
                    return &source[open + 1..i];
                }
            }
            b'"' => {
                i += 1;
                while bytes[i] != b'"' {
                    i += if bytes[i] == b'\\' { 2 } else { 1 };
                }
            }
            // `'\n'`, `'\''`, `'\u{7d}'`; not a lifetime.
            b'\'' if bytes[i + 1] == b'\\' => {
                i += 3;
                while bytes[i] != b'\'' {
                    i += 1;
                }
            }
            b'\'' if bytes[i + 2] == b'\'' => i += 2,
            b'/' if bytes[i + 1] == b'/' => {
                while bytes[i] != b'\n' {
                    i += 1;
                }
            }
            _ => {}
        }
        i += 1;
    }
    panic!("unclosed example!");
}

fn dedent(code: &str) -> String {
    let lines: Vec<&str> = code.trim_end().trim_start_matches('\n').lines().collect();
    let indent = lines
        .iter()
        .filter(|l| !l.trim().is_empty())
        .map(|l| l.len() - l.trim_start().len())
        .min()
        .unwrap_or(0);
    let lines: Vec<&str> = lines
        .iter()
        .map(|l| l.get(indent..).unwrap_or(""))
        .collect();
    lines.join("\n")
}

#[cfg(test)]
mod tests {
    use gpui_kit::ParentElement as _;

    #[test]
    fn code_is_the_source_as_written() {
        let example = example! {
            // Braces in text don't end it: }
            gpui_kit::div()
                .child("} \" {")
                .child('}'.to_string())
                .child('\u{7d}'.to_string())
                .child('\''.to_string()),
            gpui_kit::div(),
        };
        assert_eq!(
            example.code(),
            r#"// Braces in text don't end it: }
gpui_kit::div()
    .child("} \" {")
    .child('}'.to_string())
    .child('\u{7d}'.to_string())
    .child('\''.to_string()),
gpui_kit::div(),"#
        );
    }

    #[test]
    fn arguments_are_not_shown() {
        let example = example! { |_window, cx|
            gpui_kit::div().child(cx.windows().len().to_string()),
        };
        assert_eq!(
            example.code(),
            "gpui_kit::div().child(cx.windows().len().to_string()),"
        );
    }
}
