//! The battle screen: the map, the bottom bar, the unit store, the battle menu and popups.
//!
//! Mirrors the Android edition's battle view: tap a unit to see where it can go
//! and what it can attack, tap a marked square to act, tap your castle to open
//! the store, `<-` takes back the last move, `>|` ends the turn, `!` shows the
//! help pages. Swipe pans the map; the square-info box and the page buttons
//! change the square size; a long press shows a unit's details and reach.
//! After each action the damage, healing and level-ups it caused stay marked on
//! the map until the next action, in place of the original's animations.

use std::collections::{HashMap, VecDeque};
use std::time::{Duration, Instant};

use ae2_core::battle::{AfterGame, Battle, Event, PlayerKind, SaveGame};
use ae2_core::data::{Color, UnitType};
use ae2_core::{CpuStep, MapType, Xy};
use primitive_ui::{screen_rect, Canvas, GrayImage, Rect, TextStyle, BODY, CAPTION, TITLE};
use serde_json::Value;

use crate::assets::{team_level, Assets, Sprite, BASE};
use crate::anim::{SlideKind, Slides};
use crate::board::{self, Camera, Marks};
use crate::text::{plain, title_case};

/// Text resolved in the language in use when it is drawn.
#[derive(Clone, Debug)]
pub enum Txt {
    Key(&'static str),
    Raw(String),
}

impl Txt {
    fn get(&self, assets: &Assets) -> String {
        match self {
            Txt::Key(k) => assets.t(k),
            Txt::Raw(s) => s.clone(),
        }
    }
}

#[derive(Clone, Debug)]
pub enum Popup {
    Notice { title: Txt, body: Txt },
    Turn { color: Color, earn: Option<i64> },
    Briefing { text: String, face: Option<String>, right: bool },
    Story { image: Option<String>, text: String },
    GameOver { title: Txt, then: AfterGame },
    UnitInfo { unit: u32 },
    Confirm { title: Txt, action: Confirm },
    /// Help pages (`map.help`, or the game's instructions), as in the original's `!` button.
    Help { pages: Vec<Value>, page: usize },
    /// Not shown: the sound of the popup after it (`playSound`), played when that popup comes up.
    Sound { name: String, looped: bool },
}

/// A sound the battle asks for (`soundMaster.play`): road 0 is the music, road 3 the clicks.
#[derive(Clone, Debug, PartialEq)]
pub struct Cue {
    pub road: usize,
    /// The file name without `.mp3` (`bg-good`).
    pub name: String,
    pub looped: bool,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Confirm {
    EndTurn,
    Restart,
    Quit,
}

/// What the battle asks of the app around it.
#[derive(Clone, Debug)]
pub enum Request {
    None,
    Redraw,
    /// Leave the battle for the play menu.
    Quit,
    Restart,
    /// Open the settings or the save list over the battle.
    Settings,
    Save,
    Load,
    /// Write an automatic save.
    AutoSave(Box<SaveGame>),
    /// A mission was won: record it and open the next ones.
    MissionComplete { key: String, open: Vec<String> },
}

pub struct BattleView {
    pub battle: Battle,
    pub camera: Camera,
    pub selected: Option<Xy>,
    pub popups: VecDeque<Popup>,
    pub menu_open: bool,
    pub store_page: usize,
    pub step_delay: Duration,
    pub next_cpu: Option<Instant>,
    pub width: i32,
    pub height: i32,
    /// Ask before ending a turn (`confirmTurn`).
    pub confirm_turn: bool,
    /// Show the `!` help button (`help`).
    pub help: bool,
    /// Language code for the map's own texts (briefings, objective, help).
    pub lang: String,
    /// The game's instructions, shown by `!` when the map has no help of its own.
    pub help_fallback: Vec<Value>,
    /// Health changes and level-ups of the last action, by unit.
    deltas: Vec<(u32, Xy, i32)>,
    level_ups: Vec<u32>,
    levels: HashMap<u32, i32>,
    pending: Vec<Request>,
    /// Units gliding to their squares and attack marks in flight.
    pub slides: Slides,
    /// Sounds to play, taken by the app.
    pub cues: Vec<Cue>,
}

const BAR_H: i32 = 176;
/// `transition: transform 0.2s ease-out` for moves and attack marks.
const SLIDE: Duration = Duration::from_millis(200);

impl BattleView {
    pub fn new(battle: Battle, width: i32, height: i32, step_delay: Duration, lang: &str) -> BattleView {
        let levels = battle.units.iter().map(|u| (u.id, u.level)).collect();
        let mut view = BattleView {
            battle,
            camera: Camera { scale: 4, x: 0, y: 0 },
            selected: None,
            popups: VecDeque::new(),
            menu_open: false,
            store_page: 0,
            step_delay,
            next_cpu: None,
            width,
            height,
            confirm_turn: false,
            help: true,
            lang: lang.to_string(),
            help_fallback: Vec::new(),
            deltas: Vec::new(),
            level_ups: Vec::new(),
            levels,
            pending: Vec::new(),
            slides: Slides::default(),
            cues: Vec::new(),
        };
        let b = view.board_rect();
        view.camera.scale = board::fit(view.battle.map.size.width, view.battle.map.size.height, b.w, b.h);
        if let Some(active) = view.battle.active_player {
            let home = view.battle.units.iter().find(|u| u.owner_id == Some(active)).map(|u| u.xy());
            if let Some(xy) = home {
                let b = view.board_rect();
                view.camera.center_on(xy, b.w, b.h);
            }
        }
        view.clamp();
        view.after_change();
        view
    }

