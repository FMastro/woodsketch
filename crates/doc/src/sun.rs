//! Where the sun stands, and the shadows it throws (SketchUp's Shadows panel).
//!
//! This is the arithmetic alone: a date, a time and a place on the earth go in, and the direction
//! the sunlight travels comes out. Nothing here knows about a GPU, a panel or a drawing, which is
//! what lets the whole of it be checked against numbers anybody can look up -- the sun's height at
//! noon on a solstice is a fact about the earth's tilt, not about this program.
//!
//! **North is world green (+Y), whatever the drawing's own axes say.** The drawing's axes
//! ([`crate::axes`]) are how a part is marked out, and a part built at an angle is worked on
//! square by moving them; the sun is where it is regardless. So moving the axes turns the piece
//! on the bench, not the earth, and a shadow stays where the time of day puts it.
//!
//! **The year is fixed** ([`YEAR`]). SketchUp's panel asks for a date and a time and no year, and
//! the sun's position on a given date moves by under a quarter of a degree across the years of a
//! leap cycle -- less than the width of the sun itself, and far less than anything a shadow in a
//! drawing would show. A year in the panel would be a control nobody could see the effect of.
//!
//! Refraction is left out for the same reason. It lifts the sun by about half a degree at the
//! horizon and by almost nothing above it, and a shadow thrown by a sun half a degree up already
//! runs to the edge of the drawing.
//!
//! The algorithm is the one NOAA publishes for its solar position calculator, which is Meeus's
//! *Astronomical Algorithms* reduced to the accuracy a sundial needs: a minute of arc or so,
//! against the thousandths of a degree a telescope would want.

use glam::DVec3;
use serde::{Deserialize, Serialize};

/// The year every date is read in. See the note at the top of this file.
pub const YEAR: i32 = 2025;

/// Where on the earth the drawing stands.
///
/// SketchUp keeps this in Model Info > Geo-location, away from the Shadows panel that uses it.
/// Here it is in the panel itself (`docs/BACKLOG.md`): a woodworker setting the sun on a window
/// seat wants the latitude in front of them while they drag the time, and there is no second
/// place in this program that a map pin would be used for.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Place {
    /// Degrees north of the equator, negative south.
    pub latitude: f64,
    /// Degrees east of Greenwich, negative west.
    pub longitude: f64,
    /// Hours ahead of UTC, so New York in winter is -5.0. Half-hour zones are why this is not an
    /// integer.
    pub zone: f64,
}

impl Default for Place {
    /// A starting point in the middle of the northern United States, meant to be changed. There
    /// is no honest default here: the sun is wherever the person reading the drawing is, and a
    /// program that guesses puts a shadow in the wrong place without saying so. The panel shows
    /// the latitude for that reason, rather than hiding it behind a map.
    fn default() -> Self {
        Self { latitude: 40.0, longitude: -105.0, zone: -7.0 }
    }
}

impl Place {
    /// Clamped to the earth: latitude to the poles, longitude to a half turn either way, and the
    /// zone to the range real zones use. A typed box reaches this, and a latitude of 400 would
    /// otherwise come back as a sun nowhere.
    #[must_use]
    pub fn sane(self) -> Self {
        Self { latitude: self.latitude.clamp(-90.0, 90.0), longitude: self.longitude.clamp(-180.0, 180.0), zone: self.zone.clamp(-12.0, 14.0) }
    }
}

/// A date and a time of day on the clock, in the place's own zone.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct When {
    /// 1 to 12.
    pub month: u8,
    /// 1 to 31, clamped to the month's own length by [`When::sane`].
    pub day: u8,
    /// 0 to 23.
    pub hour: u8,
    /// 0 to 59.
    pub minute: u8,
}

impl Default for When {
    /// Mid-afternoon in high summer, which is SketchUp's own starting point and the one that
    /// shows a piece at its best: the sun is high enough to light the top and low enough to
    /// throw a shadow that says which way is up.
    fn default() -> Self {
        Self { month: 6, day: 21, hour: 15, minute: 0 }
    }
}

/// Days in a month of [`YEAR`].
#[must_use]
pub fn days_in(month: u8) -> u8 {
    match month {
        1 | 3 | 5 | 7 | 8 | 10 | 12 => 31,
        4 | 6 | 9 | 11 => 30,
        2 if YEAR % 4 == 0 && (YEAR % 100 != 0 || YEAR % 400 == 0) => 29,
        2 => 28,
        _ => 31,
    }
}

