//! Terminal styling. Colour is used only when the stream is a terminal and
//! `NO_COLOR` is unset, so piped output and `--json` stay plain.

use clap::builder::styling::{AnsiColor, Effects, Styles};
use std::io::IsTerminal;

pub const BOLD: &str = "1";
pub const DIM: &str = "2";
pub const RED: &str = "31";
pub const GREEN: &str = "32";
pub const YELLOW: &str = "33";
pub const CMD: &str = "36";
pub const HEADING: &str = "1;32";

/// Help and error styles, matching the headings and commands we print ourselves.
pub const STYLES: Styles = Styles::styled()
    .header(AnsiColor::Green.on_default().effects(Effects::BOLD))
    .usage(AnsiColor::Green.on_default().effects(Effects::BOLD))
    .literal(AnsiColor::Cyan.on_default().effects(Effects::BOLD))
    .placeholder(AnsiColor::Cyan.on_default())
    .valid(AnsiColor::Cyan.on_default().effects(Effects::BOLD))
    .invalid(AnsiColor::Yellow.on_default().effects(Effects::BOLD))
    .error(AnsiColor::Red.on_default().effects(Effects::BOLD));

fn paint(on: bool, code: &str, s: &str) -> String {
    if on
        && std::env::var_os("NO_COLOR").is_none()
        && std::env::var("TERM").map_or(true, |t| t != "dumb")
    {
        format!("\x1b[{code}m{s}\x1b[0m")
    } else {
        s.to_string()
    }
}

/// Style text bound for stdout.
pub fn color(code: &str, s: &str) -> String {
    paint(std::io::stdout().is_terminal(), code, s)
}

/// Style text bound for stderr.
pub fn ecolor(code: &str, s: &str) -> String {
    paint(std::io::stderr().is_terminal(), code, s)
}

/// A section heading.
pub fn heading(s: &str) -> String {
    color(HEADING, s)
}

/// A command the user can copy, shown as `$ zonectl ...`.
pub fn shell(cmd: &str) -> String {
    format!("{} {}", color(DIM, "$"), color(CMD, cmd))
}

/// Print `rows` as aligned columns under a dimmed `header`.
pub fn table(header: &[&str], rows: impl IntoIterator<Item = Vec<String>>) {
    let rows: Vec<Vec<String>> = std::iter::once(header.iter().map(|h| h.to_string()).collect())
        .chain(rows)
        .collect();
    let widths: Vec<usize> = (0..header.len())
        .map(|i| rows.iter().map(|r| visible_len(&r[i])).max().unwrap_or(0))
        .collect();
    for (n, r) in rows.iter().enumerate() {
        let line: Vec<String> = r
            .iter()
            .zip(&widths)
            .map(|(c, w)| format!("{c}{}", " ".repeat(w - visible_len(c))))
            .collect();
        let line = line.join("  ").trim_end().to_string();
        println!("{}", if n == 0 { color(DIM, &line) } else { line });
    }
}

/// How wide `s` looks in a terminal, leaving out colour codes.
fn visible_len(s: &str) -> usize {
    let mut n = 0;
    let mut in_escape = false;
    for c in s.chars() {
        match (in_escape, c) {
            (false, '\x1b') => in_escape = true,
            (true, 'm') => in_escape = false,
            (true, _) => {}
            (false, _) => n += 1,
        }
    }
    n
}

/// Print `value` as pretty JSON on stdout.
pub fn json(value: &impl serde::Serialize) -> anyhow::Result<()> {
    println!("{}", serde_json::to_string_pretty(value)?);
    Ok(())
}

#[cfg(test)]
mod tests {
    #[test]
    fn colour_codes_take_no_width() {
        assert_eq!(super::visible_len("www \x1b[2m(managed)\x1b[0m"), 13);
        assert_eq!(super::visible_len("plain"), 5);
    }
}
