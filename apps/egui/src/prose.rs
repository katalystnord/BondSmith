//! What a copilot writes: Markdown, with formulas, and with atoms and shifts that can be clicked.

use egui::{Color32, RichText, Stroke, Ui, vec2};

use crate::theme::{self, Face, Look, button};

/// What a click on a cited atom or shift asks for.
#[derive(Debug, Clone, PartialEq)]
pub enum Cited {
    Atom(String),
    Shift(f64),
    /// A cross peak, such as `HMBC: 3.78 / 158.7`.
    Pair(String),
}

#[derive(Debug, Clone, PartialEq)]
enum Block {
    Head(usize, String),
    Text(String),
    /// How deep, its sign, and what it says.
    Item(usize, String, String),
    Code(String),
    Table(Vec<Vec<String>>),
    Quote(String),
    Rule,
}

#[derive(Debug, Clone, PartialEq)]
enum Bit {
    Words { text: String, bold: bool, slanted: bool },
    Code(String),
    Link(String, String),
    Cite(String, Cited),
}

fn blocks(text: &str) -> Vec<Block> {
    let mut all: Vec<Block> = Vec::new();
    let mut lines = text.lines().peekable();
    // Whether the next line goes on with the block before it.
    let mut open = false;
    while let Some(line) = lines.next() {
        let bare = line.trim();
        if let Some(fence) = ["```", "~~~"].into_iter().find(|f| bare.starts_with(f)) {
            let mut code = Vec::new();
            for l in lines.by_ref() {
                if l.trim().starts_with(fence) {
                    break;
                }
                code.push(l);
            }
            all.push(Block::Code(code.join("\n")));
            open = false;
            continue;
        }
        if bare.is_empty() {
            open = false;
            continue;
        }
        let hashes = bare.bytes().take_while(|b| *b == b'#').count();
        if (1..=6).contains(&hashes) && bare[hashes..].starts_with(' ') {
            all.push(Block::Head(hashes, bare[hashes..].trim().into()));
            open = false;
            continue;
        }
        if bare.len() >= 3
            && ["-", "*", "_"]
                .iter()
                .any(|c| bare.replace(' ', "").trim_matches(|x| c.starts_with(x)).is_empty())
        {
            all.push(Block::Rule);
            open = false;
            continue;
        }
        if bare.contains('|') && lines.peek().is_some_and(|l| is_ruler(l)) {
            lines.next();
            let mut rows = vec![cells(bare)];
            while let Some(l) = lines.next_if(|l| l.contains('|')) {
                rows.push(cells(l.trim()));
            }
            all.push(Block::Table(rows));
            open = false;
            continue;
        }
        let deep = (line.len() - line.trim_start().len()) / 2;
        if let Some((sign, rest)) = item(bare) {
            all.push(Block::Item(deep.min(4), sign, rest.into()));
            open = true;
            continue;
        }
        if let Some(rest) = bare.strip_prefix('>') {
            match all.last_mut() {
                Some(Block::Quote(t)) if open => *t = format!("{t} {}", rest.trim()),
                _ => all.push(Block::Quote(rest.trim().into())),
            }
            open = true;
            continue;
        }
        match all.last_mut() {
            Some(Block::Text(t) | Block::Item(_, _, t) | Block::Quote(t)) if open => {
                t.push(' ');
                t.push_str(bare);
            }
            _ => all.push(Block::Text(bare.into())),
        }
        open = true;
    }
    all
}

/// The line below the head of a table.
fn is_ruler(line: &str) -> bool {
    let line = line.trim();
    line.contains('-') && line.contains('|') && line.chars().all(|c| matches!(c, '|' | '-' | ':' | ' '))
}

fn cells(line: &str) -> Vec<String> {
    let line = line.strip_prefix('|').unwrap_or(line);
    let line = line.strip_suffix('|').unwrap_or(line);
    line.split('|').map(|c| c.trim().to_owned()).collect()
}

/// The sign of a line in a list, and the rest of it.
fn item(line: &str) -> Option<(String, &str)> {
    for sign in ["- ", "* ", "+ ", "\u{2022} "] {
        if let Some(rest) = line.strip_prefix(sign) {
            return Some(("\u{2022}".into(), rest.trim()));
        }
    }
    let digits = line.bytes().take_while(u8::is_ascii_digit).count();
    let rest = &line[digits..];
    let rest = rest.strip_prefix(". ").or_else(|| rest.strip_prefix(") "))?;
    (1..=3).contains(&digits).then(|| (format!("{}.", &line[..digits]), rest.trim()))
}

