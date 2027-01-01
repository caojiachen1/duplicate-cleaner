use gpui::{prelude::*, *};

pub const BG: u32 = 0x202020;
pub const PANEL: u32 = 0x242424;
pub const RAISED: u32 = 0x2d2d2e;
pub const HOVER: u32 = 0x3a3a3c;
pub const LINE: u32 = 0x363638;
pub const SOFT: u32 = 0x2c2c2e;
pub const FG: u32 = 0xe8e8ea;
pub const MUTED: u32 = 0xa0a0a4;
pub const FAINT: u32 = 0x808084;
pub const WHITE: u32 = 0xffffff;
pub const RANK: [u32; 6] = [0xe27411, 0xcbcf05, 0x20aa2d, 0x9f3af1, 0xc53770, 0x15a3ff];

pub fn row() -> Div {
    div().flex().items_center()
}
pub fn col() -> Div {
    div().flex().flex_col()
}
pub fn panel() -> Div {
    col()
        .rounded(px(10.))
        .bg(rgb(PANEL))
        .border_1()
        .border_color(rgb(LINE))
        .overflow_hidden()
}
pub fn label(t: impl Into<SharedString>, size: f32, color: u32) -> Div {
    div()
        .text_size(px(size))
        .text_color(rgb(color))
        .whitespace_nowrap()
        .child(t.into())
}
pub fn glyph(c: &'static str, size: f32, color: u32) -> Div {
    label(c, size, color)
        .font_family("Segoe MDL2 Assets")
        .line_height(px(size))
}
pub fn strong(t: impl Into<SharedString>, size: f32) -> Div {
    label(t, size, WHITE).font_weight(FontWeight::SEMIBOLD)
}
pub fn spacer() -> Div {
    div().flex_1().min_w_0()
}
pub fn divider() -> Div {
    div()
        .flex_none()
        .w(px(1.))
        .h(px(18.))
        .bg(rgb(LINE))
        .mx(px(6.))
}
