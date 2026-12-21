use gpui::{
    App, Application, Bounds, Context, Entity, IntoElement, ParentElement, Render, Styled, Window,
    WindowBounds, WindowOptions, div, prelude::*, px, rems, size,
};
use gpuikit::elements::button::button;
use gpuikit::elements::list::{List, ListEntry};
use gpuikit::elements::popover::{PopoverState, popover};
use gpuikit::elements::sidebar::{SidebarState, sidebar, sidebar_trigger};
use gpuikit::elements::text_field::text_field;
use gpuikit::input::InputState;
use gpuikit::layout::{h_stack, v_stack};
use gpuikit::theme::{ActiveTheme, Themeable};

fn arg_f32(name: &str, default: f32) -> f32 {
    std::env::args()
        .position(|a| a == name)
        .and_then(|i| std::env::args().nth(i + 1))
        .and_then(|v| v.parse().ok())
        .unwrap_or(default)
}

struct Prototype {
    nav_open: SidebarState,
    search: Entity<InputState>,
    popover: Entity<PopoverState>,
    selected: usize,
}

impl Prototype {
    fn new(cx: &mut Context<Self>) -> Self {
        let search = cx.new(InputState::new_singleline);
        let popover = cx.new(|_cx| {
            PopoverState::new(
                popover("token-popover")
                    .trigger(|_window, _cx| {
                        button("open-popover", "Inspect token").into_any_element()
                    })
                    .content(|_window, cx| {
                        let theme = cx.theme().clone();
                        v_stack()
                            .p_3()
                            .gap_2()
                            .w(px(240.))
                            .child(
                                div()
                                    .text_sm()
                                    .font_weight(gpui::FontWeight::SEMIBOLD)
                                    .child("Token: color.surface.primary"),
                            )
                            .child(
                                div()
                                    .text_xs()
                                    .text_color(theme.fg_muted())
                                    .child("Source: variables.json · editable binding · click outside closes."),
                            )
                            .into_any_element()
                    }),
            )
        });
        Self { nav_open: SidebarState::Expanded, search, popover, selected: 0 }
    }
}

impl Render for Prototype {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.theme().clone();
        let nav_entries = vec![
            ListEntry::header("Navigation"),
            ListEntry::item("nav-components", |_w, _cx| div().child("Components").into_any_element())
                .on_click(|_event, _window, _cx| {})
                .selected(self.selected == 0),
            ListEntry::item("nav-tokens", |_w, _cx| div().child("Tokens").into_any_element())
                .on_click(|_event, _window, _cx| {})
                .selected(self.selected == 1),
            ListEntry::item("nav-motion", |_w, _cx| div().child("Motion").into_any_element())
                .on_click(|_event, _window, _cx| {})
                .selected(self.selected == 2),
        ];
        let component_entries = vec![
            ListEntry::header("GPUikit components"),
            ListEntry::item("row-button", |_w, _cx| div().child("Button · default / disabled / destructive").into_any_element()),
            ListEntry::item("row-input", |_w, _cx| div().child("Text field · search with placeholder").into_any_element()),
            ListEntry::item("row-list", |_w, _cx| div().child("List · virtualized with section headers").into_any_element()),
            ListEntry::item("row-popover", |_w, _cx| div().child("Popover · anchored overlay").into_any_element()),
            ListEntry::item("row-nav", |_w, _cx| div().child("Sidebar navigation · collapse trigger").into_any_element()),
        ];
        let toggle = |_event: &gpui::ClickEvent, _window: &mut Window, _cx: &mut App| {};

        div()
            .size_full()
            .flex()
            .flex_col()
            .bg(theme.bg())
            .text_color(theme.fg())
            .font_family("Helvetica Neue")
            .child(
                div()
                    .h(px(48.))
                    .flex_none()
                    .flex()
                    .items_center()
                    .justify_between()
                    .px(px(18.))
                    .border_b_1()
                    .border_color(theme.border())
                    .child(div().text_lg().font_weight(gpui::FontWeight::SEMIBOLD).child("Afflatus · GPUiKit Adoption Gate"))
                    .child(div().text_sm().text_color(theme.fg_muted()).child("components · theme · resize · keyboard")),
            )
            .child(
                div()
                    .flex_1()
                    .flex()
                    .min_h(px(0.))
                    .child(
                        sidebar("app-nav")
                            .label("Navigation")
                            .state(self.nav_open)
                            .width(rems(14.))
                            .rail(v_stack().child(sidebar_trigger("app-nav-rail-trigger", self.nav_open).on_click(toggle)))
                            .child(sidebar_trigger("app-nav-trigger", self.nav_open).on_click(toggle))
                            .child(List::new("nav", nav_entries).render(_window, cx)),
                    )
                    .child(
                        div()
                            .flex_1()
                            .min_w(px(0.))
                            .flex()
                            .flex_col()
                            .gap(px(12.))
                            .p(px(20.))
                            .child(
                                h_stack()
                                    .gap_2()
                                    .items_center()
                                    .w_full()
                                    .child(div().flex_1().min_w(px(180.)).child(text_field(&self.search, cx).placeholder("Search components and tokens")))
                                    .child(button("apply-btn", "Apply"))
                                    .child(button("disabled-btn", "Disabled").disabled(true)),
                            )
                            .child(
                                h_stack()
                                    .gap_2()
                                    .items_center()
                                    .child(button("primary-btn", "Create ChangeSet"))
                                    .child(button("secondary-btn", "Preview"))
                                    .child(button("danger-btn", "Reject").destructive())
                                    .child(self.popover.clone()),
                            )
                            .child(
                                div()
                                    .flex_1()
                                    .min_h(px(0.))
                                    .rounded(px(8.))
                                    .border_1()
                                    .border_color(theme.border())
                                    .bg(theme.surface())
                                    .p(px(10.))
                                    .child(List::new("components", component_entries).render(_window, cx)),
                            )
                            .child(
                                div()
                                    .text_xs()
                                    .text_color(theme.fg_muted())
                                    .child("GPUikit 0.9.0 @ 03006cf · gpui-unofficial 1.18 · components: button, text_field, list, popover, sidebar"),
                            ),
                    ),
            )
    }
}

fn boot(cx: &mut App) {
    gpuikit::init(cx);
    let width = arg_f32("--width", 1120.0);
    let height = arg_f32("--height", 720.0);
    let _ = cx
        .open_window(
            WindowOptions {
                titlebar: Some(gpui::TitlebarOptions {
                    title: Some("Afflatus GPUiKit Prototype".into()),
                    ..Default::default()
                }),
                window_bounds: Some(WindowBounds::Windowed(Bounds {
                    origin: Default::default(),
                    size: size(px(width), px(height)),
                })),
                ..Default::default()
            },
            |_window, cx| cx.new(Prototype::new),
        )
        .expect("open GPUiKit prototype window");
}

fn main() {
    Application::with_platform(gpui_platform::current_platform(false))
        .with_assets(gpuikit::assets())
        .run(boot);
}