    pub fn board_rect(&self) -> Rect {
        Rect::new(0, 0, self.width, self.height - self.px(BAR_H))
    }

    fn px(&self, n: i32) -> i32 {
        ((i64::from(n) * i64::from(self.width) + 632) / 1264) as i32
    }

    fn r(&self, x: i32, y: i32, w: i32, h: i32) -> Rect {
        screen_rect(self.width, x, y, w, h)
    }

    fn bar_y(&self) -> i32 {
        self.height - self.px(BAR_H)
    }

    fn bar_button(&self, x: i32, w: i32) -> Rect {
        let y = self.bar_y() + self.px(20);
        let r = self.r(x, 0, w, BAR_H - 40);
        Rect::new(r.x, y, r.w, r.h)
    }

    fn menu_button(&self) -> Rect {
        self.bar_button(20, 150)
    }
    fn info_square(&self) -> Rect {
        self.bar_button(186, 136)
    }
    fn status_rect(&self) -> Rect {
        self.bar_button(336, 330)
    }
    fn help_button(&self) -> Rect {
        self.bar_button(676, 116)
    }
    fn back_button(&self) -> Rect {
        self.bar_button(804, 200)
    }
    fn end_turn_button(&self) -> Rect {
        self.bar_button(1020, 224)
    }

    fn clamp(&mut self) {
        let b = self.board_rect();
        let (w, h) = (self.battle.map.size.width, self.battle.map.size.height);
        self.camera.clamp(w, h, b.w, b.h);
    }

    fn human_turn(&self) -> bool {
        !self.battle.is_end_game && self.battle.active().is_some_and(|p| p.kind == PlayerKind::Player)
    }

    pub fn take_requests(&mut self) -> Vec<Request> {
        std::mem::take(&mut self.pending)
    }

    /// The pages behind the `!` button: the map's help, or the game's instructions.
    fn help_pages(&self) -> Option<Vec<Value>> {
        match self.battle.map.localized("help", &self.lang) {
            Some(Value::Array(pages)) if !pages.is_empty() => Some(pages.clone()),
            _ => (!self.help_fallback.is_empty()).then(|| self.help_fallback.clone()),
        }
    }

    fn clear_marks(&mut self) {
        self.deltas.clear();
        self.level_ups.clear();
    }

    /// Turn the battle's events into popups, marks and requests, and schedule the CPU.
    fn after_change(&mut self) {
        for event in self.battle.take_events() {
            match event {
                Event::TurnStarted { player_id, color, earn } => {
                    self.selected = None;
                    // battle.js startNewTurn: the CPU's music, or the player's
                    let cpu = self.battle.players.iter().any(|p| p.id == player_id && p.kind == PlayerKind::Cpu);
                    let name = if cpu { "bg-bad" } else { "bg-good" };
                    self.cues.push(Cue { road: 0, name: name.into(), looped: true });
                    self.popups.push_back(Popup::Turn { color, earn });
                }
                Event::AutoSave => self.pending.push(Request::AutoSave(Box::new(self.battle.to_save()))),
                Event::Objective => self
                    .popups
                    .push_back(Popup::Notice { title: Txt::Key("objective"), body: Txt::Key("skirmishObjective") }),
                Event::Briefing { name } => self.queue_briefing(&name),
                Event::PlayerDefeated { color } => {
                    let key = match color {
                        Color::Blue => "blueDefeat",
                        Color::Red => "redDefeat",
                        Color::Green => "greenDefeat",
                        _ => "blackDefeat",
                    };
                    self.popups.push_back(Popup::Notice { title: Txt::Key(key), body: Txt::Raw(String::new()) })
                }
                Event::GameOver { victory, then } => {
                    let name = if victory { "victory" } else { "game-over" };
                    self.popups.push_back(Popup::Sound { name: name.into(), looped: false });
                    self.popups.push_back(Popup::GameOver { title: Txt::Key(if victory { "victory" } else { "defeat" }), then });
                }
                Event::MissionComplete { js_map_key, open_maps } => self.pending.push(Request::MissionComplete {
                    key: js_map_key,
                    open: open_maps.into_iter().map(|m| m.js_map_key).collect(),
                }),
                Event::TooManyUnits => self
                    .popups
                    .push_back(Popup::Notice { title: Txt::Key("tooMuchUnits"), body: Txt::Raw(String::new()) }),
                Event::HealthChanged { unit, at, delta } => self.deltas.push((unit, at, delta)),
                Event::UnitMoved { unit, from, to } => {
                    if !self.human_turn() {
                        self.keep_visible(to);
                    }
                    self.slides.push(SlideKind::Unit(unit), (from.x, from.y), (to.x, to.y), SLIDE, Instant::now());
                }
                Event::Attack { from, to } => {
                    self.slides.push(SlideKind::Mark, (from.x, from.y), (to.x, to.y), SLIDE, Instant::now());
                }
                _ => {}
            }
        }
        for u in &self.battle.units {
            let before = self.levels.insert(u.id, u.level);
            if before.is_some_and(|l| u.level > l) {
                self.level_ups.push(u.id);
            }
        }
        if self.battle.cpu_to_move() && self.next_cpu.is_none() {
            self.next_cpu = Some(Instant::now() + self.step_delay * 2);
        }
    }

