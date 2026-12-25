//! Simulate the port on a computer: play by touch through the kit's lifecycle,
//! check every control's pressed feedback, and write screenshots.
//!
//! Usage: `ae2-desktop <app-folder> <output-folder>`. The app folder holds
//! `www/` (the web edition's files) and `data/` (from scripts/js-reference/export-data.mjs).
//! The session writes `settings.json`, `progress.json` and `saves/` into a copy of
//! that folder's settings, so the app folder itself is only read.

use std::fs;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use ae2_core::battle::{Battle, BuildingState, PlayerKind, Unit};
use ae2_core::data::{BuildingType, UnitType};
use ae2_core::Xy;
use ae2_render::battle_view::{BattleView, Popup};
use ae2_render::editor::{BrushType, MapEditor};
use ae2_render::{Game, Screen};
use primitive_app::{font_paths, frame, write_png, App, Change, Lifecycle, HEIGHT, WIDTH};
use primitive_ui::{changed_rect, screen_rect, Canvas, Input, Key, Layout, MultiTouch};

struct Sim {
    game: Game,
    life: Lifecycle,
    canvas: Canvas,
    out: PathBuf,
    shots: usize,
    controls_checked: usize,
    /// Popups seen while the CPU played, with game-over titles.
    log: Vec<String>,
    attack_shot: bool,
}

fn on_error(error: std::io::Error) {
    panic!("the app could not save: {error}");
}

impl Sim {
    fn frame(&mut self) -> Vec<u8> {
        // frames are compared, so slides end before each one
        self.game.skip_animations();
        frame(&self.game, &mut self.canvas, false)
    }

    fn shot(&mut self, name: &str) {
        self.shots += 1;
        let image = self.frame();
        write_png(&self.out.join(format!("{:02}-{name}.png", self.shots)), WIDTH, HEIGHT, &image).expect("write");
    }

    fn input(&mut self, input: Input) -> Change {
        self.life.input(&mut self.game, input, on_error)
    }

    /// Tap a control: its pressed frame must differ from the normal one only near the tap.
    fn control(&mut self, x: i32, y: i32) -> Change {
        let before = self.frame();
        let tap = Input::Tap(x as f32, y as f32);
        let pressed = self
            .life
            .press_feedback(&self.game, &mut self.canvas, tap, false)
            .unwrap_or_else(|| panic!("no pressed feedback for the control at {x},{y} on {}", self.screen_name()));
        let (cx, cy, cw, ch) = changed_rect(&before, &pressed, WIDTH as usize).expect("pressed frame changes pixels");
        let (x, y) = (x as usize, y as usize);
        assert!(cx <= x && x < cx + cw + 8 && cy <= y && y < cy + ch, "feedback at {cx},{cy} {cw}x{ch} misses {x},{y}");
        assert!(cw * ch < (WIDTH * HEIGHT / 4) as usize, "feedback at {x},{y} changes too much of the screen");
        assert_eq!(self.frame(), before, "the pressed style stays after the frame");
        self.controls_checked += 1;
        self.input(tap)
    }

    /// Tap a control given in the 1264 × 1680 reference layout.
    fn control_ref(&mut self, x: i32, y: i32) -> Change {
        let r = screen_rect(WIDTH as i32, x, y, 0, 0);
        self.control(r.x, r.y)
    }

    /// Tap a point that is not a control (a map square, or a popup's background).
    fn plain_tap(&mut self, x: i32, y: i32) -> Change {
        let tap = Input::Tap(x as f32, y as f32);
        // the device loop draws after every change; hit tests use the last drawn frame
        self.frame();
        assert!(
            self.life.press_feedback(&self.game, &mut self.canvas, tap, false).is_none(),
            "a control answers the plain tap at {x},{y} on screen {}",
            self.screen_name()
        );
        self.input(tap)
    }

    fn screen_name(&self) -> String {
        match self.game.stack.last() {
            Some(Screen::Battle(v)) => format!("battle (popups {:?}, menu {}, store {})", v.popups, v.menu_open, v.battle.store.is_some()),
            Some(Screen::Title) => "title".into(),
            Some(Screen::Play) => "play".into(),
            Some(Screen::Editor(e)) => format!("editor (popups {}, typing {})", e.popup_count(), e.typing),
            _ => "other".into(),
        }
    }

    fn px(&self, n: i32) -> i32 {
        screen_rect(WIDTH as i32, n, 0, 0, 0).x
    }

    fn bar_y(&self) -> i32 {
        HEIGHT as i32 - self.px(176) + self.px(88)
    }

    fn view(&self) -> &BattleView {
        match self.game.stack.last() {
            Some(Screen::Battle(v)) => v,
            _ => panic!("not in a battle"),
        }
    }

    fn editor(&self) -> &MapEditor {
        match self.game.stack.last() {
            Some(Screen::Editor(e)) => e,
            _ => panic!("not in the editor"),
        }
    }

    /// Tap a square of the editor's map.
    fn paint(&mut self, x: i32, y: i32) {
        let e = self.editor();
        let area = e.map_area();
        let s = e.camera.square();
        let (px, py) = (area.x + x * s - e.camera.x + s / 2, area.y + y * s - e.camera.y + s / 2);
        assert!(area.contains(px as f32, py as f32), "square {x},{y} is in view");
        self.plain_tap(px, py);
    }

    fn center(r: primitive_ui::Rect) -> (i32, i32) {
        (r.x + r.w / 2, r.y + r.h / 2)
    }

    /// Choose a tool cell in the editor's panel (reference layout).
    fn tool(&mut self, row_y: i32, x: i32) {
        self.control_ref(x, row_y);
    }

    fn form(&mut self, i: i32) {
        let (col, row) = (i % 9, i / 9);
        self.tool(1240 + row * 130 + 60, 40 + col * 132 + 61);
    }

    fn status(&mut self, i: usize) {
        let (x, y) = Self::center(self.editor().status_button(i));
        self.control(x, y);
    }

    fn type_text(&mut self, text: &str) {
        let layer = self.editor().name.layer;
        let layout = Layout::new(WIDTH, HEIGHT, 4, 5);
        let keys = layout.keyboard_keys_with(layer, "OK");
        for c in text.chars() {
            let key = keys.iter().find(|(k, _)| k.key == Key::Char(c)).map(|(_, r)| *r).expect("key on the keyboard");
            self.control(key.x + key.w / 2, key.y + key.h / 2);
        }
    }

    fn battle_mut(&mut self) -> &mut Battle {
        match self.game.stack.last_mut() {
            Some(Screen::Battle(v)) => &mut v.battle,
            _ => panic!("not in a battle"),
        }
    }

