//! The Shadows panel (SketchUp's): a switch, a time, a date, two sliders and where on the earth
//! the drawing stands.
//!
//! The arithmetic is all in [`woodsketch_doc::sun`] and the fitting of the shadow map in
//! [`woodsketch_view::shadow`]; this is the arrangement and nothing else, as Entity Info is.
//!
//! **Where on the earth is in this panel**, which SketchUp keeps in Model Info > Geo-location.
//! The latitude is what decides how high the sun ever gets, so hiding it in another window
//! leaves somebody dragging the time slider and wondering why a midsummer noon in their drawing
//! is nothing like a midsummer noon out of their window. There is no map here, and no address
//! lookup: a map would want a tile server, a network call and somebody's location sent to it,
//! for two numbers that can be typed.

use woodsketch_doc::Document;
use woodsketch_doc::sun::{Position, Shadows, When, days_in, position};
use woodsketch_i18n::t;

/// The months, for the date picker. Written out rather than built from a number so the i18n
/// guard can find every key: see `crates/i18n`'s rule about `t!` taking literals.
fn month_name(month: u8) -> String {
    match month {
        1 => t!("month-january"),
        2 => t!("month-february"),
        3 => t!("month-march"),
        4 => t!("month-april"),
        5 => t!("month-may"),
        6 => t!("month-june"),
        7 => t!("month-july"),
        8 => t!("month-august"),
        9 => t!("month-september"),
        10 => t!("month-october"),
        11 => t!("month-november"),
        _ => t!("month-december"),
    }
}

/// The time of day as a clock reads it. Not `units::written`: this is a time, not a length, and
/// no unit of the drawing applies to it -- the same reason a count of dowels is not a length
/// (`units::parse_count`).
fn clock(when: When) -> String {
    let (hour, suffix) = match when.hour {
        0 => (12, t!("shadows-am")),
        h if h < 12 => (h, t!("shadows-am")),
        12 => (12, t!("shadows-pm")),
        h => (h - 12, t!("shadows-pm")),
    };
    t!("shadows-clock", "hour" => hour, "minute" => format!("{:02}", when.minute), "half" => suffix)
}

/// Where the sun stands, said in words, so the sliders have something to be read against: a
/// shadow nobody can see (the sun is down, or the drawing is edge-on to it) otherwise looks
/// like the panel not working.
fn standing(shadows: Shadows) -> String {
    let Position { azimuth, elevation } = position(shadows.place, shadows.when);
    if elevation <= 0.0 {
        return t!("shadows-sun-is-down");
    }
    let compass = match azimuth.rem_euclid(360.0) {
        a if a < 22.5 || a >= 337.5 => t!("compass-north"),
        a if a < 67.5 => t!("compass-north-east"),
        a if a < 112.5 => t!("compass-east"),
        a if a < 157.5 => t!("compass-south-east"),
        a if a < 202.5 => t!("compass-south"),
        a if a < 247.5 => t!("compass-south-west"),
        a if a < 292.5 => t!("compass-west"),
        _ => t!("compass-north-west"),
    };
    t!("shadows-sun-stands", "compass" => compass, "degrees" => format!("{elevation:.0}"))
}

