//! Touch interface for the Rust port of the first Ancient Empires (the web and
//! Android edition). The screens follow the original: title, companies (the
//! campaign) and create game (skirmish setup and maps), instruction, settings,
//! credits, and the battle with its store and menu. Rules live in `ae1-core`.

pub mod assets;
pub mod battle_view;
pub mod board;
pub mod i18n;

use std::path::{Path, PathBuf};
use std::time::Instant;

use ae1_core::battle::{Battle, Color, Player, PlayerKind};
use ae1_core::data::START_GOLD;
use ae2_core::rng;
use primitive_app::{App, Change};
use primitive_ui::{
    back_button, full_screen_message, header, screen_rect, Canvas, Input, PageTurn, Pager, Rect, Row, RowAccessory, Rows,
    BODY, CAPTION, TITLE,
};
use primitive_ui::MultiTouch;
use serde::{Deserialize, Serialize};

use assets::Assets;
use battle_view::{cap, BattleView, Request};

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct AppSettings {
    pub lang: String,
    /// 1 (slow) to 5 (fast); 3 by default.
    pub game_speed: u32,
    pub end_turn_confirm: bool,
}

impl Default for AppSettings {
    fn default() -> Self {
        // info.setting
        AppSettings { lang: "en".into(), game_speed: 3, end_turn_confirm: false }
    }
}

/// `info.openMissions`
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Progress {
    pub open_missions: Vec<String>,
}

impl Default for Progress {
    fn default() -> Self {
        Progress { open_missions: vec!["c01_regroup".into()] }
    }
}

/// One player row of the create-game screen.
#[derive(Clone, Copy, Debug)]
pub struct Seat {
    pub kind: PlayerKind,
    pub color: Color,
}

pub enum Screen {
    Title,
    /// The map list: the campaign (`mission`) or skirmish maps with the players' setup.
    Maps { mission: bool, page: usize },
    Settings,
    Instruction { page: usize },
    Credits,
    Battle(Box<BattleView>),
}

pub struct Game {
    assets: Result<Assets, String>,
    dir: PathBuf,
    width: i32,
    height: i32,
    pub stack: Vec<Screen>,
    pub settings: AppSettings,
    pub progress: Progress,
    pub seats: [Seat; 2],
    notice: Option<String>,
}

const MAPS_PER_PAGE: usize = 6;
const TIPS_PER_PAGE: usize = 5;

impl Game {
    pub fn new(dir: &Path, width: u32, height: u32) -> Game {
        let read = |name: &str| std::fs::read_to_string(dir.join(name)).ok();
        let settings: AppSettings = read("settings.json").and_then(|t| serde_json::from_str(&t).ok()).unwrap_or_default();
        let progress: Progress = read("progress.json").and_then(|t| serde_json::from_str(&t).ok()).unwrap_or_default();
        let assets = Assets::load(dir);
        if let Ok(a) = &assets {
            a.set_language(&settings.lang);
        }
        Game {
            assets,
            dir: dir.to_path_buf(),
            width: width as i32,
            height: height as i32,
            stack: vec![Screen::Title],
            settings,
            progress,
            seats: [Seat { kind: PlayerKind::Human, color: Color::Blue }, Seat { kind: PlayerKind::Cpu, color: Color::Red }],
            notice: None,
        }
    }

    fn r(&self, x: i32, y: i32, w: i32, h: i32) -> Rect {
        screen_rect(self.width, x, y, w, h)
    }

    fn px(&self, n: i32) -> i32 {
        screen_rect(self.width, n, 0, 0, 0).x
    }

    fn t(&self, key: &str) -> String {
        match &self.assets {
            Ok(a) => a.t(key),
            Err(_) => key.to_string(),
        }
    }

    fn write(&mut self, name: &str, bytes: &[u8]) {
        if let Err(e) = primitive_app::save(&self.dir.join(name), bytes) {
            self.notice = Some(e.to_string());
        }
    }