    fn keep_visible(&mut self, xy: Xy) {
        let b = self.board_rect();
        let s = self.camera.square();
        let (px, py) = (xy.x * s - self.camera.x, xy.y * s - self.camera.y);
        if px < 0 || py < 0 || px + s > b.w || py + s > b.h {
            self.camera.center_on(xy, b.w, b.h);
            self.clamp();
        }
    }

    fn queue_briefing(&mut self, name: &str) {
        let Some(Value::Array(items)) = self.battle.map.localized(name, &self.lang).cloned() else { return };
        for item in items {
            if let Some(name) = item["playSound"]["sound"].as_str() {
                let name = name.trim_end_matches(".mp3").to_string();
                let looped = item["playSound"]["isLoop"].as_bool().unwrap_or(false);
                self.popups.push_back(Popup::Sound { name, looped });
            }
            let data = &item["popupData"];
            let popup = match item["popupName"].as_str().unwrap_or("") {
                "story" => {
                    let content = data["content"].as_str().unwrap_or("");
                    let (image, text) = match content.split_once("_!_") {
                        Some((img, text)) => (Some(img.to_string()), text),
                        None => (None, content),
                    };
                    Popup::Story { image, text: plain(text) }
                }
                "briefing" => Popup::Briefing {
                    text: plain(data["text"].as_str().unwrap_or("")),
                    face: data["img"].as_str().map(str::to_string),
                    right: item["from"] == "right",
                },
                _ => Popup::Notice {
                    title: Txt::Raw(plain(data["header"].as_str().unwrap_or(""))),
                    body: Txt::Raw(plain(data["text"].as_str().unwrap_or(""))),
                },
            };
            self.popups.push_back(popup);
        }
    }

    // ------------------------------------------------------------ timing

    pub fn deadline(&self) -> Option<Instant> {
        let slide = self.slides.deadline(Instant::now());
        if self.popups.iter().any(|p| !matches!(p, Popup::Turn { earn: None, .. })) && !self.popups.is_empty() {
            return slide;
        }
        match (slide, self.next_cpu) {
            (Some(a), Some(b)) => Some(a.min(b)),
            (a, b) => a.or(b),
        }
    }

    pub fn tick(&mut self, now: Instant) -> bool {
        let changed = self.tick_inner(now);
        self.drain_cues();
        changed
    }

    /// Sound markers that reached the front of the popups become cues (the popup after them is up).
    fn drain_cues(&mut self) {
        while let Some(Popup::Sound { name, looped }) = self.popups.front().cloned() {
            self.popups.pop_front();
            self.cues.push(Cue { road: 0, name, looped });
        }
    }

    /// The sounds asked for since the last call.
    pub fn take_cues(&mut self) -> Vec<Cue> {
        self.drain_cues();
        std::mem::take(&mut self.cues)
    }

    fn tick_inner(&mut self, now: Instant) -> bool {
        let sliding = self.slides.tick(now);
        let Some(at) = self.next_cpu else { return sliding };
        if now < at || self.popups.iter().any(|p| !matches!(p, Popup::Turn { earn: None, .. })) {
            return sliding;
        }
        self.popups.retain(|p| !matches!(p, Popup::Turn { earn: None, .. }));
        self.next_cpu = None;
        self.clear_marks();
        let step = self.battle.cpu_step();
        self.after_change();
        if self.battle.cpu_to_move() && self.next_cpu.is_none() {
            let delay = if step == CpuStep::TurnEnded { self.step_delay * 2 } else { self.step_delay };
            self.next_cpu = Some(now + delay);
        }
        true
    }

    // ------------------------------------------------------------ input

    pub fn tap(&mut self, x: f32, y: f32) -> bool {
        let changed = self.tap_inner(x, y);
        self.drain_cues();
        changed
    }

    fn tap_inner(&mut self, x: f32, y: f32) -> bool {
        // a tap ends the slides on screen at once
        self.slides.clear();
        if let Some(popup) = self.popups.front().cloned() {
            return self.tap_popup(popup, x, y);
        }
        if self.menu_open {
            return self.tap_menu(x, y);
        }
        if self.battle.store.is_some() {
            return self.tap_store(x, y);
        }
        if self.menu_button().contains(x, y) {
            self.menu_open = true;
            return true;
        }
        if self.info_square().contains(x, y) {
            // tapping the square info cycles the zoom: one step smaller, down to the least, then back to fit the map
            let target = if self.camera.scale <= board::MIN_SCALE { self.fit_scale() } else { self.camera.scale.saturating_sub(board::ZOOM_STEP as u32) };
            return self.zoom_to(target);
        }
        if self.help && self.help_button().contains(x, y) {
            if let Some(pages) = self.help_pages() {
                self.popups.push_back(Popup::Help { pages, page: 0 });
                return true;
            }
        }
        if !self.human_turn() {
            return false;
        }
        if self.end_turn_button().contains(x, y) {
            if self.confirm_turn {
                self.popups.push_back(Popup::Confirm { title: Txt::Key("endTurnQuestion"), action: Confirm::EndTurn });
            } else {
                self.end_turn();
            }
            return true;
        }
        if self.battle.move_back.is_some() && self.back_button().contains(x, y) {
            self.clear_marks();
            self.battle.move_back();
            self.selected = self.battle.move_back.as_ref().map(|m| m.saved.xy()).or(self.selected);
            self.after_change();
            return true;
        }
        let b = self.board_rect();
        if b.contains(x, y) {
            let xy = self.camera.square_at(x as i32 - b.x, y as i32 - b.y);
            if xy.x < 0 || xy.y < 0 || xy.x >= self.battle.map.size.width || xy.y >= self.battle.map.size.height {
                return false;
            }
            self.clear_marks();
            self.selected = Some(xy);
            self.battle.click(xy);
            self.after_change();
            return true;
        }
        false
    }

