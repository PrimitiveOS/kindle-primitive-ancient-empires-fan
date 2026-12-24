//! Touch interface for the Rust port of Ancient Empires II.
//!
//! The screens follow the Android edition: title, play menu, campaign levels,
//! skirmish map list and setup, the battle with its store and menu, saved
//! games, settings, instructions and about. Game rules live in `ae2-core`.
//! Text comes from the original's English, Russian and Spanish tables.

pub mod anim;
pub mod assets;
pub mod battle_view;
pub mod board;
pub mod editor;
pub mod i18n;
pub mod text;
pub mod tiles;

use std::path::{Path, PathBuf};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use ae2_core::battle::{Battle, BattleArgs, Difficulty, PlayerKind, PlayerSetup, SaveGame, Settings};
use ae2_core::data::{Color, SKIRMISH_MONEY, SKIRMISH_UNIT_LIMITS};
use ae2_core::rng;
use ae2_core::MapType;
use primitive_app::{App, Change};
use primitive_ui::{
    back_button, full_screen_message, header, keyboard_key, screen_rect, Canvas, Editor, Input, Key, Layout,
    PageTurn, Pager, Press, Rect, Row, RowAccessory, Rows, TextStyle, BODY, CAPTION, TITLE,
};
use serde::{Deserialize, Serialize};
use serde_json::Value;

use assets::Assets;
use battle_view::{help_text, scaled, BattleView, Request};
use editor::{Brush, MapEditor};
use primitive_sound::Sound;
use primitive_ui::MultiTouch;

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct AppSettings {
    pub language: String,
    pub difficulty: Difficulty,
    /// 1 (slower) to 5 (faster), as in the original.
    pub game_speed: u32,
    /// The `!` help button in battle.
    pub help: bool,
    pub confirm_turn: bool,
    pub confirm_move: bool,
    pub confirm_attack: bool,
    pub auto_save: bool,
    /// Music and sounds (`music`), through Bluetooth headphones.
    pub music: bool,
}

impl Default for AppSettings {
    fn default() -> Self {
        // info.js setSettings
        AppSettings {
            language: "en".into(),
            difficulty: Difficulty::Easy,
            game_speed: 3,
            help: true,
            confirm_turn: false,
            confirm_move: false,
            confirm_attack: false,
            auto_save: true,
            music: true,
        }
    }
}

impl AppSettings {
    fn battle(&self) -> Settings {
        Settings {
            difficulty: self.difficulty,
            confirm_move: self.confirm_move,
            confirm_attack: self.confirm_attack,
            auto_save: self.auto_save,
        }
    }

    /// `info.actionTime`: 300 ms at the fastest speed, 100 ms more for each step slower.
    fn step_delay(&self) -> Duration {
        Duration::from_millis(300 + u64::from(5 - self.game_speed.clamp(1, 5)) * 100)
    }
}

