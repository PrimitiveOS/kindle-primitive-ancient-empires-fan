//! The seven campaign missions (`maps/companies/*.js`): their opening story,
//! scripted steps, and how each is won or lost.
//!
//! The original writes each as JavaScript callbacks; the same rules are kept
//! here. Where the original would throw (the winner of a mission is looked up
//! from the first building's owner, which may be no one), the win is shown.

use crate::battle::{Battle, Color, EndGame, Event, Note, OnHide, Text};
use crate::data::{BuildingKind, UnitKind};
use crate::path::Xy;

pub struct Step {
    pub check: fn(&Battle) -> bool,
    pub run: fn(&mut Battle),
}

/// The js names, in campaign order.
pub const MISSIONS: [&str; 7] = [
    "c01_regroup",
    "c02_friendsAndEnemies",
    "c03_escort",
    "c04_reinforcements",
    "c05_wyvernRescue",
    "c06_siege",
    "c07_finalAssault",
];

fn mission_key(js: &str) -> Option<&'static str> {
    MISSIONS.iter().copied().find(|m| *m == js)
}

static C01: [Step; 1] = [Step { check: c01_check, run: c01_run }];
static C02: [Step; 1] = [Step { check: c02_check, run: c02_run }];
static C04: [Step; 1] = [Step { check: c04_check, run: c04_run }];

pub fn steps(js: &str) -> &'static [Step] {
    match js {
        "c01_regroup" => &C01,
        "c02_friendsAndEnemies" => &C02,
        "c04_reinforcements" => &C04,
        _ => &[],
    }
}

fn human_units(b: &Battle) -> impl Iterator<Item = &crate::battle::Unit> {
    let id = b.players[0].id;
    b.units.values().filter(move |u| u.player_id == id)
}

fn has_human(b: &Battle, kind: UnitKind) -> bool {
    human_units(b).any(|u| u.kind == kind)
}

fn first_human(b: &Battle, kind: UnitKind) -> Option<&crate::battle::Unit> {
    human_units(b).find(|u| u.kind == kind)
}

fn spawn(b: &mut Battle, kind: UnitKind, x: i32, y: i32, player: i32) {
    let color = if player == 0 { Color::Blue } else { Color::Red };
    b.append_unit(kind, x, y, player, color);
}

// ------------------------------------------------------------ mission 1

fn c01_check(b: &Battle) -> bool {
    first_human(b, UnitKind::Knight).is_some_and(|k| k.y > 5)
}

fn c01_run(b: &mut Battle) {
    // each enemy takes its square, or the first free one above, left, below or right of it
    for (kind, x, y) in [(UnitKind::Soldier, 2, 2), (UnitKind::Soldier, 1, 2), (UnitKind::Archer, 3, 2)] {
        for (tx, ty) in [(x, y), (x, y - 1), (x - 1, y), (x, y + 1), (x + 1, y)] {
            if b.units.values().all(|u| !(u.y == ty && u.x == tx)) {
                spawn(b, kind, tx, ty, 1);
                break;
            }
        }
    }
    b.show(Note::banner(Text::Mission("c01_regroup", "H3"), "helper-1", false));
}

// ------------------------------------------------------------ mission 2

fn c02_check(b: &Battle) -> bool {
    first_human(b, UnitKind::Knight).is_some_and(|k| k.y < 9)
}

fn c02_run(b: &mut Battle) {
    for (kind, x, y) in [
        (UnitKind::Spider, 2, 2),
        (UnitKind::Spider, 4, 2),
        (UnitKind::Spider, 2, 4),
        (UnitKind::Soldier, 4, 4),
        (UnitKind::Archer, 3, 3),
    ] {
        spawn(b, kind, x, y, 1);
    }
    spawn(b, UnitKind::Lizard, 7, 3, 0);
    spawn(b, UnitKind::Lizard, 5, 3, 0);
    b.events.push(Event::Focus(Xy::new(5, 3)));
    let js = "c02_friendsAndEnemies";
    b.show_chain(vec![
        Note::banner(Text::Mission(js, "H2"), "helper-1", false),
        Note::banner(Text::Mission(js, "G3"), "galamar-1", false),
        Note::banner(Text::Mission(js, "H3"), "helper-1", false),
    ]);
}