impl When {
    /// Clamped to a date that exists, so dragging the day slider across the end of February
    /// lands on the 28th rather than on a day the arithmetic would read as early March.
    #[must_use]
    pub fn sane(self) -> Self {
        let month = self.month.clamp(1, 12);
        Self { month, day: self.day.clamp(1, days_in(month)), hour: self.hour.min(23), minute: self.minute.min(59) }
    }

    /// Minutes since midnight on the clock.
    #[must_use]
    pub fn minutes(self) -> f64 {
        f64::from(self.hour) * 60.0 + f64::from(self.minute)
    }
}

/// Where the sun is in the sky, in degrees.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Position {
    /// Clockwise from north: 90 is due east, 180 due south.
    pub azimuth: f64,
    /// Above the horizon. Negative when the sun has set.
    pub elevation: f64,
}

/// The Julian day at midnight UT on a date of [`YEAR`], by the usual calendar arithmetic.
fn julian_day(month: u8, day: u8) -> f64 {
    let (y, m) = if month <= 2 { (YEAR - 1, i32::from(month) + 12) } else { (YEAR, i32::from(month)) };
    let a = (f64::from(y) / 100.0).floor();
    let b = 2.0 - a + (a / 4.0).floor();
    (365.25 * (f64::from(y) + 4716.0)).floor() + (30.6001 * (f64::from(m) + 1.0)).floor() + f64::from(day) + b - 1524.5
}

/// Julian centuries since J2000, the clock every term below is written against.
fn century(month: u8, day: u8, minutes_ut: f64) -> f64 {
    (julian_day(month, day) + minutes_ut / 1440.0 - 2_451_545.0) / 36525.0
}

/// The sun's geometric mean longitude, degrees.
fn mean_longitude(t: f64) -> f64 {
    (280.466_46 + t * (36_000.769_83 + t * 0.000_303_2)).rem_euclid(360.0)
}

/// The sun's geometric mean anomaly, degrees.
fn mean_anomaly(t: f64) -> f64 {
    357.529_11 + t * (35_999.050_29 - 0.000_153_7 * t)
}

/// The earth's orbital eccentricity.
fn eccentricity(t: f64) -> f64 {
    0.016_708_634 - t * (0.000_042_037 + 0.000_000_126_7 * t)
}

/// The tilt of the earth's axis, corrected for nutation, degrees.
fn obliquity(t: f64) -> f64 {
    let mean = 23.0 + (26.0 + (21.448 - t * (46.815 + t * (0.000_59 - t * 0.001_813))) / 60.0) / 60.0;
    mean + 0.002_56 * (125.04 - 1934.136 * t).to_radians().cos()
}

/// The sun's apparent longitude along the ecliptic, degrees.
fn apparent_longitude(t: f64) -> f64 {
    let m = mean_anomaly(t).to_radians();
    let center = m.sin() * (1.914_602 - t * (0.004_817 + 0.000_014 * t)) + (2.0 * m).sin() * (0.019_993 - 0.000_101 * t) + (3.0 * m).sin() * 0.000_289;
    mean_longitude(t) + center - 0.005_69 - 0.004_78 * (125.04 - 1934.136 * t).to_radians().sin()
}

/// How far north of the equator the sun stands, degrees. This is what makes a summer shadow
/// short and a winter one long, and it runs between the tilt of the earth's axis either way.
#[must_use]
pub fn declination(month: u8, day: u8) -> f64 {
    let t = century(month, day, 12.0 * 60.0);
    (obliquity(t).to_radians().sin() * apparent_longitude(t).to_radians().sin()).asin().to_degrees()
}

/// How far ahead of the clock the sun runs, in minutes: positive where a sundial reads later
/// than a watch. It swings by about a quarter of an hour either way across the year, from the
/// earth's tilt and from its orbit not being a circle, and it is why noon on the clock is not
/// noon in the sky.
#[must_use]
pub fn equation_of_time(month: u8, day: u8) -> f64 {
    let t = century(month, day, 12.0 * 60.0);
    let l0 = mean_longitude(t).to_radians();
    let m = mean_anomaly(t).to_radians();
    let e = eccentricity(t);
    let y = (obliquity(t).to_radians() / 2.0).tan().powi(2);
    let minutes =
        y * (2.0 * l0).sin() - 2.0 * e * m.sin() + 4.0 * e * y * m.sin() * (2.0 * l0).cos() - 0.5 * y * y * (4.0 * l0).sin() - 1.25 * e * e * (2.0 * m).sin();
    4.0 * minutes.to_degrees()
}

