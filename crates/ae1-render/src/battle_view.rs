//! The battle screen of the first game: the map, the status bar, the store,
//! the battle menu, notifications and the end of the game.
//!
//! Layout follows the original: the map fills the screen; the status bar at
//! the bottom has the player's colour and gold, the menu and exit buttons,
//! the selected unit's attack and armour, the zoom buttons and the end turn.

use std::time::{Duration, Instant};

use ae1_core::battle::{Battle, Color, EndGame, Event, Note, NoteKind, PlayerKind, Text};
use ae1_core::{UnitKind, Xy};
use ae2_render::anim::{SlideKind, Slides};
use ae2_render::battle_view::scaled;
use ae2_render::board::{fit, Camera, MAX_SCALE, MIN_SCALE, ZOOM_STEP};
use primitive_ui::{screen_rect, Canvas, Rect, TextStyle, BODY, CAPTION, TITLE};

use crate::assets::{team_level, Assets, Sprite};
use crate::board::{self, Marks};

/// What the battle asks of the app.
#[derive(Clone, Debug, PartialEq)]
pub enum Request {
    /// Leave for the map list (exit, quit, or the end of the campaign).
    Leave,
    Restart,
    /// Start this mission number.
    Next(u32),
    OpenMission(&'static str),
    /// The end-turn confirmation setting changed in the battle menu.
    ConfirmTurn(bool),
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum Ask {
    Leave,
    Restart,
    Quit,
}

pub struct BattleView {
    pub battle: Battle,
    pub camera: Camera,
    width: i32,
    height: i32,
    pub marks: Marks,
    pub menu: bool,
    objective_open: bool,
    ask: Option<Ask>,
    pub confirm_turn: bool,
    /// The end-turn button was tapped once; a second tap within 4 seconds ends the turn.
    end_armed: Option<Instant>,
    store_info: Option<UnitKind>,
    store_counts: Vec<(UnitKind, u32)>,
    timer_from: Instant,
    note_since: Option<Instant>,
    pending: Vec<Request>,
    /// Units gliding to their squares and skulls in flight.
    pub slides: Slides,
}

const NOTE_TIME: Duration = Duration::from_secs(7);
/// `transition: all ease-out 0.2s` on units.
const SLIDE: Duration = Duration::from_millis(200);

impl BattleView {
    pub fn new(mut battle: Battle, width: i32, height: i32, confirm_turn: bool) -> BattleView {
        battle.start();
        BattleView::new_started(battle, width, height, confirm_turn)
    }

    /// A view over a battle that has already begun (a restart).
    pub fn new_started(battle: Battle, width: i32, height: i32, confirm_turn: bool) -> BattleView {
        let mut v = BattleView {
            battle,
            camera: Camera { scale: 72, x: 0, y: 0 },
            width,
            height,
            marks: Marks::default(),
            menu: false,
            objective_open: false,
            ask: None,
            confirm_turn,
            end_armed: None,
            store_info: None,
            store_counts: Vec::new(),
            timer_from: Instant::now(),
            note_since: Some(Instant::now()),
            pending: Vec::new(),
            slides: Slides::default(),
        };
        v.fit_camera();
        v.after_change();
        v
    }

    fn r(&self, x: i32, y: i32, w: i32, h: i32) -> Rect {
        screen_rect(self.width, x, y, w, h)
    }

    fn px(&self, n: i32) -> i32 {
        screen_rect(self.width, n, 0, 0, 0).x
    }

    fn bar_y(&self) -> i32 {
        self.height - self.px(176)
    }

    pub fn board_rect(&self) -> Rect {
        Rect::new(0, 0, self.width, self.bar_y())
    }

    fn bar(&self, x: i32, w: i32) -> Rect {
        Rect::new(self.px(x), self.bar_y() + self.px(18), self.px(w), self.px(140))
    }

    pub fn menu_button(&self) -> Rect {
        self.bar(16, 150)
    }
    pub fn exit_button(&self) -> Rect {
        self.bar(176, 150)
    }
    fn status_rect(&self) -> Rect {
        self.bar(340, 250)
    }
    fn info_rect(&self) -> Rect {
        self.bar(600, 270)
    }
    pub fn zoom_out_button(&self) -> Rect {
        self.bar(880, 110)
    }
    pub fn zoom_in_button(&self) -> Rect {
        self.bar(1000, 110)
    }
    pub fn end_turn_button(&self) -> Rect {
        self.bar(1120, 128)
    }

    fn fit_camera(&mut self) {
        let b = self.board_rect();
        let (mw, mh) = (self.battle.map.size.width, self.battle.map.size.height);
        self.camera.scale = fit(mw, mh, b.w, b.h);
        self.camera.clamp(mw, mh, b.w, b.h);
    }

    fn focus(&mut self, xy: Xy) {
        let b = self.board_rect();
        let s = self.camera.square();
        let (x, y) = (xy.x * s - self.camera.x, xy.y * s - self.camera.y);
        if x < s || y < s || x > b.w - 2 * s || y > b.h - 2 * s {
            self.camera.center_on(ae2_core::Xy::new(xy.x, xy.y), b.w, b.h);
            self.camera.clamp(self.battle.map.size.width, self.battle.map.size.height, b.w, b.h);
        }
    }

    /// Take the battle's events after anything changed.
    fn after_change(&mut self) {
        for e in self.battle.take_events() {
            match e {
                Event::Focus(xy) => self.focus(xy),
                Event::Attack(a, p) => {
                    // `animationTime = timer.attack - 50`
                    let ms = (self.battle.timers.attack - 50.0).max(80.0) as u64;
                    self.slides.push(SlideKind::Mark, (a.x, a.y), (p.x, p.y), Duration::from_millis(ms), Instant::now());
                }
                Event::Moved(id, from, to) => {
                    self.slides.push(SlideKind::Unit(id), (from.x, from.y), (to.x, to.y), SLIDE, Instant::now());
                }
                Event::Health(xy, d) => self.marks.deltas.push((xy, d)),
                Event::OpenMission(js) => self.pending.push(Request::OpenMission(js)),
                Event::Quit => self.pending.push(Request::Leave),
            }
        }
    }

    /// The marks with the slide on screen now.
    fn marks_now(&self) -> Marks {
        let mut marks = self.marks.clone();
        if let Some((slide, eased)) = self.slides.current(Instant::now()) {
            let (x, y) = Slides::position(&slide, eased);
            match slide.kind {
                SlideKind::Unit(id) => marks.slide = Some((id, x - slide.to.0 as f32, y - slide.to.1 as f32)),
                SlideKind::Mark => marks.skull = Some((x, y)),
            }
        }
        marks
    }

    pub fn take_requests(&mut self) -> Vec<Request> {
        std::mem::take(&mut self.pending)
    }

    fn human_turn(&self) -> bool {
        self.battle.active_player().kind == PlayerKind::Human && !self.battle.cpu_running
    }

    /// Board taps and buttons wait while an attack or the CPU plays.
    fn busy(&self) -> bool {
        self.battle.has_timers() || self.battle.disabled || !self.human_turn() || self.battle.finished
    }

    pub fn deadline(&self) -> Option<Instant> {
        let timer = self.battle.next_timer().map(|ms| self.timer_from + Duration::from_millis(ms.max(0.0) as u64));
        let note = self.battle.notes.front().and_then(|n| {
            let t = if n.kind == NoteKind::Alert { NOTE_TIME * 3 } else { NOTE_TIME };
            self.note_since.map(|s| s + t)
        });
        let arm = self.end_armed.map(|t| t + Duration::from_secs(4));
        let slide = self.slides.deadline(Instant::now());
        [timer, note, arm, slide].into_iter().flatten().min()
    }

    pub fn tick(&mut self, now: Instant) -> bool {
        let mut changed = self.slides.tick(now);
        if let Some(ms) = self.battle.next_timer() {
            if now >= self.timer_from + Duration::from_millis(ms.max(0.0) as u64) {
                self.battle.run_timer();
                // the next delay counts from this timer's moment
                self.timer_from = now;
                changed = true;
            }
        }
        if let (Some(n), Some(since)) = (self.battle.notes.front(), self.note_since) {
            let t = if n.kind == NoteKind::Alert { NOTE_TIME * 3 } else { NOTE_TIME };
            if now >= since + t {
                self.battle.hide_notification();
                self.note_since = Some(now);
                changed = true;
            }
        }
        if self.end_armed.is_some_and(|t| now >= t + Duration::from_secs(4)) {
            self.end_armed = None;
            changed = true;
        }
        if changed {
            self.after_change();
        }
        changed
    }

    /// Wake from sleep: timers start counting again from now.
    pub fn resume(&mut self) {
        self.timer_from = Instant::now();
        if self.note_since.is_some() {
            self.note_since = Some(Instant::now());
        }
    }

    // ------------------------------------------------------------ input

    pub fn tap(&mut self, assets: &Assets, x: f32, y: f32) -> bool {
        // a tap ends the slides on screen at once
        self.slides.clear();
        let changed = self.tap_inner(assets, x, y);
        if changed {
            self.after_change();
        }
        changed
    }

    fn tap_inner(&mut self, _assets: &Assets, x: f32, y: f32) -> bool {
        if let Some(end) = self.battle.end.clone() {
            return self.tap_end(&end, x, y);
        }
        if let Some(ask) = self.ask {
            let (yes, no) = self.ask_buttons();
            if yes.contains(x, y) {
                self.ask = None;
                self.menu = false;
                self.pending.push(match ask {
                    Ask::Restart => Request::Restart,
                    Ask::Leave | Ask::Quit => Request::Leave,
                });
                return true;
            }
            if no.contains(x, y) {
                self.ask = None;
                return true;
            }
            return false;
        }
        if self.menu {
            return self.tap_menu(x, y);
        }
        if self.battle.store.is_some() {
            return self.tap_store(x, y);
        }
        if !self.battle.notes.is_empty() && self.note_rect(self.battle.notes.front().expect("note")).contains(x, y) {
            self.battle.hide_notification();
            self.note_since = Some(Instant::now());
            return true;
        }
        let board = self.board_rect();
        if board.contains(x, y) {
            if self.busy() {
                if !self.battle.notes.is_empty() {
                    self.battle.hide_notification();
                    self.note_since = Some(Instant::now());
                    return true;
                }
                return false;
            }
            let had_note = !self.battle.notes.is_empty();
            let xy = self.camera.square_at(x as i32 - board.x, y as i32 - board.y);
            let (mw, mh) = (self.battle.map.size.width, self.battle.map.size.height);
            if xy.x < 0 || xy.y < 0 || xy.x >= mw || xy.y >= mh {
                return false;
            }
            self.marks = Marks::default();
            self.battle.click(Xy::new(xy.x, xy.y));
            if had_note {
                self.note_since = Some(Instant::now());
            }
            self.timer_from = Instant::now();
            return true;
        }
        if self.busy() {
            return false;
        }
        if self.menu_button().contains(x, y) {
            self.menu = true;
            self.objective_open = false;
            return true;
        }
        if self.exit_button().contains(x, y) {
            self.ask = Some(Ask::Leave);
            return true;
        }
        if self.zoom_in_button().contains(x, y) {
            return self.zoom(1);
        }
        if self.zoom_out_button().contains(x, y) {
            return self.zoom(-1);
        }
        if self.end_turn_button().contains(x, y) {
            if self.confirm_turn && self.end_armed.is_none() {
                self.end_armed = Some(Instant::now());
                return true;
            }
            self.end_armed = None;
            self.marks = Marks::default();
            self.battle.end_turn();
            self.timer_from = Instant::now();
            self.note_since = Some(Instant::now());
            return true;
        }
        false
    }

    pub fn zoom(&mut self, delta: i32) -> bool {
        let b = self.board_rect();
        let before = self.camera;
        let scale = (self.camera.scale as i32 + delta * ZOOM_STEP).clamp(MIN_SCALE as i32, MAX_SCALE as i32) as u32;
        self.camera.zoom(scale, b.w / 2, b.h / 2);
        self.camera.clamp(self.battle.map.size.width, self.battle.map.size.height, b.w, b.h);
        self.camera != before
    }

    pub fn pan(&mut self, dx: f32, dy: f32) -> bool {
        if self.menu || self.battle.store.is_some() {
            return false;
        }
        let b = self.board_rect();
        let before = self.camera;
        self.camera.x -= dx as i32;
        self.camera.y -= dy as i32;
        self.camera.clamp(self.battle.map.size.width, self.battle.map.size.height, b.w, b.h);
        self.camera != before
    }

    fn popup_rect(&self) -> Rect {
        self.r(132, 360, 1000, 960)
    }

    fn ask_rect(&self) -> Rect {
        self.r(132, 560, 1000, 460)
    }

    pub fn ask_buttons(&self) -> (Rect, Rect) {
        let p = self.ask_rect();
        let b = self.r(0, 0, 340, 110);
        let y = p.y + p.h - b.h - self.px(40);
        (Rect::new(p.x + self.px(100), y, b.w, b.h), Rect::new(p.x + p.w - self.px(100) - b.w, y, b.w, b.h))
    }

    /// Objective, the end-turn confirmation, restart, quit, close.
    pub fn menu_items(&self) -> [Rect; 5] {
        let p = self.popup_rect();
        let item = |i: i32| Rect::new(p.x + self.px(60), p.y + self.px(120) + i * self.px(150), p.w - self.px(120), self.px(120));
        [item(0), item(1), item(2), item(3), item(4)]
    }

    fn tap_menu(&mut self, x: f32, y: f32) -> bool {
        if self.objective_open {
            self.objective_open = false;
            return true;
        }
        let items = self.menu_items();
        if items[0].contains(x, y) {
            self.objective_open = true;
        } else if items[1].contains(x, y) {
            self.confirm_turn = !self.confirm_turn;
            self.pending.push(Request::ConfirmTurn(self.confirm_turn));
        } else if items[2].contains(x, y) {
            self.ask = Some(Ask::Restart);
        } else if items[3].contains(x, y) {
            self.ask = Some(Ask::Quit);
        } else if items[4].contains(x, y) {
            self.menu = false;
        } else {
            return false;
        }
        true
    }

    pub fn end_buttons(&self, end: &EndGame) -> Vec<(&'static str, Rect)> {
        let p = self.ask_rect();
        let mut keys = Vec::new();
        if end.next_mission.is_some() {
            keys.push("nextMission");
        }
        keys.push("restart");
        keys.push("quit");
        let n = keys.len() as i32;
        let w = (p.w - self.px(80) - (n - 1) * self.px(20)) / n;
        let y = p.y + p.h - self.px(150);
        keys.into_iter()
            .enumerate()
            .map(|(i, k)| (k, Rect::new(p.x + self.px(40) + i as i32 * (w + self.px(20)), y, w, self.px(110))))
            .collect()
    }

    fn tap_end(&mut self, end: &EndGame, x: f32, y: f32) -> bool {
        for (key, rect) in self.end_buttons(end) {
            if rect.contains(x, y) {
                self.pending.push(match key {
                    "nextMission" => Request::Next(end.next_mission.unwrap_or(1)),
                    "restart" => Request::Restart,
                    _ => Request::Leave,
                });
                return true;
            }
        }
        false
    }

    // ------------------------------------------------------------ store

    pub fn store_units(&self) -> Vec<UnitKind> {
        UnitKind::ALL.into_iter().filter(|k| !k.info().not_in_store).collect()
    }

    pub fn store_row(&self, i: usize) -> Rect {
        self.r(40, 170 + i as i32 * 148, 1184, 136)
    }

    pub fn store_buy(&self, i: usize) -> Rect {
        let row = self.store_row(i);
        let b = self.r(0, 0, 230, 100);
        Rect::new(row.x + row.w - b.w - self.px(18), row.y + (row.h - b.h) / 2, b.w, b.h)
    }

    pub fn store_info_button(&self, i: usize) -> Rect {
        let buy = self.store_buy(i);
        let b = self.r(0, 0, 100, 100);
        Rect::new(buy.x - b.w - self.px(16), buy.y, b.w, b.h)
    }

    pub fn store_back(&self) -> Rect {
        primitive_ui::back_button(self.width)
    }

    fn tap_store(&mut self, x: f32, y: f32) -> bool {
        if self.store_info.take().is_some() {
            return true;
        }
        if self.store_back().contains(x, y) {
            self.battle.close_store();
            self.store_counts.clear();
            return true;
        }
        for (i, kind) in self.store_units().into_iter().enumerate() {
            if self.store_info_button(i).contains(x, y) {
                self.store_info = Some(kind);
                return true;
            }
            if self.store_buy(i).contains(x, y) && self.battle.sells(kind) {
                if self.battle.buy(kind) {
                    match self.store_counts.iter_mut().find(|(k, _)| *k == kind) {
                        Some(c) => c.1 += 1,
                        None => self.store_counts.push((kind, 1)),
                    }
                }
                return true;
            }
        }
        false
    }

    // ------------------------------------------------------------ drawing

    pub fn text(&self, assets: &Assets, t: &Text) -> String {
        let raw = match t {
            Text::Key(k) => assets.t(k),
            Text::Mission(js, k) => assets.mission_text(js, k),
            Text::Failed(js, k) => format!("X {}", assets.mission_text(js, k)),
            Text::Turn(c) => assets.t(&format!("{}Turn", c.name())),
            Text::Win(c) => assets.t(&format!("{}Win", c.name())),
        };
        let plain = ae2_render::text::plain(&raw.replace("%%%%", "<br>"));
        plain.lines().map(str::trim).collect::<Vec<_>>().join("\n")
    }

    pub fn note_rect(&self, note: &Note) -> Rect {
        match note.kind {
            NoteKind::Alert => self.r(112, 300, 1040, 900),
            NoteKind::Turn(_) => self.r(282, 40, 700, 200),
            NoteKind::Banner => self.r(40, 40, 1184, 360),
        }
    }

    pub fn draw(&self, canvas: &mut Canvas, assets: &Assets) {
        if self.battle.store.is_some() {
            self.draw_store(canvas, assets);
        } else {
            let b = self.board_rect();
            let image = board::render(assets, &self.battle, &self.camera, &self.marks_now(), b.w, b.h);
            canvas.picture(b, image);
            if let Some(note) = self.battle.notes.front() {
                self.draw_note(canvas, assets, note);
            }
            // after the note: the original's notifications do not block the status bar,
            // and the kit's pop-up takes the taps of everything drawn before it
            self.draw_bar(canvas, assets);
        }
        if self.menu {
            self.draw_menu(canvas, assets);
        }
        if let Some(ask) = self.ask {
            let p = self.ask_rect();
            canvas.popup(p);
            let q = match ask {
                Ask::Leave => crate::i18n::extra(&assets.language(), "leaveMission").unwrap_or("Are you sure to leave mission?").to_string(),
                _ => assets.t("areYouSure"),
            };
            canvas.text(Rect::new(p.x + self.px(40), p.y + self.px(70), p.w - self.px(80), self.px(200)), &q, TITLE.center().lines(3));
            let (yes, no) = self.ask_buttons();
            canvas.button(yes, &cap(&assets.t("yes")), true, false);
            canvas.button(no, &cap(&assets.t("no")), false, false);
        }
        if let Some(end) = &self.battle.end {
            let p = self.ask_rect();
            canvas.popup(p);
            canvas.text(
                Rect::new(p.x + self.px(40), p.y + self.px(70), p.w - self.px(80), self.px(200)),
                &cap(&self.text(assets, &end.message)),
                TITLE.center().lines(3),
            );
            for (key, rect) in self.end_buttons(end) {
                canvas.button(rect, &cap(&assets.t(key)), key == "nextMission", false);
            }
        }
    }

    fn draw_bar(&self, canvas: &mut Canvas, assets: &Assets) {
        let y = self.bar_y();
        canvas.fill(Rect::new(0, y, self.width, self.height - y), 255);
        canvas.fill(Rect::new(0, y, self.width, self.px(3)), 0);
        let busy = self.busy();
        if !busy {
            canvas.button(self.menu_button(), &cap(&assets.t("menu")), false, false);
            canvas.button(self.exit_button(), &format!("{} ->", cap(&assets.t("exit"))), false, false);
        }
        let status = self.status_rect();
        let player = self.battle.active_player();
        let swatch = Rect::new(status.x, status.y + self.px(20), self.px(40), status.h - self.px(40));
        canvas.fill(swatch, 0);
        canvas.fill(
            Rect::new(swatch.x + self.px(4), swatch.y + self.px(4), swatch.w - self.px(8), swatch.h - self.px(8)),
            team_level(Some(player.color)),
        );
        let gold = if player.kind == PlayerKind::Cpu { player.gold.to_string().chars().map(|_| '?').collect() } else { player.gold.to_string() };
        let tx = status.x + self.px(56);
        if let Some(icon) = assets.plain("gold") {
            let h = self.px(52);
            let w = h * icon.w as i32 / icon.h.max(1) as i32;
            canvas.picture(Rect::new(tx, status.y + self.px(14), w, h), scaled(icon, w, h, 255));
        }
        canvas.text(Rect::new(tx, status.y + self.px(74), status.w - self.px(56), self.px(56)), &gold, TextStyle::new(44).bold());
        let info = self.info_rect();
        let half = info.w / 2;
        let damage = self.battle.info.damage.map_or("X".to_string(), board::number);
        let armor = board::number(self.battle.info.armor);
        for (i, (key, value)) in [("damage", damage), ("armor", armor)].into_iter().enumerate() {
            let x0 = info.x + i as i32 * half;
            if let Some(icon) = assets.plain(key) {
                let h = self.px(52);
                let w = h * icon.w as i32 / icon.h.max(1) as i32;
                canvas.picture(Rect::new(x0 + (half - w) / 2, info.y + self.px(14), w, h), scaled(icon, w, h, 255));
            }
            canvas.text(Rect::new(x0, info.y + self.px(74), half, self.px(56)), &value, TextStyle::new(44).bold().center());
        }
        if !busy {
            canvas.button(self.zoom_out_button(), "-", false, false);
            canvas.button(self.zoom_in_button(), "+", false, false);
            let label = if self.end_armed.is_some() { ">|?" } else { ">|" };
            canvas.button(self.end_turn_button(), label, true, false);
        } else if self.battle.cpu_running {
            let r = Rect::new(self.px(880), y + self.px(50), self.px(368), self.px(80));
            canvas.text(r, crate::i18n::extra(&assets.language(), "botRunning").unwrap_or("bot is running"), CAPTION.center());
        }
    }

    fn draw_note(&self, canvas: &mut Canvas, assets: &Assets, note: &Note) {
        let p = self.note_rect(note);
        canvas.popup(p);
        match note.kind {
            NoteKind::Turn(color) => {
                let s = self.px(120);
                for (i, kind) in [UnitKind::Knight, UnitKind::Soldier].into_iter().enumerate() {
                    if let Some(sp) = assets.unit(kind, color) {
                        let x = if i == 0 { p.x + self.px(30) } else { p.x + p.w - self.px(30) - s };
                        canvas.picture(Rect::new(x, p.y + (p.h - s) / 2, s, s), scaled(sp, s, s, 255));
                    }
                }
                if let Some(t) = &note.text {
                    canvas.text(
                        Rect::new(p.x + self.px(160), p.y + self.px(70), p.w - self.px(320), self.px(70)),
                        &cap(&self.text(assets, t)),
                        TITLE.center(),
                    );
                }
            }
            _ => {
                let mut tx = p.x + self.px(40);
                let mut tw = p.w - self.px(80);
                if let Some((face, right)) = note.face {
                    if let Some(sp) = assets.picture(&format!("img/face/{face}.png"), 3) {
                        let h = p.h - self.px(60);
                        let w = h * sp.w as i32 / sp.h.max(1) as i32;
                        let fx = if right { p.x + p.w - self.px(30) - w } else { p.x + self.px(30) };
                        canvas.picture(Rect::new(fx, p.y + self.px(30), w, h), scaled(&sp, w, h, 255));
                        tw -= w + self.px(20);
                        if !right {
                            tx += w + self.px(20);
                        }
                    }
                }
                let mut y = p.y + self.px(40);
                if let Some(h) = &note.header {
                    canvas.text(Rect::new(tx, y, tw, self.px(70)), &self.text(assets, h), TITLE);
                    y += self.px(90);
                }
                if let Some(t) = &note.text {
                    canvas.text(Rect::new(tx, y, tw, p.y + p.h - y - self.px(30)), &self.text(assets, t), BODY.lines(16));
                }
            }
        }
    }

    fn draw_menu(&self, canvas: &mut Canvas, assets: &Assets) {
        let p = self.popup_rect();
        canvas.popup(p);
        canvas.text(Rect::new(p.x, p.y + self.px(30), p.w, self.px(80)), &cap(&assets.t("menu")), TITLE.center());
        if self.objective_open {
            let objective = ae1_core::missions::objective(&self.battle.map.js_name);
            canvas.text(
                Rect::new(p.x + self.px(60), p.y + self.px(130), p.w - self.px(120), p.h - self.px(180)),
                &format!("{}\n\n{}", cap(&assets.t("objective")), self.text(assets, &objective)),
                BODY.lines(18),
            );
            return;
        }
        let items = self.menu_items();
        canvas.button(items[0], &cap(&assets.t("objective")), false, false);
        let check = if self.confirm_turn { "[*]" } else { "[ ]" };
        canvas.button(items[1], &format!("{check} {}", assets.t("confirmTurn")), false, false);
        canvas.button(items[2], &cap(&assets.t("restart")), false, false);
        canvas.button(items[3], &cap(&assets.t("quit")), false, false);
        canvas.button(items[4], "X", true, false);
    }

    fn draw_store(&self, canvas: &mut Canvas, assets: &Assets) {
        let player = self.battle.active_player();
        primitive_ui::header(canvas, &format!("$ {}", player.gold), &cap(&assets.t("back")));
        for (i, kind) in self.store_units().into_iter().enumerate() {
            let row = self.store_row(i);
            canvas.card(row);
            let s = row.h - self.px(24);
            if let Some(sp) = assets.unit(kind, player.color) {
                canvas.picture(Rect::new(row.x + self.px(12), row.y + self.px(12), s, s), scaled(sp, s, s, 255));
            }
            let info = kind.info();
            let tx = row.x + s + self.px(36);
            let count = self.store_counts.iter().find(|(k, _)| *k == kind).map_or(String::new(), |(_, c)| format!("  ×{c}"));
            canvas.text(Rect::new(tx, row.y + self.px(16), self.px(500), self.px(56)), &format!("{}{count}", cap(&assets.t(&format!("units.{}.name", kind.name())))), BODY.bold());
            canvas.text(
                Rect::new(tx, row.y + self.px(76), self.px(520), self.px(50)),
                &format!("atk {}  def {}  mov {}", info.atk, info.def, info.mov),
                CAPTION.ink(85),
            );
            canvas.button(self.store_info_button(i), "i", false, false);
            let label = format!("{} {}", assets.t("buy"), info.cost);
            if self.battle.sells(kind) {
                canvas.button(self.store_buy(i), &label, player.gold >= info.cost, false);
            } else {
                let b = self.store_buy(i);
                canvas.panel(b, 16, 2, 255);
                canvas.text(Rect::new(b.x, b.y + self.px(28), b.w, self.px(50)), &label, CAPTION.center().ink(170));
            }
        }
        if let Some(kind) = self.store_info {
            let p = self.popup_rect();
            canvas.popup(p);
            canvas.text(Rect::new(p.x + self.px(50), p.y + self.px(50), p.w - self.px(100), self.px(80)), &cap(&assets.t(&format!("units.{}.name", kind.name()))), TITLE);
            canvas.text(
                Rect::new(p.x + self.px(50), p.y + self.px(160), p.w - self.px(100), p.h - self.px(200)),
                &assets.t(&format!("units.{}.description", kind.name())),
                BODY.lines(16),
            );
        }
    }

    pub fn unit_sprite<'a>(&self, assets: &'a Assets, kind: UnitKind, color: Color) -> Option<&'a Sprite> {
        assets.unit(kind, color)
    }
}

/// `flttc`: the original capitalises the first letter of labels.
pub fn cap(s: &str) -> String {
    let mut c = s.chars();
    match c.next() {
        Some(f) => f.to_uppercase().chain(c).collect(),
        None => String::new(),
    }
}