    fn store_settings(&mut self) {
        let json = serde_json::to_vec_pretty(&self.settings).unwrap_or_default();
        self.write("settings.json", &json);
    }

    fn store_progress(&mut self) {
        let json = serde_json::to_vec_pretty(&self.progress).unwrap_or_default();
        self.write("progress.json", &json);
    }

    fn top(&self) -> &Screen {
        self.stack.last().unwrap_or(&Screen::Title)
    }

    fn push(&mut self, s: Screen) -> Change {
        self.stack.push(s);
        Change::Full
    }

    fn back(&mut self) -> Change {
        if self.stack.len() <= 1 {
            return Change::Exit;
        }
        self.stack.pop();
        Change::Full
    }

    // ------------------------------------------------------------ battles

    fn start(&mut self, key: &str) -> Change {
        let Ok(assets) = &self.assets else { return Change::None };
        let Some(map) = assets.map(key) else { return Change::None };
        let map = (*map).clone();
        let players = if map.is_mission() {
            vec![
                Player { id: 0, kind: PlayerKind::Human, color: Color::Blue, gold: START_GOLD, bought: Vec::new() },
                Player { id: 1, kind: PlayerKind::Cpu, color: Color::Red, gold: START_GOLD, bought: Vec::new() },
            ]
        } else {
            self.seats
                .iter()
                .enumerate()
                .map(|(i, s)| Player { id: i as i32, kind: s.kind, color: s.color, gold: START_GOLD, bought: Vec::new() })
                .collect()
        };
        let battle = Battle::new(map, players, self.settings.game_speed, Box::new(rng::from_time()));
        let view = BattleView::new(battle, self.width, self.height, self.settings.end_turn_confirm);
        self.stack.push(Screen::Battle(Box::new(view)));
        self.after_battle()
    }

    /// Act on what the battle asks after a tap or a timer.
    fn after_battle(&mut self) -> Change {
        let Some(Screen::Battle(view)) = self.stack.last_mut() else { return Change::Full };
        let requests = view.take_requests();
        let mut change = Change::Partial;
        for r in requests {
            match r {
                Request::OpenMission(js) => {
                    if !self.progress.open_missions.iter().any(|m| m == js) {
                        self.progress.open_missions.push(js.to_string());
                        self.store_progress();
                    }
                }
                Request::ConfirmTurn(on) => {
                    self.settings.end_turn_confirm = on;
                    self.store_settings();
                }
                Request::Leave => {
                    self.stack.pop();
                    return Change::Full;
                }
                Request::Restart => {
                    let Some(Screen::Battle(view)) = self.stack.pop() else { return Change::Full };
                    let battle = view.battle.restart(Box::new(rng::from_time()));
                    let mut fresh = BattleView::new_started(battle, self.width, self.height, self.settings.end_turn_confirm);
                    fresh.camera = view.camera;
                    self.stack.push(Screen::Battle(Box::new(fresh)));
                    return Change::Full;
                }
                Request::Next(n) => {
                    self.stack.pop();
                    let key = self.assets.as_ref().ok().and_then(|a| {
                        a.maps_index.iter().find(|m| m["missionNumber"].as_u64() == Some(u64::from(n))).and_then(|m| m["jsName"].as_str().map(str::to_string))
                    });
                    if let Some(key) = key {
                        return self.start(&key);
                    }
                    return Change::Full;
                }
            }
            change = Change::Full;
        }
        change
    }

    // ------------------------------------------------------------ layout

    fn menu_buttons(&self) -> Vec<Rect> {
        (0..5).map(|i| self.r(282, 860 + i * 150, 700, 120)).collect()
    }

    fn seat_buttons(&self, i: usize) -> (Rect, Rect) {
        let y = 300 + i as i32 * 150;
        (self.r(300, y, 400, 120), self.r(740, y, 300, 120))
    }

    fn map_row(&self, mission: bool, i: usize) -> Rect {
        let top = if mission { 200 } else { 680 };
        self.r(40, top + i as i32 * 140, 1184, 120)
    }

