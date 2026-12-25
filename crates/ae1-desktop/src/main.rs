//! Simulate the first game's port on a computer: play by touch through the
//! kit's lifecycle, check every control's pressed feedback, write screenshots.
//!
//! Usage: `ae1-desktop <app-folder> <output-folder>`. The app folder holds
//! `www/` (the AE1 web edition) and `data/` (from scripts/js-reference/ae1-export.mjs).

use std::fs;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use ae1_core::battle::{Battle, PlayerKind, Text};
use ae1_core::data::Action;
use ae1_core::missions::MISSIONS;
use ae1_core::{BuildingKind, UnitKind, Xy};
use ae1_render::battle_view::BattleView;
use ae1_render::{Game, Screen};
use primitive_app::{font_paths, frame, write_png, App, Change, Lifecycle, HEIGHT, WIDTH};
use primitive_ui::{changed_rect, screen_rect, Canvas, Input, MultiTouch, Rect};

struct Sim {
    game: Game,
    life: Lifecycle,
    canvas: Canvas,
    out: PathBuf,
    shots: usize,
    controls: usize,
}

fn on_error(error: std::io::Error) {
    panic!("the app could not save: {error}");
}

fn center(r: Rect) -> (i32, i32) {
    (r.x + r.w / 2, r.y + r.h / 2)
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

    fn name(&self) -> String {
        match self.game.stack.last() {
            Some(Screen::Battle(v)) => format!("battle (menu {}, store {:?}, notes {})", v.menu, v.battle.store, v.battle.notes.len()),
            Some(Screen::Title) => "title".into(),
            _ => "other".into(),
        }
    }

    /// Tap a control: its pressed frame must differ from the normal one only near the tap.
    fn control(&mut self, x: i32, y: i32) -> Change {
        let before = self.frame();
        let tap = Input::Tap(x as f32, y as f32);
        let pressed = self
            .life
            .press_feedback(&self.game, &mut self.canvas, tap, false)
            .unwrap_or_else(|| panic!("no pressed feedback for the control at {x},{y} on {}", self.name()));
        let (cx, cy, cw, ch) = changed_rect(&before, &pressed, WIDTH as usize).expect("pressed frame changes pixels");
        let (ux, uy) = (x as usize, y as usize);
        assert!(cx <= ux && ux < cx + cw + 8 && cy <= uy && uy < cy + ch, "feedback at {cx},{cy} {cw}x{ch} misses {x},{y}");
        assert!(cw * ch < (WIDTH * HEIGHT / 4) as usize, "feedback at {x},{y} changes too much");
        assert_eq!(self.frame(), before, "the pressed style stays after the frame");
        self.controls += 1;
        self.input(tap)
    }

    fn control_rect(&mut self, r: Rect) -> Change {
        let (x, y) = center(r);
        self.control(x, y)
    }

    fn control_ref(&mut self, x: i32, y: i32) -> Change {
        let r = screen_rect(WIDTH as i32, x, y, 0, 0);
        self.control(r.x, r.y)
    }

    fn plain_tap(&mut self, x: i32, y: i32) -> Change {
        let tap = Input::Tap(x as f32, y as f32);
        self.frame();
        assert!(
            self.life.press_feedback(&self.game, &mut self.canvas, tap, false).is_none(),
            "a control answers the plain tap at {x},{y} on {}",
            self.name()
        );
        self.input(tap)
    }

    fn view(&self) -> &BattleView {
        match self.game.stack.last() {
            Some(Screen::Battle(v)) => v,
            _ => panic!("not in a battle"),
        }
    }

    fn battle_mut(&mut self) -> &mut Battle {
        match self.game.stack.last_mut() {
            Some(Screen::Battle(v)) => &mut v.battle,
            _ => panic!("not in a battle"),
        }
    }

    /// Tap the end screen's button with this key (`nextMission`, `restart`, `quit`).
    fn end_button(&mut self, key: &str) {
        let end = self.battle().end.clone().expect("the end screen is up");
        let r = self.view().end_buttons(&end).into_iter().find(|(k, _)| *k == key).unwrap_or_else(|| panic!("no {key} button")).1;
        self.control_rect(r);
    }

    /// Hand the player every castle (and in mission 2 two farms), as a won game would have them.
    fn own_buildings(&mut self, kinds: &[BuildingKind], at_most: usize) {
        let b = self.battle_mut();
        let color = b.players[0].color;
        for bd in b.buildings.iter_mut().filter(|bd| kinds.contains(&bd.kind)).take(at_most) {
            bd.player_id = Some(0);
            bd.color = Some(color);
        }
    }

    /// Leave one weak enemy beside one of the player's units, and kill it by touch.
    fn last_enemy_by_touch(&mut self) {
        let b = self.battle();
        let (w, h) = (b.map.size.width, b.map.size.height);
        let mut ours: Vec<&ae1_core::battle::Unit> = b
            .units
            .values()
            .filter(|u| u.player_id == 0 && !u.is_end_turn() && u.kind != UnitKind::Catapult && u.kind.actions().contains(&Action::Attack))
            .collect();
        ours.sort_by_key(|u| u.id);
        let free = |xy: Xy| xy.x >= 0 && xy.y >= 0 && xy.x < w && xy.y < h && b.units_at(xy).is_empty();
        let (attacker, beside) = ours
            .iter()
            .find_map(|u| {
                [(1, 0), (-1, 0), (0, 1), (0, -1)].iter().map(|(dx, dy)| Xy::new(u.x + dx, u.y + dy)).find(|xy| free(*xy)).map(|xy| (u.xy(), xy))
            })
            .expect("a unit of ours with a free square beside it");
        let mut enemies: Vec<u32> = b.units.values().filter(|u| u.player_id != 0).map(|u| u.id).collect();
        enemies.sort_unstable();
        let keep = *enemies.first().expect("an enemy");
        let b = self.battle_mut();
        b.units.retain(|id, u| u.player_id == 0 || *id == keep);
        let e = b.units.get_mut(&keep).expect("the enemy");
        (e.x, e.y, e.health) = (beside.x, beside.y, 0.5);
        self.square(attacker);
        assert!(self.battle().actions.contains(&(beside, Action::Attack)), "the enemy beside {attacker:?} can be attacked");
        self.square(beside);
        self.settle();
        assert!(!self.battle().units.contains_key(&keep), "the last enemy falls");
    }

    /// Win the current mission from a set-up board: the board is changed so that one more step
    /// wins, and that step and everything after it are taps.
    fn win_from_set_up(&mut self) {
        let js = self.battle().map.js_name.clone();
        match js.as_str() {
            "c01_regroup" | "c03_escort" => {
                // a unit of ours stands on the castle to take; taking it wins
                let castle = if js == "c01_regroup" { Xy::new(8, 9) } else { Xy::new(1, 13) };
                let b = self.battle_mut();
                b.units.retain(|_, u| u.player_id == 0 || u.xy() != castle);
                let mut takers: Vec<u32> =
                    b.units.values().filter(|u| u.player_id == 0 && !u.is_end_turn() && u.kind.can_occupy(BuildingKind::Castle)).map(|u| u.id).collect();
                takers.sort_unstable();
                let id = *takers.first().expect("a unit that takes castles");
                if b.units_at(castle).is_empty() {
                    let u = b.units.get_mut(&id).expect("unit");
                    (u.x, u.y) = (castle.x, castle.y);
                }
                self.square(castle);
                assert!(self.battle().actions.contains(&(castle, Action::GetBuilding)), "the castle can be taken");
                self.square(castle);
            }
            "c02_friendsAndEnemies" => {
                // the castle and two farms are ours; buying the third unit and ending the turn wins
                self.own_buildings(&[BuildingKind::Castle], 1);
                self.own_buildings(&[BuildingKind::Farm], 2);
                let castle = Xy::new(12, 1);
                self.battle_mut().units.retain(|_, u| u.xy() != castle);
                self.battle_mut().players[0].gold = 2000;
                self.square(castle);
                assert!(self.battle().store.is_some(), "a tap on our empty castle opens the store");
                let i = self.view().store_units().iter().position(|k| *k == UnitKind::Soldier).expect("soldiers on sale");
                for _ in 0..3 {
                    let r = self.view().store_buy(i);
                    self.control_rect(r);
                }
                assert!(self.battle().players[0].bought.len() >= 3);
                let back = self.view().store_back();
                self.control_rect(back);
                self.end_turn();
            }
            _ => {
                // every castle ours and the last enemy killed by touch; the end of the turn decides
                self.own_buildings(&[BuildingKind::Castle], usize::MAX);
                self.last_enemy_by_touch();
                self.end_turn();
            }
        }
        self.settle();
    }

    fn in_battle(&self) -> bool {
        matches!(self.game.stack.last(), Some(Screen::Battle(_)))
    }

    fn battle(&self) -> &Battle {
        &self.view().battle
    }

    /// Tap a map square, swiping it into view first.
    fn square(&mut self, xy: Xy) {
        for _ in 0..8 {
            let v = self.view();
            let b = v.board_rect();
            let s = v.camera.square();
            let (x, y) = (xy.x * s - v.camera.x + s / 2, xy.y * s - v.camera.y + s / 2);
            let note = v.battle.notes.front().map(|n| v.note_rect(n));
            let under_note = note.is_some_and(|r| r.contains(x as f32, y as f32));
            if x >= s / 2 && y >= s / 2 && x < b.w - s / 2 && y < b.h - s / 2 && !under_note {
                self.plain_tap(x, y);
                return;
            }
            if under_note {
                self.dismiss_note();
                continue;
            }
            let (dx, dy) = ((x - b.w / 2) as f32, (y - b.h / 2) as f32);
            self.input(Input::Swipe { dx: -dx, dy: -dy, start_y: (b.h / 2) as f32 });
        }
        panic!("square {xy:?} never came into view");
    }

    fn dismiss_note(&mut self) {
        let Some(r) = self.view().battle.notes.front().map(|n| self.view().note_rect(n)) else { return };
        self.plain_tap(r.x + r.w / 2, r.y + r.h / 2);
    }

    fn dismiss_notes(&mut self) -> usize {
        let mut n = 0;
        while self.in_battle() && !self.battle().notes.is_empty() && n < 30 {
            self.dismiss_note();
            n += 1;
        }
        n
    }

    /// Run the battle's timers until a person may act.
    fn settle(&mut self) {
        let start = Instant::now();
        while self.in_battle() && start.elapsed() < Duration::from_secs(60) {
            let b = self.battle();
            let waiting = b.has_timers() || b.cpu_running;
            let person = b.active_player().kind == PlayerKind::Human || b.end.is_some() || b.finished;
            if (b.end.is_some() || !waiting) && person {
                return;
            }
            if self.life.deadline(&self.game).is_none() {
                return;
            }
            self.game.tick(Instant::now() + Duration::from_secs(3600));
        }
    }

    /// Where a unit should head: a building it can take, else the nearest enemy.
    fn goal(&self, id: u32) -> Xy {
        let b = self.battle();
        let u = &b.units[&id];
        let d = |a: Xy| (a.x - u.x).abs() + (a.y - u.y).abs();
        let take = b
            .buildings
            .iter()
            .filter(|bd| bd.player_id != Some(u.player_id) && u.kind.can_occupy(bd.kind))
            .map(|bd| bd.xy())
            .min_by_key(|&xy| d(xy));
        let enemy = b.units.values().filter(|e| e.player_id != u.player_id).map(|e| e.xy()).min_by_key(|&xy| d(xy));
        take.or(enemy).unwrap_or(u.xy())
    }

    /// Take, raise or attack from where the selected unit stands.
    fn act_here(&mut self) -> bool {
        let actions = self.battle().actions.clone();
        let pick = actions
            .iter()
            .find(|(_, a)| *a == Action::GetBuilding)
            .or_else(|| actions.iter().find(|(_, a)| *a == Action::UpBones))
            .or_else(|| actions.iter().find(|(_, a)| *a == Action::Attack))
            .copied();
        if let Some((xy, _)) = pick {
            self.square(xy);
            self.settle();
            return true;
        }
        false
    }

    /// One human turn by taps: buy a unit, then move and act with each unit.
    fn human_turn(&mut self, me: i32, buy: Option<UnitKind>) -> usize {
        let mut acted = 0;
        self.dismiss_notes();
        if let Some(kind) = buy {
            if let Some(castle) = self.battle().player_castle(me) {
                self.square(castle);
                if self.battle().store.is_none() && self.in_battle() {
                    self.square(castle);
                }
                if self.battle().store.is_some() {
                    let i = self.view().store_units().iter().position(|k| *k == kind).expect("unit in store");
                    let gold = self.battle().active_player().gold;
                    if self.battle().sells(kind) && gold >= kind.info().cost {
                        let r = self.view().store_buy(i);
                        self.control_rect(r);
                        acted += 1;
                    }
                    let back = self.view().store_back();
                    self.control_rect(back);
                }
            }
        }
        let mine: Vec<u32> = self.battle().units.values().filter(|u| u.player_id == me).map(|u| u.id).collect();
        for id in mine {
            if !self.in_battle() || self.battle().end.is_some() || self.battle().finished {
                break;
            }
            let Some(u) = self.battle().units.get(&id).cloned() else { continue };
            if u.is_end_turn() {
                continue;
            }
            self.square(u.xy());
            if self.battle().focused != Some(id) {
                continue;
            }
            if self.act_here() {
                acted += 1;
                continue;
            }
            let goal = self.goal(id);
            let moves: Vec<Xy> = self.battle().actions.iter().filter(|(_, a)| *a == Action::Move).map(|(xy, _)| *xy).collect();
            if let Some(&to) = moves.iter().min_by_key(|m| (m.x - goal.x).abs() + (m.y - goal.y).abs()) {
                self.square(to);
                acted += 1;
                if self.in_battle() && self.battle().end.is_none() && self.battle().focused == Some(id) {
                    self.act_here();
                }
            }
        }
        acted
    }

    fn end_turn(&mut self) {
        let r = self.view().end_turn_button();
        self.control_rect(r);
        if self.view().battle.active_player().kind == PlayerKind::Human && self.view().confirm_turn {
            // the second tap confirms
            let r = self.view().end_turn_button();
            self.control_rect(r);
        }
    }

    fn play(&mut self, me: i32, turns: u32, label: &str) -> (usize, u32) {
        let mut acted = 0;
        let mut turn = 0;
        let mut shot = false;
        while self.in_battle() && self.battle().end.is_none() && !self.battle().finished && turn < turns {
            self.settle();
            if !self.in_battle() || self.battle().end.is_some() || self.battle().finished {
                break;
            }
            let buy = if turn % 2 == 0 { Some(UnitKind::Soldier) } else { Some(UnitKind::Archer) };
            acted += self.human_turn(me, buy);
            self.settle();
            if !self.in_battle() || self.battle().end.is_some() || self.battle().finished {
                break;
            }
            if !shot && turn >= 3 {
                shot = true;
                self.shot(&format!("{label}-turn-{turn}"));
            }
            self.end_turn();
            turn += 1;
        }
        (acted, turn)
    }
}