    /// Run the battle's timers (an attack's animation) until a popup waits or nothing is due.
    fn run_timers(&mut self) {
        let start = Instant::now();
        while self.in_battle() && self.view().popups.is_empty() && self.view().deadline().is_some() && start.elapsed() < Duration::from_secs(60) {
            self.game.tick(Instant::now() + Duration::from_secs(3600));
        }
    }

    /// A unit of the player's that can attack, and a free square beside it.
    fn attacker_and_free_square(&self, filter: impl Fn(&ae2_core::battle::Unit) -> bool) -> (Xy, Xy) {
        let b = self.battle();
        let (w, h) = (b.map.size.width, b.map.size.height);
        let free = |xy: Xy| xy.x >= 0 && xy.y >= 0 && xy.x < w && xy.y < h && b.unit_at(xy).is_none();
        b.units
            .iter()
            .filter(|u| u.owner_id == Some(0) && filter(u))
            .find_map(|u| [(1, 0), (-1, 0), (0, 1), (0, -1)].iter().map(|(dx, dy)| Xy::new(u.x + dx, u.y + dy)).find(|xy| free(*xy)).map(|xy| (u.xy(), xy)))
            .expect("a unit of ours with a free square beside it")
    }

    /// A mission's ordered steps (mission 5: reach each place in turn), by touch. The set-up puts
    /// a unit of the player's one move from the place; the move is a tap.
    fn ordered_places_by_touch(&mut self) -> Vec<String> {
        let mut seen = Vec::new();
        for _ in 0..12 {
            let b = self.battle();
            let Some(place) = b.map.ordered_cases.iter().flatten().find(|c| c.is_done == Some(false)).and_then(|c| c.place.first().cloned()) else {
                break;
            };
            let (w, h) = (b.map.size.width, b.map.size.height);
            let inside = |xy: Xy| xy.x >= place.x1 && xy.x <= place.x2 && xy.y >= place.y1 && xy.y <= place.y2;
            let occupied: Vec<Xy> = b.units.iter().map(|u| u.xy()).collect();
            let free = move |xy: Xy| xy.x >= 0 && xy.y >= 0 && xy.x < w && xy.y < h && !occupied.contains(&xy);
            let mover = b.units.iter().position(|u| {
                u.owner_id == Some(0) && u.is_active && !u.did_move && !inside(u.xy()) && !matches!(u.kind.name(), "crystal" | "catapult")
            });
            let Some(mover) = mover else {
                // everyone has moved: the next turn
                self.end_turn();
                self.cpu_turns(&mut false);
                seen.extend(self.dismiss());
                continue;
            };
            // a start outside the place, one move from a free square inside it
            let mut plan = None;
            'search: for y in 0..h {
                for x in 0..w {
                    let start = Xy::new(x, y);
                    if inside(start) || !free(start) || (place.x1 - x).abs().min((place.x2 - x).abs()) + (place.y1 - y).abs().min((place.y2 - y).abs()) > 2 {
                        continue;
                    }
                    let b = self.battle_mut();
                    (b.units[mover].x, b.units[mover].y) = (x, y);
                    let b = self.battle();
                    if let Some(to) = b.path_with_team_unit(mover, false).into_iter().find(|t| inside(*t) && b.unit_at(*t).is_none()) {
                        plan = Some((start, to));
                        break 'search;
                    }
                }
            }
            let (start, to) = plan.expect("a start one move from the place");
            self.square(start);
            assert!(self.battle().available_actions.path_without_team_unit.contains(&to), "{to:?} is one move from {start:?}");
            self.square(to);
            if self.in_battle() && self.battle().available_actions.confirm_move == Some(to) {
                self.square(to);
            }
            self.run_timers();
            seen.extend(self.dismiss());
        }
        seen
    }

    /// The set-up for a win: every castle the player's and one weak enemy left beside a unit of
    /// the player's. Then the kill is made by touch.
    fn last_enemy_by_touch(&mut self) {
        let (attacker, beside) =
            self.attacker_and_free_square(|u| u.is_active && u.stats().atk_max > 0 && !matches!(u.kind.name(), "catapult" | "crystal"));
        let b = self.battle_mut();
        let (team, color) = (b.players[0].team_number, b.players[0].color);
        for bd in b.buildings.iter_mut().filter(|bd| bd.kind == BuildingType::Castle) {
            (bd.owner_id, bd.team_number, bd.color) = (Some(0), Some(team), Some(color));
        }
        let keep = b.units.iter().filter(|u| u.owner_id == Some(1)).min_by_key(|u| (u.is_commander(), u.id)).map(|u| u.id).expect("an enemy");
        b.units.retain(|u| u.owner_id != Some(1) || u.id == keep);
        let e = b.units.iter_mut().find(|u| u.id == keep).expect("the enemy");
        (e.x, e.y, e.health) = (beside.x, beside.y, 1);
        self.square(attacker);
        assert!(self.battle().available_actions.units_under_attack.contains(&beside), "the enemy beside {attacker:?} can be attacked");
        self.square(beside);
        self.run_timers();
    }

    /// Win the current mission from set-up boards: a mission whose script sends more enemies
    /// when the last one falls takes more than one round.
    fn win_from_set_up(&mut self, key: &str) -> Vec<String> {
        let mut seen = Vec::new();
        for _ in 0..4 {
            if !self.in_battle() || self.game.progress.done.iter().any(|k| k == key) {
                break;
            }
            seen.extend(self.dismiss());
            if self.in_battle() && self.view().deadline().is_some() {
                self.cpu_turns(&mut false);
            }
            seen.extend(self.ordered_places_by_touch());
            self.last_enemy_by_touch();
            seen.extend(self.dismiss());
        }
        seen
    }

    /// The defeat: the commander at one health point beside an enemy, then the turn ends and
    /// the CPU attacks. The defeat's button plays the mission again.
    fn lose_then_restart(&mut self) {
        for _ in 0..3 {
            let (commander, beside) = self.attacker_and_free_square(|u| u.is_commander());
            let b = self.battle_mut();
            let enemy = b.units.iter().filter(|u| u.owner_id == Some(1)).map(|u| u.id).min().expect("an enemy");
            let e = b.units.iter_mut().find(|u| u.id == enemy).expect("the enemy");
            (e.x, e.y) = (beside.x, beside.y);
            if let Some(c) = b.units.iter_mut().find(|u| u.xy() == commander) {
                c.health = 1;
            }
            self.end_turn();
            // the CPU's turn, until the defeat shows or the player is to move again
            let start = Instant::now();
            while self.in_battle() && start.elapsed() < Duration::from_secs(120) {
                match self.view().popups.front().cloned() {
                    Some(Popup::GameOver { title, .. }) => {
                        assert!(format!("{title:?}").contains("defeat"), "the commander's fall is a defeat");
                        self.shot("mission-defeat");
                        self.dismiss_one();
                        return;
                    }
                    Some(Popup::Turn { earn: None, .. }) | None => {}
                    Some(_) => {
                        self.dismiss_one();
                        continue;
                    }
                }
                if self.view().deadline().is_none() {
                    break;
                }
                self.game.tick(Instant::now() + Duration::from_secs(3600));
            }
        }
        panic!("the CPU never attacked the commander");
    }

    /// Set-up: a fresh unit of the player's on a free square `dist` from `target` where `fits`
    /// holds for it (it can walk there, or hit it). Returns its id and square.
    fn place_near(&mut self, kind: UnitType, target: Xy, dist: i32, fits: impl Fn(&Battle, usize) -> bool) -> (u32, Xy) {
        let (w, h) = (self.battle().map.size.width, self.battle().map.size.height);
        for y in 0..h {
            for x in 0..w {
                let xy = Xy::new(x, y);
                let b = self.battle();
                if (x - target.x).abs() + (y - target.y).abs() != dist || b.unit_at(xy).is_some() || b.building_at(xy).is_some() {
                    continue;
                }
                let b = self.battle_mut();
                let template = b.units.iter().find(|u| u.owner_id == Some(0)).cloned().expect("a unit of ours");
                let id = b.unit_counter;
                b.unit_counter += 1;
                b.units.push(Unit {
                    id,
                    kind,
                    x,
                    y,
                    health: 100,
                    xp: 0,
                    level: 0,
                    is_active: true,
                    did_move: false,
                    did_attack: false,
                    poison_count: 0,
                    under_wisp_aura: false,
                    got_building: false,
                    fixed_building: false,
                    ..template
                });
                let ui = b.units.len() - 1;
                if fits(self.battle(), ui) {
                    return (id, xy);
                }
                self.battle_mut().units.pop();
            }
        }
        panic!("no square {dist} from {target:?} for a {kind:?}");
    }

    /// Where a map square is on the screen: its left, top and size.
    fn square_on_screen(&self, xy: Xy) -> (i32, i32, i32) {
        let v = self.view();
        let b = v.board_rect();
        let s = v.camera.square();
        (b.x + xy.x * s - v.camera.x, b.y + xy.y * s - v.camera.y, s)
    }

    /// The action icon on `xy` is drawn and changes only that square: the frame with the action
    /// differs from the one without it inside the square alone.
    fn assert_icon(&mut self, xy: Xy, name: &str, drop: impl Fn(&mut ae2_core::battle::AvailableActions)) {
        let with = self.frame();
        let saved = self.battle().available_actions.clone();
        drop(&mut self.battle_mut().available_actions);
        let without = self.frame();
        self.battle_mut().available_actions = saved;
        let (cx, cy, cw, ch) = changed_rect(&with, &without, WIDTH as usize).unwrap_or_else(|| panic!("no {name} icon on {xy:?}"));
        let (sx, sy, s) = self.square_on_screen(xy);
        assert!(cx as i32 >= sx - s / 4 && cy as i32 >= sy - s / 4, "the {name} icon is on its square");
        assert!(((cx + cw) as i32) <= sx + s + s / 4 && ((cy + ch) as i32) <= sy + s + s / 4, "the {name} icon stays on its square");
        assert!(cw as i32 >= s / 2 && ch as i32 >= s / 2, "the {name} icon is big enough to see ({cw}x{ch} on {s})");
    }

    /// Walk the unit at `from` to `to` by taps, with the confirmation tap when it is asked for.
    fn move_by_touch(&mut self, from: Xy, to: Xy) {
        self.square(from);
        assert!(self.battle().available_actions.path_without_team_unit.contains(&to), "{to:?} is a move from {from:?}");
        self.square(to);
        self.run_timers();
        if self.battle().available_actions.confirm_move == Some(to) {
            self.assert_icon(to, "confirm-move", |a| a.confirm_move = None);
            self.square(to);
            self.run_timers();
        }
    }

    /// Farms and castles by touch (`occupyBuilding`, the catapult's `attackToBuilding`,
    /// `fixBuilding`): a soldier takes an enemy farm, a catapult ruins another, a soldier
    /// rebuilds the ruin and the commander takes the enemy's castle. The set-up places the
    /// units and gives the farms to the enemy; every action is a tap, and each action's icon
    /// must show on its square.
    fn buildings_by_touch(&mut self) {
        let b = self.battle();
        let enemy = b.players.iter().find(|p| p.id != 0).cloned().expect("an enemy");
        let farms: Vec<usize> =
            (0..b.buildings.len()).filter(|&i| b.buildings[i].kind == BuildingType::Farm && b.unit_at(b.buildings[i].xy()).is_none()).collect();
        assert!(farms.len() >= 2, "the map has two free farms");
        let castle = (0..b.buildings.len()).find(|&i| b.buildings[i].kind == BuildingType::Castle && b.buildings[i].owner_id == Some(enemy.id)).expect("an enemy castle");
        for &fi in &farms[..2] {
            let f = &mut self.battle_mut().buildings[fi];
            (f.owner_id, f.team_number, f.color, f.state) = (Some(enemy.id), Some(enemy.team_number), Some(enemy.color), BuildingState::Normal);
        }
        let (f1, f2) = (self.battle().buildings[farms[0]].xy(), self.battle().buildings[farms[1]].xy());
        let walks_to = |to: Xy| move |b: &Battle, ui: usize| b.path_with_team_unit(ui, false).contains(&to);

        // a soldier walks onto the enemy's farm and takes it
        let (_, start) = self.place_near(UnitType::Soldier, f1, 1, walks_to(f1));
        self.shot("farm-enemy");
        self.move_by_touch(start, f1);
        assert_eq!(self.battle().available_actions.building_to_occupy, Some(farms[0]), "the soldier can take the farm it stands on");
        self.assert_icon(f1, "occupy-building", |a| a.building_to_occupy = None);
        self.shot("farm-occupy-icon");
        self.square(f1);
        let f = &self.battle().buildings[farms[0]];
        assert_eq!((f.owner_id, f.team_number), (Some(0), Some(self.battle().players[0].team_number)), "the farm is ours");
        self.shot("farm-taken");

        // a catapult ruins the other farm from two squares away
        let (_, cat) = self.place_near(UnitType::Catapult, f2, 2, |b, ui| b.units_under_attack(ui).contains(&f2));
        self.square(cat);
        assert!(self.battle().available_actions.units_under_attack.contains(&f2), "the catapult can hit the enemy's farm");
        self.square(f2);
        self.run_timers();
        let f = &self.battle().buildings[farms[1]];
        assert_eq!((f.state, f.owner_id), (BuildingState::Destroyed, None), "the catapult ruins the farm");
        self.shot("farm-ruined");

        // a soldier rebuilds the ruin; it is nobody's until someone takes it
        let (fixer, start) = self.place_near(UnitType::Soldier, f2, 1, walks_to(f2));
        self.move_by_touch(start, f2);
        assert_eq!(self.battle().available_actions.building_to_fix, Some(farms[1]), "the soldier can rebuild the ruin");
        assert_eq!(self.battle().available_actions.building_to_occupy, None, "a ruin cannot be taken");
        self.assert_icon(f2, "fix-building", |a| a.building_to_fix = None);
        self.shot("farm-rebuild-icon");
        self.square(f2);
        let f = &self.battle().buildings[farms[1]];
        assert_eq!((f.state, f.owner_id), (BuildingState::Normal, None), "the farm stands again, neutral");
        assert!(!self.battle().unit(fixer).is_some_and(|u| u.is_active), "rebuilding ends the soldier's turn");
        self.shot("farm-rebuilt");

        // the commander takes the enemy's castle
        let c = self.battle().buildings[castle].xy();
        if let Some(ui) = self.battle().unit_at(c) {
            // set-up: whoever stands on the castle steps aside
            let (w, h) = (self.battle().map.size.width, self.battle().map.size.height);
            let b = self.battle();
            let spot = (0..w * h).map(|i| Xy::new(i % w, i / w)).find(|xy| (xy.x - c.x).abs() + (xy.y - c.y).abs() >= 3 && b.unit_at(*xy).is_none() && b.building_at(*xy).is_none()).expect("a free square");
            let u = &mut self.battle_mut().units[ui];
            (u.x, u.y) = (spot.x, spot.y);
        }
        let commander = self.battle().units.iter().position(|u| u.owner_id == Some(0) && u.is_commander()).expect("our commander");
        let (w, h) = (self.battle().map.size.width, self.battle().map.size.height);
        let mut start = None;
        for xy in (0..w * h).map(|i| Xy::new(i % w, i / w)).filter(|xy| (xy.x - c.x).abs() + (xy.y - c.y).abs() == 1) {
            let b = self.battle();
            if b.unit_at(xy).is_some() {
                continue;
            }
            let u = &mut self.battle_mut().units[commander];
            (u.x, u.y, u.is_active, u.did_move, u.did_attack) = (xy.x, xy.y, true, false, false);
            if self.battle().path_with_team_unit(commander, false).contains(&c) {
                start = Some(xy);
                break;
            }
        }
        let start = start.expect("a square beside the enemy castle");
        self.move_by_touch(start, c);
        assert_eq!(self.battle().available_actions.building_to_occupy, Some(castle), "the commander can take the castle");
        self.assert_icon(c, "occupy-building", |a| a.building_to_occupy = None);
        self.shot("castle-occupy-icon");
        self.square(c);
        assert_eq!(self.battle().buildings[castle].owner_id, Some(0), "the castle is ours");
        self.shot("castle-taken");
        let me = self.battle().players[0].id;
        println!(
            "buildings: farm taken, farm ruined by a catapult and rebuilt, castle taken; ours now {} of {}",
            self.battle().buildings.iter().filter(|b| b.owner_id == Some(me)).count(),
            self.battle().buildings.len()
        );
    }

    fn in_battle(&self) -> bool {
        matches!(self.game.stack.last(), Some(Screen::Battle(_)))
    }

    fn battle(&self) -> &Battle {
        &self.view().battle
    }

    /// Swipe the map until `xy` is in view, then tap it.
    fn square(&mut self, xy: Xy) -> Change {
        for _ in 0..8 {
            let v = self.view();
            let b = v.board_rect();
            let s = v.camera.square();
            let (x, y) = (xy.x * s - v.camera.x + s / 2, xy.y * s - v.camera.y + s / 2);
            if x >= s / 2 && y >= s / 2 && x < b.w - s / 2 && y < b.h - s / 2 {
                return self.plain_tap(x, y);
            }
            let (dx, dy) = ((x - b.w / 2) as f32, (y - b.h / 2) as f32);
            self.input(Input::Swipe { dx: -dx, dy: -dy, start_y: (b.h / 2) as f32 });
        }
        panic!("square {xy:?} never came into view");
    }

    /// Dismiss popups the way a player would, returning their kinds.
    fn dismiss(&mut self) -> Vec<String> {
        let mut seen = Vec::new();
        for _ in 0..40 {
            match self.dismiss_one() {
                Some(kind) => seen.push(kind),
                None => break,
            }
        }
        seen
    }

    /// Dismiss the front popup the way a player would; its kind, or `None` when nothing waits.
    fn dismiss_one(&mut self) -> Option<String> {
        if !self.in_battle() {
            return None;
        }
        let popup = self.view().popups.front().cloned()?;
        let kind = format!("{popup:?}").split([' ', '{', '(']).next().unwrap_or("").to_string();
        {
            match popup {
                Popup::Turn { earn: None, .. } => return None,
                Popup::Turn { .. } => {
                    self.plain_tap(self.px(632), self.px(300));
                }
                Popup::Story { .. } => {
                    let y = HEIGHT as i32 - self.px(115);
                    self.control(WIDTH as i32 / 2, y);
                }
                Popup::Confirm { .. } => {
                    self.control_ref(412, 1085);
                }
                _ => {
                    self.control_ref(632, 1085);
                }
            }
        }
        Some(kind)
    }

    /// Let the CPU play until a person is to move, with a sleep and wake in the middle.
    fn cpu_turns(&mut self, sleep_once: &mut bool) {
        // The CPU's music started with its turn. The CPU plays here in no time, and the person's
        // music would replace it before the logging player ran; on the Kindle the turn takes seconds.
        if std::env::var_os("PRIMITIVE_SOUND_PLAYER").is_some() {
            std::thread::sleep(Duration::from_millis(100));
        }
        let start = Instant::now();
        while self.in_battle() && start.elapsed() < Duration::from_secs(120) {
            if let Some(p) = self.view().popups.front().cloned().filter(|p| !matches!(p, Popup::Turn { earn: None, .. })) {
                if let Popup::GameOver { title, .. } | Popup::Notice { title, .. } = &p {
                    self.log.push(format!("{title:?}"));
                }
                self.dismiss();
                continue;
            }
            if self.view().deadline().is_none() {
                return;
            }
            if *sleep_once {
                *sleep_once = false;
                assert_eq!(self.input(Input::Sleep), Change::None);
                assert!(self.life.deadline(&self.game).is_none(), "the CPU waits while the Kindle sleeps");
                assert_eq!(self.input(Input::Wake), Change::Full);
                assert!(self.view().deadline().is_some(), "the CPU resumes after wake");
            }
            self.game.tick(Instant::now() + Duration::from_secs(3600));
        }
    }

    /// One human turn by taps: buy in the store, then move and attack with every unit.
    fn human_turn(&mut self, me: i32) -> usize {
        let mut actions = 0;
        let castle = self
            .battle()
            .buildings
            .iter()
            .find(|b| b.kind == BuildingType::Castle && b.owner_id == Some(me) && self.battle().unit_at(b.xy()).is_none())
            .map(|b| b.xy());
        if let Some(castle) = castle {
            self.square(castle);
            if self.battle().store.is_some() {
                for _ in 0..2 {
                    let money = self.battle().active().map_or(0, |p| p.money);
                    let cards = self.battle().store_cards();
                    // at the unit limit the store's buy buttons are off
                    let room = self.battle().units_by_owner(me).len() < self.battle().unit_limit as usize;
                    if let Some(i) = cards.iter().take(7).position(|c| room && c.available && i64::from(c.cost) <= money && !c.kind.is_commander()) {
                        let before = self.battle().units.len();
                        self.control_ref(1070, 200 + i as i32 * 186 + 85);
                        if self.battle().units.len() > before {
                            actions += 1;
                        }
                    }
                }
                if self.battle().store.is_some() {
                    self.control_ref(1114, 90);
                }
            }
        }
        let mine: Vec<u32> = self.battle().units.iter().filter(|u| u.owner_id == Some(me)).map(|u| u.id).collect();
        for id in mine {
            if self.battle().is_end_game || !self.view().popups.is_empty() {
                break;
            }
            let Some(u) = self.battle().unit(id).cloned() else { continue };
            if !u.is_active {
                continue;
            }
            self.square(u.xy());
            if self.act_here() {
                actions += 1;
                continue;
            }
            let moves = self.battle().available_actions.path_without_team_unit.clone();
            let goal = self.goal(&u, me);
            if let Some(&to) = moves.iter().min_by_key(|m| (m.x - goal.x).abs() + (m.y - goal.y).abs()) {
                self.square(to);
                actions += 1;
                if !self.view().popups.is_empty() || !self.in_battle() {
                    break;
                }
                self.act_here();
            }
        }
        actions
    }

    /// Attack, capture or repair from where the selected unit stands, if it can.
    fn act_here(&mut self) -> bool {
        let a = self.battle().available_actions.clone();
        if let Some(&target) = a.units_under_attack.first() {
            self.square(target);
            if !self.attack_shot && self.in_battle() && self.view().popups.is_empty() {
                self.attack_shot = true;
                self.shot("attack-marks");
            }
            return true;
        }
        if let Some(bi) = a.building_to_occupy.or(a.building_to_fix) {
            let xy = self.battle().buildings[bi].xy();
            self.square(xy);
            return true;
        }
        if let Some(&g) = a.graves_to_raise.first() {
            self.square(g);
            return true;
        }
        false
    }

    /// Head for the nearest building to take, else the nearest enemy.
    fn goal(&self, u: &ae2_core::battle::Unit, me: i32) -> Xy {
        let b = self.battle();
        let dist = |a: Xy| (a.x - u.x).abs() + (a.y - u.y).abs();
        let take = b
            .buildings
            .iter()
            .filter(|bd| bd.kind.is_wanted() && bd.owner_id != Some(me) && u.kind.can_occupy(bd.kind))
            .map(|bd| bd.xy())
            .min_by_key(|&xy| dist(xy));
        let enemy = b.units.iter().filter(|e| e.team_number != u.team_number).map(|e| e.xy()).min_by_key(|&xy| dist(xy));
        take.or(enemy).unwrap_or(u.xy())
    }

    fn end_turn(&mut self) {
        let end = screen_rect(WIDTH as i32, 1132, 0, 0, 0).x;
        let y = self.bar_y();
        self.control(end, y);
        if self.view().popups.front().is_some_and(|p| matches!(p, Popup::Confirm { .. })) {
            self.control_ref(412, 1085);
        }
    }

    /// Play a battle by touch until it ends or `turns` turns pass.
    fn play(&mut self, me: i32, turns: u32, label: &str) -> (u32, usize, Vec<String>) {
        let mut acted = 0;
        let mut popups = Vec::new();
        let mut sleep_once = true;
        let mut shot_mid = false;
        let mut rounds = 0;
        while self.in_battle() && self.battle().turn_count < turns && rounds < 400 {
            rounds += 1;
            if let Some(Popup::GameOver { title, .. } | Popup::Notice { title, .. }) = self.view().popups.front().cloned() {
                self.log.push(format!("{title:?}"));
            }
            popups.extend(self.dismiss());
            if !self.in_battle() {
                break;
            }
            if self.battle().active().is_some_and(|p| p.kind == PlayerKind::Cpu) || self.view().deadline().is_some() {
                self.cpu_turns(&mut sleep_once);
                continue;
            }
            acted += self.human_turn(me);
            popups.extend(self.dismiss());
            if !self.in_battle() || self.battle().is_end_game {
                continue;
            }
            if !shot_mid && self.battle().turn_count >= 7 {
                shot_mid = true;
                self.shot(&format!("{label}-turn-{}", self.battle().turn_count));
            }
            self.end_turn();
        }
        let turn = if self.in_battle() { self.battle().turn_count } else { 0 };
        (turn, acted, popups)
    }
}