    fn pager(&self, page: usize, pages: usize) -> Pager {
        Pager { bounds: self.r(40, 1540, 1184, 110), page, pages }
    }

    fn settings_rows(&self) -> Vec<(String, Option<String>, RowAccessory)> {
        let lang = i18n::LANGUAGES.iter().find(|(c, _)| *c == self.settings.lang).map_or("English", |(_, n)| n);
        vec![
            (cap(&self.t("confirmTurn")), None, RowAccessory::Toggle(self.settings.end_turn_confirm)),
            (cap(&self.t("language")), Some(lang.to_string()), RowAccessory::Disclosure),
            (
                cap(&self.t("gameSpeed")),
                Some(format!("{} ({} 1 … 5 {})", self.settings.game_speed, self.t("slow"), self.t("fast"))),
                RowAccessory::Disclosure,
            ),
        ]
    }

    fn settings_bounds(&self) -> Rect {
        self.r(40, 200, 1184, 3 * 140)
    }

    fn mission_open(&self, key: &str) -> bool {
        self.progress.open_missions.iter().any(|m| m == key)
    }

    // ------------------------------------------------------------ input

    fn tap(&mut self, x: f32, y: f32) -> Change {
        if self.notice.take().is_some() {
            return Change::Full;
        }
        if self.assets.is_err() {
            return Change::Exit;
        }
        let has_back = !matches!(self.top(), Screen::Title | Screen::Battle(_));
        if has_back && back_button(self.width).contains(x, y) {
            return self.back();
        }
        match self.top() {
            Screen::Title => {
                if back_button(self.width).contains(x, y) {
                    return Change::Exit;
                }
                let b = self.menu_buttons();
                if b[0].contains(x, y) {
                    return self.push(Screen::Maps { mission: true, page: 0 });
                }
                if b[1].contains(x, y) {
                    return self.push(Screen::Maps { mission: false, page: 0 });
                }
                if b[2].contains(x, y) {
                    return self.push(Screen::Instruction { page: 0 });
                }
                if b[3].contains(x, y) {
                    return self.push(Screen::Settings);
                }
                if b[4].contains(x, y) {
                    return self.push(Screen::Credits);
                }
                Change::None
            }
            Screen::Maps { mission, page } => {
                let (mission, page) = (*mission, *page);
                if !mission {
                    for i in 0..2 {
                        let (kind, color) = self.seat_buttons(i);
                        if kind.contains(x, y) {
                            let s = &mut self.seats[i];
                            s.kind = if s.kind == PlayerKind::Human { PlayerKind::Cpu } else { PlayerKind::Human };
                            return Change::Partial;
                        }
                        if color.contains(x, y) {
                            // the two players always have different colours
                            let c = if self.seats[i].color == Color::Blue { Color::Red } else { Color::Blue };
                            self.seats[i].color = c;
                            self.seats[1 - i].color = if c == Color::Blue { Color::Red } else { Color::Blue };
                            return Change::Partial;
                        }
                    }
                }
                let keys = self.assets.as_ref().map(|a| a.map_keys(if mission { "mission" } else { "skirmish" })).unwrap_or_default();
                let per = if mission { 7 } else { MAPS_PER_PAGE };
                let pages = keys.len().div_ceil(per).max(1);
                if pages > 1 {
                    match self.pager(page, pages).hit(x, y) {
                        Some(PageTurn::Next) => return self.set_page(page + 1),
                        Some(PageTurn::Previous) => return self.set_page(page.saturating_sub(1)),
                        None => {}
                    }
                }
                for i in 0..per {
                    let Some(key) = keys.get(page * per + i) else { break };
                    if self.map_row(mission, i).contains(x, y) && (!mission || self.mission_open(key)) {
                        let key = key.clone();
                        return self.start(&key);
                    }
                }
                Change::None
            }
            Screen::Settings => {
                let rows = self.settings_rows();
                let owned: Vec<Row> = rows.iter().map(|(t, d, a)| Row { title: t, detail: d.as_deref(), accessory: *a }).collect();
                let Some(i) = (Rows { bounds: self.settings_bounds(), rows: &owned }).hit(x, y) else { return Change::None };
                match i {
                    0 => self.settings.end_turn_confirm = !self.settings.end_turn_confirm,
                    1 => {
                        let at = i18n::LANGUAGES.iter().position(|(c, _)| *c == self.settings.lang).unwrap_or(0);
                        self.settings.lang = i18n::LANGUAGES[(at + 1) % i18n::LANGUAGES.len()].0.to_string();
                        if let Ok(a) = &self.assets {
                            a.set_language(&self.settings.lang);
                        }
                    }
                    _ => self.settings.game_speed = self.settings.game_speed % 5 + 1,
                }
                self.store_settings();
                if i == 1 {
                    Change::Full
                } else {
                    Change::Partial
                }
            }
            Screen::Instruction { page } => {
                let page = *page;
                let pages = self.tips().len().div_ceil(TIPS_PER_PAGE).max(1);
                match self.pager(page, pages).hit(x, y) {
                    Some(PageTurn::Next) => self.set_page(page + 1),
                    Some(PageTurn::Previous) => self.set_page(page.saturating_sub(1)),
                    None => Change::None,
                }
            }
            Screen::Credits => Change::None,
            Screen::Battle(_) => {
                let Ok(assets) = &self.assets else { return Change::None };
                let Some(Screen::Battle(view)) = self.stack.last_mut() else { return Change::None };
                if !view.tap(assets, x, y) {
                    return Change::None;
                }
                self.after_battle()
            }
        }
    }