// ------------------------------------------------------------ mission 4

fn c04_check(b: &Battle) -> bool {
    if b.step_count >= 4.5 && b.active_player().id == 0 {
        return true;
    }
    b.graves.values().any(|g| g.player_id == 0)
}

fn c04_run(b: &mut Battle) {
    b.events.push(Event::Focus(Xy::new(2, 0)));
    for (kind, x, y) in [(UnitKind::Knight, 2, 0), (UnitKind::Spider, 1, 0), (UnitKind::Spider, 3, 0), (UnitKind::Spider, 2, 1)] {
        spawn(b, kind, x, y, 1);
    }
    let js = "c04_reinforcements";
    b.hide_notification();
    b.show_chain(vec![
        Note::banner(Text::Mission(js, "H2"), "helper-1", false),
        Note::banner(Text::Mission(js, "V1"), "valadorn-2", true),
    ]);
}

// ------------------------------------------------------------ the end of a mission

fn lose(b: &mut Battle, js: &'static str, reason: &'static str) -> Option<bool> {
    let winner = b.players.get(1).map(|p| p.id);
    b.show_end_game(EndGame { message: Text::Failed(js, reason), winner, next_mission: None });
    Some(true)
}

fn win_result(b: &Battle) -> EndGame {
    let winner = b.buildings.first().and_then(|bd| bd.player_id);
    EndGame { message: Text::Key("youWin"), winner, next_mission: b.map.mission_number.map(|n| n + 1) }
}

fn win(b: &mut Battle, open: &'static str) -> Option<bool> {
    b.events.push(Event::OpenMission(open));
    let end = win_result(b);
    b.show_end_game(end);
    Some(true)
}

fn human_castles(b: &Battle) -> usize {
    b.buildings.iter().filter(|bd| bd.kind == BuildingKind::Castle && bd.player_id == Some(0)).count()
}

fn enemy_units(b: &Battle) -> usize {
    let id = b.players[1].id;
    b.units.values().filter(|u| u.player_id == id).count()
}

