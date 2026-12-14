//! What's new in the latest version, and the button that installs it.
use crate::app::App;
use crate::kit::{self, Kind};
use crate::update::{CURRENT, Phase, RELEASES};
use eframe::egui::{self, RichText, Ui};
use egui_phosphor::regular as ic;

pub fn update(app: &mut App, ui: &mut Ui) {
    let pal = app.pal.clone();
    let st = app.update.updater.state();
    let Some(r) = st.release else {
        app.update.open = false;
        return;
    };
    let unsaved = app.env_unsaved();
    let sub = format!("You have {CURRENT}. The new version is a {:.0} MB download.", r.size as f64 / 1e6);
    let (mut later, mut go) = (false, false);
    kit::page_header(ui, &pal, &format!("Tern {} is out", r.version), &sub, |ui| match st.phase {
        Phase::Installing(p) => {
            ui.label(RichText::new(format!("Downloading {p}%")).color(pal.sub()));
            ui.add(egui::Spinner::new().size(16.0).color(pal.accent));
        }
        ref phase => {
            let label = if *phase == Phase::Ready { "Restart Tern" } else { "Install and restart" };
            ui.add_enabled_ui(!unsaved, |ui| go = kit::button(ui, &pal, Kind::Primary, Some(ic::ARROW_CLOCKWISE), label).clicked());
            later = kit::button(ui, &pal, Kind::Secondary, None, "Later").clicked();
        }
    });
    if unsaved {
        ui.label(RichText::new(format!("{}  Save or discard your changes on the Envs page first. Restarting would lose them.", ic::WARNING)).color(pal.get("yellow")));
        ui.add_space(12.0);
    }
    if let Some(e) = &st.error {
        ui.add(egui::Label::new(RichText::new(format!("{}  {e}", ic::WARNING)).color(pal.err())).wrap());
        ui.add_space(12.0);
    }
    kit::group(
        ui,
        &pal,
        "What's new",
        "",
        |ui| {
            if kit::button(ui, &pal, Kind::Ghost, Some(ic::ARROW_SQUARE_OUT), "See on GitHub").clicked() {
                let _ = open::that(format!("{RELEASES}/tag/v{}", r.version));
            }
        },
        |ui| {
            ui.add_space(12.0);
            for (heading, text) in notes(&r.notes) {
                let t = RichText::new(text).color(if heading { pal.text() } else { pal.sub() });
                ui.add_space(if heading { 8.0 } else { 0.0 });
                ui.add(egui::Label::new(if heading { t.family(egui::FontFamily::Name("semibold".into())) } else { t }).wrap());
            }
            if r.notes.trim().is_empty() {
                ui.label(RichText::new("This release has no notes.").color(pal.sub()));
            }
            ui.add_space(12.0);
        },
    );
    if go && st.phase == Phase::Ready {
        app.restart_into_update(ui.ctx());
    } else if go {
        app.install_update(ui.ctx());
    }
    if later {
        app.close_overlay();
    }
}

/// Release notes as (is a heading, plain text) lines. They're written in Markdown.
fn notes(md: &str) -> Vec<(bool, String)> {
    md.lines()
        .map(str::trim)
        .filter(|l| !l.is_empty())
        .map(|l| {
            let heading = l.starts_with('#') || l.starts_with("**") && l.ends_with("**");
            let bullet = l.strip_prefix("- ").or_else(|| l.strip_prefix("* "));
            let text = bullet.unwrap_or(l.trim_start_matches('#').trim_start()).replace("**", "").replace('`', "");
            (heading, if bullet.is_some() { format!("•  {text}") } else { text })
        })
        .collect()
}

#[cfg(test)]
mod tests {
    #[test]
    fn notes_lose_their_markdown() {
        let want = [(true, "New look"), (false, "•  Press Ctrl B"), (true, "Fixes"), (false, "Full Changelog: x")];
        let got = super::notes("**New look**\r\n- Press `Ctrl B`\r\n\r\n## Fixes\n**Full Changelog**: x");
        assert_eq!(got, want.map(|(h, t)| (h, t.to_string())));
    }
}