    fn set_page(&mut self, new: usize) -> Change {
        if let Some(Screen::Maps { page, .. } | Screen::Instruction { page }) = self.stack.last_mut() {
            *page = new;
        }
        Change::Full
    }

    fn tips(&self) -> Vec<String> {
        let Ok(a) = &self.assets else { return Vec::new() };
        a.table()["instructions"].as_array().map(|l| l.iter().filter_map(|v| v.as_str().map(str::to_string)).collect()).unwrap_or_default()
    }

    // ------------------------------------------------------------ drawing

    fn draw_screen(&self, canvas: &mut Canvas, assets: &Assets) {
        let back = cap(&self.t("back"));
        match self.top() {
            Screen::Title => {
                canvas.button(back_button(self.width), &cap(&self.t("exit")), false, false);
                if let Some(bg) = assets.picture("img/other/title-bg.png", 1) {
                    let w = self.width - self.px(80);
                    let h = (w as i64 * bg.h as i64 / bg.w.max(1) as i64) as i32;
                    canvas.picture(Rect::new(self.px(40), self.px(170), w, h), ae2_render::battle_view::scaled(&bg, w, h, 255));
                }
                let labels = ["companies", "createGame", "instruction", "settings", "credits"];
                for (rect, key) in self.menu_buttons().into_iter().zip(labels) {
                    canvas.button(rect, &cap(&self.t(key)), false, false);
                }
                let fan = i18n::extra(&assets.language(), "fanGame").unwrap_or_default();
                canvas.text(self.r(40, 1610, 1184, 50), fan, CAPTION.center());
            }
            Screen::Maps { mission, page } => {
                let (mission, page) = (*mission, *page);
                header(canvas, &cap(&self.t(if mission { "companies" } else { "createGame" })), &back);
                if !mission {
                    canvas.text(self.r(40, 200, 1184, 70), &cap(&self.t("players")), BODY.bold().center());
                    for i in 0..2 {
                        let (kind, color) = self.seat_buttons(i);
                        let s = self.seats[i];
                        canvas.text(Rect::new(self.px(60), kind.y + self.px(30), self.px(220), self.px(60)), &format!("P{}", i + 1), BODY.bold());
                        let label = if s.kind == PlayerKind::Human { cap(&self.t("human")) } else { self.t("cpu") };
                        canvas.button(kind, &label, false, false);
                        let pressed = canvas.control_pressed(color, false);
                        canvas.panel(color, 16, 3, if pressed { 0 } else { 255 });
                        let sw = Rect::new(color.x + self.px(30), color.y + self.px(24), color.w - self.px(60), color.h - self.px(48));
                        canvas.fill(sw, if pressed { 255 } else { 0 });
                        canvas.fill(
                            Rect::new(sw.x + self.px(5), sw.y + self.px(5), sw.w - self.px(10), sw.h - self.px(10)),
                            assets::team_level(Some(s.color)),
                        );
                    }
                    canvas.text(self.r(40, 600, 1184, 70), &cap(&self.t("maps")), BODY.bold().center());
                }
                let keys = assets.map_keys(if mission { "mission" } else { "skirmish" });
                let per = if mission { 7 } else { MAPS_PER_PAGE };
                for i in 0..per {
                    let Some(key) = keys.get(page * per + i) else { break };
                    let row = self.map_row(mission, i);
                    let Some(map) = assets.map(key) else { continue };
                    let name = assets.t(&format!("mapsName.{}", map.name));
                    let open = !mission || self.mission_open(key);
                    let label = if open { name } else { name.chars().map(|c| if c.is_whitespace() { c } else { '?' }).collect() };
                    if open {
                        let pressed = canvas.control_pressed(row, false);
                        canvas.panel(row, 16, 3, if pressed { 0 } else { 255 });
                        let ink = if pressed { 255 } else { 0 };
                        canvas.text(Rect::new(row.x + self.px(40), row.y + self.px(30), row.w - self.px(300), self.px(60)), &label, BODY.bold().ink(ink));
                        canvas.text(
                            Rect::new(row.x + row.w - self.px(260), row.y + self.px(36), self.px(220), self.px(50)),
                            &format!("{} × {}", map.size.width, map.size.height),
                            CAPTION.right().ink(if pressed { 255 } else { 85 }),
                        );
                    } else {
                        canvas.panel(row, 16, 2, 255);
                        canvas.text(Rect::new(row.x + self.px(40), row.y + self.px(30), row.w - self.px(80), self.px(60)), &label, BODY.ink(150));
                    }
                }
                let pages = keys.len().div_ceil(per).max(1);
                if pages > 1 {
                    self.pager(page, pages).draw(canvas, None);
                }
            }
            Screen::Settings => {
                header(canvas, &cap(&self.t("settings")), &back);
                let rows = self.settings_rows();
                let owned: Vec<Row> = rows.iter().map(|(t, d, a)| Row { title: t, detail: d.as_deref(), accessory: *a }).collect();
                Rows { bounds: self.settings_bounds(), rows: &owned }.draw(canvas, None);
            }
            Screen::Instruction { page } => {
                header(canvas, &cap(&self.t("instruction")), &back);
                let tips = self.tips();
                let mut y = self.px(200);
                for tip in tips.iter().skip(page * TIPS_PER_PAGE).take(TIPS_PER_PAGE) {
                    let r = Rect::new(self.px(60), y, self.width - self.px(120), self.px(250));
                    canvas.text(r, tip, BODY.lines(6));
                    y += self.px(265);
                }
                self.pager(*page, tips.len().div_ceil(TIPS_PER_PAGE).max(1)).draw(canvas, None);
            }
            Screen::Credits => {
                header(canvas, &cap(&self.t("credits")), &back);
                let thanks = ae2_render::text::plain(&self.t("thanks"));
                canvas.text(self.r(60, 300, 1144, 700), &thanks, TITLE.center().lines(12));
                canvas.text(self.r(60, 1100, 1144, 160), "statlex.com\nae.fan.game@gmail.com", BODY.center().lines(2));
            }
            Screen::Battle(view) => view.draw(canvas, assets),
        }
    }
}

