//! The one screen: the drive on the left, what can go on the right.

use std::cell::Cell;
use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::sync::Arc;
use std::sync::atomic::Ordering::Relaxed;
use std::time::Duration;

use diskos_core::*;
use diskos_core::size as amount;
use gpui_kit::prelude::*;
use gpui_kit::*;

use crate::look::*;
use crate::recycle::recycle;
use crate::settings::Settings;

const LEFT: f32 = 410.;
/// So many places are listed for one line.
const PLACES: usize = 6;

pub struct Diskos {
    drives: Vec<String>,
    root: String,
    /// Nothing while Diskos looks.
    report: Option<Report>,
    progress: Arc<Progress>,
    picked: HashSet<usize>,
    open: Option<usize>,
    slice: Option<usize>,
    ring: Rc<Cell<Bounds<Pixels>>>,
    menu: bool,
    asking: bool,
    moving: bool,
    said: Option<SharedString>,
    settings: Settings,
    focus: FocusHandle,
    _watch: Subscription,
}

fn part_name(part: Part) -> &'static str {
    match part {
        Part::Programs => "programs and games",
        Part::Files => "your files",
        Part::Apps => "app data",
        Part::Windows => "Windows",
    }
}

impl Diskos {
    pub fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        let drives = drives();
        let home = std::env::var("SYSTEMDRIVE").map(|d| d + "\\").unwrap_or_default();
        // Tests look at a folder of their own.
        let root = std::env::var("DISKOS_ROOT").ok().or_else(|| drives.iter().find(|d| **d == home).or(drives.first()).cloned()).unwrap_or(home);
        let mut this = Self {
            drives,
            root,
            report: None,
            progress: Arc::default(),
            picked: HashSet::new(),
            open: None,
            slice: None,
            ring: Rc::default(),
            menu: false,
            asking: false,
            moving: false,
            said: None,
            settings: Settings::load(),
            focus: cx.focus_handle(),
            _watch: cx.observe_window_appearance(window, |this, window, cx| this.apply_look(window, cx)),
        };
        this.apply_look(window, cx);
        this.focus.focus(window, cx);
        this.look(cx);
        this
    }

    fn apply_look(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let system = matches!(window.appearance(), WindowAppearance::Dark | WindowAppearance::VibrantDark);
        set_dark(self.settings.dark().unwrap_or(system));
        cx.notify();
    }

    /// Reads the drive. A look that was still running stops.
    fn look(&mut self, cx: &mut Context<Self>) {
        self.progress.stop.store(true, Relaxed);
        self.progress = Arc::default();
        (self.report, self.open, self.slice, self.asking) = (None, None, None, false);
        self.picked.clear();
        let (progress, root) = (self.progress.clone(), PathBuf::from(&self.root));
        let work = cx.background_executor().spawn({
            let progress = progress.clone();
            async move { scan(&root, &Catalog::new(), &progress) }
        });
        cx.spawn({
            let progress = progress.clone();
            async move |this, cx| {
                let report = work.await;
                let _ = this.update(cx, |this, cx| {
                    if !progress.stop.load(Relaxed) {
                        this.picked = (0..report.findings.len()).filter(|i| report.findings[*i].can_go()).collect();
                        this.report = Some(report);
                        cx.notify();
                    }
                });
            }
        })
        .detach();
        cx.spawn(async move |this, cx| {
            loop {
                cx.background_executor().timer(Duration::from_millis(100)).await;
                if progress.stop.load(Relaxed) || !this.update(cx, |this, cx| { cx.notify(); this.report.is_none() }).unwrap_or(false) {
                    break;
                }
            }
        })
        .detach();
        cx.notify();
    }

    fn say(&mut self, words: impl Into<SharedString>, cx: &mut Context<Self>) {
        let words = words.into();
        self.said = Some(words.clone());
        cx.spawn(async move |this, cx| {
            cx.background_executor().timer(Duration::from_secs(5)).await;
            let _ = this.update(cx, |this, cx| if this.said.as_ref() == Some(&words) {
                this.said = None;
                cx.notify();
            });
        })
        .detach();
        cx.notify();
    }

    fn chosen(&self) -> Vec<&Finding> {
        let all = self.report.iter().flat_map(|r| r.findings.iter().enumerate());
        all.filter(|(i, _)| self.picked.contains(i)).map(|(_, f)| f).collect()
    }

    /// What the user picked and may move from here. Their own files are never part of it.
    fn movable(&self) -> Vec<&Finding> {
        self.chosen().into_iter().filter(|f| f.can_go()).collect()
    }

    fn copy(&mut self, cx: &mut Context<Self>) {
        let words = text(&self.chosen());
        cx.write_to_clipboard(ClipboardItem::new_string(words));
        self.say("Copied. Now paste it to your agent.", cx);
    }

    fn move_away(&mut self, cx: &mut Context<Self>) {
        if !self.settings.recycle() || self.moving {
            return;
        }
        let work: Vec<Finding> = self.movable().into_iter().cloned().collect();
        (self.asking, self.moving) = (false, true);
        let work = cx.background_executor().spawn(async move {
            let catalog = Catalog::new();
            // Minutes may have passed since Diskos looked.
            let paths: Vec<PathBuf> = work.iter().flat_map(|f| f.paths.iter().filter(|p| still(&f.known, p, &catalog)).cloned()).collect();
            // One at a time, so that one that is in use does not hold back the others.
            paths.iter().filter(|p| !recycle(std::slice::from_ref(p))).count()
        });
        cx.spawn(async move |this, cx| {
            let left = work.await;
            let _ = this.update(cx, |this, cx| {
                this.moving = false;
                this.say(match left {
                    0 => "It is in the Recycle Bin. Empty it to get the space.".to_string(),
                    1 => "One folder stayed, a program may be using it.".to_string(),
                    n => format!("{n} folders stayed, a program may be using them."),
                }, cx);
                this.look(cx);
            });
        })
        .detach();
        cx.notify();
    }

    fn top(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let control = |id: &'static str, area| div().id(id).flex().flex_none().items_center().justify_center().w(px(46.)).h_full().window_control_area(area).hover(|s| s.bg(rgb(ui().line))).child(icon(id, 15., ui().ink));
        div().flex().flex_none().items_center().h(px(52.)).pl(px(20.)).gap(px(10.)).child(mark(22.)).child(div().text_size(px(15.)).font_weight(FontWeight::SEMIBOLD).child("Diskos"))
            .child(div().flex_1().h_full().window_control_area(WindowControlArea::Drag))
            .child(div().id("settings").flex().items_center().justify_center().size(px(34.)).rounded(px(9.)).cursor_pointer().hover(|s| s.bg(rgb(ui().line))).child(icon("settings", 17., ui().muted)).on_click(cx.listener(|this, _, _, cx| {
                this.menu = !this.menu;
                cx.notify();
            })))
            .child(div().flex().h_full().child(control("win-min", WindowControlArea::Min)).child(control("win-max", WindowControlArea::Max)).child(control("win-close", WindowControlArea::Close)))
    }

    fn drive(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let c = ui();
        let now = space(Path::new(&self.root)).unwrap_or_default();
        let mut sizes: Vec<(u64, String)> = Vec::new();
        let (big, small, colors): (String, String, Vec<(f32, f32, u32)>);
        if let Some(report) = &self.report {
            sizes.push((report.can_go(), "can go".into()));
            let mut parts = report.parts.clone();
            parts.sort_by_key(|p| std::cmp::Reverse(p.1));
            sizes.extend(parts.iter().map(|p| (p.1, part_name(p.0).into())));
            let shown = &sizes[self.slice.unwrap_or(0)];
            (big, small) = (amount(shown.0), shown.1.clone());
            let all = slices(&sizes.iter().map(|s| s.0).collect::<Vec<_>>());
            colors = all.iter().enumerate().map(|(i, (from, to))| (*from, *to, if i == 0 { c.go } else { c.rest[i - 1] })).collect();
        } else {
            let read = self.progress.bytes.load(Relaxed);
            (big, small) = (amount(read), "looked at".into());
            let part = (read as f32 / (now.total - now.free).max(1) as f32).min(1.);
            colors = vec![(0., part, c.rest[0]), (part, 1., c.rest[3])];
        }
        let seen: Vec<(f32, f32)> = colors.iter().map(|s| (s.0, s.1)).collect();
        let area = self.ring.clone();
        let ready = self.report.is_some();
        div().flex().flex_col().flex_none().items_center().justify_center().w(px(LEFT)).pb(px(40.))
            .child(
                div().id("ring").relative().size(px(RING)).flex().flex_col().items_center().justify_center()
                    .child(canvas(move |bounds, _, _| area.set(bounds), |_, _, _, _| ()).absolute().size_full())
                    .child(ring(colors))
                    .child(div().text_size(px(42.)).line_height(px(46.)).font_weight(FontWeight::SEMIBOLD).child(big))
                    .child(div().mt(px(6.)).text_size(px(15.)).text_color(rgb(c.muted)).child(small))
                    .on_mouse_move(cx.listener(move |this, event: &MouseMoveEvent, _, cx| {
                        let from = event.position - this.ring.get().center();
                        let slice = if ready { slice_at(&seen, from.x.into(), from.y.into()) } else { None };
                        if slice != this.slice {
                            this.slice = slice;
                            cx.notify();
                        }
                    }))
                    .on_hover(cx.listener(|this, inside: &bool, _, cx| if !inside && this.slice.take().is_some() { cx.notify() })),
            )
            .child(div().mt(px(32.)).flex().gap(px(4.)).child(div().font_weight(FontWeight::SEMIBOLD).child(format!("{} free", amount(now.free)))).child(div().text_color(rgb(c.muted)).child(format!("of {} on {}", amount(now.total), &self.root[..self.root.len().min(2)]))))
            .child(div().mt(px(6.)).text_size(px(13.)).text_color(rgb(c.muted)).child(if self.settings.recycle() { "Nothing moves until you say so." } else { "Diskos looks and explains. It deletes nothing." }))
            .child(
                div().mt(px(14.)).flex().gap(px(4.)).text_size(px(13.))
                    .when(self.drives.len() > 1, |d| d.children(self.drives.iter().enumerate().map(|(i, name)| {
                        let to = name.clone();
                        word(("drive", i), name[..2].to_string(), false).when(*name == self.root, |d| d.bg(rgb(c.line)).font_weight(FontWeight::SEMIBOLD)).on_click(cx.listener(move |this, _, _, cx| {
                            this.root = to.clone();
                            this.look(cx);
                        }))
                    }).collect::<Vec<_>>()))
                    .child(word("again", "Look again", false).text_color(rgb(c.muted)).when(!ready, |d| d.invisible()).on_click(cx.listener(|this, _, _, cx| this.look(cx)))),
            )
    }

    fn details(&self, i: usize, f: &Finding, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let c = ui();
        let line = |name: &'static str, words: String| div().flex().gap(px(12.)).child(div().flex_none().w(px(104.)).text_color(rgb(c.muted)).child(name)).child(div().flex_1().min_w_0().child(words));
        let more = f.paths.len().saturating_sub(PLACES);
        let places = div().flex().gap(px(12.)).child(div().flex_none().w(px(104.)).text_color(rgb(c.muted)).child("Where")).child(
            div().flex_1().min_w_0().flex().flex_col().gap(px(2.)).children(f.paths.iter().take(PLACES).enumerate().map(|(n, path)| {
                let to = path.clone();
                div().id(("place", i * PLACES + n)).flex().gap(px(6.)).cursor_pointer().hover(|s| s.underline()).child(icon("folder", 14., c.muted).mt(px(3.))).child(div().flex_1().min_w_0().child(path.display().to_string())).on_click(cx.listener(move |_, _, _, cx| cx.reveal_path(&to)))
            }).collect::<Vec<_>>()).when(more > 0, |d| d.child(div().text_color(rgb(c.muted)).child(format!("and {more} more")))),
        );
        div().flex().flex_col().gap(px(8.)).pl(px(46.)).pr(px(12.)).pb(px(16.)).text_size(px(13.))
            .child(line("What it is", f.known.what.clone()))
            .child(line("If it goes", f.known.gone.clone()))
            .when(!f.known.back.is_empty(), |d| d.child(line("To get it back", f.known.back.clone())))
            .child(line("Proof", f.known.proof.clone()))
            .child(places)
    }

    fn row(&self, i: usize, f: &Finding, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let c = ui();
        let (picked, open) = (self.picked.contains(&i), self.open == Some(i));
        // Green is for what can go, also here.
        let (fill, tick) = if f.can_go() { (c.go, c.on_go) } else { (c.ink, c.paper) };
        div().flex().flex_col().flex_none().border_t_1().border_color(rgb(c.line)).child(
            div().id(("row", i)).flex().items_center().h(px(60.)).pr(px(12.)).cursor_pointer().hover(|s| s.bg(rgb(c.hover)))
                .child(
                    div().id(("pick", i)).flex().flex_none().items_center().justify_center().w(px(46.)).h_full()
                        .child(div().flex().items_center().justify_center().size(px(20.)).rounded_full().border_1().map(|d| if picked { d.bg(rgb(fill)).border_color(rgb(fill)).child(icon("check", 13., tick)) } else { d.border_color(rgb(c.edge)) }))
                        .on_click(cx.listener(move |this, _, _, cx| {
                            cx.stop_propagation();
                            if !this.picked.remove(&i) {
                                this.picked.insert(i);
                            }
                            cx.notify();
                        })),
                )
                .child(div().flex_1().min_w_0().child(div().truncate().font_weight(FontWeight::SEMIBOLD).child(f.known.name.clone())).child(div().truncate().text_size(px(13.)).text_color(rgb(c.muted)).child(f.known.why.clone())))
                .child(div().flex_none().pl(px(12.)).child(amount(f.size)))
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.open = (this.open != Some(i)).then_some(i);
                    cx.notify();
                })),
        )
        .when(open, |d| d.child(self.details(i, f, cx)))
    }

    fn findings(&self, cx: &mut Context<Self>) -> AnyElement {
        let c = ui();
        let quiet = |words: &'static str| div().flex().flex_1().items_center().justify_center().text_color(rgb(c.muted)).child(words).into_any_element();
        let Some(report) = &self.report else { return quiet("Looking for what can go…") };
        if report.findings.is_empty() {
            return quiet("Nothing here is worth your time.");
        }
        let title = |words: &'static str| div().flex_none().px(px(12.)).pb(px(6.)).text_size(px(13.)).text_color(rgb(c.muted)).child(words).into_any_element();
        let mut all = Vec::new();
        for (go, words) in [(true, "Can be made again"), (false, "Your decision")] {
            let rows: Vec<_> = report.findings.iter().enumerate().filter(|(_, f)| f.can_go() == go).map(|(i, f)| self.row(i, f, cx).into_any_element()).collect();
            if !rows.is_empty() {
                if !all.is_empty() {
                    all.push(div().flex_none().h(px(22.)).into_any_element());
                }
                all.push(title(words));
                all.extend(rows);
            }
        }
        div().id("findings").flex().flex_col().flex_1().min_h_0().overflow_y_scroll().pt(px(14.)).children(all).into_any_element()
    }

    fn bottom(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let c = ui();
        let (sum, away) = (self.chosen().iter().map(|f| f.size).sum::<u64>(), self.movable().iter().map(|f| f.size).sum::<u64>());
        let manual = self.settings.recycle();
        div().flex().flex_none().items_center().gap(px(8.)).h(px(76.)).pl(px(12.)).when(self.report.is_some(), |d| {
            d.child(div().font_weight(FontWeight::SEMIBOLD).child(amount(sum))).child(div().flex_1().text_color(rgb(c.muted)).child("selected"))
                .when(manual && away > 0, |d| d.child(if self.moving {
                    word("moving", "Moving…", false).text_color(rgb(c.muted))
                } else {
                    word("bin", "Move to Recycle Bin", false).on_click(cx.listener(|this, _, _, cx| {
                        this.asking = true;
                        cx.notify();
                    }))
                }))
                .when(sum > 0, |d| d.child(word("copy", "Copy for my agent", true).on_click(cx.listener(|this, _, _, cx| this.copy(cx)))))
        })
    }

    /// What lies over the screen. A click next to it closes it.
    fn over(&self, inside: Div, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        div().id("over").absolute().inset_0().occlude().on_any_mouse_down(cx.listener(|this, _, _, cx| this.close(cx)))
            .when(self.asking, |d| d.flex().items_center().justify_center().bg(rgba(0x00000066)))
            .child(inside.bg(rgb(ui().paper)).border_1().border_color(rgb(ui().line)).rounded(px(14.)).shadow_lg().on_any_mouse_down(|_, _, cx| cx.stop_propagation()))
    }

    fn close(&mut self, cx: &mut Context<Self>) {
        (self.menu, self.asking) = (false, false);
        cx.notify();
    }

    fn settings_menu(&self, cx: &mut Context<Self>) -> Div {
        let c = ui();
        let now = self.settings.dark();
        let looks = [("Windows", None), ("Light", Some(false)), ("Dark", Some(true))].map(|(name, dark)| {
            word(name, name, false).when(now == dark, |d| d.bg(rgb(c.line)).font_weight(FontWeight::SEMIBOLD)).on_click(cx.listener(move |this, _, window, cx| {
                this.settings.set_dark(dark);
                this.apply_look(window, cx);
            }))
        });
        let on = self.settings.recycle();
        let switch = div().flex().flex_none().items_center().w(px(38.)).h(px(22.)).p(px(3.)).rounded_full().bg(rgb(if on { c.go } else { c.edge })).when(on, |d| d.justify_end()).child(div().size(px(16.)).rounded_full().bg(rgb(c.paper)));
        div().absolute().top(px(50.)).right(px(16.)).w(px(330.)).p(px(16.)).flex().flex_col().gap(px(14.))
            .child(div().flex().items_center().child(div().flex_1().child("Look")).children(looks))
            .child(
                div().id("manual").flex().items_center().gap(px(16.)).cursor_pointer()
                    .child(div().flex_1().min_w_0().child("Let me move things myself").child(div().mt(px(2.)).text_size(px(13.)).text_color(rgb(c.muted)).child("Adds a button that moves what you picked to the Recycle Bin. At your own risk.")))
                    .child(switch)
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.settings.set_recycle(!on);
                        cx.notify();
                    })),
            )
    }

    fn question(&self, cx: &mut Context<Self>) -> Div {
        let all = self.movable();
        let (sum, count) = (all.iter().map(|f| f.size).sum(), all.iter().map(|f| f.paths.len()).sum::<usize>());
        let folders = if count == 1 { "One folder goes".to_string() } else { format!("{count} folders go") };
        div().w(px(420.)).p(px(24.)).flex().flex_col().gap(px(10.))
            .child(div().text_size(px(18.)).font_weight(FontWeight::SEMIBOLD).child(format!("Move {} to the Recycle Bin?", amount(sum))))
            .child(div().text_color(rgb(ui().muted)).child(format!("{folders} there, and you can put them back. The space is free only after you empty the bin. Close your programs first. This is at your own risk.")))
            .child(div().mt(px(10.)).flex().justify_end().items_center().gap(px(8.)).child(word("no", "Cancel", false).on_click(cx.listener(|this, _, _, cx| this.close(cx)))).child(word("yes", "Move them", true).on_click(cx.listener(|this, _, _, cx| this.move_away(cx)))))
    }
}

impl Render for Diskos {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let over = if self.asking { Some(self.question(cx)) } else if self.menu { Some(self.settings_menu(cx)) } else { None };
        div().track_focus(&self.focus).relative().size_full().flex().flex_col().bg(rgb(ui().paper)).font_family("Inter").text_size(px(14.)).text_color(rgb(ui().ink))
            .on_key_down(cx.listener(|this, event: &KeyDownEvent, _, cx| if event.keystroke.key == "escape" { this.close(cx) }))
            .child(self.top(cx))
            .child(div().flex().flex_1().min_h_0().child(self.drive(cx)).child(div().flex().flex_col().flex_1().min_w_0().pr(px(34.)).child(self.findings(cx)).child(self.bottom(cx))))
            .children(self.said.clone().map(|words| div().absolute().bottom(px(20.)).left(px(20.)).max_w(px(LEFT - 40.)).px(px(14.)).py(px(9.)).rounded(px(10.)).bg(rgb(ui().ink)).text_color(rgb(ui().paper)).text_size(px(13.)).child(words)))
            .children(over.map(|o| self.over(o, cx)))
    }
}