/// The mission's `gameOverDetect`; `None` for skirmish maps (all buildings decide).
pub fn game_over(b: &mut Battle) -> Option<bool> {
    let js = mission_key(&b.map.js_name)?;
    let human = b.players[0].id;
    match js {
        "c01_regroup" => {
            let castle = b.building_at(Xy::new(8, 9)).and_then(|i| b.buildings[i].player_id);
            if castle == Some(human) {
                return win(b, "c02_friendsAndEnemies");
            }
            if human_units(b).count() < 3 {
                return lose(b, js, "Keep all troops alive");
            }
            Some(false)
        }
        "c02_friendsAndEnemies" => {
            if !has_human(b, UnitKind::Knight) {
                return lose(b, js, "Keep the knight");
            }
            let farms = b.buildings.iter().filter(|bd| bd.kind == BuildingKind::Farm && bd.player_id == Some(human)).count();
            if b.players[0].bought.len() >= 3 && farms >= 2 {
                return win(b, "c03_escort");
            }
            Some(false)
        }
        "c03_escort" => {
            if !has_human(b, UnitKind::Knight) {
                return lose(b, js, "Keep the knight");
            }
            if !has_human(b, UnitKind::Lizard) {
                return lose(b, js, "Keep the Lizard Chief");
            }
            let castle = b.building_at(Xy::new(1, 13)).and_then(|i| b.buildings[i].player_id);
            if castle == Some(human) {
                return win(b, "c04_reinforcements");
            }
            Some(false)
        }
        "c04_reinforcements" => {
            if !has_human(b, UnitKind::Knight) {
                return lose(b, js, "Keep the knight");
            }
            if human_castles(b) == 2 && enemy_units(b) == 0 {
                b.events.push(Event::OpenMission("c05_wyvernRescue"));
                let end = win_result(b);
                b.finish();
                let mut note = Note::banner(Text::Mission(js, "V2"), "valadorn-2", true);
                note.on_hide = Some(OnHide::EndGame(end));
                b.show(note);
                return Some(true);
            }
            Some(false)
        }
        "c05_wyvernRescue" => {
            if !has_human(b, UnitKind::Knight) {
                return lose(b, js, "Keep the knight");
            }
            if human_castles(b) == 2 && enemy_units(b) == 0 {
                b.events.push(Event::OpenMission("c06_siege"));
                b.events.push(Event::Focus(Xy::new(2, 2)));
                // the captive wyverns join: whoever stands on their squares goes, without a grave
                for (x, y) in [(1, 2), (3, 2)] {
                    let ids: Vec<u32> = b.units.values().filter(|u| u.x == x && u.y == y).map(|u| u.id).collect();
                    for id in ids {
                        if let Some(u) = b.units.get_mut(&id) {
                            u.not_create_grave = true;
                        }
                        b.kill_unit(id);
                    }
                }
                spawn(b, UnitKind::Wyvern, 1, 2, 0);
                spawn(b, UnitKind::Wyvern, 3, 2, 0);
                let end = win_result(b);
                b.finish();
                let mut note = Note::banner(Text::Mission(js, "H2"), "helper-1", false);
                note.on_hide = Some(OnHide::EndGame(end));
                b.show(note);
                return Some(true);
            }
            Some(false)
        }
        "c06_siege" => {
            if !has_human(b, UnitKind::Knight) {
                return lose(b, js, "Keep the knight");
            }
            if human_castles(b) == 2 && enemy_units(b) == 0 {
                return win(b, "c07_finalAssault");
            }
            Some(false)
        }
        "c07_finalAssault" => {
            if !has_human(b, UnitKind::Knight) {
                return lose(b, js, "Keep the knight");
            }
            if human_castles(b) == 2 && enemy_units(b) == 0 {
                b.finish();
                let mut thanks = Note::alert(None, Text::Key("thanks"));
                thanks.on_hide = Some(OnHide::Quit);
                b.show_chain(vec![
                    Note::banner(Text::Mission(js, "V2"), "valadorn-2", true),
                    Note::banner(Text::Mission(js, "G3"), "galamar-1", false),
                    Note::alert(None, Text::Mission(js, "A2")),
                    thanks,
                ]);
                return Some(true);
            }
            Some(false)
        }
        _ => None,
    }
}

/// The opening story (`map.notification`), shown when the first turn banner hides.
pub fn intro(js: &str) -> Vec<Note> {
    let Some(js) = mission_key(js) else { return Vec::new() };
    let chapter = Note::alert(Some(Text::Mission(js, "A1Header")), Text::Mission(js, "A1"));
    let objective = Note::alert(Some(Text::Key("objective")), Text::Mission(js, "T1"));
    let b = |key: &'static str, face: &'static str, right: bool| Note::banner(Text::Mission(js, key), face, right);
    let mut notes = vec![chapter];
    notes.extend(match js {
        "c01_regroup" => vec![b("H1", "helper-1", false), b("G1", "galamar-2", true), b("H2", "helper-1", false)],
        "c02_friendsAndEnemies" => vec![b("G1", "galamar-1", false)],
        "c03_escort" => vec![b("H1", "helper-1", false), b("G1", "galamar-1", false), b("H2", "helper-1", false)],
        "c04_reinforcements" => vec![b("H1", "helper-1", false)],
        "c05_wyvernRescue" => vec![b("G1", "galamar-1", false), b("H1", "helper-2", true)],
        "c06_siege" => vec![b("H1", "helper-1", false), b("G1", "galamar-2", true)],
        "c07_finalAssault" => {
            vec![b("G1", "galamar-1", false), b("V1", "valadorn-2", true), b("G2", "galamar-1", false)]
        }
        _ => Vec::new(),
    });
    notes.push(objective);
    notes
}

/// The objective text for the battle menu: the mission's, or "Occupy all buildings."
pub fn objective(js: &str) -> Text {
    match mission_key(js) {
        Some(js) => Text::Mission(js, "objective"),
        None => Text::Key("occupyAllBuildings"),
    }
}
