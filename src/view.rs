use super::*;
use Button::{EmptyAction, Option as Opt, Primary, Secondary};
use ui::{Button, Layout, menu::Menu};
fn num(n: usize) -> String {
    let s = n.to_string();
    let mut out = String::new();
    for (i, c) in s.chars().enumerate() {
        if i > 0 && (s.len() - i).is_multiple_of(3) {
            out.push(',');
        }
        out.push(c);
    }
    out
}
fn bytes(n: u64) -> String {
    let mut v = n as f64;
    for unit in ["B", "KiB", "MiB", "GiB", "TiB", "PiB"] {
        if v < 1024. {
            return if unit == "B" {
                format!("{n} B")
            } else {
                format!("{v:.1} {unit}")
            };
        }
        v /= 1024.;
    }
    format!("{v:.1} EiB")
}
fn date(f: &engine::Item) -> String {
    chrono::DateTime::<chrono::Local>::from(f.modified)
        .format("%Y-%m-%d %H:%M")
        .to_string()
}
fn flexible(d: Div) -> Div {
    d.flex_1().min_w_0().truncate()
}
fn right(d: Div, w: f32) -> Div {
    d.flex_none().w(px(w)).text_right().truncate()
}
impl Cleaner {
    fn btn(
        &self,
        id: impl Into<ElementId>,
        t: impl Into<SharedString>,
        style: Button,
        enabled: bool,
        cmd: Cmd,
        cx: &Context<Self>,
    ) -> Stateful<Div> {
        ui::button(
            id,
            t,
            style,
            enabled,
            cx.listener(move |s, _, _, cx| s.action(cmd, cx)),
        )
    }
    fn top(&self, cx: &Context<Self>) -> Div {
        let free = !self.busy();
        let scan = self.phase == Phase::Scan;
        let text = match self.roots.first() {
            None => "尚未选择文件夹".into(),
            Some(p) => p.display().to_string(),
        };
        ui::topbar()
            .child(ui::glyph("\u{E838}", 16., ui::MUTED))
            .child(flexible(ui::label(text, 14., ui::FG)).text_ellipsis_middle())
            .when(!self.roots.is_empty(), |d| {
                d.child(self.btn(
                    "sources",
                    format!("管理位置  {}", self.roots.len()),
                    Opt(false),
                    free,
                    Cmd::Sources,
                    cx,
                ))
            })
            .child(self.btn("browse", "添加文件夹…", Secondary, free, Cmd::Browse, cx))
            .child(self.btn(
                "scan",
                if scan {
                    "停止扫描"
                } else if self.phase == Phase::Idle {
                    "开始扫描"
                } else {
                    "重新扫描"
                },
                Primary,
                (free && !self.roots.is_empty()) || scan,
                if scan { Cmd::Stop } else { Cmd::Scan },
                cx,
            ))
            .child(self.btn(
                "clean",
                if self.phase == Phase::Recycle {
                    "正在移入…"
                } else {
                    "移入回收站"
                },
                Secondary,
                self.phase == Phase::Ready && self.results.marked > 0,
                Cmd::Ask,
                cx,
            ))
    }
    fn tools(&self, l: Layout, cx: &Context<Self>) -> Div {
        let o = self.options;
        let free = !self.busy();
        ui::toolbar()
            .when(l.secondary, |d| d.child(ui::caption("匹配").mr(px(4.))))
            .child(self.btn(
                "exact",
                "内容相同",
                Opt(!o.same_name),
                free,
                Cmd::Name(false),
                cx,
            ))
            .child(self.btn(
                "same-name",
                "内容和名称相同",
                Opt(o.same_name),
                free,
                Cmd::Name(true),
                cx,
            ))
            .child(ui::divider())
            .when(l.secondary, |d| d.child(ui::caption("类型").mr(px(4.))))
            .children(Kind::LIST.into_iter().enumerate().map(|(i, (kind, name))| {
                self.btn(
                    ("kind", i),
                    name,
                    Opt(o.kind == kind),
                    free,
                    Cmd::Filter(kind),
                    cx,
                )
            }))
            .child(ui::spacer())
            .when(l.secondary, |d| d.child(ui::caption("最小文件").mr(px(4.))))
            .child(self.btn(
                "min",
                format!("≥ {}  ›", bytes(o.min).replace(".0 ", " ")),
                Opt(false),
                free,
                Cmd::Min,
                cx,
            ))
            .child(ui::divider())
            .child(self.btn(
                "recursive",
                if o.recursive {
                    "含子目录"
                } else {
                    "仅当前层"
                },
                Opt(o.recursive),
                free,
                Cmd::Subdirs,
                cx,
            ))
    }
    fn status(&self) -> &'static str {
        match self.phase {
            Phase::Idle => "准备就绪",
            Phase::Scan if !self.stats.enumerated => "正在枚举文件",
            Phase::Scan => "正在比对内容",
            Phase::Stopped => "扫描已停止",
            Phase::Failed => "扫描遇到问题",
            Phase::Ready => "扫描完成",
            Phase::Recycle => "重新校验并移入回收站",
        }
    }
    fn blank(&self, cx: &Context<Self>) -> Div {
        let (title, desc, btn, cmd, tip) = match self.phase {
            Phase::Idle if self.roots.is_empty() => (
                "查找重复文件",
                "拖入一个或多个文件夹，按文件内容查找完全相同的副本。",
                "选择文件夹…",
                Cmd::Browse,
                "Ctrl+O  添加文件夹",
            ),
            Phase::Idle => (
                "准备扫描",
                "扫描只读取文件。完成后可逐组检查，再选择要清理的副本。",
                "开始扫描",
                Cmd::Scan,
                "F5  开始扫描",
            ),
            Phase::Scan => (
                self.status(),
                "正在检查所选位置，发现的重复文件将按组显示。",
                "停止扫描",
                Cmd::Stop,
                "Esc  停止扫描",
            ),
            Phase::Failed => (
                "部分文件无法扫描",
                "请检查文件夹是否可访问，或查看下方的问题详情。",
                "重新扫描",
                Cmd::Scan,
                "可在「管理位置」中移除不可用的文件夹",
            ),
            Phase::Stopped => (
                "扫描已停止",
                "本次扫描未完成，请重新扫描后再清理。",
                "重新扫描",
                Cmd::Scan,
                "F5  重新扫描",
            ),
            _ if self.results.only_marked => (
                "没有勾选的文件",
                "返回全部结果，勾选要移入回收站的副本。",
                "显示全部",
                Cmd::Marked,
                "每组至少保留一份",
            ),
            _ if self.stats.busy > 0 => (
                "可读取的文件中没有重复项",
                "部分文件正被占用，已跳过。关闭相关程序后可重新扫描。",
                "重新扫描",
                Cmd::Scan,
                "点击底栏的跳过数量查看详情",
            ),
            _ if self.options != Options::default() => (
                "未发现重复文件",
                "当前条件下没有匹配项。可以恢复默认条件，在相同位置重新扫描。",
                "重置条件并扫描",
                Cmd::ClearFilters,
                "F5  按当前条件重新扫描",
            ),
            _ => (
                "未发现重复文件",
                "所选范围内没有符合当前条件的重复文件。可更改类型或添加位置。",
                "添加文件夹…",
                Cmd::Browse,
                "F5  重新扫描",
            ),
        };
        ui::empty_state(
            title,
            desc,
            self.btn("blank-action", btn, EmptyAction, !self.picking, cmd, cx),
            tip,
        )
    }
    fn progress(&self) -> f32 {
        if self.phase == Phase::Recycle {
            self.processed as f32 / self.results.marked.max(1) as f32
        } else if self.phase == Phase::Ready {
            1.
        } else {
            self.stats.bytes as f32 / self.stats.total_bytes.max(1) as f32
        }
    }
    fn stats_panel(&self, l: Layout) -> Div {
        let s = &self.stats;
        let r = &self.results;
        let seconds = s.elapsed.as_secs_f64();
        let time = if seconds < 1. {
            format!("{:.1} ms", seconds * 1000.)
        } else {
            format!("{seconds:.2} s")
        };
        let cats = ui::ranked(
            r.types
                .iter()
                .map(|(k, &(count, amount))| ui::Category {
                    name: k.clone(),
                    count,
                    amount,
                })
                .collect(),
        );
        let top = ui::panel()
            .flex_none()
            .p(px(l.pad))
            .gap(px(l.gap))
            .child(
                ui::row()
                    .child(ui::strong("扫描统计", 15.))
                    .child(ui::spacer())
                    .child(ui::caption(self.status())),
            )
            .child(
                ui::row()
                    .items_baseline()
                    .gap(px(9.))
                    .child(ui::number(num(s.seen), 32.))
                    .child(ui::caption("个文件")),
            )
            .child(ui::progress(self.progress()))
            .child(
                ui::row()
                    .child(ui::metric("重复组", num(r.groups.len())))
                    .child(ui::metric("多余副本", num(r.count - r.groups.len()))),
            )
            .child(
                ui::row()
                    .child(ui::metric("最多可清理", bytes(r.extra)))
                    .child(ui::metric("已勾选容量", bytes(r.marked_size))),
            )
            .when(!l.compact, |d| {
                d.child(div().h(px(1.)).bg(rgb(ui::LINE))).child(
                    ui::row()
                        .child(ui::metric("扫描耗时", time))
                        .child(ui::metric(
                            "平均读取速度",
                            if seconds > 0. {
                                format!("{}/s", bytes((s.bytes as f64 / seconds) as u64))
                            } else {
                                "—".into()
                            },
                        )),
                )
            });
        let lower = ui::panel()
            .flex_1()
            .min_h_0()
            .p(px(l.pad))
            .gap(px(l.gap))
            .child(
                ui::row()
                    .child(ui::strong("重复文件类型", 15.))
                    .child(ui::spacer())
                    .child(ui::caption("按总大小排序")),
            )
            .child(ui::distribution(&cats))
            .when(cats.is_empty(), |d| d.child(ui::caption("暂无重复文件")))
            .child(
                ui::col()
                    .id("legend")
                    .min_h_0()
                    .overflow_y_scroll()
                    .children(cats.iter().enumerate().map(|(i, c)| {
                        ui::legend(i, c.name.clone(), num(c.count as usize), bytes(c.amount))
                    })),
            );
        ui::sidebar().child(top).child(lower)
    }
    fn popup(
        &self,
        at: Point<Pixels>,
        row: Option<Row>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let dismiss = cx.listener(|s, _, _, cx| s.action(Cmd::Close, cx));
        let mut m = Menu::new(window, cx, dismiss);
        let act = |cmd| cx.listener(move |s, _, _, cx| s.action(cmd, cx));
        if let Some(r @ Row(g, Some(i))) = row {
            let ready = self.phase == Phase::Ready;
            m = m
                .item(
                    "reveal",
                    "在资源管理器中显示",
                    "Enter",
                    true,
                    act(Cmd::Reveal),
                )
                .item("copy", "复制文件路径", "Ctrl+C", true, act(Cmd::Copy))
                .separator()
                .item(
                    "check",
                    if self.results.groups[g].files[i].marked {
                        "取消勾选"
                    } else {
                        "勾选此副本"
                    },
                    "Space",
                    ready,
                    act(Cmd::Toggle(r)),
                )
                .item("keep", "只保留此文件", "", ready, act(Cmd::Keep(r)));
        } else {
            m = m
                .item(
                    "pick",
                    "添加文件夹…",
                    "Ctrl+O",
                    !self.busy(),
                    act(Cmd::Browse),
                )
                .item(
                    "rescan",
                    "重新扫描",
                    "F5",
                    !self.busy() && !self.roots.is_empty(),
                    act(Cmd::Scan),
                );
        }
        m.show(at, window.viewport_size())
    }
    fn show_menu(&mut self, at: Point<Pixels>, r: Option<Row>, cx: &mut Context<Self>) {
        if self.dialog.is_none() {
            self.selected = r;
            self.menu = Some((at, r));
            cx.stop_propagation();
            cx.notify();
        }
    }
    fn file_row(&self, r: Row, wide: bool, cx: &Context<Self>) -> AnyElement {
        let Row(g, item) = r;
        let group = &self.results.groups[g];
        let Some(i) = item else {
            return ui::row()
                .w_full()
                .h(px(ui::ROW))
                .px(px(16.))
                .gap(px(12.))
                .bg(rgb(ui::BG))
                .border_b_1()
                .border_color(rgb(ui::LINE))
                .child(ui::strong(format!("第 {} 组", num(g + 1)), 12.))
                .child(ui::caption(format!("{} 个文件", num(group.files.len()))))
                .child(ui::spacer())
                .child(ui::caption(format!("可清理  {}", bytes(group.extra()))))
                .into_any_element();
        };
        let f = &group.files[i];
        let selected = self.selected == Some(r);
        let ready = self.phase == Phase::Ready;
        let check = ui::row()
            .id(("mark", i))
            .w(px(20.))
            .h_full()
            .flex_none()
            .justify_center()
            .when(ready, |d| {
                d.on_click(cx.listener(move |s, _, _, cx| {
                    cx.stop_propagation();
                    s.action(Cmd::Toggle(r), cx);
                }))
            })
            .child(ui::glyph(
                if f.marked { "\u{E73A}" } else { "\u{E739}" },
                15.,
                if f.marked { ui::WHITE } else { ui::MUTED },
            ));
        ui::table_row(("file", (g as u64) << 32 | i as u64), selected)
            .on_click(cx.listener(move |s, e: &ClickEvent, _, cx| {
                s.action(Cmd::Focus(r), cx);
                if e.click_count() == 2 {
                    s.action(Cmd::Reveal, cx);
                }
            }))
            .on_mouse_down(
                MouseButton::Right,
                cx.listener(move |s, e: &MouseDownEvent, _, cx| {
                    s.show_menu(e.position, Some(r), cx)
                }),
            )
            .child(check)
            .child(
                flexible(ui::label(
                    f.path
                        .file_name()
                        .unwrap_or_default()
                        .to_string_lossy()
                        .into_owned(),
                    13.,
                    ui::FG,
                ))
                .text_ellipsis_middle(),
            )
            .child(
                flexible(ui::caption(
                    f.path.parent().unwrap_or(&f.path).display().to_string(),
                ))
                .text_ellipsis_start(),
            )
            .when(wide, |d| {
                d.child(right(ui::caption(date(f)).font_family(ui::NUMBER), 118.))
            })
            .child(right(
                ui::caption(bytes(f.size)).font_family(ui::NUMBER),
                80.,
            ))
            .child(right(
                ui::label(
                    if f.marked { "待移入" } else { "保留" },
                    12.,
                    if f.marked { ui::WHITE } else { ui::MUTED },
                ),
                48.,
            ))
            .into_any_element()
    }
    fn scrollbar(&self, cx: &Context<Self>) -> Stateful<Div> {
        let handle = self.scroll.0.borrow().base_handle.clone();
        div()
            .id("scrollbar")
            .absolute()
            .right_0()
            .top_0()
            .bottom_0()
            .w(px(11.))
            .block_mouse_except_scroll()
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|s, e: &MouseDownEvent, _, cx| {
                    let h = s.scroll.0.borrow().base_handle.clone();
                    let (height, top, thumb) = thumb(&h);
                    if height > thumb {
                        let pos = f32::from(e.position.y - h.bounds().origin.y);
                        s.drag = Some(if (top..top + thumb).contains(&pos) {
                            pos - top
                        } else {
                            thumb / 2.
                        });
                        s.scroll_drag(e.position.y);
                        cx.notify();
                    }
                }),
            )
            .child(
                canvas(
                    |_, _, _| (),
                    move |bounds, _, window, _| {
                        let (height, top, thumb) = thumb(&handle);
                        if height > thumb {
                            window.paint_quad(
                                fill(
                                    Bounds::new(
                                        point(bounds.origin.x + px(3.), bounds.origin.y + px(top)),
                                        size(px(5.), px(thumb)),
                                    ),
                                    rgb(0x606064),
                                )
                                .corner_radii(px(3.)),
                            );
                        }
                    },
                )
                .size_full(),
            )
    }
    fn scroll_drag(&self, y: Pixels) {
        if let Some(grab) = self.drag {
            let h = self.scroll.0.borrow().base_handle.clone();
            let (height, _, thumb) = thumb(&h);
            let fraction = ((f32::from(y - h.bounds().origin.y) - grab) / (height - thumb).max(1.))
                .clamp(0., 1.);
            h.set_offset(point(px(0.), -h.max_offset().y * fraction));
        }
    }
    fn main_panel(&self, l: Layout, wide: bool, cx: &Context<Self>) -> Div {
        let r = &self.results;
        let ready = self.phase == Phase::Ready;
        let mut panel = ui::panel().flex_1().min_w_0().min_h_0();
        if r.count == 0 {
            panel = panel.child(ui::col().flex_1().min_h_0().child(self.blank(cx)));
        } else {
            panel = panel.child(
                ui::heading(format!("重复文件  {}", num(r.count)))
                    .child(self.btn(
                        "oldest",
                        "保留最早",
                        Opt(false),
                        ready,
                        Cmd::Select(Keep::Oldest),
                        cx,
                    ))
                    .child(self.btn(
                        "newest",
                        "保留最新",
                        Opt(false),
                        ready,
                        Cmd::Select(Keep::Newest),
                        cx,
                    ))
                    .child(self.btn(
                        "first",
                        "保留首项",
                        Opt(false),
                        ready,
                        Cmd::Select(Keep::First),
                        cx,
                    ))
                    .child(ui::divider())
                    .child(self.btn(
                        "clear",
                        "清空勾选",
                        Opt(false),
                        ready && r.marked > 0,
                        Cmd::Clear,
                        cx,
                    ))
                    .child(self.btn(
                        "marked",
                        format!("已勾选  {}", num(r.marked)),
                        Opt(r.only_marked),
                        ready,
                        Cmd::Marked,
                        cx,
                    )),
            );
            if r.rows.is_empty() {
                panel = panel.child(self.blank(cx));
            } else {
                let header = ui::table_header()
                    .child(div().w(px(20.)).flex_none())
                    .child(flexible(ui::caption("文件名")))
                    .child(flexible(ui::caption("所在文件夹")))
                    .when(wide, |d| d.child(right(ui::caption("修改时间"), 118.)))
                    .child(right(ui::caption("大小"), 80.))
                    .child(right(ui::caption("状态"), 48.));
                let entity = cx.entity();
                let list = uniform_list("matches", r.rows.len(), move |range, _, cx| {
                    entity.update(cx, |s, cx| {
                        range
                            .filter_map(|i| {
                                s.results.rows.get(i).map(|row| s.file_row(*row, wide, cx))
                            })
                            .collect()
                    })
                })
                .track_scroll(&self.scroll)
                .size_full();
                panel = panel.child(header).child(
                    div()
                        .relative()
                        .flex_1()
                        .min_h_0()
                        .overflow_hidden()
                        .child(list)
                        .child(self.scrollbar(cx)),
                );
                if let Some(f) = self.current() {
                    panel = panel.child(
                        ui::detail()
                            .child(
                                ui::col()
                                    .flex_1()
                                    .min_w_0()
                                    .gap(px(3.))
                                    .child(
                                        div()
                                            .id("full-path")
                                            .max_h(px(64.))
                                            .overflow_y_scroll()
                                            .text_size(px(12.))
                                            .child(f.path.display().to_string()),
                                    )
                                    .child(ui::caption(format!(
                                        "修改于 {}    ·    {} 字节",
                                        date(f),
                                        num(f.size as usize)
                                    ))),
                            )
                            .child(self.btn(
                                "locate",
                                "定位文件",
                                Opt(false),
                                true,
                                Cmd::Reveal,
                                cx,
                            ))
                            .child(self.btn(
                                "copy-path",
                                "复制路径",
                                Opt(false),
                                true,
                                Cmd::Copy,
                                cx,
                            )),
                    );
                }
            }
        }
        if !l.sidebar && self.phase != Phase::Idle {
            panel = panel.child(ui::progress(self.progress())).child(
                ui::detail()
                    .child(ui::caption(format!(
                        "{}    ·    扫描 {} 个文件    ·    {} 组    ·    可清理 {}",
                        self.status(),
                        num(self.stats.seen),
                        num(r.groups.len()),
                        bytes(r.extra)
                    )))
                    .child(ui::spacer())
                    .child(ui::caption(format!("勾选 {}", bytes(r.marked_size)))),
            );
        }
        panel
    }
    fn overlay(&self, d: Dialog, cx: &Context<Self>) -> Div {
        let r = &self.results;
        if d == Dialog::Confirm {
            return ui::confirmation(
                "将勾选的副本移入回收站？",
                format!(
                    "共 {} 个文件（{}），其余 {} 个保留。每组至少留一份。文件已变化、无法校验或不支持回收时会跳过。可在 Windows 回收站还原，清空后无法还原。",
                    num(r.marked),
                    bytes(r.marked_size),
                    num(r.count - r.marked)
                ),
                self.btn("back", "取消", Secondary, true, Cmd::Close, cx),
                self.btn("confirm", "确认移入", Primary, true, Cmd::Apply, cx),
            );
        }
        let mut panel = ui::panel().w(px(600.)).p(px(20.)).gap(px(16.));
        if d == Dialog::Sources {
            panel = panel
                .child(ui::strong(format!("扫描位置  {}", self.roots.len()), 16.))
                .child(
                    ui::col()
                        .id("roots")
                        .max_h(px(290.))
                        .overflow_y_scroll()
                        .children(self.roots.iter().enumerate().map(|(i, p)| {
                            ui::row()
                                .flex_none()
                                .py(px(7.))
                                .gap(px(10.))
                                .border_b_1()
                                .border_color(rgb(ui::LINE))
                                .child(ui::glyph("\u{E838}", 14., ui::MUTED))
                                .child(div().flex_1().min_w_0().child(p.display().to_string()))
                                .child(self.btn(
                                    ("remove", i),
                                    "移除",
                                    Opt(false),
                                    true,
                                    Cmd::Remove(i),
                                    cx,
                                ))
                        })),
                )
                .child(ui::caption(
                    "移除位置只会更改扫描范围，磁盘上的文件会保留。",
                ))
                .child(
                    ui::row()
                        .gap(px(8.))
                        .child(self.btn(
                            "add-more",
                            "添加文件夹…",
                            Secondary,
                            true,
                            Cmd::Browse,
                            cx,
                        ))
                        .child(self.btn(
                            "clear-roots",
                            "全部移除",
                            Secondary,
                            !self.roots.is_empty(),
                            Cmd::ClearRoots,
                            cx,
                        ))
                        .child(ui::spacer())
                        .child(self.btn("done", "完成", Primary, true, Cmd::Close, cx)),
                );
        } else {
            panel = panel
                .child(ui::strong("处理详情", 16.))
                .child(
                    ui::col()
                        .id("report")
                        .max_h(px(260.))
                        .overflow_y_scroll()
                        .gap(px(12.))
                        .when(!self.report.is_empty(), |d| d.child(self.report.clone()))
                        .child(format!(
                            "扫描跳过 {} 项，遇到 {} 个问题。",
                            num(self.stats.skipped), num(self.stats.errors)
                        ))
                        .when(self.stats.sidecars > 0, |d| {
                            d.child(format!(
                                "已排除 {} 个 SQLite 数据库辅助文件，避免清理正在使用的日志和共享内存。",
                                num(self.stats.sidecars)
                            ))
                        })
                        .when_some(self.stats.first_busy.clone(), |d, path| {
                            d.child(format!(
                                "{} 项正被其他程序占用，已跳过。关闭相关程序后可按 F5 重新扫描。",
                                num(self.stats.busy)
                            ))
                            .child(ui::caption("首个占用项"))
                            .child(path)
                        })
                        .when(self.stats.skipped > self.stats.sidecars + self.stats.busy, |d| {
                            d.child(format!(
                                "其他跳过项共 {} 项，包括系统文件、链接、离线文件或重复路径。",
                                num(self.stats.skipped - self.stats.sidecars - self.stats.busy)
                            ))
                        })
                        .when_some(self.stats.first_error.clone(), |d, e| {
                            d.child(format!("首个问题  {e}"))
                        }),
                )
                .child(ui::row().justify_end().child(self.btn(
                    "ok",
                    "关闭",
                    Primary,
                    true,
                    Cmd::Close,
                    cx,
                )));
        }
        ui::row()
            .absolute()
            .inset_0()
            .occlude()
            .justify_center()
            .bg(rgba(0x00000080))
            .child(panel)
    }
}
fn thumb(handle: &ScrollHandle) -> (f32, f32, f32) {
    let height = f32::from(handle.bounds().size.height);
    let max = f32::from(handle.max_offset().y);
    let thumb = (height * height / (height + max).max(1.))
        .max(30.)
        .min(height);
    let top = (-f32::from(handle.offset().y) / max.max(1.)).clamp(0., 1.) * (height - thumb);
    (height, top, thumb)
}
impl Render for Cleaner {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let size = window.viewport_size();
        let l = Layout::new(size);
        let wide = if l.sidebar {
            size.width >= px(1100.)
        } else {
            size.width >= px(795.)
        };
        let body = ui::workspace()
            .on_mouse_down(
                MouseButton::Right,
                cx.listener(|s, e: &MouseDownEvent, _, cx| s.show_menu(e.position, None, cx)),
            )
            .child(self.main_panel(l, wide, cx))
            .when(l.sidebar && self.phase != Phase::Idle, |d| {
                d.child(self.stats_panel(l))
            });
        let status = if self.phase == Phase::Recycle {
            format!(
                "已处理 {} / {} 个文件",
                num(self.processed),
                num(self.results.marked)
            )
        } else if !self.note.is_empty() {
            self.note.clone()
        } else if !self.report.is_empty()
            && self.results.marked == 0
            && self.phase != Phase::Stopped
        {
            self.report.clone()
        } else if self.phase == Phase::Scan && self.stats.enumerated {
            format!(
                "已检查 {} / {} 个同大小文件    ·    已读取 {}",
                num(self.stats.checked),
                num(self.stats.total),
                bytes(self.stats.bytes)
            )
        } else if self.phase == Phase::Stopped {
            "结果不完整，请重新扫描后再清理".into()
        } else if self.results.marked > 0 {
            format!(
                "将移入回收站 {} 个文件，共 {}",
                num(self.results.marked),
                bytes(self.results.marked_size)
            )
        } else if self.results.count > 0 {
            "勾选要清理的副本，每组至少保留一份".into()
        } else {
            "按内容精确匹配，跳过空文件和链接".into()
        };
        let footer = ui::footer()
            .child(ui::glyph("\u{E72E}", 12., ui::MUTED))
            .child(ui::caption(self.status()))
            .child(ui::divider())
            .child(flexible(ui::caption(status)))
            .when(
                self.stats.errors + self.stats.skipped > 0
                    || self.stats.first_error.is_some()
                    || !self.report.is_empty(),
                |d| {
                    d.child(self.btn(
                        "info",
                        if self.stats.skipped + self.stats.errors == 0 {
                            "处理详情  ›".to_owned()
                        } else if self.stats.errors == 0 {
                            format!("已跳过 {} 项  ›", num(self.stats.skipped))
                        } else {
                            format!(
                                "扫描跳过 {}  ·  问题 {}  ›",
                                self.stats.skipped, self.stats.errors
                            )
                        },
                        Opt(false),
                        !self.busy(),
                        Cmd::Info,
                        cx,
                    ))
                },
            )
            .when(
                l.secondary && self.phase == Phase::Ready && self.current().is_some(),
                |d| d.child(ui::caption("Space  勾选     Ctrl+C  复制路径")),
            )
            .when(self.phase != Phase::Recycle, |d| {
                d.child(ui::caption(if self.phase == Phase::Scan {
                    "Esc  停止"
                } else if self.roots.is_empty() {
                    "Ctrl+O  添加文件夹"
                } else {
                    "F5  扫描"
                }))
            });
        let mut root = ui::root()
            .id("cleaner")
            .track_focus(&self.focus)
            .on_key_down(cx.listener(Self::key))
            .on_drop(cx.listener(|s, p: &ExternalPaths, _, cx| {
                if !s.busy() && s.dialog.is_none() && s.menu.is_none() {
                    s.add(p.paths().to_vec());
                    cx.notify();
                }
            }))
            .on_mouse_move(cx.listener(|s, e: &MouseMoveEvent, _, cx| {
                if s.drag.is_some() {
                    if e.pressed_button == Some(MouseButton::Left) {
                        s.scroll_drag(e.position.y);
                    } else {
                        s.drag = None;
                    }
                    cx.notify();
                }
            }))
            .on_mouse_up(MouseButton::Left, cx.listener(|s, _, _, _| s.drag = None))
            .child(self.top(cx))
            .child(self.tools(l, cx))
            .child(body)
            .child(footer);
        if let Some((at, r)) = self.menu {
            root = root.child(self.popup(at, r, window, cx));
        }
        if let Some(d) = self.dialog {
            root = root.child(self.overlay(d, cx));
        }
        root
    }
}