/// Where the sun stands, seen from `place` at `when`.
#[must_use]
pub fn position(place: Place, when: When) -> Position {
    let place = place.sane();
    let when = when.sane();
    let t = century(when.month, when.day, when.minutes() - place.zone * 60.0);
    let decl = (obliquity(t).to_radians().sin() * apparent_longitude(t).to_radians().sin()).asin();
    let lat = place.latitude.to_radians();

    // The clock says one thing and the sky another: the equation of time and the distance from
    // the zone's own meridian are both minutes of difference between them.
    let solar = (when.minutes() + equation_of_time(when.month, when.day) + 4.0 * place.longitude - 60.0 * place.zone).rem_euclid(1440.0);
    let hour_angle = (solar / 4.0 - 180.0).to_radians();

    let zenith = (lat.sin() * decl.sin() + lat.cos() * decl.cos() * hour_angle.cos()).clamp(-1.0, 1.0).acos();
    let elevation = 90.0 - zenith.to_degrees();

    // Straight overhead or at a pole there is no direction for the sun to be in; due south is as
    // good an answer as any, and the elevation is what a shadow is drawn from.
    let across = lat.cos() * zenith.sin();
    let azimuth = if across.abs() < 1e-9 {
        180.0
    } else {
        let a = ((lat.sin() * zenith.cos() - decl.sin()) / across).clamp(-1.0, 1.0).acos().to_degrees();
        if hour_angle > 0.0 { (a + 180.0).rem_euclid(360.0) } else { (540.0 - a).rem_euclid(360.0) }
    };
    Position { azimuth, elevation }
}

/// Which way the sunlight travels, in the drawing's own world: Z up, green (+Y) north, red (+X)
/// east. `None` once the sun is down, which is the one answer a shadow cannot be drawn from.
///
/// The vector points *from* the sun, so it is the direction a ray of light goes and the
/// direction a shadow is cast in.
#[must_use]
pub fn direction(place: Place, when: When) -> Option<DVec3> {
    let Position { azimuth, elevation } = position(place, when);
    if elevation <= 0.0 {
        return None;
    }
    let (az, el) = (azimuth.to_radians(), elevation.to_radians());
    let toward = DVec3::new(el.cos() * az.sin(), el.cos() * az.cos(), el.sin());
    Some(-toward)
}

/// How the drawing is lit and how dark its shadows are (SketchUp's Shadows panel).
///
/// Saved with the drawing. The time of day a piece is drawn in is part of designing it -- the
/// whole reason to put the sun on a window seat is to see where the light falls at four o'clock
/// in December -- so a drawing opens where it was left, as it does with its camera and its units.
/// That is the opposite of View > Hidden Objects, which is a way of looking while you work.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Shadows {
    /// Shadows drawn at all.
    pub shown: bool,
    /// The sun lights the model even with shadows off (SketchUp's "Use sun for shading"), so a
    /// piece can be shaded by where the sun is without the cost or the clutter of the shadows.
    ///
    /// **Off to start with, where SketchUp has it on.** On by default it would change how every
    /// drawing made before this version looks, the moment the version arrived and without anyone
    /// asking: the shaded side of every piece would move. Switching shadows on switches this on
    /// with it, since a shadow thrown across flat headlight shading reads as a stain rather than
    /// as a shadow, so nobody has to find this to get what they came for.
    pub shading: bool,
    /// Faces take the shadows of other faces.
    pub on_faces: bool,
    /// The ground under the drawing takes them.
    pub on_ground: bool,
    /// How bright the lit side is, 0 to 100.
    pub light: u8,
    /// How dark the shadowed side is, 0 to 100: higher is darker.
    pub dark: u8,
    pub place: Place,
    pub when: When,
}

impl Default for Shadows {
    fn default() -> Self {
        Self {
            shown: false,
            shading: false,
            on_faces: true,
            on_ground: true,
            light: Self::LIGHT,
            dark: Self::DARK,
            place: Place::default(),
            when: When::default(),
        }
    }
}

impl Shadows {
    /// SketchUp's own starting points for the two sliders.
    pub const LIGHT: u8 = 80;
    pub const DARK: u8 = 45;

    /// How much of the plain face colour survives in shadow, 0 to 1. The darkest the slider goes
    /// is deliberately not black: a shadow in a drawing is there to say which way a face turns,
    /// and a face nobody can read the colour of has stopped saying anything.
    #[must_use]
    pub fn in_shadow(self) -> f32 {
        1.0 - 0.75 * f32::from(self.dark.min(100)) / 100.0
    }