fn bits(text: &str) -> Vec<Bit> {
    let mut all = Vec::new();
    let (mut bold, mut slanted) = (false, false);
    let mut words = String::new();
    let mut rest = text;
    let mut before = ' ';
    while let Some(c) = rest.chars().next() {
        let mut flush = |words: &mut String, bold: bool, slanted: bool| {
            if !words.is_empty() {
                let text = chemistry(&std::mem::take(words));
                all.push(Bit::Words { text, bold, slanted });
            }
        };
        if c == '\\' && rest[1..].starts_with(|n: char| n.is_ascii_punctuation()) {
            words.push_str(&rest[1..2]);
            (before, rest) = ('\\', &rest[2..]);
            continue;
        }
        if c == '`'
            && let Some(end) = rest[1..].find('`')
        {
            flush(&mut words, bold, slanted);
            all.push(Bit::Code(rest[1..=end].into()));
            (before, rest) = ('`', &rest[end + 2..]);
            continue;
        }
        if let Some(sign) = ["**", "__"].into_iter().find(|s| rest.starts_with(s))
            && (bold || rest[2..].contains(sign))
        {
            flush(&mut words, bold, slanted);
            bold = !bold;
            rest = &rest[2..];
            continue;
        }
        // A star or line inside a word, as in `a_4` or `2*3`, is only that.
        if matches!(c, '*' | '_') {
            let next = rest[1..].chars().next().unwrap_or(' ');
            let opens =
                !slanted && !before.is_alphanumeric() && !next.is_whitespace() && rest[1..].contains(c);
            let closes = slanted && !before.is_whitespace() && !next.is_alphanumeric();
            if opens || closes {
                flush(&mut words, bold, slanted);
                slanted = !slanted;
                rest = &rest[1..];
                continue;
            }
        }
        if c == '['
            && let Some(end) = rest.find(']')
        {
            let inside = &rest[1..end];
            let after = &rest[end + 1..];
            if let Some(url) = after.strip_prefix('(').and_then(|a| a.split_once(')')).map(|a| a.0)
                && (url.starts_with("https://") || url.starts_with("http://"))
            {
                flush(&mut words, bold, slanted);
                all.push(Bit::Link(inside.into(), url.into()));
                (before, rest) = (')', &after[url.len() + 2..]);
                continue;
            }
            if let Some(cited) = cited(inside) {
                flush(&mut words, bold, slanted);
                all.push(Bit::Cite(inside.strip_prefix("atom:").unwrap_or(inside).trim().into(), cited));
                (before, rest) = (']', after);
                continue;
            }
        }
        words.push(c);
        (before, rest) = (c, &rest[c.len_utf8()..]);
    }
    if !words.is_empty() {
        all.push(Bit::Words { text: chemistry(&words), bold, slanted });
    }
    all
}

/// `C4`, `H-5`, `a_4`, `atom:a_4`, `δ 7.26`, or `HMBC: 3.78 / 158.7`.
fn cited(inside: &str) -> Option<Cited> {
    let t = inside.trim();
    if let Some(a) = t.strip_prefix("atom:") {
        let a = a.trim();
        return (!a.is_empty() && a.len() < 24).then(|| Cited::Atom(a.into()));
    }
    if let Some(n) = t.strip_prefix('\u{3b4}').or_else(|| t.strip_prefix("delta ")) {
        let n = n.trim().trim_end_matches("ppm").trim();
        return n.parse().ok().filter(|n: &f64| n.is_finite()).map(Cited::Shift);
    }
    if ["HMBC", "HSQC", "HMQC", "COSY", "NOESY", "ROESY", "TOCSY"]
        .iter()
        .any(|k| t.strip_prefix(k).is_some_and(|r| r.starts_with(':')))
    {
        return Some(Cited::Pair(t.into()));
    }
    let digits = |s: &str| !s.is_empty() && s.bytes().all(|b| b.is_ascii_digit());
    if t.strip_prefix("a_").is_some_and(digits) {
        return Some(Cited::Atom(t.into()));
    }
    let letters = t.bytes().take_while(u8::is_ascii_alphabetic).count();
    let number = t[letters..].strip_prefix('-').unwrap_or(&t[letters..]);
    let number = number.trim_end_matches(|c: char| c == '\'' || c.is_ascii_lowercase());
    (ELEMENTS.contains(&&t[..letters]) && digits(number) && t.len() < 8).then(|| Cited::Atom(t.into()))
}