pub fn show(ui: &mut egui::Ui, doc: &mut Document) {
    let before = doc.shadows();
    let mut shadows = before;

    ui.checkbox(&mut shadows.shown, t!("shadows-show"));
    ui.add_enabled_ui(!shadows.shown, |ui| {
        // Switching shadows on switches this on with it, so while shadows are on it is both
        // true and not something to argue with: disabled rather than hidden, so nobody goes
        // looking for the setting they remember being here.
        let mut shading = shadows.shading || shadows.shown;
        if ui.checkbox(&mut shading, t!("shadows-use-sun")).on_hover_text(t!("shadows-use-sun-hint")).changed() {
            shadows.shading = shading;
        }
    });

    ui.separator();
    ui.add_enabled_ui(shadows.shown || shadows.shading, |ui| {
        egui::Grid::new("shadows-when").num_columns(2).spacing([8.0, 4.0]).show(ui, |ui| {
            ui.label(t!("shadows-time"));
            let mut minutes = shadows.when.minutes();
            // Five-minute steps: a shadow does not visibly move in one minute, and a slider
            // across a whole day that stops at every minute is a slider nobody can land on a
            // round number with.
            if ui.add(egui::Slider::new(&mut minutes, 0.0..=1439.0).step_by(5.0).show_value(false).text(clock(shadows.when))).changed() {
                #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
                {
                    shadows.when.hour = (minutes / 60.0) as u8;
                    shadows.when.minute = (minutes % 60.0) as u8;
                }
            }
            ui.end_row();

            ui.label(t!("shadows-date"));
            ui.horizontal(|ui| {
                egui::ComboBox::from_id_salt("shadows-month")
                    .selected_text(month_name(shadows.when.month))
                    .width(110.0)
                    .show_ui(ui, |ui| {
                        for month in 1..=12 {
                            ui.selectable_value(&mut shadows.when.month, month, month_name(month));
                        }
                    })
                    .response
                    .accessible_name(t!("shadows-month"));
                // Clamped first, so stepping from the 31st into February lands on the 28th
                // rather than leaving the slider past its own end.
                shadows.when = shadows.when.sane();
                ui.add(egui::DragValue::new(&mut shadows.when.day).range(1..=days_in(shadows.when.month)).speed(0.2)).accessible_name(t!("shadows-day"));
            });
            ui.end_row();
        });

        ui.add_space(2.0);
        ui.weak(standing(shadows));
        ui.add_space(2.0);
        ui.separator();

        egui::Grid::new("shadows-strength").num_columns(2).spacing([8.0, 4.0]).show(ui, |ui| {
            ui.label(t!("shadows-light"));
            ui.add(egui::Slider::new(&mut shadows.light, 0..=100).show_value(false));
            ui.end_row();
            ui.label(t!("shadows-dark"));
            ui.add(egui::Slider::new(&mut shadows.dark, 0..=100).show_value(false));
            ui.end_row();
        });

        ui.add_enabled_ui(shadows.shown, |ui| {
            ui.horizontal(|ui| {
                ui.checkbox(&mut shadows.on_faces, t!("shadows-on-faces")).on_hover_text(t!("shadows-on-faces-hint"));
                ui.checkbox(&mut shadows.on_ground, t!("shadows-on-ground"));
            });
        });

        ui.separator();
        egui::CollapsingHeader::new(t!("shadows-where")).id_salt("Shadows place").show(ui, |ui| {
            egui::Grid::new("shadows-place").num_columns(2).spacing([8.0, 4.0]).show(ui, |ui| {
                let named_0 = ui.label(t!("shadows-latitude"));
                ui.add(egui::DragValue::new(&mut shadows.place.latitude).range(-90.0..=90.0).speed(0.25).suffix("\u{b0}")).labelled_by(named_0.id);
                ui.end_row();
                let named_1 = ui.label(t!("shadows-longitude"));
                ui.add(egui::DragValue::new(&mut shadows.place.longitude).range(-180.0..=180.0).speed(0.25).suffix("\u{b0}")).labelled_by(named_1.id);
                ui.end_row();
                let named_2 = ui.label(t!("shadows-zone"));
                ui.add(egui::DragValue::new(&mut shadows.place.zone).range(-12.0..=14.0).speed(0.1)).labelled_by(named_2.id);
                ui.end_row();
            });
            ui.weak(t!("shadows-where-hint"));
        });
    });

    let shadows = Shadows { place: shadows.place.sane(), when: shadows.when.sane(), ..shadows };
    if shadows != before {
        // Not an edit: see `Document::set_shadows`. Dragging the time slider leaves no undo step
        // and no `*` in the title.
        doc.set_shadows(shadows);
    }
}
