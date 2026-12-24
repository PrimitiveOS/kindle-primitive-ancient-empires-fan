//! Interface words the original's language tables do not have.
//!
//! Everything else comes from the original's own tables (`data/lang/<code>.json`).
//! Chinese is not offered: the Kindle's Noto Sans fonts have no CJK characters.

/// Languages offered, as (code, own name).
pub const LANGUAGES: [(&str, &str); 3] = [("en", "English"), ("ru", "Русский"), ("es", "Español")];

pub fn extra(lang: &str, key: &str) -> Option<&'static str> {
    let row: [&str; 3] = match key {
        "back" => ["Back", "Назад", "Atrás"],
        "close" => ["Close", "Закрыть", "Cerrar"],
        "units" => ["Units", "Войска", "Unidades"],
        "def" => ["def", "защ", "def"],
        "atk" => ["atk", "атк", "atq"],
        "mov" => ["mov", "ход", "mov"],
        "health" => ["Health", "Здоровье", "Salud"],
        "level" => ["Level", "Уровень", "Nivel"],
        "terrain" => ["terrain", "местность", "terreno"],
        "done" => ["done", "пройдено", "hecho"],
        "locked" => ["locked", "закрыто", "bloqueado"],
        "players" => ["players", "игроков", "jugadores"],
        "turn" => ["turn", "ход", "turno"],
        "next" => ["Next", "Далее", "Siguiente"],
        "fanGame" => [
            "Fan game · web and Android edition",
            "Фанатская игра · веб и Android версия",
            "Juego de fans · edición web y Android",
        ],
        "twoPlayers" => [
            "Choose at least two players.",
            "Выберите хотя бы двух игроков.",
            "Elige al menos dos jugadores.",
        ],
        "unreadableSave" => [
            "This saved game could not be read.",
            "Не удалось прочитать сохранённую игру.",
            "No se pudo leer la partida guardada.",
        ],
        "couldNotSave" => ["Could not save.", "Не удалось сохранить.", "No se pudo guardar."],
        "aboutPort" => [
            "A fan game. This app is a Rust port of the web and Android edition by webbestmaster, for PrimitiveOS on Kindle. It plays the original's rules, missions, maps and computer player, and reads the original's pictures from the app folder.\n\nAncient Empires II is a game by Macrospace.",
            "Фанатская игра. Это приложение — перенос веб и Android версии (автор webbestmaster) на Rust для PrimitiveOS на Kindle. Оно повторяет правила, миссии, карты и компьютерного игрока оригинала и берёт картинки оригинала из папки приложения.\n\nAncient Empires II — игра Macrospace.",
            "Un juego de fans. Esta app es una adaptación a Rust de la edición web y Android de webbestmaster, para PrimitiveOS en Kindle. Reproduce las reglas, misiones, mapas y el jugador de la computadora del original, y lee las imágenes del original desde la carpeta de la app.\n\nAncient Empires II es un juego de Macrospace.",
        ],
        _ => return None,
    };
    let i = LANGUAGES.iter().position(|(code, _)| *code == lang).unwrap_or(0);
    Some(row[i])
}