/// Campaign progress: missions opened and won.
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct Progress {
    pub open: Vec<String>,
    pub done: Vec<String>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
struct SaveFile {
    name: String,
    date: u64,
    game: SaveGame,
}

#[derive(Clone, Debug)]
pub struct Setup {
    pub key: String,
    pub players: Vec<(PlayerKind, Color, i32)>,
    pub money: usize,
    pub limit: usize,
}

pub enum Screen {
    Title,
    Play,
    Levels,
    /// The skirmish maps, or the player's own maps (`user`).
    Maps { page: usize, user: bool },
    Setup(Setup),
    Battle(Box<BattleView>),
    Saves { save: bool, page: usize },
    Settings,
    Help { page: usize },
    About,
    Editor(Box<MapEditor>),
}

/// A question asked over the save list.
#[derive(Clone, Debug)]
enum Ask {
    Load(PathBuf),
    Delete(PathBuf),
}

pub struct Game {
    assets: Result<Assets, String>,
    dir: PathBuf,
    width: i32,
    height: i32,
    pub stack: Vec<Screen>,
    pub settings: AppSettings,
    pub progress: Progress,
    notice: Option<String>,
    /// The name being typed on the save screen.
    pub save_name: Editor,
    sound: Sound,
    sound_poll: Option<Instant>,
    ask: Option<Ask>,
    /// The editor's brush, kept for the whole session as the original keeps it.
    brush: Brush,
}

const PER_PAGE: usize = 6;
/// Saved games listed above the keyboard on the save screen.
const SAVE_ROWS: usize = 4;

impl Game {
    pub fn new(dir: &Path, width: u32, height: u32) -> Game {
        let read = |name: &str| std::fs::read_to_string(dir.join(name)).ok();
        let settings: AppSettings = read("settings.json").and_then(|t| serde_json::from_str(&t).ok()).unwrap_or_default();
        let assets = Assets::load(dir);
        if let Ok(a) = &assets {
            a.set_language(&settings.language);
        }
        Game {
            assets,
            dir: dir.to_path_buf(),
            width: width as i32,
            height: height as i32,
            stack: vec![Screen::Title],
            settings,
            progress: read("progress.json").and_then(|t| serde_json::from_str(&t).ok()).unwrap_or_default(),
            notice: None,
            save_name: Editor::new(40),
            ask: None,
            brush: Brush::default(),
            sound: Sound::new("ancient-empires-fan"),
            sound_poll: None,
        }
        .with_sound()
    }

    fn with_sound(mut self) -> Game {
        self.sound.set_enabled(self.settings.music);
        self.after_sound();
        self
    }

    /// `soundMaster.play`: `name` from the app folder's `sounds/` (WAV files made from the
    /// web edition's MP3s at install). A missing file plays nothing.
    fn cue(&mut self, road: usize, name: &str, looped: bool) {
        let path = self.dir.join("sounds").join(format!("{name}.wav"));
        if path.is_file() {
            self.sound.play(road, &path, looped);
        }
    }

    /// After anything changed: the battle's sounds, and the menu music (`getCurrentBgSound`).
    fn after_sound(&mut self) {
        let cues = match self.stack.last_mut() {
            Some(Screen::Battle(view)) => view.take_cues(),
            _ => Vec::new(),
        };
        for c in cues {
            self.cue(c.road, &c.name, c.looped);
        }
        if matches!(self.top(), Screen::Title | Screen::Play | Screen::Levels | Screen::Maps { user: false, .. }) {
            self.cue(0, "main-theme", true);
        }
        self.sound.set_enabled(self.settings.music);
        self.sound_poll = self.sound.poll();
    }

    /// Whether a tap lands on a map (squares do not click; the buttons do, `data-sound`).
    fn on_map(&self, x: f32, y: f32) -> bool {
        match self.top() {
            Screen::Battle(view) => {
                view.popups.is_empty() && !view.menu_open && view.battle.store.is_none() && view.board_rect().contains(x, y)
            }
            Screen::Editor(editor) => editor.popup_count() == 0 && !editor.typing && editor.map_area().contains(x, y),
            _ => false,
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
        let path = self.dir.join(name);
        if let Some(parent) = path.parent() {
            let _ = std::fs::create_dir_all(parent);
        }
        if let Err(e) = primitive_app::save(&path, bytes) {
            self.notice = Some(format!("{} {e}", self.t("couldNotSave")));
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

    fn battle_mut(&mut self) -> Option<&mut BattleView> {
        self.stack.iter_mut().rev().find_map(|s| match s {
            Screen::Battle(b) => Some(b.as_mut()),
            _ => None,
        })
    }

    fn top(&self) -> &Screen {
        self.stack.last().unwrap_or(&Screen::Title)
    }

    fn push(&mut self, screen: Screen) -> Change {
        self.stack.push(screen);
        Change::Full
    }

    /// Apply the settings to a battle (at its start, and when leaving the settings screen over it).
    fn configure(&self, view: &mut BattleView) {
        view.battle.settings = self.settings.battle();
        view.confirm_turn = self.settings.confirm_turn;
        view.step_delay = self.settings.step_delay();
        view.help = self.settings.help;
        view.lang = self.settings.language.clone();
        if let Ok(a) = &self.assets {
            view.help_fallback = a.table()["helpList"].as_array().cloned().unwrap_or_default();
        }
    }

    fn back(&mut self) -> Change {
        if self.stack.len() <= 1 {
            return Change::Exit;
        }
        self.stack.pop();
        self.ask = None;
        if matches!(self.stack.last(), Some(Screen::Battle(_))) {
            if let Some(Screen::Battle(mut view)) = self.stack.pop() {
                self.configure(&mut view);
                self.stack.push(Screen::Battle(view));
            }
        }
        Change::Full
    }

    /// Leave a battle (and the screens it was started from) for the play menu, as `backTo('play')` does.
    fn leave_battle(&mut self) {
        while self.stack.len() > 1 && !matches!(self.top(), Screen::Play) {
            self.stack.pop();
        }
        if !matches!(self.top(), Screen::Play) {
            self.stack.push(Screen::Play);
        }
    }

    fn mission_open(&self, key: &str, assets: &Assets) -> bool {
        self.progress.open.iter().any(|k| k == key) || assets.map(key).is_some_and(|m| m.is_open == Some(true))
    }

    fn start_battle(&mut self, battle: Battle) -> Change {
        let mut view =
            BattleView::new(battle, self.width, self.height, self.settings.step_delay(), &self.settings.language);
        self.configure(&mut view);
        self.handle_requests(&mut view);
        self.stack.push(Screen::Battle(Box::new(view)));
        Change::Full
    }

    fn start_mission(&mut self, key: &str) -> Change {
        let Ok(assets) = &self.assets else { return Change::None };
        let Some(map) = assets.map(key) else { return Change::None };
        let map = (*map).clone();
        let args = BattleArgs::mission(key, &map);
        let battle = Battle::new(map, args, self.settings.battle(), Box::new(rng::from_time()));
        self.start_battle(battle)
    }

    fn start_skirmish(&mut self, setup: &Setup) -> Change {
        let Ok(assets) = &self.assets else { return Change::None };
        let Some(map) = assets.map(&setup.key) else { return Change::None };
        let players = setup
            .players
            .iter()
            .enumerate()
            .map(|(i, &(kind, color, team))| PlayerSetup { id: i as i32, team_number: team, kind, color })
            .collect();
        let args = BattleArgs {
            js_map_key: setup.key.clone(),
            money: SKIRMISH_MONEY[setup.money],
            unit_limit: SKIRMISH_UNIT_LIMITS[setup.limit],
            players,
        };
        let battle = Battle::new((*map).clone(), args, self.settings.battle(), Box::new(rng::from_time()));
        self.start_battle(battle)
    }

    fn handle_requests(&mut self, view: &mut BattleView) -> Option<Request> {
        let mut navigation = None;
        for request in view.take_requests() {
            match request {
                Request::AutoSave(game) => {
                    // `lang.get(map.type) + ' ' + lang.get('autoSave')`
                    let kind = match game.map.map_type {
                        MapType::Mission => "mission",
                        MapType::Skirmish => "skirmish",
                        MapType::UserMap => "userMap",
                    };
                    let name = format!("{} {}", self.t(kind), self.t("autoSave"));
                    let file = SaveFile { name, date: now_secs(), game: *game };
                    let json = serde_json::to_vec(&file).unwrap_or_default();
                    self.write(&format!("saves/autosave-{kind}.json"), &json);
                }
                Request::MissionComplete { key, open } => {
                    if !self.progress.done.contains(&key) {
                        self.progress.done.push(key);
                    }
                    for k in open {
                        if !self.progress.open.contains(&k) {
                            self.progress.open.push(k);
                        }
                    }
                    self.store_progress();
                }
                other => navigation = Some(other),
            }
        }
        navigation
    }

    /// Run the battle's requests after an input or a CPU step.
    fn after_battle(&mut self) -> Change {
        let Some(Screen::Battle(mut view)) = self.stack.pop() else { return Change::Partial };
        let request = self.handle_requests(&mut view);
        self.stack.push(Screen::Battle(view));
        match request {
            Some(Request::Quit) => {
                self.leave_battle();
                Change::Full
            }
            Some(Request::Restart) => {
                let Some(Screen::Battle(view)) = self.stack.pop() else { return Change::Full };
                let battle = view.battle.restart(Box::new(rng::from_time()));
                self.start_battle(battle)
            }
            Some(Request::Settings) => self.push(Screen::Settings),
            Some(Request::Save) => {
                let name = self.default_save_name();
                self.set_save_name(&name);
                self.push(Screen::Saves { save: true, page: 0 })
            }
            Some(Request::Load) => self.push(Screen::Saves { save: false, page: 0 }),
            _ => Change::Partial,
        }
    }

    // ------------------------------------------------------------ saved games

    /// Saved games, newest first: file, name, date.
    pub fn saves(&self) -> Vec<(PathBuf, String, u64)> {
        let mut list: Vec<(PathBuf, String, u64)> = std::fs::read_dir(self.dir.join("saves"))
            .into_iter()
            .flatten()
            .flatten()
            .filter_map(|e| {
                let path = e.path();
                let text = std::fs::read_to_string(&path).ok()?;
                let v: Value = serde_json::from_str(&text).ok()?;
                Some((path, v["name"].as_str()?.to_string(), v["date"].as_u64().unwrap_or(0)))
            })
            .collect();
        list.sort_by_key(|s| std::cmp::Reverse(s.2));
        list
    }

    fn set_save_name(&mut self, name: &str) {
        self.save_name = Editor::new(40);
        for c in name.chars() {
            self.save_name.press(Key::Char(c));
        }
    }

    fn default_save_name(&self) -> String {
        let Some(view) = self.stack.iter().rev().find_map(|s| match s {
            Screen::Battle(v) => Some(v),
            _ => None,
        }) else {
            return String::new();
        };
        let key = &view.battle.js_map_key;
        let name = match &self.assets {
            Ok(a) => a.map(key).map_or_else(|| key.clone(), |m| m.localized_name(&self.settings.language)),
            Err(_) => key.clone(),
        };
        format!("{name} {} {}", self.t("turn"), view.battle.turn_count)
    }

    /// Save under the typed name, replacing a save of the same name (`saveGame`).
    fn save_current(&mut self) -> Change {
        let name = self.save_name.string().trim().to_string();
        if name.is_empty() {
            return Change::None;
        }
        let Some(game) = self.battle_mut().map(|b| b.battle.to_save()) else { return Change::None };
        let date = now_secs();
        let existing = self.saves().into_iter().find(|(_, n, _)| *n == name).map(|(p, ..)| p);
        let file = SaveFile { name, date, game };
        let json = serde_json::to_vec(&file).unwrap_or_default();
        let target = existing
            .and_then(|p| p.file_name().map(|f| format!("saves/{}", f.to_string_lossy())))
            .unwrap_or_else(|| format!("saves/{date}.json"));
        self.write(&target, &json);
        if self.notice.is_none() {
            self.notice = Some(self.t("gameSaved"));
        }
        self.back()
    }

    fn load_save(&mut self, path: &Path) -> Change {
        let Some(file) = std::fs::read_to_string(path).ok().and_then(|t| serde_json::from_str::<SaveFile>(&t).ok()) else {
            self.notice = Some(self.t("unreadableSave"));
            return Change::Full;
        };
        let mut battle = Battle::from_save(file.game, Box::new(rng::from_time()));
        battle.settings = self.settings.battle();
        self.leave_battle();
        self.start_battle(battle)
    }

    fn name_field(&self) -> Rect {
        self.r(40, 180, 860, 110)
    }

    fn save_button(&self) -> Rect {
        self.r(920, 180, 304, 110)
    }

    fn save_row(&self, save: bool, i: usize) -> Rect {
        if save {
            self.r(40, 320 + i as i32 * 156, 1184, 140)
        } else {
            self.r(40, 200 + i as i32 * 215, 1184, 195)
        }
    }

    fn delete_button(&self, row: Rect) -> Rect {
        let b = self.r(0, 0, 240, 100);
        Rect::new(row.x + row.w - b.w - self.px(20), row.y + (row.h - b.h) / 2, b.w, b.h)
    }

    fn keyboard_layout(&self) -> Layout {
        Layout::new(self.width as u32, self.height as u32, 4, 5)
    }

    fn ask_rect(&self) -> Rect {
        self.r(132, 560, 1000, 460)
    }

    fn ask_buttons(&self) -> (Rect, Rect) {
        let p = self.ask_rect();
        let b = self.r(0, 0, 340, 110);
        let y = p.y + p.h - b.h - self.px(40);
        (Rect::new(p.x + self.px(100), y, b.w, b.h), Rect::new(p.x + p.w - self.px(100) - b.w, y, b.w, b.h))
    }

    fn saves_per_page(save: bool) -> usize {
        if save {
            SAVE_ROWS
        } else {
            PER_PAGE
        }
    }

    fn tap_saves(&mut self, save: bool, page: usize, x: f32, y: f32) -> Change {
        if let Some(ask) = self.ask.clone() {
            let (yes, no) = self.ask_buttons();
            if yes.contains(x, y) {
                self.ask = None;
                return match ask {
                    Ask::Load(path) => self.load_save(&path),
                    Ask::Delete(path) => {
                        if let Err(e) = primitive_app::with_storage(|| std::fs::remove_file(&path)) {
                            self.notice = Some(e.to_string());
                        }
                        Change::Full
                    }
                };
            }
            if no.contains(x, y) {
                self.ask = None;
                return Change::Full;
            }
            return Change::None;
        }
        let saves = self.saves();
        let per = Self::saves_per_page(save);
        if save {
            if self.save_button().contains(x, y) {
                return self.save_current();
            }
            let layout = self.keyboard_layout();
            if layout.keyboard_area().contains(x, y) {
                let go = self.save_label(&saves);
                return match keyboard_key(&layout, &self.save_name, &go, x, y) {
                    Some(key) => match self.save_name.press(key) {
                        Press::Go => self.save_current(),
                        _ => Change::Partial,
                    },
                    None => Change::None,
                };
            }
        } else {
            let pages = saves.len().div_ceil(per).max(1);
            match self.pager(page, pages).hit(x, y) {
                Some(PageTurn::Next) => return self.set_page(page + 1),
                Some(PageTurn::Previous) => return self.set_page(page.saturating_sub(1)),
                None => {}
            }
        }
        for i in 0..per {
            let Some((path, name, _)) = saves.get(page * per + i) else { break };
            let row = self.save_row(save, i);
            if self.delete_button(row).contains(x, y) {
                self.ask = Some(Ask::Delete(path.clone()));
                return Change::Full;
            }
            if row.contains(x, y) {
                if save {
                    // tapping a saved game puts its name in the field, to replace it
                    let name = name.clone();
                    self.set_save_name(&name);
                    return Change::Partial;
                }
                self.ask = Some(Ask::Load(path.clone()));
                return Change::Full;
            }
        }
        Change::None
    }

    /// "Replace" when the typed name is a saved game's, "Save" otherwise.
    fn save_label(&self, saves: &[(PathBuf, String, u64)]) -> String {
        let name = self.save_name.string();
        if saves.iter().any(|(_, n, _)| *n == name.trim()) {
            self.t("replace")
        } else {
            self.t("save")
        }
    }

    // ------------------------------------------------------------ layout helpers

    fn menu_buttons(&self, count: usize) -> Vec<Rect> {
        (0..count).map(|i| self.r(282, 760 + i as i32 * 150, 700, 120)).collect()
    }

    fn list_row(&self, i: usize) -> Rect {
        self.r(40, 200 + i as i32 * 215, 1184, 195)
    }

    fn pager(&self, page: usize, pages: usize) -> Pager {
        Pager { bounds: self.r(40, 1520, 1184, 110), page, pages }
    }

    fn setup_rows(&self, setup: &Setup) -> Vec<[Rect; 3]> {
        (0..setup.players.len())
            .map(|i| {
                let y = 620 + i as i32 * 150;
                [self.r(330, y, 330, 120), self.r(690, y, 250, 120), self.r(970, y, 250, 120)]
            })
            .collect()
    }

    fn setup_money(&self) -> Rect {
        self.r(330, 1240, 330, 120)
    }
    fn setup_limit(&self) -> Rect {
        self.r(890, 1240, 330, 120)
    }
    fn setup_fight(&self) -> Rect {
        self.r(382, 1460, 500, 130)
    }

    fn settings_rows(&self) -> Vec<(String, Option<String>, RowAccessory)> {
        let s = &self.settings;
        let cap = |k: &str| capitalize(&self.t(k));
        let language = i18n::LANGUAGES.iter().find(|(c, _)| *c == s.language).map_or("English", |(_, n)| n);
        let difficulty = match s.difficulty {
            Difficulty::Easy => "easy",
            Difficulty::Normal => "normal",
            Difficulty::Hard => "hard",
        };
        let speed = format!("gameSpeed-{}", s.game_speed.clamp(1, 5));
        vec![
            (cap("language"), Some(language.to_string()), RowAccessory::Disclosure),
            (cap("gameDifficulty"), Some(self.t(difficulty)), RowAccessory::Disclosure),
            (cap("gameSpeed"), Some(self.t(&speed)), RowAccessory::Disclosure),
            (cap("help"), None, RowAccessory::Toggle(s.help)),
            (cap("confirmTurn"), None, RowAccessory::Toggle(s.confirm_turn)),
            (cap("confirmMove"), None, RowAccessory::Toggle(s.confirm_move)),
            (cap("confirmAttack"), None, RowAccessory::Toggle(s.confirm_attack)),
            (cap("music"), None, RowAccessory::Toggle(s.music)),
            (cap("autoSave"), None, RowAccessory::Toggle(s.auto_save)),
        ]
    }

    fn settings_bounds(&self) -> Rect {
        self.r(40, 200, 1184, 9 * 140)
    }

    // ------------------------------------------------------------ input per screen

    fn tap(&mut self, x: f32, y: f32) -> Change {
        if self.notice.take().is_some() {
            return Change::Full;
        }
        let Ok(assets) = &self.assets else {
            return Change::Exit;
        };
        let has_back = !matches!(self.top(), Screen::Title | Screen::Battle(_) | Screen::Editor(_));
        if has_back && self.ask.is_none() && back_button(self.width).contains(x, y) {
            return self.back();
        }
        match self.top() {
            Screen::Title => {
                if back_button(self.width).contains(x, y) {
                    return Change::Exit;
                }
                let b = self.menu_buttons(5);
                if b[2].contains(x, y) {
                    let editor = MapEditor::new(self.width, self.height, self.brush.clone());
                    return self.push(Screen::Editor(Box::new(editor)));
                }
                let target = [Screen::Play, Screen::Settings, Screen::Help { page: 0 }, Screen::About];
                for (rect, screen) in [b[0], b[1], b[3], b[4]].into_iter().zip(target) {
                    if rect.contains(x, y) {
                        return self.push(screen);
                    }
                }
                Change::None
            }
            Screen::Play => {
                let b = self.menu_buttons(5);
                if b[4].contains(x, y) {
                    return self.push(Screen::Maps { page: 0, user: true });
                }
                if b[0].contains(x, y) {
                    return self.start_mission("mission_001_001");
                }
                if b[1].contains(x, y) {
                    return self.push(Screen::Saves { save: false, page: 0 });
                }
                if b[2].contains(x, y) {
                    return self.push(Screen::Levels);
                }
                if b[3].contains(x, y) {
                    return self.push(Screen::Maps { page: 0, user: false });
                }
                Change::None
            }
            Screen::Levels => {
                let keys = assets.map_keys("mission");
                for (i, key) in keys.iter().enumerate() {
                    if self.level_row(i).contains(x, y) && self.mission_open(key, assets) {
                        let key = key.clone();
                        return self.start_mission(&key);
                    }
                }
                Change::None
            }
            Screen::Maps { page, user } => {
                let (page, user) = (*page, *user);
                let keys = self.list_keys(assets, user);
                let pages = keys.len().div_ceil(PER_PAGE);
                match self.pager(page, pages).hit(x, y) {
                    Some(PageTurn::Next) => return self.set_page(page + 1),
                    Some(PageTurn::Previous) => return self.set_page(page.saturating_sub(1)),
                    None => {}
                }
                for i in 0..PER_PAGE {
                    let Some(key) = keys.get(page * PER_PAGE + i) else { break };
                    if self.list_row(i).contains(x, y) {
                        let Some(map) = assets.map(key) else { return Change::None };
                        let players = (0..map.max_players.max(2))
                            .map(|p| (PlayerKind::Player, Color::PLAYER_COLORS[p as usize % 4], p as i32 + 1))
                            .collect();
                        return self.push(Screen::Setup(Setup { key: key.clone(), players, money: 0, limit: 0 }));
                    }
                }
                Change::None
            }
            Screen::Setup(setup) => {
                let mut setup = setup.clone();
                if self.setup_fight().contains(x, y) {
                    if setup.players.iter().filter(|p| p.0 != PlayerKind::None).count() < 2 {
                        self.notice = Some(self.t("twoPlayers"));
                        return Change::Full;
                    }
                    return self.start_skirmish(&setup);
                }
                if self.setup_money().contains(x, y) {
                    setup.money = (setup.money + 1) % SKIRMISH_MONEY.len();
                } else if self.setup_limit().contains(x, y) {
                    setup.limit = (setup.limit + 1) % SKIRMISH_UNIT_LIMITS.len();
                } else {
                    let rows = self.setup_rows(&setup);
                    let n = setup.players.len();
                    for (i, [kind, color, team]) in rows.into_iter().enumerate() {
                        let p = &mut setup.players[i];
                        if kind.contains(x, y) {
                            p.0 = match p.0 {
                                PlayerKind::Player => PlayerKind::Cpu,
                                PlayerKind::Cpu => PlayerKind::None,
                                PlayerKind::None => PlayerKind::Player,
                            };
                        } else if color.contains(x, y) {
                            let at = Color::PLAYER_COLORS.iter().position(|c| *c == p.1).unwrap_or(0);
                            p.1 = Color::PLAYER_COLORS[(at + 1) % 4];
                        } else if team.contains(x, y) {
                            p.2 = p.2 % n as i32 + 1;
                        }
                    }
                }
                if let Some(Screen::Setup(s)) = self.stack.last_mut() {
                    *s = setup;
                }
                Change::Partial
            }
            Screen::Saves { save, page } => {
                let (save, page) = (*save, *page);
                self.tap_saves(save, page, x, y)
            }
            Screen::Settings => {
                let rows = self.settings_rows();
                let owned: Vec<Row> = rows.iter().map(|(t, d, a)| Row { title: t, detail: d.as_deref(), accessory: *a }).collect();
                let hit = Rows { bounds: self.settings_bounds(), rows: &owned }.hit(x, y);
                let Some(i) = hit else { return Change::None };
                let s = &mut self.settings;
                match i {
                    0 => {
                        let at = i18n::LANGUAGES.iter().position(|(c, _)| *c == s.language).unwrap_or(0);
                        s.language = i18n::LANGUAGES[(at + 1) % i18n::LANGUAGES.len()].0.to_string();
                        assets.set_language(&s.language);
                    }
                    1 => {
                        s.difficulty = match s.difficulty {
                            Difficulty::Easy => Difficulty::Normal,
                            Difficulty::Normal => Difficulty::Hard,
                            Difficulty::Hard => Difficulty::Easy,
                        }
                    }
                    2 => s.game_speed = s.game_speed % 5 + 1,
                    3 => s.help = !s.help,
                    4 => s.confirm_turn = !s.confirm_turn,
                    5 => s.confirm_move = !s.confirm_move,
                    6 => s.confirm_attack = !s.confirm_attack,
                    7 => s.music = !s.music,
                    _ => s.auto_save = !s.auto_save,
                }
                self.store_settings();
                if i == 0 {
                    Change::Full
                } else {
                    Change::Partial
                }
            }
            Screen::Help { page } => {
                let page = *page;
                let pages = assets.table()["helpList"].as_array().map_or(1, Vec::len);
                match self.pager(page, pages).hit(x, y) {
                    Some(PageTurn::Next) => self.set_page(page + 1),
                    Some(PageTurn::Previous) => self.set_page(page.saturating_sub(1)),
                    None => Change::None,
                }
            }
            Screen::About => Change::None,
            Screen::Editor(_) => {
                let Some(Screen::Editor(editor)) = self.stack.last_mut() else { return Change::None };
                let change = editor.tap(assets, x, y);
                if editor.exit {
                    // quitMapEditor: back to the title
                    self.brush = editor.brush.clone();
                    self.stack.pop();
                    return Change::Full;
                }
                change
            }
            Screen::Battle(_) => {
                if let Some(Screen::Battle(view)) = self.stack.last_mut() {
                    if !view.tap(x, y) {
                        return Change::None;
                    }
                }
                self.after_battle()
            }
        }
    }

    fn set_page(&mut self, new: usize) -> Change {
        if let Some(Screen::Maps { page, .. } | Screen::Saves { page, .. } | Screen::Help { page }) = self.stack.last_mut() {
            *page = new;
        }
        Change::Full
    }

    /// Keys of the maps a map list shows.
    fn list_keys(&self, assets: &Assets, user: bool) -> Vec<String> {
        if user {
            assets.user_maps().into_iter().map(|m| m.key).collect()
        } else {
            assets.map_keys("skirmish")
        }
    }

    fn level_row(&self, i: usize) -> Rect {
        self.r(40, 200 + i as i32 * 160, 1184, 140)
    }

    // ------------------------------------------------------------ drawing per screen

    fn draw_screen(&self, canvas: &mut Canvas, assets: &Assets) {
        let lang = self.settings.language.as_str();
        let back = self.t("back");
        match self.top() {
            Screen::Title => {
                canvas.button(back_button(self.width), &self.t("exit"), false, false);
                if let Some(logo) = assets.picture("img/other/logo.png", 1) {
                    let w = self.px(1000);
                    let h = (w as i64 * logo.h as i64 / logo.w.max(1) as i64) as i32;
                    ink_picture(canvas, &logo, Rect::new((self.width - w) / 2, self.px(220), w, h));
                } else {
                    canvas.text(self.r(40, 300, 1184, 200), "Ancient Empires II", TITLE.center());
                }
                for (rect, key) in self.menu_buttons(5).into_iter().zip(["play", "settings", "mapEditor", "instructions", "about"]) {
                    canvas.button(rect, &self.t(key), false, false);
                }
                canvas.text(self.r(40, 1560, 1184, 60), &self.t("fanGame"), CAPTION.center());
            }
            Screen::Play => {
                header(canvas, &self.t("play"), &back);
                if let Some(logo) = assets.picture("img/other/logo.png", 1) {
                    let w = self.px(800);
                    let h = (w as i64 * logo.h as i64 / logo.w.max(1) as i64) as i32;
                    ink_picture(canvas, &logo, Rect::new((self.width - w) / 2, self.px(230), w, h));
                }
                for (rect, key) in
                    self.menu_buttons(5).into_iter().zip(["companies", "loadGame", "selectLevel", "skirmish", "userMaps"])
                {
                    canvas.button(rect, &self.t(key), false, false);
                }
            }
            Screen::Levels => {
                header(canvas, &self.t("selectLevel"), &back);
                for (i, key) in assets.map_keys("mission").iter().enumerate() {
                    let row = self.level_row(i);
                    let open = self.mission_open(key, assets);
                    let done = self.progress.done.contains(key);
                    let name = assets.map(key).map_or_else(|| key.clone(), |m| m.localized_name(lang));
                    if open {
                        let pressed = canvas.control_pressed(row, false);
                        canvas.panel(row, 16, 3, if pressed { 0 } else { 255 });
                        let ink = if pressed { 255 } else { 0 };
                        canvas.text(
                            Rect::new(row.x + self.px(40), row.y + self.px(30), row.w - self.px(300), self.px(70)),
                            &format!("{}. {}", i + 1, capitalize(&name.to_lowercase())),
                            BODY.bold().ink(ink),
                        );
                        let mark = if done { self.t("done") } else { String::new() };
                        canvas.text(
                            Rect::new(row.x + row.w - self.px(260), row.y + self.px(40), self.px(220), self.px(60)),
                            &mark,
                            CAPTION.right().ink(ink),
                        );
                    } else {
                        canvas.panel(row, 16, 2, 255);
                        canvas.text(
                            Rect::new(row.x + self.px(40), row.y + self.px(30), row.w - self.px(80), self.px(70)),
                            &format!("{}. {}", i + 1, self.t("locked")),
                            BODY.ink(150),
                        );
                    }
                }
            }
            Screen::Maps { page, user } => {
                header(canvas, &self.t(if *user { "userMaps" } else { "skirmish" }), &back);
                let keys = self.list_keys(assets, *user);
                if keys.is_empty() {
                    canvas.text(self.r(40, 400, 1184, 80), &self.t("noSavedMaps"), BODY.center());
                }
                for i in 0..PER_PAGE {
                    let Some(key) = keys.get(page * PER_PAGE + i) else { break };
                    let row = self.list_row(i);
                    let pressed = canvas.control_pressed(row, false);
                    canvas.panel(row, 16, 3, if pressed { 0 } else { 255 });
                    let ink = if pressed { 255 } else { 0 };
                    let pic = row.h - self.px(24);
                    if let Some(preview) = assets.preview(key) {
                        let (w, h) = fit(preview.w, preview.h, pic, pic);
                        let at = Rect::new(row.x + self.px(12) + (pic - w) / 2, row.y + self.px(12) + (pic - h) / 2, w, h);
                        canvas.picture(at, scaled(&preview, w, h, 255));
                    }
                    if let Some(map) = assets.map(key) {
                        let tx = row.x + pic + self.px(40);
                        canvas.text(
                            Rect::new(tx, row.y + self.px(36), row.w - pic - self.px(60), self.px(60)),
                            &map.localized_name(lang),
                            BODY.bold().ink(ink),
                        );
                        canvas.text(
                            Rect::new(tx, row.y + self.px(110), row.w - pic - self.px(60), self.px(50)),
                            &format!("{} {} · {} × {}", map.max_players, self.t("players"), map.size.width, map.size.height),
                            CAPTION.ink(if pressed { 255 } else { 85 }),
                        );
                    }
                }
                self.pager(*page, keys.len().div_ceil(PER_PAGE)).draw(canvas, None);
            }
            Screen::Setup(setup) => {
                let name = assets.map(&setup.key).map_or_else(|| setup.key.clone(), |m| m.localized_name(lang));
                header(canvas, &name, &back);
                if let Some(preview) = assets.preview(&setup.key) {
                    let box_ = self.px(380);
                    let (w, h) = fit(preview.w, preview.h, box_, box_);
                    let at = Rect::new((self.width - w) / 2, self.px(190) + (box_ - h) / 2, w, h);
                    canvas.picture(at, scaled(&preview, w, h, 255));
                }
                for (i, [kind, color, team]) in self.setup_rows(setup).into_iter().enumerate() {
                    let (k, c, t) = setup.players[i];
                    canvas.text(
                        Rect::new(self.px(40), kind.y + self.px(30), self.px(280), self.px(60)),
                        &format!("{} {}", capitalize(&self.t("player")), i + 1),
                        BODY.bold(),
                    );
                    let label = match k {
                        PlayerKind::Player => self.t("player"),
                        PlayerKind::Cpu => self.t("cpu"),
                        PlayerKind::None => self.t("none"),
                    };
                    canvas.button(kind, &label, false, false);
                    let pressed = canvas.control_pressed(color, false);
                    canvas.panel(color, 16, 3, if pressed { 0 } else { 255 });
                    let swatch = Rect::new(color.x + self.px(20), color.y + self.px(20), self.px(60), color.h - self.px(40));
                    canvas.fill(swatch, if pressed { 255 } else { 0 });
                    canvas.fill(
                        Rect::new(swatch.x + self.px(4), swatch.y + self.px(4), swatch.w - self.px(8), swatch.h - self.px(8)),
                        assets::team_level(c),
                    );
                    canvas.text(
                        Rect::new(swatch.x + self.px(76), color.y + self.px(34), color.w - self.px(110), self.px(50)),
                        &capitalize(&self.t(c.name())),
                        TextStyle::new(32).ink(if pressed { 255 } else { 0 }),
                    );
                    canvas.button(team, &format!("{} {t}", self.t("team")), false, false);
                }
                canvas.text(
                    Rect::new(self.px(40), self.setup_money().y + self.px(30), self.px(280), self.px(60)),
                    &self.t("money"),
                    BODY.bold(),
                );
                canvas.button(self.setup_money(), &SKIRMISH_MONEY[setup.money].to_string(), false, false);
                canvas.text(
                    Rect::new(self.px(680), self.setup_limit().y + self.px(10), self.px(200), self.px(100)),
                    &self.t("unitLimit"),
                    BODY.bold().lines(2),
                );
                canvas.button(self.setup_limit(), &SKIRMISH_UNIT_LIMITS[setup.limit].to_string(), false, false);
                canvas.button(self.setup_fight(), &self.t("fight"), true, false);
            }
            Screen::Saves { save, page } => self.draw_saves(canvas, *save, *page),
            Screen::Settings => {
                header(canvas, &self.t("settings"), &back);
                let rows = self.settings_rows();
                let owned: Vec<Row> = rows.iter().map(|(t, d, a)| Row { title: t, detail: d.as_deref(), accessory: *a }).collect();
                Rows { bounds: self.settings_bounds(), rows: &owned }.draw(canvas, None);
            }
            Screen::Help { page } => {
                header(canvas, &self.t("instructions"), &back);
                let items = assets.table()["helpList"].as_array().cloned().unwrap_or_default();
                if let Some(item) = items.get(*page) {
                    let mut y = self.px(200);
                    if let Some(img) = item["img"].as_str().and_then(|p| assets.picture(p, 1)) {
                        let h = self.px(420);
                        let w = (h as i64 * img.w as i64 / img.h.max(1) as i64) as i32;
                        canvas.picture(Rect::new((self.width - w) / 2, y, w, h), scaled(&img, w, h, 255));
                        y += h + self.px(40);
                    }
                    canvas.text(Rect::new(self.px(60), y, self.width - self.px(120), self.px(1500) - y), &help_text(item), BODY.lines(18));
                }
                self.pager(*page, items.len().max(1)).draw(canvas, None);
            }
            Screen::About => {
                header(canvas, &self.t("about"), &back);
                canvas.text(
                    self.r(60, 260, 1144, 1200),
                    &format!("Ancient Empire: Strike Back\n\n{}", self.t("aboutPort")),
                    BODY.lines(20),
                );
            }
            Screen::Battle(view) => view.draw(canvas, assets),
            Screen::Editor(editor) => editor.draw(canvas, assets),
        }
    }

    fn draw_saves(&self, canvas: &mut Canvas, save: bool, page: usize) {
        header(canvas, &self.t(if save { "saveGame" } else { "loadGame" }), &self.t("back"));
        let saves = self.saves();
        let per = Self::saves_per_page(save);
        if save {
            canvas.single_line_field(self.name_field(), &self.save_name, &self.t("name"), false);
            canvas.button(self.save_button(), &self.save_label(&saves), true, false);
        } else if saves.is_empty() {
            canvas.text(self.r(40, 400, 1184, 80), &self.t("noSavedGames"), BODY.center());
        }
        for i in 0..per {
            let Some((_, name, date)) = saves.get(page * per + i) else { break };
            let row = self.save_row(save, i);
            let delete = self.delete_button(row);
            let text_w = row.w - delete.w - self.px(80);
            let pressed = canvas.control_pressed(row, false);
            canvas.panel(row, 16, 3, if pressed { 0 } else { 255 });
            let ink = if pressed { 255 } else { 0 };
            let top = if save { self.px(20) } else { self.px(36) };
            canvas.text(Rect::new(row.x + self.px(40), row.y + top, text_w, self.px(60)), name, BODY.bold().ink(ink));
            canvas.text(
                Rect::new(row.x + self.px(40), row.y + top + self.px(64), text_w, self.px(50)),
                &format_date(*date),
                CAPTION.ink(if pressed { 255 } else { 85 }),
            );
            canvas.button(delete, &self.t("delete"), false, false);
        }
        if save {
            let go = self.save_label(&saves);
            canvas.keyboard(self.save_name.layer, &go, None);
        } else {
            let pages = saves.len().div_ceil(per).max(1);
            if pages > 1 {
                self.pager(page, pages).draw(canvas, None);
            }
        }
        if let Some(ask) = &self.ask {
            let p = self.ask_rect();
            canvas.popup(p);
            let question = match ask {
                Ask::Load(_) => self.t("areYouSureToLoadGame"),
                Ask::Delete(_) => self.t("areYouSureToDeleteSavedGame"),
            };
            canvas.text(
                Rect::new(p.x + self.px(40), p.y + self.px(70), p.w - self.px(80), self.px(200)),
                &question,
                TITLE.center().lines(3),
            );
            let (yes, no) = self.ask_buttons();
            canvas.button(yes, &self.t("yes"), true, false);
            canvas.button(no, &self.t("no"), false, false);
        }
    }
}

impl App for Game {
    fn draw(&self, canvas: &mut Canvas) {
        let assets = match &self.assets {
            Ok(a) => a,
            Err(e) => {
                full_screen_message(canvas, "Ancient Empires II", e);
                return;
            }
        };
        self.draw_screen(canvas, assets);
        if let Some(notice) = &self.notice {
            let p = self.r(182, 700, 900, 280);
            canvas.popup(p);
            canvas.text(Rect::new(p.x + self.px(40), p.y + self.px(90), p.w - self.px(80), self.px(120)), notice, BODY.center().lines(2));
        }
    }

    fn input(&mut self, input: Input) -> Change {
        let click = match input {
            Input::Tap(x, y) | Input::LongTap(x, y) => !self.on_map(x, y),
            _ => false,
        };
        let change = self.handle_input(input);
        match input {
            // the Kindle asleep is silent; the music comes back on wake
            Input::Sleep => self.sound.set_enabled(false),
            Input::Wake => self.sound.set_enabled(self.settings.music),
            _ => {}
        }
        if click && change != Change::None {
            self.cue(3, "click", false);
        }
        if !matches!(input, Input::Sleep) {
            self.after_sound();
        }
        change
    }

    /// Two fingers apart zoom the map in, together zoom it out.
    fn multi_touch(&mut self, gesture: MultiTouch) -> Change {
        let delta = match gesture {
            MultiTouch::Spread => 1,
            MultiTouch::Pinch => -1,
            _ => return Change::None,
        };
        let zoomed = match self.stack.last_mut() {
            Some(Screen::Battle(view)) => view.zoom(delta),
            Some(Screen::Editor(editor)) => editor.zoom(delta),
            _ => false,
        };
        if zoomed {
            Change::Partial
        } else {
            Change::None
        }
    }

    fn deadline(&self) -> Option<Instant> {
        let screen = match self.top() {
            Screen::Battle(view) => view.deadline(),
            _ => None,
        };
        match (screen, self.sound_poll) {
            (Some(a), Some(b)) => Some(a.min(b)),
            (a, b) => a.or(b),
        }
    }

    fn tick(&mut self, now: Instant) -> Change {
        if self.sound_poll.is_some_and(|t| now >= t) {
            self.sound_poll = self.sound.poll();
        }
        let mut change = Change::None;
        if let Some(Screen::Battle(view)) = self.stack.last_mut() {
            if view.tick(now) {
                change = self.after_battle();
            }
        }
        if change != Change::None {
            self.after_sound();
        }
        change
    }

    fn save(&mut self) -> std::io::Result<()> {
        self.store_settings();
        Ok(())
    }
}

impl Game {
    fn handle_input(&mut self, input: Input) -> Change {
        match input {
            Input::Tap(x, y) => self.tap(x, y),
            Input::LongTap(x, y) => {
                if let Some(Screen::Battle(view)) = self.stack.last_mut() {
                    if view.long_press(x, y) {
                        return self.after_battle();
                    }
                    return Change::None;
                }
                self.tap(x, y)
            }
            Input::Swipe { dx, dy, start_y } => match self.stack.last_mut() {
                Some(Screen::Editor(editor)) => {
                    if editor.pan(dx, dy, start_y) {
                        Change::Partial
                    } else {
                        Change::None
                    }
                }
                Some(Screen::Battle(view)) => {
                    if view.pan(dx, dy) {
                        Change::Partial
                    } else {
                        Change::None
                    }
                }
                Some(Screen::Maps { .. } | Screen::Saves { .. } | Screen::Help { .. }) if dx.abs() > dy.abs() => {
                    self.page_turn(dx < 0.0)
                }
                _ => Change::None,
            },
            Input::PageForward | Input::PageBack => {
                let forward = matches!(input, Input::PageForward);
                if let Some(Screen::Battle(view)) = self.stack.last_mut() {
                    return if view.zoom(if forward { 1 } else { -1 }) { Change::Partial } else { Change::None };
                }
                if let Some(Screen::Editor(editor)) = self.stack.last_mut() {
                    return if editor.zoom(if forward { 1 } else { -1 }) { Change::Partial } else { Change::None };
                }
                self.page_turn(forward)
            }
            Input::Sleep | Input::Wake => Change::None,
            // live finger movement (kits that report it): the games use taps, swipes and pinches
            #[allow(unreachable_patterns)]
            _ => Change::None,
        }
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
        let Ok(assets) = &self.assets else { return Change::None };
        let pages = match self.top() {
            Screen::Maps { user, .. } => self.list_keys(assets, *user).len().div_ceil(PER_PAGE),
            Screen::Help { .. } => assets.table()["helpList"].as_array().map_or(1, Vec::len),
            Screen::Saves { save, .. } => self.saves().len().div_ceil(Self::saves_per_page(*save)).max(1),
            _ => return Change::None,
        };
        let page = match self.top() {
            Screen::Maps { page, .. } | Screen::Saves { page, .. } | Screen::Help { page } => *page,
            _ => 0,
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

fn capitalize(s: &str) -> String {
    let mut chars = s.chars();
    match chars.next() {
        Some(c) => c.to_uppercase().chain(chars).collect(),
        None => String::new(),
    }
}

/// Draw flat artwork (the logo) as ink, so the theme inverts it with the text.
/// Pictures keep their own shades in dark mode, which would leave a white box.
fn ink_picture(canvas: &mut Canvas, sprite: &assets::Sprite, at: Rect) {
    if sprite.w == 0 || sprite.h == 0 || at.w <= 0 || at.h <= 0 {
        return;
    }
    for y in 0..at.h {
        let sy = (y as u32 * sprite.h / at.h as u32).min(sprite.h - 1);
        let mut x = 0;
        while x < at.w {
            let ink = |x: i32| {
                let sx = (x as u32 * sprite.w / at.w as u32).min(sprite.w - 1);
                let i = (sy * sprite.w + sx) as usize;
                (sprite.alpha[i] >= 128).then_some(sprite.gray[i] / 64 * 85)
            };
            let Some(level) = ink(x) else {
                x += 1;
                continue;
            };
            let start = x;
            while x < at.w && ink(x) == Some(level) {
                x += 1;
            }
            if level < 255 {
                canvas.fill(Rect::new(at.x + start, at.y + y, x - start, 1), level);
            }
        }
    }
}

/// The largest size with the picture's proportions that fits in `max_w` × `max_h`.
fn fit(w: u32, h: u32, max_w: i32, max_h: i32) -> (i32, i32) {
    let (w, h) = (i64::from(w.max(1)), i64::from(h.max(1)));
    if w * i64::from(max_h) > h * i64::from(max_w) {
        (max_w, (i64::from(max_w) * h / w) as i32)
    } else {
        ((i64::from(max_h) * w / h) as i32, max_h)
    }
}

fn now_secs() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_secs())
}

/// `2026-12-22 14:05` in the device's local time.
pub fn format_date(secs: u64) -> String {
    // musl reads the Kindle's /etc/localtime as UTC, so the kit reads the TZif file itself.
    let offset = std::fs::read("/etc/localtime").ok().and_then(|d| kl_core::tz::offset_at(&d, secs as i64)).unwrap_or(0);
    format_date_at(secs, offset)
}

/// `secs` shown with a UTC offset in seconds.
pub fn format_date_at(secs: u64, offset: i32) -> String {
    let local = (secs as i64 + i64::from(offset)).max(0) as u64;
    let days = (local / 86_400) as i64;
    let rem = local % 86_400;
    // civil-from-days (Howard Hinnant)
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let y = yoe + era * 400 + i64::from(m <= 2);
    format!("{y:04}-{m:02}-{d:02} {:02}:{:02}", rem / 3600, rem % 3600 / 60)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn formats_dates() {
        assert_eq!(format_date_at(0, 0), "1970-01-01 00:00");
        assert_eq!(format_date_at(1_798_000_000, 0), "2026-12-23 04:26");
        assert_eq!(format_date_at(1_797_994_677, 7 * 3600), "2026-12-23 09:57");
    }

    #[test]
    fn step_delay_matches_action_time() {
        let mut s = AppSettings::default();
        assert_eq!(s.step_delay(), Duration::from_millis(500));
        s.game_speed = 1;
        assert_eq!(s.step_delay(), Duration::from_millis(700));
        s.game_speed = 5;
        assert_eq!(s.step_delay(), Duration::from_millis(300));
    }
}