fn main() -> Result<(), String> {
    let mut args = std::env::args_os().skip(1);
    let source = PathBuf::from(args.next().ok_or("usage: ae2-desktop <app-folder> <output-folder>")?);
    let out = PathBuf::from(args.next().unwrap_or_else(|| "build/previews".into()));
    fs::create_dir_all(&out).map_err(|e| e.to_string())?;

    // a fresh app folder per run: the game files, empty settings and saves
    let app = std::env::temp_dir().join(format!("ae2-desktop-{}", std::process::id()));
    fs::create_dir_all(&app).map_err(|e| e.to_string())?;
    // the game files in one archive, as the package installs them: a staged game.tar as it is,
    // or packed here from www/ and data/
    if source.join("game.tar").is_file() {
        fs::copy(source.join("game.tar"), app.join("game.tar")).map_err(|e| format!("game.tar: {e}"))?;
    } else {
        let (www, data) = (source.join("www"), source.join("data"));
        ae_pack::write(&app.join("game.tar"), &[("www", &www), ("data", &data)]).map_err(|e| format!("game.tar: {e}"))?;
    }
    // sounds (WAV, made by scripts/kindle-bundle.sh) play through a fake player that only logs them
    let sound_log = app.join("sound.log");
    let with_sound = source.join("sounds").is_dir();
    if with_sound {
        let target = fs::canonicalize(source.join("sounds")).map_err(|e| e.to_string())?;
        std::os::unix::fs::symlink(target, app.join("sounds")).map_err(|e| e.to_string())?;
        let player = app.join("player.sh");
        fs::write(&player, format!("#!/bin/sh\necho \"$1\" >> '{}'\n", sound_log.display())).map_err(|e| e.to_string())?;
        use std::os::unix::fs::PermissionsExt;
        fs::set_permissions(&player, fs::Permissions::from_mode(0o755)).map_err(|e| e.to_string())?;
        std::env::set_var("PRIMITIVE_SOUND_PLAYER", &player);
    } else {
        std::env::set_var("PRIMITIVE_SOUND_PLAYER", "none");
    }

    let fonts = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../doannt-kindle-launcher/assets/fonts");
    let canvas = Canvas::new(WIDTH, HEIGHT, &font_paths(&fonts))?;
    let mut s = Sim { game: Game::new(&app, WIDTH, HEIGHT), life: Lifecycle::default(), canvas, out, shots: 0, controls_checked: 0, log: Vec::new(), attack_shot: false };

    // menus
    s.shot("title");
    s.control_ref(632, 970); // Settings
    s.shot("settings");
    s.control_ref(632, 200 + 70 + 140 * 5); // confirm move on
    assert!(s.game.settings.confirm_move);
    s.control_ref(632, 200 + 70 + 140); // difficulty easy -> normal
    s.control_ref(632, 200 + 70); // language: English -> Russian
    assert_eq!(s.game.settings.language, "ru");
    s.shot("settings-ru");
    s.control_ref(1114, 90); // Back
    s.shot("title-ru");
    s.control_ref(632, 970); // Settings
    s.control_ref(632, 200 + 70); // Russian -> Spanish
    s.shot("settings-es");
    s.control_ref(632, 200 + 70); // Spanish -> English
    assert_eq!(s.game.settings.language, "en");
    s.control_ref(1114, 90); // Back
    s.control_ref(632, 1270); // Instructions
    s.shot("instructions");
    s.control_ref(1114, 90);

    // the map editor, by touch
    s.control_ref(632, 1120); // Map editor
    assert!(matches!(s.game.stack.last(), Some(Screen::Editor(_))));
    s.shot("editor");
    s.status(0); // Save with no name
    s.shot("editor-no-name");
    s.plain_tap(s.px(632), s.px(840));
    let (fx, fy) = Sim::center(s.editor().name_field());
    s.control(fx, fy);
    assert!(s.editor().typing, "the name field opens the keyboard");
    s.type_text("test");
    s.shot("editor-typing");
    s.paint(5, 5); // a tap on the map closes the keyboard and paints nothing
    assert!(!s.editor().typing);
    assert_eq!(s.editor().name.string(), "test");
    s.form(13); // water-1
    for (x, y) in [(4, 4), (5, 4), (6, 4), (4, 5), (5, 5), (6, 5), (5, 6)] {
        s.paint(x, y);
    }
    s.form(5); // road-1
    for x in 0..11 {
        s.paint(x, 8);
    }
    s.paint(5, 7);
    s.form(0); // bridge-1
    s.paint(5, 6);
    assert_eq!(s.editor().terrain_at(4, 4), Some("water-1"));
    s.tool(1160, 40 + 130 + 60); // Units
    assert_eq!(s.editor().brush.kind, BrushType::Unit);
    s.form(0); // Galamar (blue)
    s.paint(1, 9);
    s.form(1); // soldier
    s.paint(2, 9);
    s.tool(1160, 450 + 130 + 60); // red
    s.form(0); // Valadorn
    s.paint(9, 1);
    s.form(1);
    s.paint(8, 1);
    assert_eq!(s.editor().unit_count(), 4);
    s.tool(1160, 40 + 260 + 60); // Buildings
    s.form(0); // red castle
    s.paint(9, 2);
    s.tool(1160, 450 + 60); // blue
    s.form(0);
    s.paint(1, 10);
    s.tool(1160, 450 + 520 + 60); // grey
    s.form(1); // neutral farm
    s.paint(3, 3);
    s.paint(7, 7);
    assert_eq!(s.editor().building_count(), 4);
    assert_eq!(s.editor().terrain_at(9, 2), Some("road-1"), "a castle stands on road");
    let (px, py) = Sim::center(screen_rect(WIDTH as i32, 1130, 500, 110, 110)); // right +
    s.control(px, py);
    assert_eq!(s.editor().size(), (12, 11));
    let (px, py) = Sim::center(screen_rect(WIDTH as i32, 462, 150, 160, 96)); // top -
    s.control(px, py);
    assert_eq!(s.editor().size(), (12, 10));
    let (px, py) = Sim::center(screen_rect(WIDTH as i32, 642, 150, 160, 96)); // top +
    s.control(px, py);
    assert_eq!(s.editor().size(), (12, 11));
    assert_eq!(s.editor().terrain_at(4, 4), Some("water-1"), "the cut row comes back");
    s.input(Input::PageForward);
    s.input(Input::Swipe { dx: -300.0, dy: -200.0, start_y: s.px(600) as f32 });
    s.shot("editor-zoomed");
    s.input(Input::PageBack);
    s.shot("editor-map");
    s.status(0); // Save
    s.shot("editor-saved");
    s.plain_tap(s.px(632), s.px(840));
    s.status(3); // Clean
    s.shot("editor-clean");
    let (yes, _) = s.editor().ask_buttons();
    let (x, y) = Sim::center(yes);
    s.control(x, y);
    assert_eq!(s.editor().unit_count(), 0);
    assert!(s.editor().name.string().is_empty());
    assert_eq!(s.editor().brush.kind, BrushType::Building, "the brush survives clearing");
    s.status(1); // Open
    s.shot("editor-open");
    let (x, y) = Sim::center(s.editor().list_row(0));
    s.control(x, y);
    assert_eq!(s.editor().name.string(), "test");
    assert_eq!(s.editor().size(), (12, 11));
    assert_eq!(s.editor().unit_count(), 4, "the opened map has its units");
    s.status(4); // Exit
    let (yes, _) = s.editor().ask_buttons();
    let (x, y) = Sim::center(yes);
    s.control(x, y);
    assert!(matches!(s.game.stack.last(), Some(Screen::Title)), "Exit leaves for the title");

    // play the new map from User maps
    s.control_ref(632, 820); // Play
    s.control_ref(632, 1420); // User maps
    s.shot("user-maps");
    s.control_ref(632, 297); // the map
    assert!(matches!(s.game.stack.last(), Some(Screen::Setup(_))));
    s.control_ref(495, 830); // player 2: Player -> CPU
    s.shot("user-map-setup");
    s.control_ref(632, 1525); // Fight
    assert!(s.in_battle(), "a user map starts a battle");
    assert_eq!(s.battle().map.size.width, 12);
    s.dismiss();
    s.shot("user-map-battle");
    let (turn, acted, _) = s.play(0, 4, "user-map");
    println!("user map: {acted} actions by touch, turn {turn}");
    if s.in_battle() {
        let mut no_sleep = false;
        s.cpu_turns(&mut no_sleep);
        s.dismiss();
        s.control(s.px(95), s.bar_y());
        s.control_ref(632, 505 + 130 * 5); // Quit
        s.control_ref(412, 1085); // Yes
    }
    s.control_ref(1114, 90); // back to the title

    // delete the map again in the editor
    s.control_ref(632, 1120);
    s.status(2); // Delete
    s.shot("editor-delete");
    let row = s.editor().list_row(0);
    let (x, y) = Sim::center(s.editor().row_delete(row));
    s.control(x, y);
    let (yes, _) = s.editor().ask_buttons();
    let (x, y) = Sim::center(yes);
    s.control(x, y);
    s.shot("editor-deleted");
    s.plain_tap(s.px(632), s.px(840));
    s.control_ref(1092 - 125, 330 + 50); // Close
    s.status(4);
    let (yes, _) = s.editor().ask_buttons();
    let (x, y) = Sim::center(yes);
    s.control(x, y);
    s.control_ref(632, 820); // Play
    s.control_ref(632, 1270); // Skirmish
    s.shot("skirmish-maps");
    s.input(Input::Swipe { dx: -400.0, dy: 0.0, start_y: 800.0 });
    s.input(Input::Swipe { dx: 400.0, dy: 0.0, start_y: 800.0 });
    s.control_ref(632, 297 + 215); // second map: River, 10 x 10
    s.control_ref(495, 770 + 60); // player 2: Player -> CPU
    s.control_ref(495, 1300); // money 500 -> 750
    s.shot("skirmish-setup");
    s.control_ref(632, 1525); // Fight
    assert!(s.in_battle(), "Fight starts the battle");
    s.dismiss();
    s.shot("skirmish-start");

    // confirm move, then undo it with the move-back button
    let commander = s.battle().units.iter().find(|u| u.owner_id == Some(0)).map(|u| (u.id, u.xy())).ok_or("no unit")?;
    s.square(commander.1);
    s.shot("unit-selected");
    let to = *s.battle().available_actions.path_without_team_unit.first().ok_or("no move")?;
    s.square(to);
    assert_eq!(s.battle().available_actions.confirm_move, Some(to), "confirm move offers the square");
    s.shot("confirm-move");
    s.square(to);
    assert_eq!(s.battle().unit(commander.0).map(|u| u.xy()), Some(to));
    let back = screen_rect(WIDTH as i32, 904, 0, 0, 0).x;
    s.control(back, s.bar_y());
    assert_eq!(s.battle().unit(commander.0).map(|u| u.xy()), Some(commander.1), "move back returns the unit");
    s.plain_tap(s.px(632), s.px(60)); // a tap off the map changes nothing

    // zoom by touch, and a long press for unit details
    let info = screen_rect(WIDTH as i32, 254, 0, 0, 0).x;
    let scale = s.view().camera.scale;
    s.control(info, s.bar_y());
    assert_ne!(s.view().camera.scale, scale, "the info box changes the zoom");
    s.shot("zoom");
    s.control(info, s.bar_y());
    s.control(info, s.bar_y());
    assert_eq!(s.view().camera.scale, scale);
    let v = s.view();
    let sq = v.camera.square();
    let (lx, ly) = (commander.1.x * sq - v.camera.x + sq / 2, commander.1.y * sq - v.camera.y + sq / 2);
    s.input(Input::LongTap(lx as f32, ly as f32));
    s.shot("unit-info");
    s.plain_tap(s.px(632), s.px(200));

    // save through the battle menu
    s.control(s.px(95), s.bar_y()); // Menu
    s.shot("battle-menu");
    s.control_ref(632, 505 + 130 * 2); // Save game
    let typed = s.game.save_name.string();
    assert!(!typed.is_empty(), "the save screen suggests a name");
    let layout = Layout::new(WIDTH, HEIGHT, 4, 5);
    let keys = layout.keyboard_keys_with(s.game.save_name.layer, "Save");
    let key_x = keys.iter().find(|(k, _)| k.key == Key::Char('x')).map(|(_, r)| *r).ok_or("no x key")?;
    s.control(key_x.x + key_x.w / 2, key_x.y + key_x.h / 2);
    assert_eq!(s.game.save_name.string(), format!("{typed}x"), "the keyboard types");
    let key_del = keys.iter().find(|(k, _)| k.key == Key::Delete).map(|(_, r)| *r).ok_or("no delete key")?;
    s.control(key_del.x + key_del.w / 2, key_del.y + key_del.h / 2);
    assert_eq!(s.game.save_name.string(), typed);
    s.shot("save-screen");
    s.control_ref(1072, 235); // Save
    s.dismiss();
    s.plain_tap(s.px(632), s.px(60));
    let saved_turn = s.battle().turn_count;

    // farms and castles: take, ruin, rebuild, by touch (confirm move is still on)
    s.buildings_by_touch();

    // play by touch against the CPU
    s.control(s.px(95), s.bar_y());
    s.control_ref(632, 505 + 130); // Settings
    s.control_ref(632, 200 + 70 + 140 * 5); // confirm move off
    s.control_ref(1114, 90);
    assert!(s.in_battle());
    // two fingers: together zoom out, apart zoom in
    let scale = s.view().camera.scale;
    s.game.multi_touch(MultiTouch::Pinch);
    assert!(s.view().camera.scale < scale, "a pinch zooms out");
    s.game.multi_touch(MultiTouch::Spread);
    assert_eq!(s.view().camera.scale, scale, "a spread zooms back in");
    let (turn, acted, popups) = s.play(0, 40, "skirmish");
    println!("skirmish: {acted} actions by touch, ended at turn {turn}, popups {popups:?}");
    assert!(acted > 10, "the scripted player acted by touch");
    println!("skirmish notices: {:?}", s.log);
    s.log.clear();
    if s.in_battle() {
        let mut no_sleep = false;
        s.cpu_turns(&mut no_sleep);
        s.dismiss();
        s.shot("skirmish-end");
        s.control(s.px(95), s.bar_y());
        s.control_ref(632, 505 + 130 * 5); // Quit
        s.control_ref(412, 1085); // Yes
    }
    assert!(matches!(s.game.stack.last(), Some(Screen::Play)), "leaving a battle returns to Play");
    {
        // load the earlier save from the play menu
        s.control_ref(632, 970); // Load game
        s.shot("load-game");
        // delete the auto save, with confirmation
        let count = s.game.saves().len();
        if let Some(auto) = s.game.saves().iter().position(|(_, name, _)| name.contains("auto save")) {
            s.control_ref(1084, 297 + 215 * auto as i32); // Delete
            s.shot("delete-confirm");
            s.control_ref(402, 925); // Yes
            assert_eq!(s.game.saves().len(), count - 1, "Delete removes the save");
        }
        let index = s.game.saves().iter().position(|(_, name, _)| !name.contains("auto save")).ok_or("manual save missing")?;
        assert!(index < 6, "the manual save is on the first page");
        s.control_ref(500, 297 + 215 * index as i32);
        assert!(!s.in_battle(), "loading asks first");
        s.control_ref(402, 925); // Yes
        assert!(s.in_battle(), "loading resumes a battle");
        assert_eq!(s.battle().turn_count, saved_turn, "the loaded game is the saved one");
        s.dismiss();
        s.shot("loaded-game");
        s.control(s.px(95), s.bar_y());
        s.control_ref(632, 505 + 130 * 5); // Quit
        s.control_ref(412, 1085); // Yes
    }
    assert!(matches!(s.game.stack.last(), Some(Screen::Play)), "quitting a loaded game returns to Play");

    // campaign: the first mission, by touch
    s.control_ref(632, 820); // Companies
    let story = s.dismiss();
    println!("mission briefing: {story:?}");
    assert!(story.iter().any(|k| k == "Story") && story.iter().any(|k| k == "Briefing"));
    s.shot("mission-start");
    // the help pages behind the ! button
    let help = screen_rect(WIDTH as i32, 734, 0, 0, 0).x;
    s.control(help, s.bar_y());
    assert!(s.view().popups.front().is_some_and(|p| matches!(p, ae2_render::battle_view::Popup::Help { .. })));
    s.shot("mission-help");
    if let Some(ae2_render::battle_view::Popup::Help { pages, .. }) = s.view().popups.front().cloned() {
        if pages.len() > 1 {
            s.control_ref(952, 1385); // Next
            s.shot("mission-help-2");
        }
    }
    s.control_ref(312, 1385); // Close
    assert!(s.view().popups.is_empty());
    let (turn, acted, popups) = s.play(0, 30, "mission");
    println!("mission 1: {acted} actions by touch, ended at turn {turn}, popups {popups:?}");
    println!("mission notices: {:?}", s.log);
    println!("progress: {:?}", s.game.progress);
    // the campaign by touch: the scripted player does not win, so each mission is won from
    // set-up boards (`win_from_set_up`); the win opens the next mission in the level list.
    // Mission 2 is lost first: its defeat's button plays it again.
    let missions: Vec<String> = (1..=8).map(|i| format!("mission_001_{i:03}")).collect();
    for (i, key) in missions.iter().enumerate() {
        if !s.in_battle() {
            while !matches!(s.game.stack.last(), Some(Screen::Play)) {
                s.control_ref(1114, 90);
            }
            s.control_ref(632, 760 + 2 * 150 + 60); // Levels
            s.shot(&format!("levels-{}", i + 1));
            s.control_ref(632, 200 + i as i32 * 160 + 70);
            assert!(s.in_battle(), "{key} opens from the level list");
            let story = s.dismiss();
            println!("{key}: briefing {story:?}");
        }
        assert_eq!(&s.battle().js_map_key, key);
        if i == 1 {
            s.lose_then_restart();
            assert!(s.in_battle() && s.battle().turn_count <= 1, "the defeat's button plays {key} again");
            let story = s.dismiss();
            println!("{key}: lost, restarted, briefing {story:?}");
            assert!(story.iter().any(|k| k == "Briefing"), "the restarted mission plays its briefing again");
        }
        let seen = s.win_from_set_up(key);
        println!("{key}: won from a set-up board, popups {seen:?}");
        assert!(s.game.progress.done.iter().any(|k| k == key), "{key} is done");
        assert!(!s.in_battle(), "the closing briefing leads out of {key}");
        if let Some(next) = missions.get(i + 1) {
            assert!(s.game.progress.open.iter().any(|k| k == next), "winning {key} opens {next}");
            let saved = fs::read_to_string(app.join("progress.json")).unwrap_or_default();
            assert!(saved.contains(next.as_str()), "the opened mission is saved");
        }
    }
    s.shot("campaign-done");

    // dark frame, then leave through the title's Exit
    while s.game.stack.len() > 1 {
        s.control_ref(1114, 90);
    }
    let dark = frame(&s.game, &mut s.canvas, true);
    write_png(&s.out.join("dark-title.png"), WIDTH, HEIGHT, &dark).map_err(|e| e.to_string())?;
    assert_eq!(s.control_ref(1114, 90), Change::Exit);
    assert!(app.join("settings.json").is_file(), "settings are saved on exit");
    assert!(app.join("saves").read_dir().map(|d| d.count()).unwrap_or(0) >= 1, "the save exists");
    println!("checked pressed feedback on {} control taps", s.controls_checked);
    if with_sound {
        std::thread::sleep(Duration::from_millis(500));
        let log = fs::read_to_string(&sound_log).unwrap_or_default();
        let played = |name: &str| log.lines().filter(|l| l.ends_with(&format!("{name}.wav"))).count();
        println!(
            "sounds: main-theme {}, click {}, bg-good {}, bg-bad {}, bg-story {}, victory {}, game-over {}",
            played("main-theme"), played("click"), played("bg-good"), played("bg-bad"), played("bg-story"), played("victory"), played("game-over")
        );
        assert!(played("main-theme") >= 1 && played("click") >= 10, "menus play the theme and buttons click");
        assert!(played("bg-good") >= 1 && played("bg-bad") >= 1, "each side's turn has its music");
        assert!(played("bg-story") >= 1, "the mission story plays its music");
    }
    fs::remove_dir_all(&app).map_err(|e| e.to_string())?;
    Ok(())
}