const ELEMENTS: [&str; 42] = [
    "H", "D", "Li", "B", "C", "N", "O", "F", "Na", "Mg", "Al", "Si", "P", "S", "Cl", "K", "Ca", "Ti", "Cr",
    "Mn", "Fe", "Co", "Ni", "Cu", "Zn", "Se", "Br", "Zr", "Mo", "Ru", "Rh", "Pd", "Ag", "Sn", "I", "Cs",
    "Ir", "Pt", "Au", "Hg", "Ce", "Sm",
];
const GROUPS: [&str; 14] =
    ["Me", "Et", "Pr", "Bu", "Ph", "Bn", "Bz", "Ac", "Tf", "Ts", "Ms", "Boc", "Cy", "Ar"];
/// They look like formulas, and are not.
const NAMES: [&str; 3] = ["SN1", "SN2", "CO1"];

fn lower(digit: char) -> char {
    digit.to_digit(10).and_then(|d| char::from_u32(0x2080 + d)).unwrap_or(digit)
}

/// Formulas and isotopes in running text, with small digits.
fn chemistry(text: &str) -> String {
    let mut out = String::with_capacity(text.len() + 8);
    let inside = |c: char| c.is_alphanumeric() || matches!(c, '(' | ')');
    let mut rest = text;
    while !rest.is_empty() {
        let end = rest.find(|c| !inside(c)).unwrap_or(rest.len());
        if end == 0 {
            let c = rest.chars().next().unwrap_or(' ');
            out.push(c);
            rest = &rest[c.len_utf8()..];
            continue;
        }
        let word = &rest[..end];
        // A bracket that only stands around it is not part of a formula.
        let (left, core, right) = if word.starts_with('(') && word.ends_with(')') && word.len() > 2 {
            ("(", &word[1..word.len() - 1], ")")
        } else if word.starts_with('(') && !word.contains(')') {
            ("(", &word[1..], "")
        } else if word.ends_with(')') && !word.contains('(') {
            ("", &word[..word.len() - 1], ")")
        } else {
            ("", word, "")
        };
        out.push_str(left);
        match isotope(core).or_else(|| formula(core)) {
            Some(nice) => out.push_str(&nice),
            None => out.push_str(core),
        }
        out.push_str(right);
        rest = &rest[end..];
    }
    out
}

fn isotope(word: &str) -> Option<String> {
    Some(
        match word {
            "1H" => "\u{b9}H",
            "13C" => "\u{b9}\u{b3}C",
            "15N" => "\u{b9}\u{2075}N",
            "19F" => "\u{b9}\u{2079}F",
            "31P" => "\u{b3}\u{b9}P",
            "29Si" => "\u{b2}\u{2079}Si",
            "11B" => "\u{b9}\u{b9}B",
            _ => return None,
        }
        .into(),
    )
}

/// The word with small digits, if it is a formula of two kinds of atoms or more, or a gas.
fn formula(word: &str) -> Option<String> {
    if !word.is_ascii()
        || word.len() > 40
        || NAMES.contains(&word)
        || !word.bytes().any(|b| b.is_ascii_digit())
    {
        return None;
    }
    let (mut out, mut rest) = (String::new(), word);
    let (mut units, mut depth) = (0, 0_i32);
    while let Some(c) = rest.chars().next() {
        let unit = match c {
            '(' => {
                depth += 1;
                out.push('(');
                rest = &rest[1..];
                continue;
            }
            ')' if depth > 0 => {
                depth -= 1;
                ")"
            }
            _ => {
                let known = |n: usize| rest.get(..n).filter(|u| ELEMENTS.contains(u) || GROUPS.contains(u));
                units += 1;
                known(3).or_else(|| known(2)).or_else(|| known(1))?
            }
        };
        out.push_str(unit);
        rest = &rest[unit.len()..];
        let n = rest.bytes().take_while(u8::is_ascii_digit).count();
        if n > 0 {
            let count: u32 = rest[..n].parse().ok()?;
            // Nobody writes a 1, and larger numbers are names of something else.
            if rest.starts_with('0') || !(2..250).contains(&count) {
                return None;
            }
            out.extend(rest[..n].chars().map(lower));
            rest = &rest[n..];
        }
    }
    let gas = matches!(word, "H2" | "D2" | "N2" | "O2" | "O3" | "Cl2" | "Br2" | "I2" | "P4" | "S8");
    (depth == 0 && (units > 1 || gas)).then_some(out)
}

