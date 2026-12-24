//! Words this port needs that the original's tables lack (it used `confirm()`
//! and plain strings for these).

pub const LANGUAGES: [(&str, &str); 2] = [("en", "English"), ("ru", "Русский")];

pub fn extra(lang: &str, key: &str) -> Option<&'static str> {
    let ru = lang == "ru";
    Some(match key {
        "leaveMission" => if ru { "Вы уверены, что хотите покинуть миссию?" } else { "Are you sure to leave mission?" },
        "botRunning" => if ru { "ход компьютера" } else { "bot is running" },
        "language" => if ru { "язык" } else { "language" },
        "locked" => "???",
        "fanGame" => if ru { "Фанатская игра, не связанная с авторами оригинала." } else { "A fan game, not affiliated with the original's makers." },
        _ => return None,
    })
}
