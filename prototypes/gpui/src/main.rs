use gpui::{
    App, AppContext, Application, Bounds, Context, FocusHandle, Focusable, InteractiveElement,
    IntoElement, KeyDownEvent, ParentElement, Render, StatefulInteractiveElement, Styled,
    StyledImage, Window, WindowBounds, WindowOptions, div, img, px, size,
};

fn arg_usize(name: &str, default: usize) -> usize {
    std::env::args()
        .position(|a| a == name)
        .and_then(|i| std::env::args().nth(i + 1))
        .and_then(|v| v.parse().ok())
        .unwrap_or(default)
}

fn arg_str(name: &str, default: &'static str) -> &'static str {
    std::env::args()
        .position(|a| a == name)
        .and_then(|i| std::env::args().nth(i + 1))
        .map(|v| &*Box::leak(v.into_boxed_str()))
        .unwrap_or(default)
}

fn arg_f32(name: &str, default: f32) -> f32 {
    std::env::args()
        .position(|a| a == name)
        .and_then(|i| std::env::args().nth(i + 1))
        .and_then(|v| v.parse().ok())
        .unwrap_or(default)
}

#[derive(Clone, Copy, PartialEq)]
enum Tab {
    Gallery,
    Nodes,
    Inspector,
}

impl Tab {
    fn from_usize(v: usize) -> Self {
        match v % 3 {
            0 => Tab::Gallery,
            1 => Tab::Nodes,
            _ => Tab::Inspector,
        }
    }
    fn label(self) -> &'static str {
        match self {
            Tab::Gallery => "Gallery",
            Tab::Nodes => "Nodes",
            Tab::Inspector => "Inspector",
        }
    }
}

struct Prototype {
    tab: Tab,
    zoom: f32,
    focus_index: usize,
    focus_handles: Vec<FocusHandle>,
}

impl Prototype {
    fn new(cx: &mut Context<Self>) -> Self {
        let handles = (0..4).map(|_| cx.focus_handle()).collect();
        let mut this = Self {
            tab: Tab::from_usize(arg_usize("--tab", 0)),
            zoom: arg_f32("--zoom", 1.0).clamp(0.5, 2.0),
            focus_index: arg_usize("--focus", 0) % 4,
            focus_handles: handles,
        };
        this.focus_index %= 4;
        this
    }

    fn set_focus(&mut self, index: usize, window: &mut Window, cx: &mut Context<Self>) {
        self.focus_index = index % 4;
        window.focus(&self.focus_handles[self.focus_index], cx);
    }

    fn on_key(&mut self, event: &KeyDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        match event.keystroke.key.as_str() {
            "tab" => self.set_focus((self.focus_index + 1) % 4, window, cx),
            "left" | "right" => {
                let next = match self.tab {
                    Tab::Gallery => if event.keystroke.key == "right" { Tab::Nodes } else { Tab::Inspector },
                    Tab::Nodes => if event.keystroke.key == "right" { Tab::Inspector } else { Tab::Gallery },
                    Tab::Inspector => if event.keystroke.key == "right" { Tab::Gallery } else { Tab::Nodes },
                };
                self.tab = next;
                self.set_focus(match next { Tab::Gallery => 0, Tab::Nodes => 1, Tab::Inspector => 2 }, window, cx);
            }
            "+" | "=" => self.zoom = (self.zoom + 0.1).min(2.0),
            "-" | "_" => self.zoom = (self.zoom - 0.1).max(0.5),
            "escape" => self.zoom = 1.0,
            _ => {}
        }
        cx.notify();
    }
}

impl Focusable for Prototype {
    fn focus_handle(&self, _cx: &App) -> FocusHandle {
        self.focus_handles[self.focus_index].clone()
    }
}

impl Render for Prototype {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        window.focus(&self.focus_handles[self.focus_index], cx);

        let tab = self.tab;
        let focus = self.focus_index;
        let zoom = self.zoom;