/// Draw it, and tell what was clicked.
pub fn show(ui: &mut Ui, text: &str) -> Option<Cited> {
    let mut hit = None;
    ui.spacing_mut().item_spacing.y = 5.0;
    for (i, block) in blocks(text).iter().enumerate() {
        ui.push_id(i, |ui| match block {
            Block::Head(level, t) => {
                ui.add_space(3.0);
                let size = [15.0, 14.0, 13.0][(*level - 1).min(2)];
                line(ui, t, size, true, &mut hit);
            }
            Block::Text(t) => line(ui, t, SIZE, false, &mut hit),
            Block::Item(deep, sign, t) => {
                ui.horizontal_top(|ui| {
                    #[allow(clippy::cast_precision_loss)]
                    ui.add_space(4.0 + 14.0 * *deep as f32);
                    ui.spacing_mut().item_spacing.x = 6.0;
                    ui.add_sized(
                        [8.0, 17.0],
                        egui::Label::new(Face::Regular.text(sign, SIZE, theme::ink2())),
                    );
                    ui.vertical(|ui| line(ui, t, SIZE, false, &mut hit));
                });
            }
            Block::Quote(t) => {
                ui.horizontal_top(|ui| {
                    ui.add_space(10.0);
                    let all = ui.vertical(|ui| line(ui, t, SIZE, false, &mut hit)).response.rect;
                    let x = all.left() - 9.0;
                    ui.painter().vline(x, all.y_range(), Stroke::new(2.0, theme::tint_line()));
                });
            }
            Block::Code(t) => {
                let frame = egui::Frame::new().fill(theme::raised()).stroke(Stroke::new(1.0, theme::line()));
                frame.corner_radius(6).inner_margin(7.0).show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    egui::ScrollArea::horizontal().show(ui, |ui| {
                        let words = Face::Mono.text(t, 11.0, theme::text());
                        ui.add(egui::Label::new(words).extend());
                    });
                    if button(ui, "Copy", Look::link()).clicked() {
                        ui.ctx().copy_text(t.clone());
                    }
                });
            }
            Block::Table(rows) => table(ui, rows, &mut hit),
            Block::Rule => theme::rule(ui),
        });
    }
    hit
}

const SIZE: f32 = 12.5;

fn table(ui: &mut Ui, rows: &[Vec<String>], hit: &mut Option<Cited>) {
    egui::ScrollArea::horizontal().show(ui, |ui| {
        let grid = egui::Grid::new("table").striped(true).spacing(vec2(14.0, 4.0));
        grid.show(ui, |ui| {
            for (i, row) in rows.iter().enumerate() {
                for cell in row {
                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing.x = 0.0;
                        pieces(ui, cell, 11.5, i == 0, hit);
                    });
                }
                ui.end_row();
            }
        });
    });
}

fn line(ui: &mut Ui, text: &str, size: f32, heavy: bool, hit: &mut Option<Cited>) {
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing = vec2(0.0, 2.0);
        ui.spacing_mut().interact_size.y = 17.0;
        pieces(ui, text, size, heavy, hit);
    });
}

