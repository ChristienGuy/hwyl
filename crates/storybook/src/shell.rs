//! The storybook window: sidebar, theme switch and the open page.

use std::time::Duration;

use gpui::{
    AnyElement, App, ClipboardItem, Context, Div, FontWeight, InteractiveElement as _, IntoElement,
    ParentElement, Pixels, Render, StatefulInteractiveElement as _, Styled, Subscription, Task,
    Window, div, prelude::FluentBuilder as _, px,
};
use kit::{
    ActiveTheme as _, Button, ButtonSize, Mode, Segmented, Theme,
    stories::{Page, Story, pages},
};

const SIDEBAR_W: Pixels = px(200.);
/// Room for the traffic lights.
const TITLEBAR: Pixels = px(44.);

pub struct Shell {
    pages: Vec<Page>,
    open: usize,
    /// `None` follows the system.
    mode: Option<Mode>,
    /// The story whose code was just copied, until the timer clears it.
    copied: Option<(usize, Task<()>)>,
    _subscriptions: [Subscription; 2],
}

impl Shell {
    pub fn new(
        open: usize,
        mode: Option<Mode>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let shell = Self {
            pages: pages(),
            open,
            mode,
            copied: None,
            _subscriptions: [
                cx.observe_window_appearance(window, |this, window, cx| {
                    this.apply_theme(window, cx);
                }),
                kit::theme::follow_reduce_motion(window, cx),
            ],
        };
        shell.apply_theme(window, cx);
        shell
    }

    fn apply_theme(&self, window: &Window, cx: &mut App) {
        match self.mode {
            Some(mode) => Theme::new(mode),
            None => Theme::for_appearance(window.appearance()),
        }
        .apply(cx);
    }

    fn copy(&mut self, story: usize, cx: &mut Context<Self>) {
        let Some(code) = self.pages[self.open].stories()[story].code() else {
            return;
        };
        cx.write_to_clipboard(ClipboardItem::new_string(code.into()));
        let clear = cx.spawn(async move |this, cx| {
            cx.background_executor().timer(Duration::from_secs(1)).await;
            this.update(cx, |this, cx| {
                this.copied = None;
                cx.notify();
            })
            .ok();
        });
        self.copied = Some((story, clear));
        cx.notify();
    }

