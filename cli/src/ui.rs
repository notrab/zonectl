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

/// Print rows as aligned columns; the first row is a dimmed header.
pub fn table(rows: &[Vec<String>]) {
    let widths: Vec<usize> = (0..rows.first().map_or(0, Vec::len))
        .map(|i| rows.iter().map(|r| r[i].chars().count()).max().unwrap_or(0))
        .collect();
    for (n, r) in rows.iter().enumerate() {
        let line: Vec<String> = r
            .iter()
            .zip(&widths)
            .map(|(c, w)| format!("{c:<w$}"))
            .collect();
        let line = line.join("  ").trim_end().to_string();
        println!("{}", if n == 0 { color("2", &line) } else { line });
    }
}