        div()
            .size_full()
            .flex()
            .flex_col()
            .bg(gpui::rgb(0x111418))
            .text_color(gpui::rgb(0xe8edf2))
            .font_family(arg_str("--font", "Helvetica Neue"))
            .track_focus(&self.focus_handles[0])
            .on_key_down(cx.listener(Self::on_key))
            .child(
                div()
                    .h(px(48.))
                    .flex_none()
                    .flex()
                    .items_center()
                    .justify_between()
                    .px(px(18.))
                    .bg(gpui::rgb(0x1a1f26))
                    .border_b_1()
                    .border_color(gpui::rgb(0x2c3540))
                    .child(div().text_lg().font_weight(gpui::FontWeight::SEMIBOLD).child("Afflatus · GPUI Prototype"))
                    .child(div().text_sm().text_color(gpui::rgb(0x8b98a8)).child(format!("Tab: {}   Zoom: {:.0}%   Focus: {}", tab.label(), zoom * 100.0, focus + 1))),
            )
            .child(
                div()
                    .flex_1()
                    .flex()
                    .min_h(px(0.))
                    .child(self.render_nav(tab, focus, cx))
                    .child(
                        div()
                            .flex_1()
                            .flex()
                            .flex_col()
                            .gap(px(12.))
                            .p(px(20.))
                            .min_w(px(0.))
                            .child(self.render_toolbar(zoom, cx))
                            .child(
                                div()
                                    .flex_1()
                                    .flex()
                                    .items_center()
                                    .justify_center()
                                    .overflow_hidden()
                                    .bg(gpui::rgb(0x0b0e11))
                                    .rounded(px(10.))
                                    .border_1()
                                    .border_color(gpui::rgb(0x2c3540))
                                    .child(match tab {
                                        Tab::Gallery => div()
                                            .flex()
                                            .flex_col()
                                            .items_center()
                                            .gap(px(10.))
                                            .child(
                                                div()
                                                    .id("gallery-image-frame")
                                                    .role(gpui::Role::Image)
                                                    .aria_label("Sample design screenshot, 800 by 600 pixels")
                                                    .bg(gpui::rgb(0xffffff))
                                                    .rounded(px(6.))
                                                    .overflow_hidden()
                                                    .child(
                                                        img(std::path::PathBuf::from(concat!(env!("CARGO_MANIFEST_DIR"), "/assets/sample.png")))
                                                            .w(px(640.0 * zoom))
                                                            .h(px(480.0 * zoom))
                                                            .object_fit(gpui::ObjectFit::Contain),
                                                    ),
                                            )
                                            .child(div().text_sm().text_color(gpui::rgb(0x8b98a8)).child("Image loaded from assets/sample.png · zoom with +/- · Esc resets"))
                                            .into_any_element(),
                                        Tab::Nodes => div()
                                            .flex()
                                            .flex_col()
                                            .gap(px(8.))
                                            .p(px(24.))
                                            .text_sm()
                                            .child(div().text_lg().font_weight(gpui::FontWeight::SEMIBOLD).child("Editable node tree"))
                                            .child(div().child("Screen / Home"))
                                            .child(div().pl(px(18.)).text_color(gpui::rgb(0x9ecbff)).child("├─ Frame / Header  [engine_managed]"))
                                            .child(div().pl(px(18.)).child("├─ Text / Headline  [engine_managed]"))
                                            .child(div().pl(px(18.)).child("├─ Image / Hero  [engine_managed]"))
                                            .child(div().pl(px(18.)).text_color(gpui::rgb(0xffd580)).child("└─ Button / CTA  [user_edited]"))
                                            .into_any_element(),
                                        Tab::Inspector => div()
                                            .flex()
                                            .flex_col()
                                            .gap(px(10.))
                                            .p(px(24.))
                                            .text_sm()
                                            .child(div().text_lg().font_weight(gpui::FontWeight::SEMIBOLD).child("Inspector"))
                                            .child(div().child(format!("Selection: Button / CTA")))
                                            .child(div().child("Policy: user_edited · protected from overwrite"))
                                            .child(div().child("Source: tests/fixtures/vision/images/ui-sample-01.png"))
                                            .child(div().text_color(gpui::rgb(0x8b98a8)).child("GPU: Metal required (no software renderer) · missing font falls back to system default"))
                                            .into_any_element(),
                                    }),
                            ),
                    ),
            )
    }
}