    /// How brightly a face square to the sun is lit, as a multiplier on its colour. Over 1 at the
    /// top of the slider, so the lit side of a piece can read brighter than the flat shading it
    /// replaces rather than only less dark than the shadow.
    #[must_use]
    pub fn in_light(self) -> f32 {
        0.75 + 0.5 * f32::from(self.light.min(100)) / 100.0
    }

    /// Which way the light travels, or `None` with the sun down or shadows off altogether.
    #[must_use]
    pub fn sunlight(self) -> Option<DVec3> {
        (self.shown || self.shading).then(|| direction(self.place, self.when)).flatten()
    }

    /// Whether anything is actually casting a shadow: the switch, a sun in the sky, and
    /// somewhere for the shadow to land.
    #[must_use]
    pub fn casting(self) -> bool {
        self.shown && (self.on_faces || self.on_ground) && direction(self.place, self.when).is_some()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The sun's height at noon on a solstice is the earth's tilt, and nothing else: at 40 north
    /// midsummer noon puts it 90 - 40 + 23.44 degrees up, and midwinter noon 90 - 40 - 23.44.
    /// Those are the two numbers a shadow in a drawing lives between, so they are worth asserting
    /// as numbers rather than as "about right".
    #[test]
    fn the_solstice_sun_stands_at_the_earths_tilt() {
        let place = Place { latitude: 40.0, longitude: 0.0, zone: 0.0 };
        let noon = |month, day| {
            // Clock noon is not solar noon; back out the equation of time to stand under the sun.
            let eq = equation_of_time(month, day);
            let minutes = 720.0 - eq;
            #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
            position(place, When { month, day, hour: (minutes / 60.0) as u8, minute: (minutes % 60.0).round() as u8 })
        };
        let summer = noon(6, 21);
        let winter = noon(12, 21);
        assert!((summer.elevation - 73.44).abs() < 0.2, "midsummer noon at 40N: {summer:?}");
        assert!((winter.elevation - 26.56).abs() < 0.2, "midwinter noon at 40N: {winter:?}");
        // Due south both times, the sun never reaching north of 40 north.
        assert!((summer.azimuth - 180.0).abs() < 1.0, "{summer:?}");
        assert!((winter.azimuth - 180.0).abs() < 1.0, "{winter:?}");
    }

    /// At the equinox the sun crosses the equator, so it rises due east, sets due west, and
    /// stands overhead at noon on the equator itself.
    #[test]
    fn the_equinox_sun_crosses_the_equator() {
        assert!(declination(3, 20).abs() < 0.5, "March equinox: {}", declination(3, 20));
        assert!(declination(9, 22).abs() < 0.5, "September equinox: {}", declination(9, 22));

        let equator = Place { latitude: 0.0, longitude: 0.0, zone: 0.0 };
        let eq = equation_of_time(3, 20);
        #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
        let noon = When { month: 3, day: 20, hour: ((720.0 - eq) / 60.0) as u8, minute: ((720.0 - eq) % 60.0).round() as u8 };
        assert!(position(equator, noon).elevation > 89.0, "{:?}", position(equator, noon));
    }

    /// The solstices are the far ends of the sun's travel north and south, and the tilt of the
    /// earth's axis is how far that is.
    #[test]
    fn the_declination_runs_between_the_tropics() {
        assert!((declination(6, 21) - 23.44).abs() < 0.1, "{}", declination(6, 21));
        assert!((declination(12, 21) + 23.44).abs() < 0.1, "{}", declination(12, 21));
        for month in 1..=12 {
            let d = declination(month, 15);
            assert!(d.abs() <= 23.5, "month {month} puts the sun at {d}");
        }
    }

    /// The equation of time swings about a quarter of an hour either way across the year, and
    /// both ends are dates anybody can look up: the sundial runs furthest ahead in early
    /// November and furthest behind in mid February.
    #[test]
    fn the_sundial_runs_ahead_in_november_and_behind_in_february() {
        let november = equation_of_time(11, 3);
        let february = equation_of_time(2, 11);
        assert!((november - 16.4).abs() < 0.5, "3 November: {november}");
        assert!((february + 14.2).abs() < 0.5, "11 February: {february}");
        // It passes through zero four times a year; mid April is one of them.
        assert!(equation_of_time(4, 15).abs() < 1.0, "15 April: {}", equation_of_time(4, 15));
    }

    /// Morning in the east, afternoon in the west, in the northern hemisphere and the southern
    /// alike. This is the one that would catch the azimuth coming out mirrored, which no test of
    /// the elevation could see.
    #[test]
    fn the_sun_comes_up_in_the_east_and_goes_down_in_the_west() {
        for latitude in [-35.0, -10.0, 10.0, 51.5] {
            let place = Place { latitude, longitude: 0.0, zone: 0.0 };
            let morning = position(place, When { month: 3, day: 20, hour: 9, minute: 0 });
            let evening = position(place, When { month: 3, day: 20, hour: 15, minute: 0 });
            assert!(morning.azimuth < 180.0, "at {latitude} the 9am sun is at {}", morning.azimuth);
            assert!(evening.azimuth > 180.0, "at {latitude} the 3pm sun is at {}", evening.azimuth);
        }
    }

    /// Which way the light actually travels, which is what the renderer asks for: a sun in the
    /// south east is light heading north west and downward.
    #[test]
    fn the_light_travels_away_from_the_sun() {
        let place = Place { latitude: 40.0, longitude: 0.0, zone: 0.0 };
        let light = direction(place, When { month: 6, day: 21, hour: 9, minute: 0 }).expect("the sun is up at 9am in June");
        assert!(light.z < 0.0, "sunlight goes downward: {light}");
        // The sun is in the south east, so the light runs north and west.
        assert!(light.x < 0.0, "away from an eastern sun: {light}");
        assert!(light.y > 0.0, "away from a southern sun: {light}");
        assert!((light.length() - 1.0).abs() < 1e-9, "a direction, not a distance: {light}");
    }

    /// Midnight has no sunlight to give, which is what stops a shadow being drawn from a sun
    /// under the floor.
    #[test]
    fn there_is_no_sunlight_at_night() {
        let place = Place { latitude: 40.0, longitude: 0.0, zone: 0.0 };
        assert!(direction(place, When { month: 6, day: 21, hour: 1, minute: 0 }).is_none());
        assert!(position(place, When { month: 12, day: 21, hour: 23, minute: 30 }).elevation < 0.0);
    }

    /// Polar winter: above the arctic circle in December the sun never comes up at all, so there
    /// is never anything to cast a shadow with.
    #[test]
    fn the_sun_does_not_rise_inside_the_arctic_circle_in_december() {
        let place = Place { latitude: 78.0, longitude: 15.0, zone: 1.0 };
        for hour in 0..24 {
            let when = When { month: 12, day: 21, hour, minute: 0 };
            assert!(direction(place, when).is_none(), "the sun is up at {hour}:00 at 78N in December: {:?}", position(place, when));
        }
        // And in June it never goes down.
        for hour in 0..24 {
            let when = When { month: 6, day: 21, hour, minute: 0 };
            assert!(direction(place, when).is_some(), "the sun has set at {hour}:00 at 78N in June");
        }
    }

    /// A time zone is minutes of difference and nothing else: at the same clock time, fifteen
    /// degrees of longitude further east in a zone an hour further east stands under the same
    /// sun. Not quite the *same* instant, though -- it is an hour earlier in UT -- so what is
    /// left after the hour angle cancels is the sun's own crawl along the ecliptic in that hour,
    /// a hundredth of a degree. The loose tolerance is that crawl, not slack in the arithmetic:
    /// a zone handled as a whole hour of hour angle would be out by fifteen degrees, not by a
    /// hundredth.
    #[test]
    fn a_zone_and_its_meridian_cancel_out() {
        let here = position(Place { latitude: 45.0, longitude: 0.0, zone: 0.0 }, When { month: 5, day: 10, hour: 14, minute: 0 });
        let east = position(Place { latitude: 45.0, longitude: 15.0, zone: 1.0 }, When { month: 5, day: 10, hour: 14, minute: 0 });
        assert!((here.elevation - east.elevation).abs() < 0.05, "{here:?} vs {east:?}");
        assert!((here.azimuth - east.azimuth).abs() < 0.05, "{here:?} vs {east:?}");

        // And an hour of the clock really is fifteen degrees of hour angle, which is the thing
        // the tolerance above could otherwise be hiding.
        let later = position(Place { latitude: 45.0, longitude: 0.0, zone: 0.0 }, When { month: 5, day: 10, hour: 15, minute: 0 });
        assert!((later.azimuth - here.azimuth) > 10.0, "an hour should swing the sun west: {here:?} then {later:?}");
    }

    /// A date that doesn't exist is pulled onto one that does, rather than read as the next
    /// month: dragging the day slider over the end of February lands on the 28th.
    #[test]
    fn a_day_past_the_end_of_the_month_is_the_last_of_it() {
        assert_eq!(When { month: 2, day: 31, hour: 9, minute: 0 }.sane().day, 28);
        assert_eq!(When { month: 4, day: 31, hour: 9, minute: 0 }.sane().day, 30);
        assert_eq!(When { month: 13, day: 1, hour: 99, minute: 99 }.sane(), When { month: 12, day: 1, hour: 23, minute: 59 });
        assert_eq!(days_in(2), 28, "2025 is not a leap year");
    }

    /// The sliders run between answers that are both still readable: a face in shadow keeps some
    /// of its colour at the darkest setting, and a lit face is brighter than a flat one at the
    /// brightest.
    #[test]
    fn the_sliders_stay_inside_what_can_be_read() {
        let dark = Shadows { dark: 100, ..Shadows::default() };
        assert!((dark.in_shadow() - 0.25).abs() < 1e-6, "{}", dark.in_shadow());
        let pale = Shadows { dark: 0, ..Shadows::default() };
        assert!((pale.in_shadow() - 1.0).abs() < 1e-6, "{}", pale.in_shadow());
        assert!(Shadows { light: 100, ..Shadows::default() }.in_light() > 1.0);
        assert!(Shadows { light: 0, ..Shadows::default() }.in_light() < 1.0);
        // Out-of-range values from a hand-edited file stay inside the same answers.
        assert!((Shadows { dark: 200, ..Shadows::default() }.in_shadow() - 0.25).abs() < 1e-6);
    }

    /// Nothing casts a shadow with the switch off, with the sun down, or with nothing for the
    /// shadow to land on -- and the sun still shades the piece with shadows off, which is what
    /// "Use sun for shading" is for.
    #[test]
    fn what_counts_as_casting_a_shadow() {
        let noon = When { month: 6, day: 21, hour: 12, minute: 0 };
        let night = When { month: 6, day: 21, hour: 1, minute: 0 };
        let on = Shadows { shown: true, when: noon, ..Shadows::default() };
        assert!(on.casting());
        assert!(!Shadows { shown: false, ..on }.casting());
        assert!(!Shadows { when: night, ..on }.casting());
        assert!(!Shadows { on_faces: false, on_ground: false, ..on }.casting());

        let shading_only = Shadows { shown: false, shading: true, when: noon, ..Shadows::default() };
        assert!(!shading_only.casting());
        assert!(shading_only.sunlight().is_some(), "the sun still lights the piece with shadows off");
        assert!(Shadows { shading: false, ..shading_only }.sunlight().is_none());
    }

    /// **A drawing nobody has shown the Shadows panel to is lit by nothing**, so it is drawn
    /// exactly as this program drew it before there was a sun in it. That is the whole of the
    /// compatibility promise here, and it is one line: no sunlight means the renderer falls back
    /// to the flat headlight shading, which is what every drawing already had.
    #[test]
    fn a_drawing_that_has_never_seen_the_panel_asks_for_no_sun() {
        let untouched = Shadows::default();
        assert!(untouched.sunlight().is_none(), "no sun at all");
        assert!(!untouched.casting());
        assert!(!untouched.shown && !untouched.shading);
        // Which stays true at every hour of every day, the switches being what decides it and
        // not where the sun happens to be standing.
        for month in 1..=12 {
            for hour in 0..24 {
                let when = When { month, day: 15, hour, minute: 0 };
                assert!(Shadows { when, ..untouched }.sunlight().is_none(), "month {month} at {hour}:00");
            }
        }
        // And switching shadows on is enough on its own: nobody has to find the shading box to
        // get a shadow that reads as one.
        assert!(Shadows { shown: true, when: When { month: 6, day: 21, hour: 12, minute: 0 }, ..untouched }.sunlight().is_some());
    }

    /// Settings a drawing was saved without come back as the defaults rather than stopping it
    /// opening, which is what `serde(default)` on every field buys.
    #[test]
    fn an_older_drawing_gets_the_default_sun() {
        let from_nothing: Shadows = serde_json::from_str("{}").expect("an empty object is every default");
        assert_eq!(from_nothing, Shadows::default());
        let part: Shadows = serde_json::from_str(r#"{"shown":true,"dark":90}"#).expect("some fields and not others");
        assert!(part.shown && part.dark == 90);
        assert_eq!(part.place, Place::default());
        assert_eq!(part.when, When::default());
        assert_eq!(part.light, Shadows::LIGHT);
    }
}
