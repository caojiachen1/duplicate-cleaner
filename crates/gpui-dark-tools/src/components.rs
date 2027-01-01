use crate::theme::*;
use gpui::{prelude::*, *};

pub const TOP: f32 = 60.;
pub const TOOLBAR: f32 = 48.;
pub const FOOT: f32 = 30.;
pub const GUTTER: f32 = 12.;
pub const GAP: f32 = 10.;
pub const ASIDE: f32 = 310.;
pub const HEADING: f32 = 52.;
pub const HEADER: f32 = 31.;
pub const ROW: f32 = 32.;
pub const INK: u32 = 0x121212;
pub const PRIMARY_HOVER: u32 = 0xe0e0e0;
pub const CHINESE: &str = "Microsoft YaHei UI";
pub const NUMBER: &str = "Segoe UI";
pub const MONO: &str = "Consolas";

#[derive(Clone, Copy, Debug)]
pub struct Layout {
    pub compact: bool,
    pub sidebar: bool,
    pub secondary: bool,
    pub pad: f32,
    pub gap: f32,
}
impl Layout {
    pub fn new(size: Size<Pixels>) -> Self {
        let compact = size.height < px(740.);
        Self {
            compact,
            sidebar: size.width >= px(980.) && size.height >= px(600.),
            secondary: size.width >= px(1080.),
            pad: if compact { 13. } else { 18. },
            gap: if compact { 8. } else { 14. },
        }
    }
}