    fn end_turn(&mut self) {
        self.selected = None;
        self.clear_marks();
        self.battle.end_turn();
        self.after_change();
    }

    pub fn long_press(&mut self, x: f32, y: f32) -> bool {
        if !self.popups.is_empty() || self.menu_open || self.battle.store.is_some() {
            return self.tap(x, y);
        }
        let b = self.board_rect();
        if !b.contains(x, y) {
            return self.tap(x, y);
        }
        let xy = self.camera.square_at(x as i32 - b.x, y as i32 - b.y);
        self.selected = Some(xy);
        if let Some(ui) = self.battle.unit_at(xy) {
            let id = self.battle.units[ui].id;
            self.battle.inspect(xy);
            self.popups.push_back(Popup::UnitInfo { unit: id });
        }
        true
    }

    pub fn pan(&mut self, dx: f32, dy: f32) -> bool {
        if !self.popups.is_empty() || self.menu_open {
            return false;
        }
        if self.battle.store.is_some() {
            let pages = self.store_pages();
            if dx < 0.0 && self.store_page + 1 < pages {
                self.store_page += 1;
            } else if dx > 0.0 && self.store_page > 0 {
                self.store_page -= 1;
            }
            return true;
        }
        let before = self.camera;
        self.camera.x -= dx as i32;
        self.camera.y -= dy as i32;
        self.clamp();
        self.camera != before
    }

    pub fn zoom(&mut self, delta: i32) -> bool {
        self.zoom_to((self.camera.scale as i32 + delta * board::ZOOM_STEP).max(0) as u32)
    }

    /// The square size that shows the whole map in the board.
    pub fn fit_scale(&self) -> u32 {
        let b = self.board_rect();
        board::fit(self.battle.map.size.width, self.battle.map.size.height, b.w, b.h)
    }

    fn zoom_to(&mut self, scale: u32) -> bool {
        let b = self.board_rect();
        let scale = scale.clamp(board::MIN_SCALE, board::MAX_SCALE);
        if scale == self.camera.scale {
            return false;
        }
        self.camera.zoom(scale, b.w / 2, b.h / 2);
        self.clamp();
        true
    }

    fn popup_rect(&self) -> Rect {
        self.r(112, 420, 1040, 760)
    }

    fn popup_ok(&self) -> Rect {
        let p = self.popup_rect();
        let b = self.r(0, 0, 360, 110);
        Rect::new(p.x + (p.w - b.w) / 2, p.y + p.h - b.h - self.px(40), b.w, b.h)
    }

    fn popup_yes_no(&self) -> (Rect, Rect) {
        let p = self.popup_rect();
        let b = self.r(0, 0, 360, 110);
        let y = p.y + p.h - b.h - self.px(40);
        (Rect::new(p.x + self.px(120), y, b.w, b.h), Rect::new(p.x + p.w - self.px(120) - b.w, y, b.w, b.h))
    }

    fn help_rect(&self) -> Rect {
        self.r(72, 160, 1120, 1320)
    }

    fn help_buttons(&self) -> (Rect, Rect) {
        let p = self.help_rect();
        let b = self.r(0, 0, 360, 110);
        let y = p.y + p.h - b.h - self.px(40);
        (Rect::new(p.x + self.px(60), y, b.w, b.h), Rect::new(p.x + p.w - self.px(60) - b.w, y, b.w, b.h))
    }

    fn tap_popup(&mut self, popup: Popup, x: f32, y: f32) -> bool {
        match popup {
            Popup::Sound { .. } => {
                self.drain_cues();
                true
            }
            Popup::Confirm { action, .. } => {
                let (yes, no) = self.popup_yes_no();
                if yes.contains(x, y) {
                    self.popups.pop_front();
                    match action {
                        Confirm::EndTurn => self.end_turn(),
                        Confirm::Restart => self.pending.push(Request::Restart),
                        Confirm::Quit => self.pending.push(Request::Quit),
                    }
                } else if no.contains(x, y) {
                    self.popups.pop_front();
                }
                true
            }
            Popup::Help { pages, page } => {
                let (close, next) = self.help_buttons();
                if close.contains(x, y) {
                    self.popups.pop_front();
                } else if next.contains(x, y) && page + 1 < pages.len() {
                    if let Some(Popup::Help { page, .. }) = self.popups.front_mut() {
                        *page += 1;
                    }
                }
                true
            }
            Popup::Turn { earn: None, .. } => false,
            Popup::GameOver { then, .. } => {
                self.popups.pop_front();
                self.pending.push(match then {
                    AfterGame::BackToMenu => Request::Quit,
                    AfterGame::Restart => Request::Restart,
                });
                true
            }
            Popup::UnitInfo { .. } => {
                self.popups.pop_front();
                self.battle.clear_available_actions();
                true
            }
            _ => {
                self.popups.pop_front();
                if self.popups.is_empty() && self.battle.is_end_game && self.battle.map.map_type == MapType::Mission {
                    // the end briefing of a won mission leads back to the level list
                    self.pending.push(Request::Quit);
                }
                true
            }
        }
    }