impl App for Game {
    fn draw(&self, canvas: &mut Canvas) {
        let assets = match &self.assets {
            Ok(a) => a,
            Err(e) => {
                full_screen_message(canvas, "Ancient Empires", e);
                return;
            }
        };
        self.draw_screen(canvas, assets);
        if let Some(n) = &self.notice {
            let p = self.r(182, 700, 900, 280);
            canvas.popup(p);
            canvas.text(Rect::new(p.x + self.px(40), p.y + self.px(90), p.w - self.px(80), self.px(120)), n, BODY.center().lines(2));
        }
    }

    fn input(&mut self, input: Input) -> Change {
        match input {
            Input::Tap(x, y) | Input::LongTap(x, y) => self.tap(x, y),
            Input::Swipe { dx, dy, .. } => match self.stack.last_mut() {
                Some(Screen::Battle(view)) => {
                    if view.pan(dx, dy) {
                        Change::Partial
                    } else {
                        Change::None
                    }
                }
                Some(Screen::Maps { .. } | Screen::Instruction { .. }) if dx.abs() > dy.abs() => self.page_turn(dx < 0.0),
                _ => Change::None,
            },
            Input::PageForward | Input::PageBack => {
                let forward = matches!(input, Input::PageForward);
                if let Some(Screen::Battle(view)) = self.stack.last_mut() {
                    return if view.zoom(if forward { 1 } else { -1 }) { Change::Partial } else { Change::None };
                }
                self.page_turn(forward)
            }
            Input::Wake => {
                if let Some(Screen::Battle(view)) = self.stack.last_mut() {
                    view.resume();
                }
                Change::None
            }
            Input::Sleep => Change::None,
            // live finger movement (kits that report it): the game uses taps, swipes and pinches
            #[allow(unreachable_patterns)]
            _ => Change::None,
        }
    }