impl Prototype {
    fn render_nav(&mut self, tab: Tab, focus: usize, cx: &mut Context<Self>) -> gpui::AnyElement {
        let items = [Tab::Gallery, Tab::Nodes, Tab::Inspector];
        div()
            .w(px(220.))
            .flex_none()
            .flex()
            .flex_col()
            .gap(px(6.))
            .p(px(14.))
            .bg(gpui::rgb(0x151a20))
            .border_r_1()
            .border_color(gpui::rgb(0x2c3540))
            .child(
                div()
                    .id("nav-heading")
                    .role(gpui::Role::Label)
                    .aria_label("Navigation")
                    .px(px(8.))
                    .py(px(8.))
                    .text_xs()
                    .text_color(gpui::rgb(0x8b98a8))
                    .child("NAVIGATION"),
            )
            .children(items.into_iter().enumerate().map(|(i, item)| {
                let active = tab == item;
                let focused = focus == i;
                div()
                    .id(("nav", i))
                    .track_focus(&self.focus_handles[i])
                    .role(gpui::Role::ListItem)
                    .accessibility_id(format!("nav-{}", item.label().to_lowercase()))
                    .aria_label(item.label())
                    .aria_selected(active)
                    .on_click(cx.listener(move |this, _event, window, cx| {
                        this.tab = item;
                        this.set_focus(i, window, cx);
                        cx.notify();
                    }))
                    .px(px(10.))
                    .py(px(9.))
                    .rounded(px(6.))
                    .cursor_pointer()
                    .bg(if active { gpui::rgb(0x27384d) } else { gpui::rgb(0x151a20) })
                    .border_1()
                    .border_color(if focused { gpui::rgb(0x6ea8ff) } else { gpui::rgb(0x151a20) })
                    .text_color(if active { gpui::rgb(0xffffff) } else { gpui::rgb(0xb8c4d0) })
                    .child(format!("{}{}", if focused { "▸ " } else { "  " }, item.label()))
            }))
            .into_any_element()
    }

    fn render_toolbar(&mut self, zoom: f32, cx: &mut Context<Self>) -> gpui::AnyElement {
        let btn = |label: &'static str, id: &'static str, cx: &mut Context<Self>, action: fn(&mut Self)| {
            div()
                .id(id)
                .role(gpui::Role::Button)
                .accessibility_id(id)
                .aria_label(label)
                .on_click(cx.listener(move |this, _event, _window, cx| {
                    action(this);
                    cx.notify();
                }))
                .px(px(12.))
                .py(px(7.))
                .rounded(px(6.))
                .cursor_pointer()
                .bg(gpui::rgb(0x26303b))
                .border_1()
                .border_color(gpui::rgb(0x3b4959))
                .text_sm()
                .child(label)
        };
        div()
            .flex()
            .items_center()
            .gap(px(8.))
            .child(btn("Zoom -", "zoom-out", cx, |this| this.zoom = (this.zoom - 0.1).max(0.5)))
            .child(btn("Zoom +", "zoom-in", cx, |this| this.zoom = (this.zoom + 0.1).min(2.0)))
            .child(btn("Reset", "zoom-reset", cx, |this| this.zoom = 1.0))
            .child(div().ml_auto().text_sm().text_color(gpui::rgb(0x8b98a8)).child(format!("{:.0}%", zoom * 100.0)))
            .into_any_element()
    }
}

fn boot(cx: &mut App) {
    let window = cx
        .open_window(
            WindowOptions {
                titlebar: Some(gpui::TitlebarOptions {
                    title: Some("Afflatus GPUI Prototype".into()),
                    ..Default::default()
                }),
                window_bounds: Some(WindowBounds::Windowed(Bounds {
                    origin: Default::default(),
                    size: size(px(1100.), px(760.)),
                })),
                ..Default::default()
            },
            |_window, cx| cx.new(Prototype::new),
        )
        .expect("open GPUI prototype window");
    window
        .update(cx, |this, window, _cx| {
            this.set_focus(this.focus_index, window, _cx);
        })
        .ok();
}

fn main() {
    Application::with_platform(gpui_platform::current_platform(false)).run(boot);
}