    fn menu_items(&self) -> [(&'static str, Rect); 7] {
        let p = self.r(232, 300, 800, 1080);
        let item = |i: i32| Rect::new(p.x + self.px(60), p.y + self.px(150 + i * 130), p.w - self.px(120), self.px(110));
        [
            ("objective", item(0)),
            ("settings", item(1)),
            ("saveGame", item(2)),
            ("loadGame", item(3)),
            ("restartBattle", item(4)),
            ("quitBattle", item(5)),
            ("close", item(6)),
        ]
    }

    fn tap_menu(&mut self, x: f32, y: f32) -> bool {
        let Some(i) = self.menu_items().iter().position(|(_, r)| r.contains(x, y)) else { return true };
        self.menu_open = false;
        match i {
            0 => {
                let body = if self.battle.map.map_type == MapType::Mission {
                    let objective = self.battle.map.localized("objective", &self.lang).and_then(Value::as_str).unwrap_or("");
                    Txt::Raw(plain(objective))
                } else {
                    Txt::Key("skirmishObjective")
                };
                self.popups.push_back(Popup::Notice { title: Txt::Key("objective"), body });
            }
            1 => self.pending.push(Request::Settings),
            2 => self.pending.push(Request::Save),
            3 => self.pending.push(Request::Load),
            4 => self
                .popups
                .push_back(Popup::Confirm { title: Txt::Key("areYouSureToRestartBattle"), action: Confirm::Restart }),
            5 => self
                .popups
                .push_back(Popup::Confirm { title: Txt::Key("areYouSureToQuitBattle"), action: Confirm::Quit }),
            _ => {}
        }
        true
    }

    // ------------------------------------------------------------ store

    const STORE_ROWS: usize = 7;

    fn store_pages(&self) -> usize {
        self.battle.store_cards().len().div_ceil(Self::STORE_ROWS).max(1)
    }

    fn store_row(&self, i: usize) -> Rect {
        self.r(40, 200 + i as i32 * 186, 1184, 170)
    }

    fn store_buy(&self, i: usize) -> Rect {
        let row = self.store_row(i);
        let b = self.r(0, 0, 260, 110);
        Rect::new(row.x + row.w - b.w - self.px(24), row.y + (row.h - b.h) / 2, b.w, b.h)
    }

    fn store_close(&self) -> Rect {
        primitive_ui::back_button(self.width)
    }

    fn store_pager(&self) -> primitive_ui::Pager {
        primitive_ui::Pager { bounds: self.r(40, 1540, 1184, 110), page: self.store_page, pages: self.store_pages() }
    }

    fn tap_store(&mut self, x: f32, y: f32) -> bool {
        if self.store_close().contains(x, y) {
            self.battle.close_store();
            self.after_change();
            return true;
        }
        let pager = self.store_pager();
        match pager.hit(x, y) {
            Some(primitive_ui::PageTurn::Next) => {
                self.store_page += 1;
                return true;
            }
            Some(primitive_ui::PageTurn::Previous) => {
                self.store_page = self.store_page.saturating_sub(1);
                return true;
            }
            None => {}
        }
        let cards = self.battle.store_cards();
        for i in 0..Self::STORE_ROWS {
            let Some(card) = cards.get(self.store_page * Self::STORE_ROWS + i) else { break };
            if self.store_buy(i).contains(x, y) && card.available {
                self.battle.buy(card.kind);
                self.after_change();
                return true;
            }
        }
        true
    }

    // ------------------------------------------------------------ drawing

    fn marks(&self) -> Marks {
        let mut marks = Marks::from_actions(&self.battle.available_actions, &self.battle, self.selected);
        for &(id, at, delta) in &self.deltas {
            let xy = self.battle.unit(id).map_or(at, |u| u.xy());
            marks.deltas.push((xy, delta));
        }
        for id in &self.level_ups {
            if let Some(u) = self.battle.unit(*id) {
                marks.level_ups.push(u.xy());
            }
        }
        if let Some((slide, eased)) = self.slides.current(Instant::now()) {
            let (x, y) = Slides::position(&slide, eased);
            match slide.kind {
                SlideKind::Unit(id) => marks.slide = Some((id, x - slide.to.0 as f32, y - slide.to.1 as f32)),
                SlideKind::Mark => marks.spark = Some((x, y)),
            }
        }
        marks
    }

    pub fn draw(&self, canvas: &mut Canvas, assets: &Assets) {
        if self.battle.store.is_some() {
            self.draw_store(canvas, assets);
        } else {
            let b = self.board_rect();
            let image = board::render(assets, &self.battle, &self.camera, &self.marks(), b.w, b.h);
            canvas.picture(b, image);
            self.draw_bar(canvas, assets);
        }
        if self.menu_open {
            let p = self.r(232, 300, 800, 1080);
            canvas.popup(p);
            canvas.text(Rect::new(p.x, p.y + self.px(40), p.w, self.px(90)), &assets.t("menu"), TITLE.center());
            for (key, rect) in self.menu_items() {
                canvas.button(rect, &assets.t(key), key == "close", false);
            }
        }
        if let Some(popup) = self.popups.front() {
            self.draw_popup(canvas, assets, popup);
        }
    }

    fn draw_bar(&self, canvas: &mut Canvas, assets: &Assets) {
        let y = self.bar_y();
        canvas.fill(Rect::new(0, y, self.width, self.height - y), 255);
        canvas.fill(Rect::new(0, y, self.width, self.px(3)), 0);
        canvas.button(self.menu_button(), &assets.t("menu"), false, false);

        // The square info box also cycles the zoom, so it reverses while held like any control.
        let info = self.info_square();
        let pressed = canvas.control_pressed(info, false);
        let ink = if pressed { 255 } else { 0 };
        canvas.panel(info, 12, 3, if pressed { 0 } else { 255 });
        let label = Rect::new(info.x, info.y + info.h - self.px(44), info.w, self.px(40));
        if let Some(xy) = self.selected {
            let s = info.w - self.px(24);
            let mut tile = GrayImage::blank(s as u32, s as u32);
            if let Some(t) = assets.terrain(&self.battle.js_map_key, &self.battle.map) {
                if t.w == self.battle.map.size.width as u32 * BASE {
                    tile = scaled(&crop(&t, xy.x as u32 * BASE, xy.y as u32 * BASE, BASE, BASE), s, s, 255);
                }
            }
            // `autoSetSquareInfo`: a building shows itself, in its team's colour or ruined
            if let Some(bi) = self.battle.building_at(xy) {
                let b = &self.battle.buildings[bi];
                let destroyed = b.state == ae2_core::battle::BuildingState::Destroyed;
                if let Some(sp) = assets.building(b.kind, b.color, destroyed) {
                    over(&mut tile, sp);
                }
            }
            canvas.picture(Rect::new(info.x + self.px(12), info.y + self.px(12), s, s - self.px(44)), tile);
            let def = format!("{} {}", assets.t("def"), self.battle.armor_at(xy));
            canvas.text(label, &def, CAPTION.center().ink(ink).bold());
        } else {
            canvas.text(
                Rect::new(info.x, info.y + (info.h - self.px(44)) / 2, info.w, self.px(44)),
                &format!("{:.1}×", self.camera.scale as f32 / BASE as f32),
                BODY.center().ink(ink).bold(),
            );
        }

        let status = self.status_rect();
        if let Some(player) = self.battle.active() {
            let swatch = Rect::new(status.x, status.y, self.px(28), status.h);
            canvas.fill(swatch, 0);
            canvas.fill(
                Rect::new(swatch.x + self.px(4), swatch.y + self.px(4), swatch.w - self.px(8), swatch.h - self.px(8)),
                team_level(player.color),
            );
            let units = self.battle.units_by_owner(player.id).len();
            let color = title_case(&assets.t(player.color.name()));
            let who = if player.kind == PlayerKind::Cpu { format!("{color} ({})", assets.t("cpu")) } else { color };
            let tx = status.x + self.px(44);
            let tw = status.w - self.px(44);
            canvas.text(Rect::new(tx, status.y, tw, self.px(44)), &who, CAPTION.ink(0));
            canvas.text(Rect::new(tx, status.y + self.px(40), tw, self.px(50)), &format!("$ {}", player.money), TextStyle::new(40).bold());
            canvas.text(
                Rect::new(tx, status.y + self.px(90), tw, self.px(44)),
                &format!("{} {}/{}", assets.t("units"), units, self.battle.unit_limit),
                CAPTION.ink(0),
            );
        }
        if self.help && self.help_pages().is_some() {
            canvas.button(self.help_button(), "!", false, false);
        }
        if self.human_turn() {
            if self.battle.move_back.is_some() {
                canvas.button(self.back_button(), "<-", false, false);
            }
            canvas.button(self.end_turn_button(), ">|", true, false);
        }
    }

    fn draw_store(&self, canvas: &mut Canvas, assets: &Assets) {
        let Some(player) = self.battle.active() else { return };
        primitive_ui::header(canvas, &format!("{}   $ {}", assets.t("unitStoreHeader"), player.money), &assets.t("back"));
        let cards = self.battle.store_cards();
        let owned = self.battle.units_by_owner(player.id).len();
        let (atk, def, mov) = (assets.t("atk"), assets.t("def"), assets.t("mov"));
        for i in 0..Self::STORE_ROWS {
            let Some(card) = cards.get(self.store_page * Self::STORE_ROWS + i) else { break };
            let row = self.store_row(i);
            canvas.card(row);
            let pic = row.h - self.px(30);
            if let Some(sp) = assets.unit(card.kind, player.color) {
                canvas.picture(Rect::new(row.x + self.px(16), row.y + self.px(15), pic, pic), scaled(sp, pic, pic, 255));
            }
            let st = card.kind.stats();
            let name = unit_name(assets, card.kind);
            let tx = row.x + pic + self.px(40);
            canvas.text(Rect::new(tx, row.y + self.px(18), self.px(560), self.px(56)), &name, BODY.bold());
            canvas.text(
                Rect::new(tx, row.y + self.px(82), self.px(600), self.px(50)),
                &format!("{atk} {}-{}   {def} {}   {mov} {}", st.atk_min, st.atk_max, st.def, st.mov),
                CAPTION.ink(0),
            );
            let buy = self.store_buy(i);
            let affordable = i64::from(card.cost) <= player.money && owned < self.battle.unit_limit as usize;
            let live_commander = card.kind.is_commander() && player.commander.is_live;
            if card.available && affordable && !live_commander {
                canvas.button(buy, &format!("{}", card.cost), true, false);
            } else {
                canvas.panel(buy, 16, 2, 255);
                canvas.text(
                    Rect::new(buy.x, buy.y + (buy.h - self.px(45)) / 2, buy.w, self.px(50)),
                    &format!("{}", card.cost),
                    TextStyle::new(36).center().ink(150),
                );
            }
        }
        canvas.text(
            self.r(40, 1500, 1184, 40),
            &format!("{} {}/{}", assets.t("units"), owned, self.battle.unit_limit),
            CAPTION.center(),
        );
        if self.store_pages() > 1 {
            self.store_pager().draw(canvas, None);
        }
    }

    fn draw_popup(&self, canvas: &mut Canvas, assets: &Assets, popup: &Popup) {
        let p = self.popup_rect();
        let pad = self.px(48);
        let inner = Rect::new(p.x + pad, p.y + pad, p.w - 2 * pad, p.h - 2 * pad);
        let ok = assets.t("ok");
        match popup {
            Popup::Sound { .. } => {}
            Popup::Notice { title, body } => {
                canvas.popup(p);
                canvas.text(Rect::new(inner.x, inner.y, inner.w, self.px(180)), &title.get(assets), TITLE.center().lines(2));
                canvas.text(
                    Rect::new(inner.x, inner.y + self.px(200), inner.w, inner.h - self.px(340)),
                    &body.get(assets),
                    BODY.center().lines(8),
                );
                canvas.button(self.popup_ok(), &ok, true, false);
            }
            Popup::Turn { color, earn } => {
                let small = self.r(232, 640, 800, 320);
                canvas.popup(small);
                canvas.fill(
                    Rect::new(small.x + self.px(30), small.y + self.px(30), self.px(40), small.h - self.px(60)),
                    team_level(*color),
                );
                let income = earn.map_or("?".to_string(), |e| e.to_string());
                canvas.text(
                    Rect::new(small.x + self.px(90), small.y + self.px(60), small.w - self.px(120), self.px(90)),
                    &assets.t("newTurn"),
                    TITLE,
                );
                canvas.text(
                    Rect::new(small.x + self.px(90), small.y + self.px(170), small.w - self.px(120), self.px(70)),
                    &format!("{} · {}: {income}", title_case(&assets.t(color.name())), assets.t("income")),
                    BODY,
                );
            }
            Popup::Briefing { text, face, right } => {
                canvas.popup(p);
                let fs = self.px(255);
                let fx = if *right { inner.x + inner.w - fs } else { inner.x };
                if let Some(face) = face.as_deref().and_then(|f| assets.picture(f, 1)) {
                    canvas.picture(Rect::new(fx, inner.y, fs, fs), scaled(&face, fs, fs, 255));
                }
                let tx = if *right { inner.x } else { inner.x + fs + self.px(30) };
                canvas.text(Rect::new(tx, inner.y, inner.w - fs - self.px(30), inner.h - self.px(140)), text, BODY.lines(9));
                canvas.button(self.popup_ok(), &ok, true, false);
            }
            Popup::Story { image, text } => {
                let full = Rect::new(0, 0, self.width, self.height);
                canvas.popup(full);
                let mut y = self.px(80);
                if let Some(img) = image.as_deref().and_then(|i| assets.picture(i, 1)) {
                    let w = self.width - self.px(160);
                    let h = (w as i64 * img.h as i64 / img.w.max(1) as i64) as i32;
                    canvas.picture(Rect::new(self.px(80), y, w, h), scaled(&img, w, h, 255));
                    y += h + self.px(50);
                }
                canvas.text(Rect::new(self.px(80), y, self.width - self.px(160), self.height - y - self.px(220)), text, BODY.lines(16));
                let b = self.r(452, 0, 360, 110);
                canvas.button(Rect::new(b.x, self.height - self.px(170), b.w, b.h), &assets.t("continue"), true, false);
            }
            Popup::GameOver { title, .. } => {
                canvas.popup(p);
                canvas.text(
                    Rect::new(inner.x, inner.y + self.px(120), inner.w, self.px(120)),
                    &title.get(assets),
                    TextStyle::new(96).bold().center(),
                );
                canvas.button(self.popup_ok(), &ok, true, false);
            }
            Popup::Confirm { title, .. } => {
                canvas.popup(p);
                canvas.text(Rect::new(inner.x, inner.y + self.px(80), inner.w, self.px(260)), &title.get(assets), TITLE.center().lines(3));
                let (yes, no) = self.popup_yes_no();
                canvas.button(yes, &assets.t("yes"), true, false);
                canvas.button(no, &assets.t("no"), false, false);
            }
            Popup::Help { pages, page } => {
                let h = self.help_rect();
                canvas.popup(h);
                let pad = self.px(48);
                let mut y = h.y + pad;
                let item = &pages[(*page).min(pages.len().saturating_sub(1))];
                if let Some(img) = item["img"].as_str().and_then(|p| assets.picture(p, 1)) {
                    let ih = self.px(360);
                    let iw = (ih as i64 * img.w as i64 / img.h.max(1) as i64) as i32;
                    let iw = iw.min(h.w - 2 * pad);
                    canvas.picture(Rect::new(h.x + (h.w - iw) / 2, y, iw, ih), scaled(&img, iw, ih, 255));
                    y += ih + self.px(30);
                }
                canvas.text(Rect::new(h.x + pad, y, h.w - 2 * pad, h.y + h.h - y - self.px(190)), &help_text(item), CAPTION.ink(0).lines(14));
                let (close, next) = self.help_buttons();
                canvas.button(close, &assets.t("close"), false, false);
                if page + 1 < pages.len() {
                    canvas.button(next, &format!("{}  {}/{}", assets.t("next"), page + 1, pages.len()), true, false);
                }
            }
            Popup::UnitInfo { unit } => {
                let Some(u) = self.battle.unit(*unit) else { return };
                let info = self.r(72, 900, 1120, 560);
                canvas.popup(info);
                let pic = self.px(220);
                if let Some(sp) = assets.unit(u.kind, u.color) {
                    canvas.picture(Rect::new(info.x + self.px(40), info.y + self.px(40), pic, pic), scaled(sp, pic, pic, 255));
                }
                let tx = info.x + pic + self.px(80);
                let tw = info.w - pic - self.px(120);
                let st = u.stats();
                canvas.text(Rect::new(tx, info.y + self.px(40), tw, self.px(70)), &unit_name(assets, u.kind), TITLE);
                let terrain = self.battle.armor_at(u.xy());
                canvas.text(
                    Rect::new(tx, info.y + self.px(130), tw, self.px(130)),
                    &format!(
                        "{} {}   {} {}\n{} {}-{}   {} {} (+{} {})   {} {}",
                        assets.t("health"),
                        u.health,
                        assets.t("level"),
                        u.level,
                        assets.t("atk"),
                        st.atk_min,
                        st.atk_max,
                        assets.t("def"),
                        st.def,
                        terrain,
                        assets.t("terrain"),
                        assets.t("mov"),
                        st.mov
                    ),
                    BODY.lines(2),
                );
                let description = assets.table()["unitsList"][st.lang_key]["description"].as_str().unwrap_or("");
                canvas.text(
                    Rect::new(info.x + self.px(40), info.y + self.px(290), info.w - self.px(80), info.h - self.px(320)),
                    &plain(description),
                    CAPTION.ink(0).lines(5),
                );
            }
        }
    }
}

/// The text of one help page (`{img, text: [...]}`).
pub fn help_text(item: &Value) -> String {
    let lines: Vec<String> = match &item["text"] {
        Value::Array(a) => a.iter().filter_map(Value::as_str).map(plain).collect(),
        Value::String(s) => vec![plain(s)],
        _ => Vec::new(),
    };
    lines.join("\n\n")
}

pub fn unit_name(assets: &Assets, kind: UnitType) -> String {
    assets.table()["unitsList"][kind.stats().lang_key]["name"]
        .as_str()
        .map_or_else(|| title_case(kind.name()), str::to_string)
}

pub fn crop(src: &Sprite, x: u32, y: u32, w: u32, h: u32) -> Sprite {
    let mut gray = Vec::with_capacity((w * h) as usize);
    let mut alpha = Vec::with_capacity((w * h) as usize);
    for yy in y..y + h {
        for xx in x..x + w {
            let i = (yy.min(src.h.saturating_sub(1)) * src.w + xx.min(src.w.saturating_sub(1))) as usize;
            gray.push(src.gray[i]);
            alpha.push(src.alpha[i]);
        }
    }
    Sprite { w, h, gray, alpha }
}

/// Draw `sp` over `image`, its height filling the image and centred across (a castle is
/// two squares tall), nearest pixel.
pub fn over(image: &mut GrayImage, sp: &Sprite) {
    if sp.w == 0 || sp.h == 0 || image.width == 0 || image.height == 0 {
        return;
    }
    let h = image.height;
    let w = (h * sp.w / sp.h).max(1);
    let left = (image.width as i64 - w as i64) / 2;
    for y in 0..h {
        let sy = (y * sp.h / h).min(sp.h - 1);
        for x in 0..w {
            let tx = left + x as i64;
            if tx < 0 || tx >= image.width as i64 {
                continue;
            }
            let sx = (x * sp.w / w).min(sp.w - 1);
            let i = (sy * sp.w + sx) as usize;
            if sp.alpha[i] >= 128 {
                image.pixels[(y * image.width) as usize + tx as usize] = sp.gray[i];
            }
        }
    }
}

/// A sprite stretched to `w` × `h` over a plain background, nearest pixel.
pub fn scaled(sp: &Sprite, w: i32, h: i32, background: u8) -> GrayImage {
    let (w, h) = (w.max(1) as u32, h.max(1) as u32);
    let mut pixels = vec![background; (w * h) as usize];
    if sp.w > 0 && sp.h > 0 {
        for y in 0..h {
            let sy = (y * sp.h / h).min(sp.h - 1);
            for x in 0..w {
                let sx = (x * sp.w / w).min(sp.w - 1);
                let i = (sy * sp.w + sx) as usize;
                if sp.alpha[i] >= 128 {
                    pixels[(y * w + x) as usize] = sp.gray[i];
                }
            }
        }
    }
    GrayImage { width: w, height: h, pixels }
}
