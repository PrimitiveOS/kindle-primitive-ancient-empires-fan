//! Text from the original's language tables, which contain a little HTML.

/// Drop tags, turn `<br>` into line breaks and decode the common entities.
pub fn plain(html: &str) -> String {
    let mut out = String::with_capacity(html.len());
    let mut rest = html;
    while let Some(start) = rest.find('<') {
        out.push_str(&rest[..start]);
        let Some(end) = rest[start..].find('>') else {
            rest = &rest[start..];
            break;
        };
        let tag = rest[start + 1..start + end].trim().to_ascii_lowercase();
        if tag.starts_with("br") || tag.starts_with("/p") {
            out.push('\n');
        }
        rest = &rest[start + end + 1..];
    }
    out.push_str(rest);
    // inline icons (`tap (<img>) to unit`) leave empty brackets or a leading dash behind
    let out = out.replace("( )", "").replace("()", "").replace("  ", " ");
    let out: Vec<String> = out
        .lines()
        .map(|l| {
            let l = l.trim_start().trim_start_matches("- ");
            let mut c = l.chars();
            c.next().map_or(String::new(), |f| f.to_uppercase().chain(c).collect())
        })
        .collect();
    out.join("\n").replace(" .", ".").replace(" ,", ",")
        .replace("&nbsp;", " ")
        .replace("&amp;", "&")
        .replace("&quot;", "\"")
        .replace("&#39;", "'")
        .replace("&lt;", "<")
        .replace("&gt;", ">")
        .trim()
        .to_string()
}

pub fn title_case(s: &str) -> String {
    let mut out = String::new();
    for (i, word) in s.split(['-', ' ']).enumerate() {
        if i > 0 {
            out.push(' ');
        }
        let mut chars = word.chars();
        if let Some(c) = chars.next() {
            out.extend(c.to_uppercase());
            out.push_str(chars.as_str());
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn strips_tags_and_keeps_breaks() {
        assert_eq!(plain("a<br />b <img src=\"x\" class=\"y\" />c&nbsp;d"), "A\nB c d");
        assert_eq!(plain("To select unit tap (<img src=\"t.png\" />) to unit."), "To select unit tap to unit.");
        assert_eq!(plain("<img src=\"r.png\" /> - the red squares"), "The red squares");
        assert_eq!(title_case("demon-lord"), "Demon Lord");
    }
}
