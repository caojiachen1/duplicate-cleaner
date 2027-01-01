#![windows_subsystem = "windows"]
mod engine;
mod view;
use engine::{Cancel, Event, Group, Keep, Kind, Options, Stats};
use gpui::{prelude::*, *};
use gpui_dark_tools as ui;
use std::{
    collections::BTreeMap,
    path::PathBuf,
    sync::atomic::Ordering::Relaxed,
    time::{Duration, Instant},
};

#[derive(Clone, Copy, Debug, PartialEq)]
enum Phase {
    Idle,
    Scan,
    Stopped,
    Ready,
    Recycle,
    Failed,
}
#[derive(Clone, Copy, PartialEq)]
enum Dialog {
    Sources,
    Confirm,
    Notice,
}
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
struct Row(usize, Option<usize>);
#[derive(Clone, Copy)]
enum Cmd {
    Browse,
    Sources,
    Remove(usize),
    ClearRoots,
    Scan,
    Stop,
    Name(bool),
    Filter(Kind),
    Subdirs,
    Min,
    ClearFilters,
    Select(Keep),
    Clear,
    Marked,
    Focus(Row),
    Toggle(Row),
    Keep(Row),
    Reveal,
    Copy,
    Ask,
    Apply,
    Close,
    Info,
}
#[derive(Default)]
struct Results {
    groups: Vec<Group>,
    rows: Vec<Row>,
    count: usize,
    extra: u64,
    marked: usize,
    marked_size: u64,
    categories: std::cell::OnceCell<Vec<ui::Category>>,
    types: BTreeMap<String, (u64, u64)>,
    only_marked: bool,
}
impl Results {
    fn push(&mut self, g: Group) {
        self.categories.take();
        self.count += g.files.len();
        self.extra += g.extra();
        for f in &g.files {
            let ext = f
                .path
                .extension()
                .and_then(|s| s.to_str())
                .unwrap_or("无扩展名")
                .to_uppercase();
            let v = self.types.entry(ext).or_default();
            v.0 += 1;
            v.1 += f.size;
        }
        let idx = self.groups.len();
        self.rows.push(Row(idx, None));
        self.rows
            .extend((0..g.files.len()).map(|i| Row(idx, Some(i))));
        self.groups.push(g);
    }
    fn categories(&self) -> &[ui::Category] {
        self.categories.get_or_init(|| {
            ui::ranked(
                self.types
                    .iter()
                    .map(|(name, &(count, amount))| ui::Category {
                        name: name.clone(),
                        count,
                        amount,
                    })
                    .collect(),
            )
        })
    }
    fn toggle(&mut self, g: usize, i: usize) -> bool {
        if self.only_marked && !self.groups[g].files[i].marked {
            return false;
        }
        if !self.groups[g].toggle(i) {
            return false;
        }
        let file = &self.groups[g].files[i];
        if file.marked {
            self.marked += 1;
            self.marked_size += file.size;
        } else {
            self.marked -= 1;
            self.marked_size -= file.size;
            if self.only_marked {
                // Remove the header as well if the last visible file in this group disappears.
                let index = self.rows.binary_search(&Row(g, Some(i))).unwrap();
                let last = self.rows[index - 1].1.is_none()
                    && self.rows.get(index + 1).is_none_or(|r| r.0 != g);
                self.rows.drain(index - usize::from(last)..=index);
            }
        }
        true
    }
    fn refresh(&mut self) {
        self.rows.clear();
        self.marked = 0;
        self.marked_size = 0;
        for (i, g) in self.groups.iter().enumerate() {
            let mut header = false;
            for (j, f) in g.files.iter().enumerate() {
                if f.marked {
                    self.marked += 1;
                    self.marked_size += f.size;
                } else if self.only_marked {
                    continue;
                }
                if !header {
                    self.rows.push(Row(i, None));
                    header = true;
                }
                self.rows.push(Row(i, Some(j)));
            }
        }
    }
}
struct Cleaner {
    focus: FocusHandle,
    roots: Vec<PathBuf>,
    options: Options,
    phase: Phase,
    stats: Stats,
    results: Results,
    selected: Option<Row>,
    scroll: UniformListScrollHandle,
    drag: Option<f32>,
    menu: Option<(Point<Pixels>, Option<Row>)>,
    dialog: Option<Dialog>,
    picking: bool,
    note: String,
    report: String,
    cancel: Cancel,
    processed: usize,
}
impl Drop for Cleaner {
    fn drop(&mut self) {
        self.cancel.store(true, Relaxed);
    }
}
impl Cleaner {
    fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        let focus = cx.focus_handle();
        focus.focus(window, cx);
        cx.observe_window_activation(window, |s, w, cx| {
            if !w.is_window_active() {
                s.menu = None;
                s.drag = None;
                cx.notify();
            }
        })
        .detach();
        let weak = cx.weak_entity();
        window.on_window_should_close(cx, move |_, cx| {
            weak.upgrade()
                .is_none_or(|v| v.read(cx).phase != Phase::Recycle)
        });
        let roots = std::env::args_os()
            .skip(1)
            .filter_map(|p| std::path::absolute(p).ok())
            .filter(|p| p.is_dir())
            .collect();
        Self {
            focus,
            roots,
            options: Options::default(),
            phase: Phase::Idle,
            stats: Stats::default(),
            results: Results::default(),
            selected: None,
            scroll: Default::default(),
            drag: None,
            menu: None,
            dialog: None,
            picking: false,
            note: String::new(),
            report: String::new(),
            cancel: Cancel::default(),
            processed: 0,
        }
    }
    fn busy(&self) -> bool {
        self.picking || matches!(self.phase, Phase::Scan | Phase::Recycle)
    }
    fn reset_list(&mut self) {
        self.selected = None;
        self.scroll = Default::default();
        self.drag = None;
    }
    fn reset(&mut self) {
        self.phase = Phase::Idle;
        self.menu = None;
        self.reset_list();
        self.results = Results::default();
        self.stats = Stats::default();
        self.note.clear();
        self.report.clear();
    }
    fn add(&mut self, paths: Vec<PathBuf>) {
        let before = self.roots.len();
        for p in paths {
            if p.is_dir() && !self.roots.contains(&p) {
                self.roots.push(p);
            }
        }
        if self.roots.len() != before {
            self.reset();
        } else {
            self.note = "请选择尚未添加的文件夹".into();
        }
    }
    fn browse(&mut self, cx: &mut Context<Self>) {
        self.picking = true;
        let dialog = cx.prompt_for_paths(PathPromptOptions {
            files: false,
            directories: true,
            multiple: true,
            prompt: Some("添加文件夹".into()),
        });
        cx.spawn(async move |this, cx| {
            let value = dialog.await;
            let _ = this.update(cx, |s, cx| {
                s.picking = false;
                match value {
                    Ok(Ok(Some(paths))) => s.add(paths),
                    Ok(Ok(None)) => {}
                    _ => s.note = "无法打开选择器，请将文件夹拖入窗口".into(),
                }
                cx.notify();
            });
        })
        .detach();
    }
    fn start(&mut self, cx: &mut Context<Self>) {
        self.reset();
        self.phase = Phase::Scan;
        self.cancel = Cancel::default();
        let (roots, opt, stop) = (self.roots.clone(), self.options, self.cancel.clone());
        self.run(move |tx| engine::scan(roots, opt, stop, tx), cx);
    }
    fn run(&self, job: impl FnOnce(flume::Sender<Event>) + Send + 'static, cx: &mut Context<Self>) {
        let (tx, rx) = flume::bounded(4096);
        std::thread::spawn(move || job(tx));
        cx.spawn(async move |this, cx| {
            loop {
                let mut next = rx
                    .recv_async()
                    .await
                    .map_err(|_| flume::TryRecvError::Disconnected);
                let again = this
                    .update(cx, |s, cx| {
                        cx.notify();
                        let start = Instant::now();
                        loop {
                            match next {
                                Ok(Event::Progress(stats)) => s.stats = stats,
                                Ok(Event::Found(g)) => s.results.push(g),
                                Ok(Event::Processed(n)) => s.processed = n,
                                Ok(Event::End(stopped)) => {
                                    s.phase = if stopped {
                                        Phase::Stopped
                                    } else if s.stats.errors > 0 && s.results.count == 0 {
                                        Phase::Failed
                                    } else {
                                        Phase::Ready
                                    };
                                    s.note.clear();
                                    s.reset_list();
                                    s.menu = None;
                                    s.results.groups.sort_unstable_by(|a, b| {
                                        b.extra()
                                            .cmp(&a.extra())
                                            .then_with(|| a.files[0].path.cmp(&b.files[0].path))
                                    });
                                    s.results.refresh();
                                    return false;
                                }
                                Ok(Event::Recycled {
                                    ok,
                                    failed,
                                    first_error,
                                }) => {
                                    s.start(cx);
                                    s.report = format!(
                                        "已移入回收站 {} 个，跳过或失败 {} 个。{}",
                                        ok,
                                        failed,
                                        first_error
                                            .map(|e| format!("首个问题  {e}"))
                                            .unwrap_or_default()
                                    );
                                    if failed > 0 {
                                        s.dialog = Some(Dialog::Notice);
                                    }
                                    return false;
                                }
                                Err(flume::TryRecvError::Empty) => return true,
                                Err(flume::TryRecvError::Disconnected) => {
                                    s.reset();
                                    s.phase = Phase::Failed;
                                    s.stats.first_error = Some("后台任务中断，请重新扫描。".into());
                                    return false;
                                }
                            }
                            // Yield between bursts so input and painting can run during a large scan.
                            if start.elapsed() >= Duration::from_millis(4) {
                                return true;
                            }
                            next = rx.try_recv();
                        }
                    })
                    .unwrap_or(false);
                if !again {
                    break;
                }
                if !rx.is_empty() {
                    cx.background_executor()
                        .timer(Duration::from_millis(4))
                        .await;
                }
            }
        })
        .detach();
    }
    fn current(&self) -> Option<&engine::Item> {
        let Row(g, i) = self.selected?;
        self.results.groups.get(g)?.files.get(i?)
    }
    fn action(&mut self, cmd: Cmd, cx: &mut Context<Self>) {
        use Cmd::*;
        if self.picking {
            return;
        }
        if let Some(d) = self.dialog {
            if !matches!(cmd, Close)
                && !matches!(
                    (d, cmd),
                    (Dialog::Confirm, Apply) | (Dialog::Sources, Remove(_) | ClearRoots | Browse)
                )
            {
                return;
            }
        }
        if self.busy() && !matches!(cmd, Stop | Close | Focus(_) | Reveal | Copy) {
            return;
        }
        self.menu = None;
        self.note.clear();
        cx.notify();
        match cmd {
            Close => {
                self.dialog = None;
                self.drag = None;
            }
            Browse => self.browse(cx),
            Sources => self.dialog = Some(Dialog::Sources),
            Remove(i) => {
                self.roots.remove(i);
                self.reset();
            }
            ClearRoots => {
                self.roots.clear();
                self.reset();
            }
            Scan => {
                if self.roots.is_empty() {
                    self.browse(cx)
                } else {
                    self.start(cx)
                }
            }
            Stop => {
                if self.phase == Phase::Scan {
                    self.cancel.store(true, Relaxed);
                    self.note = "正在停止扫描…".into();
                }
            }
            Name(v) => {
                if self.options.same_name != v {
                    self.options.same_name = v;
                    self.reset();
                }
            }
            Filter(v) => {
                if self.options.kind != v {
                    self.options.kind = v;
                    self.reset();
                }
            }
            Subdirs => {
                self.options.recursive = !self.options.recursive;
                self.reset();
            }
            ClearFilters => {
                self.options = Options::default();
                self.start(cx);
            }
            Min => {
                self.options.min = match self.options.min {
                    1 => 1024,
                    1024 => 1048576,
                    1048576 => 10485760,
                    10485760 => 104857600,
                    _ => 1,
                };
                self.reset();
            }
            Select(_) | Clear | Marked if self.phase == Phase::Ready => {
                if matches!(cmd, Marked) {
                    self.results.only_marked = !self.results.only_marked;
                } else {
                    self.results.only_marked = false;
                    for g in &mut self.results.groups {
                        if let Select(rule) = cmd {
                            g.select(rule);
                        } else {
                            for f in &mut g.files {
                                f.marked = false;
                            }
                        }
                    }
                }
                self.results.refresh();
                self.reset_list();
            }
            Focus(r) => self.selected = Some(r),
            Toggle(r @ Row(g, Some(i))) | Keep(r @ Row(g, Some(i)))
                if self.phase == Phase::Ready =>
            {
                self.selected = Some(r);
                if matches!(cmd, Keep(_)) {
                    self.results.groups[g].keep(i);
                    self.results.only_marked = false;
                    self.results.refresh();
                } else if !self.results.toggle(g, i) {
                    self.note = "每组至少保留一份。右键选择「只保留此文件」即可换一份。".into();
                    return;
                }
                if self.results.only_marked {
                    self.selected = None;
                }
            }
            Copy => {
                if let Some(f) = self.current() {
                    cx.write_to_clipboard(ClipboardItem::new_string(f.path.display().to_string()));
                    self.note = "已复制完整路径".into();
                }
            }
            Reveal => {
                if let Some(f) = self.current() {
                    cx.reveal_path(&f.path);
                }
            }
            Ask if self.results.marked > 0 && self.phase == Phase::Ready => {
                self.dialog = Some(Dialog::Confirm)
            }
            Apply if self.dialog == Some(Dialog::Confirm) && self.results.marked > 0 => {
                self.dialog = None;
                self.phase = Phase::Recycle;
                self.processed = 0;
                self.report.clear();
                let plan = self
                    .results
                    .groups
                    .iter()
                    .filter(|g| g.files.iter().any(|f| f.marked))
                    .cloned()
                    .collect();
                self.run(move |tx| engine::recycle(plan, tx), cx);
            }
            Info => self.dialog = Some(Dialog::Notice),
            _ => {}
        }
    }
    fn key(&mut self, e: &KeyDownEvent, _: &mut Window, cx: &mut Context<Self>) {
        use Cmd::*;
        let k = e.keystroke.key.as_str();
        let ctrl = e.keystroke.modifiers.control;
        if self.menu.is_some() || self.dialog.is_some() {
            if k == "escape" {
                self.action(Close, cx);
                return;
            }
            if self.dialog.is_some() {
                return;
            }
            if !matches!(k, "enter" | "space" | "c" | "o" | "f5") {
                return;
            }
        }
        let cmd = match k {
            "o" if ctrl => Browse,
            "c" if ctrl => Copy,
            "f5" if !self.roots.is_empty() => Scan,
            "escape" if self.phase == Phase::Scan => Stop,
            "escape" => {
                self.selected = None;
                Close
            }
            "enter" => Reveal,
            "space" if self.selected.is_some() && !e.is_held => Toggle(self.selected.unwrap()),
            "up" | "down" | "home" | "end" => {
                let rows = &self.results.rows;
                let pos = self.selected.and_then(|r| rows.binary_search(&r).ok());
                let next = match k {
                    "up" => (0..pos.unwrap_or(rows.len()))
                        .rev()
                        .find(|i| rows[*i].1.is_some()),
                    "end" => rows.len().checked_sub(1),
                    "home" => rows.iter().position(|r| r.1.is_some()),
                    _ => (pos.map_or(0, |p| p + 1)..rows.len()).find(|i| rows[*i].1.is_some()),
                };
                let Some(i) = next else { return };
                self.scroll.scroll_to_item(i, ScrollStrategy::Nearest);
                Focus(rows[i])
            }
            _ => return,
        };
        self.action(cmd, cx);
    }
}
fn main() {
    gpui_platform::application().run(|cx| {
        cx.on_window_closed(|cx, _| {
            if cx.windows().is_empty() {
                cx.quit();
            }
        })
        .detach();
        let mut initial = size(px(1280.), px(800.));
        if let Some(display) = cx.primary_display() {
            let available = display.visible_bounds().size;
            initial.width = initial.width.min((available.width - px(40.)).max(px(760.)));
            initial.height = initial
                .height
                .min((available.height - px(60.)).max(px(560.)));
        }
        let bounds = Bounds::centered(None, initial, cx);
        cx.open_window(
            WindowOptions {
                titlebar: Some(TitlebarOptions {
                    title: Some("Duplicate Cleaner  ·  重复文件清理".into()),
                    ..Default::default()
                }),
                window_bounds: Some(WindowBounds::Windowed(bounds)),
                window_min_size: Some(size(px(760.), px(560.))),
                ..Default::default()
            },
            |window, cx| cx.new(|cx| Cleaner::new(window, cx)),
        )
        .detach_and_log_err(cx);
        cx.activate(true);
    });
}