fn main() -> Result<(), String> {
    let mut args = std::env::args_os().skip(1);
    let source = PathBuf::from(args.next().ok_or("usage: ae1-desktop <app-folder> <output-folder>")?);
    let out = PathBuf::from(args.next().unwrap_or_else(|| "build/previews-ae1".into()));
    fs::create_dir_all(&out).map_err(|e| e.to_string())?;
    let app = std::env::temp_dir().join(format!("ae1-desktop-{}", std::process::id()));
    fs::create_dir_all(&app).map_err(|e| e.to_string())?;
    // the game files in one archive, as the package installs them: a staged game.tar as it is,
    // or packed here from www/ and data/
    if source.join("game.tar").is_file() {
        fs::copy(source.join("game.tar"), app.join("game.tar")).map_err(|e| format!("game.tar: {e}"))?;
    } else {
        let (www, data) = (source.join("www"), source.join("data"));
        ae_pack::write(&app.join("game.tar"), &[("www", &www), ("data", &data)]).map_err(|e| format!("game.tar: {e}"))?;
    }
    let fonts = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../doannt-kindle-launcher/assets/fonts");
    let canvas = Canvas::new(WIDTH, HEIGHT, &font_paths(&fonts))?;
    let mut s = Sim { game: Game::new(&app, WIDTH, HEIGHT), life: Lifecycle::default(), canvas, out, shots: 0, controls: 0 };

    // menus
    s.shot("title");
    s.control_ref(632, 860 + 3 * 150 + 60); // settings
    s.shot("settings");
    s.control_ref(632, 270); // confirm turn on
    assert!(s.game.settings.end_turn_confirm);
    s.control_ref(632, 410); // language -> Russian
    assert_eq!(s.game.settings.lang, "ru");
    s.shot("settings-ru");
    s.control_ref(632, 410); // back to English
    for _ in 0..5 {
        s.control_ref(632, 550); // game speed cycles back to 3
    }
    assert_eq!(s.game.settings.game_speed, 3);
    s.control_ref(632, 270); // confirm turn off
    s.control_ref(1114, 90);
    s.control_ref(632, 860 + 2 * 150 + 60); // instruction
    s.shot("instruction");
    s.input(Input::PageForward);
    s.shot("instruction-2");
    s.control_ref(1114, 90);
    s.control_ref(632, 860 + 4 * 150 + 60); // credits
    s.shot("credits");
    s.control_ref(1114, 90);

    // create game: swap colours, then River against the CPU
    s.control_ref(632, 860 + 150 + 60);
    s.control_ref(890, 360); // P1 colour -> red, P2 -> blue
    assert_eq!(s.game.seats[1].color, ae1_core::Color::Blue);
    s.control_ref(890, 360);
    s.shot("create-game");
    s.control_ref(632, 740); // River
    assert!(s.in_battle(), "a map tap starts the battle");
    s.shot("battle-start");
    s.dismiss_notes();
    let knight = s.battle().units.values().find(|u| u.player_id == 0 && u.kind == UnitKind::Knight).map(|u| (u.id, u.xy())).ok_or("knight")?;
    s.square(knight.1);
    s.shot("knight-selected");
    assert_eq!(s.battle().highlight.go_to_store, Some(knight.1), "a unit on its castle offers the store");
    s.square(knight.1);
    assert!(s.battle().store.is_some(), "a second tap opens the store");
    s.shot("store");
    let info = s.view().store_info_button(0);
    s.control_rect(info);
    s.shot("store-info");
    s.plain_tap(s.view().board_rect().w / 2, screen_rect(WIDTH as i32, 0, 700, 0, 0).y);
    let gold = s.battle().active_player().gold;
    let buy = s.view().store_buy(0);
    s.control_rect(buy);
    assert_eq!(s.battle().active_player().gold, gold - 150, "a soldier costs 150");
    let back = s.view().store_back();
    s.control_rect(back);
    assert!(s.battle().store.is_none());
    let zoom_out = s.view().zoom_out_button();
    let scale = s.view().camera.scale;
    s.control_rect(zoom_out);
    assert_ne!(s.view().camera.scale, scale, "the - button zooms out");
    s.shot("zoom");
    let zoom_in = s.view().zoom_in_button();
    s.control_rect(zoom_in);
    assert_eq!(s.view().camera.scale, scale);
    // two fingers: together zoom out, apart zoom in
    let scale = s.view().camera.scale;
    s.game.multi_touch(MultiTouch::Pinch);
    assert!(s.view().camera.scale < scale, "a pinch zooms out");
    s.game.multi_touch(MultiTouch::Spread);
    assert_eq!(s.view().camera.scale, scale, "a spread zooms back in");
    let (acted, turns) = s.play(0, 14, "skirmish");
    println!("skirmish: {acted} actions by touch over {turns} turns");
    assert!(acted > 5, "the scripted player acted");
    s.settle();
    s.shot("skirmish-later");
    if let Some(end) = s.battle().end.clone() {
        println!("skirmish ended: {:?}", end.message);
        let buttons = s.view().end_buttons(&end);
        s.control_rect(buttons.last().expect("quit").1);
    } else {
        let exit = s.view().exit_button();
        s.control_rect(exit);
        s.shot("leave-confirm");
        let (yes, _) = s.view().ask_buttons();
        s.control_rect(yes);
    }
    assert!(matches!(s.game.stack.last(), Some(Screen::Maps { .. })), "leaving returns to the map list");
    s.control_ref(1114, 90);

    // the campaign by touch. Each mission is played by the scripted player first (it wins the
    // first and loses the others), restarted from the end screen when lost, then won from a
    // set-up board (see `win_from_set_up`); the end screen's Next mission opens the next one.
    s.control_ref(632, 860 + 60);
    s.shot("companies");
    s.control_ref(632, 260);
    assert!(s.in_battle());
    s.shot("mission-start");
    s.dismiss_note(); // the turn banner; the chapter's story follows
    s.shot("mission-story");
    let story = s.dismiss_notes();
    println!("mission 1 story: {story} notes");
    assert!(story >= 4, "the opening story plays");
    let menu = s.view().menu_button();
    s.control_rect(menu);
    s.shot("battle-menu");
    let items = s.view().menu_items();
    s.control_rect(items[0]);
    s.shot("objective");
    s.plain_tap(WIDTH as i32 / 2, screen_rect(WIDTH as i32, 0, 1200, 0, 0).y);
    let items = s.view().menu_items();
    s.control_rect(items[4]); // close
    for n in 1..=7 {
        assert_eq!(s.battle().map.js_name, MISSIONS[n - 1], "mission {n} is open");
        let story = s.dismiss_notes();
        let (acted, turns) = s.play(0, 10, &format!("mission-{n}"));
        s.settle();
        s.dismiss_notes();
        let end = if s.in_battle() { s.battle().end.clone() } else { None };
        println!("mission {n}: story {story}, scripted player {acted} actions over {turns} turns, end {:?}", end.as_ref().map(|e| &e.message));
        let won = |s: &Sim| !s.in_battle() || s.battle().end.as_ref().is_some_and(|e| e.message == Text::Key("youWin"));
        if !won(&s) {
            if s.battle().end.is_some() {
                s.shot(&format!("mission-{n}-failed"));
                s.end_button("restart");
                assert!(s.in_battle() && s.battle().end.is_none(), "Restart plays mission {n} again");
                let story = s.dismiss_notes();
                println!("mission {n}: restarted, story {story}");
            }
            s.win_from_set_up();
            let notes = s.dismiss_notes();
            println!("mission {n}: won from a set-up board, {notes} closing notes");
            assert!(won(&s), "mission {n} is won: {:?}", s.in_battle().then(|| s.battle().end.clone()));
        }
        if n < 7 {
            s.shot(&format!("mission-{n}-won"));
            assert!(s.game.progress.open_missions.iter().any(|m| m == MISSIONS[n]), "winning opens mission {}", n + 1);
            let saved = fs::read_to_string(app.join("progress.json")).unwrap_or_default();
            assert!(saved.contains(MISSIONS[n]), "the opened mission is saved");
            s.end_button("nextMission");
            assert!(s.in_battle(), "Next mission starts mission {}", n + 1);
        }
    }
    assert!(!s.in_battle(), "the last mission's closing story ends the campaign");
    s.shot("campaign-done");
    while s.game.stack.len() > 1 {
        s.control_ref(1114, 90);
    }
    let dark = frame(&s.game, &mut s.canvas, true);
    write_png(&s.out.join("dark-title.png"), WIDTH, HEIGHT, &dark).map_err(|e| e.to_string())?;
    assert_eq!(s.control_ref(1114, 90), Change::Exit);
    println!("open missions: {:?}", s.game.progress.open_missions);
    println!("checked pressed feedback on {} control taps", s.controls);
    fs::remove_dir_all(&app).map_err(|e| e.to_string())?;
    Ok(())
}