    /// Two fingers apart zoom the map in, together zoom it out.
    fn multi_touch(&mut self, gesture: MultiTouch) -> Change {
        let delta = match gesture {
            MultiTouch::Spread => 1,
            MultiTouch::Pinch => -1,
            _ => return Change::None,
        };
        match self.stack.last_mut() {
            Some(Screen::Battle(view)) => {
                if view.zoom(delta) {
                    Change::Partial
                } else {
                    Change::None
                }
            }
            _ => Change::None,
        }
    }

    fn deadline(&self) -> Option<Instant> {
        match self.top() {
            Screen::Battle(view) => view.deadline(),
            _ => None,
        }
    }

    fn tick(&mut self, now: Instant) -> Change {
        if let Some(Screen::Battle(view)) = self.stack.last_mut() {
            if view.tick(now) {
                return match self.after_battle() {
                    Change::None => Change::Partial,
                    c => c,
                };
            }
        }
        Change::None
    }

    fn save(&mut self) -> std::io::Result<()> {
        self.store_settings();
        Ok(())
    }
}

impl Game {
    /// End any slide on screen (the simulator compares frames, which must not move).
    pub fn skip_animations(&mut self) {
        if let Some(Screen::Battle(view)) = self.stack.last_mut() {
            view.slides.clear();
        }
    }

    fn page_turn(&mut self, forward: bool) -> Change {
        let (page, pages) = match self.top() {
            Screen::Maps { mission, page } => {
                let n = self.assets.as_ref().map(|a| a.map_keys(if *mission { "mission" } else { "skirmish" }).len()).unwrap_or(0);
                (*page, n.div_ceil(if *mission { 7 } else { MAPS_PER_PAGE }).max(1))
            }
            Screen::Instruction { page } => (*page, self.tips().len().div_ceil(TIPS_PER_PAGE).max(1)),
            _ => return Change::None,
        };
        if forward && page + 1 < pages {
            self.set_page(page + 1)
        } else if !forward && page > 0 {
            self.set_page(page - 1)
        } else {
            Change::None
        }
    }
}