pub fn root() -> Div {
    col()
        .relative()
        .size_full()
        .overflow_hidden()
        .bg(rgb(BG))
        .font_family(CHINESE)
        .text_color(rgb(FG))
        .text_size(px(13.))
        .line_height(px(20.))
}
pub fn topbar() -> Div {
    row().flex_none().h(px(TOP)).px(px(18.)).gap(px(10.))
}
pub fn toolbar() -> Div {
    row()
        .flex_none()
        .h(px(TOOLBAR))
        .px(px(18.))
        .gap(px(4.))
        .bg(rgb(PANEL))
        .border_y_1()
        .border_color(rgb(SOFT))
}
pub fn workspace() -> Div {
    row()
        .items_stretch()
        .flex_1()
        .min_h_0()
        .p(px(GUTTER))
        .gap(px(GAP))
}
pub fn sidebar() -> Div {
    col().flex_none().w(px(ASIDE)).gap(px(GAP))
}
pub fn footer() -> Div {
    row()
        .flex_none()
        .h(px(FOOT))
        .border_t_1()
        .border_color(rgb(LINE))
        .gap(px(10.))
        .px(px(18.))
}
pub fn heading(title: impl Into<SharedString>) -> Div {
    row()
        .flex_none()
        .h(px(HEADING))
        .gap(px(6.))
        .px(px(16.))
        .child(strong(title, 15.).flex_1().min_w_0().truncate())
}
pub fn table_header() -> Div {
    row()
        .flex_none()
        .h(px(HEADER))
        .px(px(16.))
        .gap(px(12.))
        .bg(rgb(RAISED))
}
pub fn table_row(id: impl Into<ElementId>, selected: bool) -> Stateful<Div> {
    row()
        .id(id)
        .w_full()
        .h(px(ROW))
        .px(px(16.))
        .gap(px(12.))
        .border_b_1()
        .border_color(rgb(SOFT))
        .cursor_pointer()
        .when(selected, |d| d.bg(rgb(HOVER)))
        .when(!selected, |d| d.hover(|d| d.bg(rgb(RAISED))))
}
/// Use None for a leaf. For a directory, Some(open) draws the correct disclosure glyph.
pub fn tree_cell(title: impl Into<SharedString>, depth: usize, expanded: Option<bool>) -> Div {
    row()
        .min_w_0()
        .flex_1()
        .pl(px(20. * depth as f32))
        .gap(px(9.))
        .when_some(expanded, |d, open| {
            d.child(glyph(
                if open { "\u{E70D}" } else { "\u{E76C}" },
                11.,
                MUTED,
            ))
            .child(glyph("\u{E838}", 14., MUTED))
        })
        .when(expanded.is_none() && depth > 0, |d| {
            d.child(div().w(px(13.)))
        })
        .child(label(title, 13., FG).min_w_0().flex_1().truncate())
}
pub fn target_cell(title: impl Into<SharedString>) -> Div {
    row()
        .flex_1()
        .min_w_0()
        .gap(px(10.))
        .child(glyph("\u{E72A}", 13., FAINT))
        .child(
            label(title, 13., FG)
                .font_family(MONO)
                .min_w_0()
                .flex_1()
                .truncate(),
        )
}
pub fn size_cell(value: f32) -> Div {
    row().flex_1().min_w_0().child(
        div()
            .h(px(7.))
            .rounded(px(2.))
            .w(relative(value.clamp(0., 1.)))
            .bg(rgb(MUTED)),
    )
}
pub fn virtual_rows<R: IntoElement>(
    id: impl Into<ElementId>,
    len: usize,
    scroll: &UniformListScrollHandle,
    make_row: impl Fn(usize) -> R + 'static,
) -> impl IntoElement {
    uniform_list(id, len, move |range, _, _| range.map(&make_row).collect())
        .track_scroll(scroll)
        .flex_1()
        .min_h_0()
        .w_full()
}
pub fn detail() -> Div {
    row()
        .flex_none()
        .gap(px(12.))
        .border_t_1()
        .border_color(rgb(LINE))
        .px(px(16.))
        .py(px(10.))
}
pub fn caption(text: impl Into<SharedString>) -> Div {
    label(text, 12., MUTED)
}
pub fn number(text: impl Into<SharedString>, size: f32) -> Div {
    strong(text, size)
        .font_family(NUMBER)
        .line_height(px(size + 7.))
}
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum Button {
    Primary,
    Secondary,
    Option(bool),
    EmptyAction,
}
/// Disabled buttons never receive a pointer cursor or click handler.
pub fn button(
    id: impl Into<ElementId>,
    text: impl Into<SharedString>,
    style: Button,
    enabled: bool,
    click: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
) -> Stateful<Div> {
    let primary = matches!(
        style,
        Button::Primary | Button::EmptyAction | Button::Option(true)
    );
    let small = matches!(style, Button::Option(_));
    let h = if small {
        26.
    } else if style == Button::EmptyAction {
        36.
    } else {
        30.
    };
    row()
        .id(id)
        .flex_none()
        .justify_center()
        .h(px(h))
        .px(px(if small { 8. } else { 11. }))
        .rounded(px(6.))
        .border_1()
        .whitespace_nowrap()
        .bg(rgb(if primary { WHITE } else { PANEL }))
        .border_color(rgb(if primary { WHITE } else { LINE }))
        .text_size(px(if small { 12. } else { 13. }))
        .text_color(rgb(if primary { INK } else { FG }))
        .when(primary, |d| d.font_weight(FontWeight::SEMIBOLD))
        .when(enabled, |d| {
            d.cursor_pointer()
                .hover(move |s| s.bg(rgb(if primary { PRIMARY_HOVER } else { HOVER })))
                .on_click(click)
        })
        .when(!enabled, |d| d.opacity(0.42))
        .child(text.into())
}
pub fn progress(value: f32) -> Div {
    div().w_full().flex_none().h(px(4.)).bg(rgb(LINE)).child(
        div()
            .bg(rgb(WHITE))
            .h_full()
            .w(relative(value.clamp(0., 1.))),
    )
}
pub fn metric(title: impl Into<SharedString>, value: impl Into<SharedString>) -> Div {
    col()
        .flex_1()
        .min_w_0()
        .gap(px(3.))
        .child(caption(title))
        .child(number(value, 17.).truncate())
}
pub fn histogram(values: &[u32; 64]) -> Div {
    let max = values.iter().copied().max().unwrap_or(0).max(1);
    row()
        .items_end()
        .flex_none()
        .w_full()
        .h(px(40.))
        .gap(px(1.))
        .children(values.iter().enumerate().map(|(i, v)| {
            div()
                .flex_1()
                .bg(rgb(if i == 63 { WHITE } else { MUTED }))
                .h(relative(*v as f32 / max as f32))
        }))
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Category {
    pub name: String,
    pub count: u64,
    pub amount: u64,
}
/// Both the proportion bar and legend consume this same ordered list.
pub fn ranked(mut items: Vec<Category>) -> Vec<Category> {
    items.sort_by_key(|v| std::cmp::Reverse(v.amount));
    if items.len() > RANK.len() {
        let tail = items.split_off(RANK.len());
        items.push(Category {
            name: "其他".into(),
            count: tail.iter().map(|v| v.count).sum(),
            amount: tail.iter().map(|v| v.amount).sum(),
        });
    }
    items
}
pub fn rank_color(i: usize) -> u32 {
    RANK.get(i).copied().unwrap_or(FAINT)
}
pub fn distribution(items: &[Category]) -> Div {
    let sum = items.iter().map(|v| v.amount).sum::<u64>().max(1);
    row()
        .flex_none()
        .w_full()
        .h(px(18.))
        .bg(rgb(LINE))
        .children(items.iter().enumerate().map(|(i, v)| {
            div()
                .flex_none()
                .h_full()
                .bg(rgb(rank_color(i)))
                .w(relative(v.amount as f32 / sum as f32))
        }))
}
pub fn legend(
    i: usize,
    name: impl Into<SharedString>,
    count: impl Into<SharedString>,
    value: impl Into<SharedString>,
) -> Div {
    row()
        .gap(px(9.))
        .border_b_1()
        .border_color(rgb(SOFT))
        .flex_none()
        .h(px(27.))
        .child(div().size(px(8.)).rounded(px(2.)).bg(rgb(rank_color(i))))
        .child(label(name, 12., FG).flex_1().min_w_0().truncate())
        .child(caption(count).font_family(NUMBER))
        .child(
            label(value, 12., FG)
                .font_family(NUMBER)
                .w(px(86.))
                .text_right(),
        )
}
pub fn mark() -> Div {
    let blocks = [
        (0., 0., 36., 32.),
        (38., 0., 32., 20.),
        (38., 22., 15., 33.),
        (55., 22., 15., 33.),
        (0., 34., 18., 21.),
        (20., 34., 16., 21.),
    ];
    div()
        .relative()
        .w(px(70.))
        .h(px(55.))
        .children(blocks.into_iter().enumerate().map(|(i, (x, y, w, h))| {
            div()
                .absolute()
                .left(px(x))
                .top(px(y))
                .w(px(w))
                .h(px(h))
                .rounded(px(2.))
                .bg(rgb(RANK[i]))
        }))
}
pub fn empty_state(
    title: impl Into<SharedString>,
    message: impl Into<SharedString>,
    action: impl IntoElement,
    tip: impl Into<SharedString>,
) -> Div {
    col()
        .size_full()
        .items_center()
        .justify_center()
        .gap(px(12.))
        .child(mark())
        .child(strong(title, 21.).mt(px(8.)).line_height(px(30.)))
        .child(label(message, 13., MUTED))
        .child(div().mt(px(8.)).child(action))
        .child(caption(tip))
}
/// Mount after the workspace at the window root. The host routes Esc and Enter.
pub fn confirmation(
    title: impl Into<SharedString>,
    message: impl Into<SharedString>,
    cancel: impl IntoElement,
    confirm: impl IntoElement,
) -> Div {
    row()
        .absolute()
        .inset_0()
        .occlude()
        .justify_center()
        .bg(rgba(0x00000080))
        .child(
            panel()
                .w(px(400.))
                .p(px(22.))
                .gap(px(18.))
                .child(strong(title, 17.))
                .child(
                    div()
                        .text_color(rgb(FG))
                        .line_height(px(23.))
                        .child(message.into()),
                )
                .child(row().justify_end().gap(px(8.)).child(cancel).child(confirm)),
        )
}
#[cfg(test)]
mod tests {
    use super::{Category, FAINT, Layout, px, rank_color, ranked, size};
    #[test]
    fn fixed_geometry_and_palette() {
        use super::{
            ASIDE, BG, FOOT, GAP, GUTTER, HEADER, HEADING, LINE, PANEL, RANK, ROW, TOOLBAR, TOP,
        };
        assert_eq!(
            [TOP, TOOLBAR, FOOT, GUTTER, GAP, ASIDE, HEADING, HEADER, ROW],
            [60., 48., 30., 12., 10., 310., 52., 31., 32.]
        );
        assert_eq!([BG, PANEL, LINE], [0x202020, 0x242424, 0x363638]);
        assert_eq!(
            RANK,
            [0xe27411, 0xcbcf05, 0x20aa2d, 0x9f3af1, 0xc53770, 0x15a3ff]
        );
    }
    #[test]
    fn breakpoints() {
        let small = Layout::new(size(px(760.), px(560.)));
        assert!(small.compact && !small.sidebar && !small.secondary);
        let large = Layout::new(size(px(1080.), px(740.)));
        assert!(!large.compact && large.sidebar && large.secondary);
    }
    #[test]
    fn totals_and_color_order() {
        let r = ranked(
            (1..=9)
                .map(|i| Category {
                    name: i.to_string(),
                    count: 1,
                    amount: i,
                })
                .collect(),
        );
        assert_eq!(r.len(), 7);
        assert_eq!(r[0].amount, 9);
        assert_eq!((r[6].amount, r[6].count, rank_color(6)), (6, 3, FAINT));
        assert_eq!(r.iter().map(|v| v.amount).sum::<u64>(), 45);
        assert!(ranked(vec![]).is_empty());
    }
}