    fn sidebar(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let t = cx.theme().clone();
        let c = t.colors;
        column()
            .id("sidebar")
            .overflow_y_scroll()
            .flex_none()
            .w(SIDEBAR_W)
            .h_full()
            .pt(TITLEBAR)
            .pb(t.space.sm)
            .px(t.space.sm)
            .bg(c.surface)
            .border_r_1()
            .border_color(c.border)
            .children(self.pages.iter().enumerate().map(|(ix, page)| {
                let open = ix == self.open;
                let first = ix == 0 || self.pages[ix - 1].group() != page.group();
                let heading = first.then(|| {
                    div()
                        .px(t.space.sm)
                        .pb(t.space.sm)
                        .when(ix > 0, |d| d.pt(t.space.xl))
                        .text_size(px(12.))
                        .text_color(c.text_muted)
                        .child(page.group())
                });
                let item = gpui_base::Button::new(("page", ix))
                    .selected(open)
                    .justify_start()
                    .h(px(28.))
                    // With the border, in line with the headings.
                    .px(t.space.sm - px(2.))
                    .border_2()
                    .border_color(gpui::transparent_black())
                    .rounded(t.radius.sm)
                    .text_size(px(13.))
                    .when(open, |b| b.bg(c.surface_raised))
                    .hover(|s| s.bg(c.surface_raised))
                    .focus_visible(|s| s.border_color(c.violet))
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.open = ix;
                        this.copied = None;
                        cx.notify();
                    }))
                    .child(page.name());
                column().flex_none().children(heading).child(item)
            }))
    }

    fn theme_switch(&self, cx: &mut Context<Self>) -> Segmented {
        const MODES: [Option<Mode>; 3] = [Some(Mode::Light), Some(Mode::Dark), None];
        let view = cx.entity();
        Segmented::new("theme")
            .label("Theme")
            .option("light")
            .option("dark")
            .option("system")
            .selected(MODES.iter().position(|m| *m == self.mode).unwrap_or(2))
            .on_select(move |ix, window, cx| {
                view.update(cx, |this, cx| {
                    this.mode = MODES[ix];
                    this.apply_theme(window, cx);
                    cx.notify();
                })
            })
    }

    fn story(
        &self,
        ix: usize,
        story: &Story,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let drawing = story.render(window, cx);
        let t = cx.theme().clone();
        let c = t.colors;
        let code = story.code().map(|code| {
            div()
                .flex()
                .items_start()
                .justify_between()
                .gap(t.space.md)
                .p(t.space.lg)
                .border_t_1()
                .border_color(c.border)
                .font_family(t.fonts.mono.clone())
                .text_size(t.fonts.mono_size)
                .line_height(px(17.))
                .child(
                    column().min_w_0().children(
                        code.lines()
                            .map(|l| div().min_h(px(17.)).child(l.to_string())),
                    ),
                )
                .child(
                    Button::outline(("copy", ix))
                        .size(ButtonSize::Small)
                        .child(
                            if self
                                .copied
                                .as_ref()
                                .is_some_and(|(copied, _)| *copied == ix)
                            {
                                "Copied"
                            } else {
                                "Copy"
                            },
                        )
                        .on_click(cx.listener(move |this, _, _, cx| this.copy(ix, cx))),
                )
        });
        column()
            // Keeps ids in one story's examples apart from the next one's.
            .id(("story", ix))
            .gap(t.space.sm)
            .child(
                div()
                    .text_size(px(13.))
                    .font_weight(FontWeight::MEDIUM)
                    .child(story.name()),
            )
            .child(
                column()
                    .rounded(t.radius.lg)
                    .border_1()
                    .border_color(c.border)
                    .child(div().p(t.space.xl).child(drawing))
                    .children(code),
            )
            .into_any_element()
    }
}

impl Render for Shell {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let page = &self.pages[self.open];
        let stories: Vec<AnyElement> = page
            .stories()
            .iter()
            .enumerate()
            .map(|(ix, story)| self.story(ix, story, window, cx))
            .collect();
        let t = cx.theme().clone();
        let c = t.colors;

        div()
            .size_full()
            .flex()
            .bg(c.background)
            .text_color(c.text)
            .font_family(t.fonts.ui.clone())
            .child(self.sidebar(cx))
            .child(
                column()
                    // A new id per page, so each opens scrolled to the top.
                    .id(("content", self.open))
                    .flex_1()
                    .min_w_0()
                    .h_full()
                    .overflow_y_scroll()
                    .pt(TITLEBAR)
                    .px(t.space.margin)
                    .pb(t.space.margin)
                    .gap(t.space.xl)
                    .child(
                        column()
                            .gap(t.space.sm)
                            .child(
                                div()
                                    .flex()
                                    .items_center()
                                    .justify_between()
                                    .child(
                                        div()
                                            .text_size(px(18.))
                                            .font_weight(FontWeight::SEMIBOLD)
                                            .child(page.name()),
                                    )
                                    .child(self.theme_switch(cx)),
                            )
                            .child(
                                div()
                                    .max_w(px(560.))
                                    .text_size(t.fonts.ui_size)
                                    .line_height(px(20.))
                                    .text_color(c.text_muted)
                                    .child(page.usage()),
                            )
                            .children(page.motion().map(|motion| {
                                div()
                                    .max_w(px(560.))
                                    .text_size(t.fonts.ui_size)
                                    .line_height(px(20.))
                                    .text_color(c.text_muted)
                                    .child(motion)
                            })),
                    )
                    .children(stories),
            )
    }
}

fn column() -> Div {
    div().flex().flex_col()
}