fn pieces(ui: &mut Ui, text: &str, size: f32, heavy: bool, hit: &mut Option<Cited>) {
    // No layout of its own for each: that would not go over to the next line with the others.
    for bit in bits(text) {
        match bit {
            Bit::Words { text, bold, slanted } => {
                let face = if bold || heavy { Face::Semibold } else { Face::Regular };
                let words = face.text(text, size, theme::text());
                ui.label(if slanted { words.italics() } else { words });
            }
            Bit::Code(text) => {
                let words: RichText = Face::Mono.text(text, size - 1.0, theme::text());
                ui.label(words.background_color(theme::light()));
            }
            Bit::Link(text, url) => {
                ui.hyperlink_to(Face::Regular.text(text, size, theme::primary_ink()), &url)
                    .on_hover_text(url);
            }
            Bit::Cite(text, to) => {
                let tip = match &to {
                    Cited::Atom(_) => "Show this atom",
                    Cited::Shift(_) => "Show this shift in the spectrum",
                    Cited::Pair(_) => "Show this cross peak",
                };
                let look = Look {
                    line: theme::tint_line(),
                    pad: vec2(4.0, 0.0),
                    fill: Color32::TRANSPARENT,
                    ..Look::link()
                };
                if button(ui, &text, look).on_hover_text(tip).clicked() {
                    *hit = Some(to);
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn formulas_get_small_digits_and_names_do_not() {
        for (text, nice) in [
            ("C7H7BrO and (CDCl3)", "C\u{2087}H\u{2087}BrO and (CDCl\u{2083})"),
            ("Pd(PPh3)4, K2CO3", "Pd(PPh\u{2083})\u{2084}, K\u{2082}CO\u{2083}"),
            ("1H and 13C in H2", "\u{b9}H and \u{b9}\u{b3}C in H\u{2082}"),
            ("SN2 at C4, HEK293, UV254, COX2, B12", "SN2 at C4, HEK293, UV254, COX2, B12"),
        ] {
            assert_eq!(chemistry(text), nice);
        }
    }

    #[test]
    fn two_hydrogens_are_not_deuterium() {
        // In "(2H, d)" it counts hydrogens, which is by far the more common meaning.
        assert_eq!(chemistry("7.26 (2H, d)"), "7.26 (2H, d)");
    }

    #[test]
    fn atoms_and_shifts_can_be_clicked() {
        let all =
            bits("The **[C4]** at [\u{3b4} 7.26] and [HMBC: 3.78 / 158.7], a_4, [note], [x](https://a.b/c)");
        let cites: Vec<_> =
            all.iter().filter_map(|b| if let Bit::Cite(_, c) = b { Some(c.clone()) } else { None }).collect();
        let pair = Cited::Pair("HMBC: 3.78 / 158.7".into());
        assert_eq!(cites, [Cited::Atom("C4".into()), Cited::Shift(7.26), pair]);
        assert!(all.contains(&Bit::Link("x".into(), "https://a.b/c".into())));
        assert!(all.iter().any(|b| matches!(b, Bit::Words { text, .. } if text.contains("a_4, [note]"))));
    }

    #[test]
    fn text_falls_into_its_parts() {
        let text = "## Title\nOne\ntwo\n\n- a\n  - b\n1. c\n\n| x | y |\n|---|:-:|\n| 1 | 2 |\n\n```json\n{}\n```\n> q\n---\nend *it* 2*3";
        let all = blocks(text);
        let table = vec![vec!["x".to_owned(), "y".into()], vec!["1".into(), "2".into()]];
        assert_eq!(
            all,
            [
                Block::Head(2, "Title".into()),
                Block::Text("One two".into()),
                Block::Item(0, "\u{2022}".into(), "a".into()),
                Block::Item(1, "\u{2022}".into(), "b".into()),
                Block::Item(0, "1.".into(), "c".into()),
                Block::Table(table),
                Block::Code("{}".into()),
                Block::Quote("q".into()),
                Block::Rule,
                Block::Text("end *it* 2*3".into()),
            ]
        );
        let words = |text: &str, slanted| Bit::Words { text: text.into(), bold: false, slanted };
        assert_eq!(bits("end *it* 2*3"), [words("end ", false), words("it", true), words(" 2*3", false)]);
    }

    #[test]
    fn a_half_written_answer_does_no_harm() {
        let text = "**[C4] `x [\u{3b4} 7. | a |\n|--\n``` \u{e9}\\";
        for end in (0..=text.len()).filter(|i| text.is_char_boundary(*i)) {
            for b in blocks(&text[..end]) {
                if let Block::Text(t) = b {
                    bits(&t);
                }
            }
        }
    }
}
