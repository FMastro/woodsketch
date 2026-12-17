//! Parsing and formatting lengths the way SketchUp's Measurements box does. Lengths are inches.
//!
//! Accepted: `1.5`, `1.5"`, `1.5in`, `1 1/2`, `1-1/2"`, `3/4`, `3'`, `3ft`, `3'6"`, `3' 6 1/2"`,
//! `38mm`, `3.8cm`, `1.2m`, and a leading `-` to flip direction. A comma is a decimal point too
//! (`38,5`). Bare numbers are in the units chosen ([`set_units`]): inches, or millimeters;
//! lengths are shown in them too.
//!
//! [`Units::FeetInches`] is how a length is *written*, not what it is measured in: `123"` becomes
//! `10' 3"`, and a bare number typed is still inches. It is there because 123 is a number nobody
//! reads as ten feet without stopping to divide, and everything a shop buys comes in feet.

use std::cell::Cell;
use std::fmt;

use serde::{Deserialize, Serialize};

/// How lengths are shown, and what a bare number means.
// Lowercase: the `.woodsketch` header has written `"units": "inches"` since the first version,
// so the spelling is part of the file format.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Units {
    /// Fractional inches, to the nearest 1/16".
    #[default]
    Inches,
    /// Feet and inches, like `10' 3"`, which is SketchUp's Architectural format. Under a foot it
    /// is plain inches, so a 3/4" board still reads `3/4"` and not `0' 3/4"`, and a number typed
    /// without a unit is still inches, as it is there: the inch is what this measures in either
    /// way, and only how it is *written* changes. Spelled out rather than lowercased, since
    /// `feetinches` would be a poor thing to find in a file somebody opened in a text editor.
    #[serde(rename = "feet-inches")]
    FeetInches,
    /// Millimeters, to the nearest 0.1.
    Millimeters,
}

impl Units {
    pub const ALL: [Self; 3] = [Self::Inches, Self::FeetInches, Self::Millimeters];
    pub fn name(self) -> &'static str {
        match self {
            Self::Inches => "Inches",
            Self::FeetInches => "Feet and inches",
            Self::Millimeters => "Millimeters",
        }
    }
}

thread_local! {
    // Per thread: the app's (one window) thread sets it; tests running side by side don't share it.
    static UNITS: Cell<Units> = const { Cell::new(Units::Inches) };
}

/// Show lengths in `units`, and read bare numbers as them (on this thread).
pub fn set_units(units: Units) {
    UNITS.with(|u| u.set(units));
}

pub fn units() -> Units {
    UNITS.with(Cell::get)
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ParseLengthError(String);

impl fmt::Display for ParseLengthError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "Invalid length: \"{}\"", self.0)
    }
}

impl std::error::Error for ParseLengthError {}

/// Parse one length, in inches.
pub fn parse_length(input: &str) -> Result<f64, ParseLengthError> {
    let error = || ParseLengthError(input.trim().to_owned());
    let s = input.trim();
    // `~` is this module's own mark for a length that had to be rounded to be written
    // ([`written`]), and the app puts what it writes into boxes people then press a button over:
    // the Joinery panel's sizes, the Sizes panel, the kerf, a material's stock list. Refusing it
    // meant the app wrote something it would not read back, which in millimeters is almost every
    // suggested size -- 3/8" is `~ 9.5 mm` -- so those buttons stayed greyed out and a joint
    // could not be made at all (#43).
    let s = s.strip_prefix('~').map_or(s, str::trim_start);
    let (sign, s) = match s.strip_prefix('-') {
        Some(rest) => (-1.0, rest.trim_start()),
        None => (1.0, s.strip_prefix('+').unwrap_or(s).trim_start()),
    };
    let inches = if let Some((feet, rest)) = s.split_once('\'') {
        let rest = rest.trim();
        let rest = rest.strip_suffix('"').or_else(|| rest.strip_suffix("in")).unwrap_or(rest);
        let inches = if rest.trim().is_empty() { 0.0 } else { parse_number(rest).ok_or_else(error)? };
        parse_number(feet).ok_or_else(error)? * 12.0 + inches
    } else {
        // Longest suffixes first, so "mm" isn't read as "m".
        const UNITS: [(&str, f64); 6] = [("mm", 1.0 / 25.4), ("cm", 1.0 / 2.54), ("in", 1.0), ("ft", 12.0), ("\"", 1.0), ("m", 1.0 / 0.0254)];
        let (number, scale) = UNITS
            .iter()
            .find_map(|(suffix, scale)| Some((s.strip_suffix(suffix)?, *scale)))
            .unwrap_or((s, if units() == Units::Millimeters { 1.0 / 25.4 } else { 1.0 }));
        parse_number(number).ok_or_else(error)? * scale
    };
    Ok(sign * inches)
}

/// Parse a number of pieces: dowels, biscuits, pocket screws, dovetails.
///
/// A count is not a length, and the drawing's units have nothing to say about how many there are.
/// Reading one with [`parse_length`] meant a `2` in a millimeter drawing was two millimeters,
/// which rounded to no dowels at all and refused the joint (#43). A unit is refused rather than
/// stripped: `2 mm` is not a number of dowels, and a greyed-out button is better than a number
/// nobody meant.
pub fn parse_count(input: &str) -> Result<f64, ParseLengthError> {
    parse_number(input.trim()).ok_or_else(|| ParseLengthError(input.trim().to_owned()))
}

/// Parse a comma- or semicolon-separated list, like `1.5",3.5"`. Empty entries are `None`,
/// meaning "keep the current value" (`,3.5` changes only the second dimension).
///
/// A semicolon anywhere in the input says *that* is the separator, which leaves the comma free
/// to be a decimal point: `5,5';6'` and `5.5',6'` are the same two lengths. Without a semicolon
/// the comma separates, as it always has, so `3,5` is still two lengths and not three and a
/// half -- which is why someone writing decimals with a comma needs the semicolon to say so.
pub fn parse_lengths(input: &str) -> Result<Vec<Option<f64>>, ParseLengthError> {
    split_values(input).iter().map(|part| if part.is_empty() { Ok(None) } else { parse_length(part).map(Some) }).collect()
}

/// Split typed input into its values: a semicolon anywhere makes the semicolon the separator and
/// every comma a decimal point, otherwise the comma separates. Each part comes back trimmed with
/// its comma already a point, so a plain `f64` parse reads it -- which is what Scale's factors
/// need, and the reason this is one function rather than the same two lines in two places.
pub fn split_values(input: &str) -> Vec<String> {
    let separator = if input.contains(';') { ';' } else { ',' };
    input.split(separator).map(|part| part.trim().replace(',', ".")).collect()
}

/// Format inches as fractional inches to the nearest 1/16", like `3 1/2"`. Rounded values get
/// SketchUp's `~` prefix.
pub fn format_length(inches: f64) -> String {
    written(inches, units())
}

/// The same length written as plain inches, to say in brackets beside one already shown in feet
/// and inches: `Some("123\"")` for `10' 3"`. A shop reads a piece in feet and sets a fence in
/// inches, and SketchUp makes you pick one.
///
/// `None` where it would say nothing: another unit is chosen, or there were no feet in it anyway
/// and the two read the same. That second case is decided by writing it both ways and comparing,
/// rather than by a length written down here as the point where feet begin -- the rounding is
/// `written`'s, so only `written` can say whether this length reached a foot once rounded.
pub fn also_in_inches(inches: f64) -> Option<String> {
    if units() != Units::FeetInches {
        return None;
    }
    let plain = written(inches, Units::Inches);
    (plain != written(inches, Units::FeetInches)).then_some(plain)
}

fn written(inches: f64, units: Units) -> String {
    // Millimeters to the nearest 0.1 (`88.9 mm`), when chosen.
    if units == Units::Millimeters {
        let tenths = inches * 254.0;
        let exact = (tenths - tenths.round()).abs() < 1e-6;
        let mm = tenths.round() / 10.0;
        let approx = if exact { "" } else { "~ " };
        return if mm.fract() == 0.0 { format!("{approx}{mm:.0} mm") } else { format!("{approx}{mm:.1} mm") };
    }
    const DENOMINATOR: i64 = 16;
    let sixteenths = (inches.abs() * DENOMINATOR as f64).round();
    let exact = (inches.abs() * DENOMINATOR as f64 - sixteenths).abs() < 1e-6;
    let sixteenths = sixteenths as i64;
    let (whole, mut num, mut den) = (sixteenths / DENOMINATOR, sixteenths % DENOMINATOR, DENOMINATOR);
    while num > 0 && num % 2 == 0 {
        num /= 2;
        den /= 2;
    }
    // Feet, once there is a whole one to show. Under that it is plain inches whichever is chosen,
    // so a board's thickness never reads `0' 3/4"`.
    let feet = if units == Units::FeetInches { whole / 12 } else { 0 };
    let magnitude = if feet > 0 {
        let rest = whole % 12;
        match (rest, num) {
            (0, 0) => format!("{feet}'"),
            (r, 0) => format!("{feet}' {r}\""),
            // `10' 0 1/4"`, never `10' 1/4"`, which reads as ten and a quarter feet. SketchUp has
            // a Force Display of 0" setting for exactly this ambiguity; here the 0 is always there,
            // since a length that can be read two ways is worth less than the character it saves.
            (r, n) => format!("{feet}' {r} {n}/{den}\""),
        }
    } else {
        match (whole, num) {
            (w, 0) => format!("{w}\""),
            (0, n) => format!("{n}/{den}\""),
            (w, n) => format!("{w} {n}/{den}\""),
        }
    };
    let sign = if inches < 0.0 && sixteenths > 0 { "-" } else { "" };
    let approx = if exact { "" } else { "~ " };
    format!("{approx}{sign}{magnitude}")
}

/// A plain number: decimal (`1.5`), fraction (`3/4`) or mixed (`1 1/2`, `1-1/2`).
fn parse_number(s: &str) -> Option<f64> {
    let s = s.trim();
    let decimal = |t: &str| -> Option<f64> {
        // Half the world writes 5,5 for five and a half. Taken here rather than in the callers
        // so it holds for feet and inches, millimeters and the whole part of a fraction alike.
        let t = t.trim().replace(',', ".");
        let t = t.trim();
        let valid = !t.is_empty() && t != "." && t.chars().all(|c| c.is_ascii_digit() || c == '.') && t.matches('.').count() <= 1;
        if valid { t.parse().ok() } else { None }
    };
    let Some((numerator, denominator)) = s.rsplit_once('/') else { return decimal(s) };
    let (whole, numerator) = match numerator.trim().rsplit_once([' ', '-']) {
        Some((whole, n)) => (decimal(whole)?, n),
        None => (0.0, numerator),
    };
    let denominator = decimal(denominator)?;
    if denominator == 0.0 {
        return None;
    }
    Some(whole + decimal(numerator)? / denominator)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn parse(s: &str) -> f64 {
        parse_length(s).unwrap_or_else(|e| panic!("{e}"))
    }

    #[test]
    fn inches() {
        assert_eq!(parse("1.5"), 1.5);
        assert_eq!(parse("1.5\""), 1.5);
        assert_eq!(parse(" 3.5in "), 3.5);
        assert_eq!(parse(".75"), 0.75);
    }

    #[test]
    fn fractions() {
        assert_eq!(parse("3/4"), 0.75);
        assert_eq!(parse("1 1/2\""), 1.5);
        assert_eq!(parse("1-1/2"), 1.5);
        assert_eq!(parse("3 1/2"), 3.5);
    }

    #[test]
    fn feet_and_inches() {
        assert_eq!(parse("8'"), 96.0);
        assert_eq!(parse("8ft"), 96.0);
        assert_eq!(parse("3'6\""), 42.0);
        assert_eq!(parse("3' 6 1/2\""), 42.5);
        assert_eq!(parse("3'6"), 42.0);
    }

    #[test]
    fn metric() {
        assert!((parse("38mm") - 1.496_062_992).abs() < 1e-9);
        assert!((parse("2.54cm") - 1.0).abs() < 1e-12);
        assert!((parse("1m") - 39.370_078_74).abs() < 1e-6);
    }

    #[test]
    fn a_comma_is_a_decimal_point() {
        // Portuguese, Spanish, French, German: 5,5 is five and a half. One value on its own has
        // nothing to separate, so the comma can only be the decimal point.
        assert_eq!(parse("1,5"), 1.5);
        assert_eq!(parse("1,5\""), 1.5);
        assert_eq!(parse("5,5'"), 66.0);
        assert!((parse("38,5mm") - 38.5 / 25.4).abs() < 1e-9);
        assert_eq!(parse("1 1/2"), parse("1,5"));
    }

    #[test]
    fn a_semicolon_says_the_comma_is_a_decimal_point() {
        // The reason the semicolon is worth accepting: without it there is no way to write a
        // list of lengths that have decimals, because the comma would be doing both jobs.
        assert_eq!(parse_lengths("5,5';6'").unwrap(), parse_lengths("5.5',6'").unwrap());
        assert_eq!(parse_lengths("5,5';6'").unwrap(), vec![Some(66.0), Some(72.0)]);
        assert_eq!(parse_lengths("38,5;10;2,25").unwrap().len(), 3);
    }

    #[test]
    fn without_a_semicolon_the_comma_still_separates() {
        // Unchanged, and the whole reason the semicolon has to be typed: `3,5` has meant two
        // lengths since the first version, and drawings are full of people meaning that.
        assert_eq!(parse_lengths("3,5").unwrap(), vec![Some(3.0), Some(5.0)]);
        assert_eq!(parse_lengths("1.5\",3.5\"").unwrap(), vec![Some(1.5), Some(3.5)]);
        assert_eq!(parse_lengths(",3.5").unwrap(), vec![None, Some(3.5)]);
    }

    #[test]
    fn two_decimal_points_in_one_number_is_still_wrong() {
        assert!(parse_length("5,5.5").is_err());
        assert!(parse_lengths("5,5,5;6").is_err());
    }

    #[test]
    fn negative_flips() {
        assert_eq!(parse("-1.5\""), -1.5);
        assert_eq!(parse("-1 1/2"), -1.5);
    }

    #[test]
    fn rejects_garbage() {
        for bad in ["", "abc", "1..5", "1/0", ".", "inf", "NaN", "1.5x", "--2"] {
            assert!(parse_length(bad).is_err(), "{bad:?} should not parse");
        }
    }

    #[test]
    fn dimension_lists() {
        assert_eq!(parse_lengths("1.5\",3.5\"").unwrap(), [Some(1.5), Some(3.5)]);
        assert_eq!(parse_lengths("1 1/2; 3 1/2").unwrap(), [Some(1.5), Some(3.5)]);
        assert_eq!(parse_lengths(",3.5").unwrap(), [None, Some(3.5)]);
        assert!(parse_lengths("1.5,x").is_err());
    }

    #[test]
    fn formatting() {
        assert_eq!(format_length(1.5), "1 1/2\"");
        assert_eq!(format_length(3.5), "3 1/2\"");
        assert_eq!(format_length(96.0), "96\"");
        assert_eq!(format_length(0.0625), "1/16\"");
        assert_eq!(format_length(0.0), "0\"");
        assert_eq!(format_length(-0.75), "-3/4\"");
        assert_eq!(format_length(1.0 / 3.0), "~ 5/16\"");
    }
}

#[cfg(test)]
mod metric_tests {
    use super::*;

    #[test]
    fn millimeters_show_and_read_bare_numbers_as_millimeters() {
        set_units(Units::Millimeters);
        assert_eq!(format_length(3.5), "88.9 mm");
        assert_eq!(format_length(0.75), "~ 19.1 mm", "19.05 mm, rounded");
        assert_eq!(format_length(1.0 / 25.4 * 19.0), "19 mm");
        assert!((parse_length("19").unwrap() - 19.0 / 25.4).abs() < 1e-12, "a bare number is millimeters");
        assert_eq!(parse_length("3/4\"").unwrap(), 0.75, "inches still say so");
        assert!((parse_length(&format_length(1.0 / 25.4 * 88.9)).unwrap() - 88.9 / 25.4).abs() < 1e-9, "what's shown reads back");
        set_units(Units::Inches);
        assert_eq!(format_length(3.5), "3 1/2\"");
        assert_eq!(parse_length("19").unwrap(), 19.0);
    }
}

#[cfg(test)]
mod feet_tests {
    use super::*;

    #[test]
    fn feet_and_inches_write_the_feet_and_still_read_a_bare_number_as_inches() {
        set_units(Units::FeetInches);
        assert_eq!(format_length(123.0), "10' 3\"");
        assert_eq!(format_length(123.5), "10' 3 1/2\"");
        assert_eq!(format_length(120.0), "10'", "a round number of feet says nothing more");
        assert_eq!(format_length(96.0), "8'");
        assert_eq!(format_length(12.0), "1'");
        assert_eq!(format_length(-123.0), "-10' 3\"");
        // Ten feet and a quarter of an inch. See the note in `format_length`: `10' 1/4"` would
        // read as ten and a quarter feet, so the 0 is written.
        assert_eq!(format_length(120.25), "10' 0 1/4\"");
        // Under a foot it is plain inches, so nothing a shop actually cuts grew a `0'`.
        assert_eq!(format_length(0.75), "3/4\"");
        assert_eq!(format_length(11.5), "11 1/2\"");
        assert_eq!(format_length(0.0), "0\"");
        assert_eq!(format_length(1.0 / 3.0), "~ 5/16\"", "rounding still says so");
        // A number typed without a unit is inches, as in SketchUp's Architectural format: this
        // changes how a length is written and not what the drawing measures in.
        assert_eq!(parse_length("10").unwrap(), 10.0);
        assert_eq!(parse_length("10'").unwrap(), 120.0);
        set_units(Units::Inches);
        assert_eq!(format_length(123.0), "123\"", "inches alone are untouched");
    }

    #[test]
    fn a_length_in_feet_can_say_the_inches_too_and_a_small_one_has_nothing_to_add() {
        set_units(Units::FeetInches);
        assert_eq!(also_in_inches(123.0).as_deref(), Some("123\""), "10' 3\" (123\")");
        assert_eq!(also_in_inches(96.0).as_deref(), Some("96\""));
        assert_eq!(also_in_inches(120.25).as_deref(), Some("120 1/4\""));
        assert_eq!(also_in_inches(-123.0).as_deref(), Some("-123\""));
        // Nothing to add: these are already written as plain inches, so `3/4" (3/4")` is noise.
        assert_eq!(also_in_inches(0.75), None);
        assert_eq!(also_in_inches(11.5), None);
        assert_eq!(also_in_inches(0.0), None);
        // Just under a foot once rounded is still under a foot, and just over is over. This is the
        // case a threshold written out in the window would get wrong, the rounding being in here.
        assert_eq!(format_length(11.99), "~ 1'", "11.99\" is twelve inches once rounded, which is a foot");
        assert_eq!(also_in_inches(11.99).as_deref(), Some("~ 12\""), "it rounded up to a foot, so it reads in feet");
        set_units(Units::Inches);
        assert_eq!(also_in_inches(123.0), None, "inches alone have nothing to say twice");
        set_units(Units::Millimeters);
        assert_eq!(also_in_inches(123.0), None, "nor do millimeters");
        set_units(Units::Inches);
    }

    #[test]
    fn what_is_shown_in_feet_reads_back() {
        // The pair has to hold, because what the Measurements box shows is what somebody retypes.
        set_units(Units::FeetInches);
        for inches in [0.0, 0.75, 11.5, 12.0, 12.75, 96.0, 120.0, 120.25, 123.5, -123.0, 1000.0] {
            let shown = format_length(inches);
            let read = parse_length(&shown).unwrap_or_else(|e| panic!("{shown:?}: {e}"));
            assert!((read - inches).abs() < 1e-9, "{inches} shows as {shown:?}, which reads back as {read}");
        }
        set_units(Units::Inches);
    }
}

#[cfg(test)]
mod round_trip_tests {
    use super::*;

    /// Whatever this module writes, it reads back -- in every unit, and for lengths that can only
    /// be written rounded, which get the `~` mark. The app puts what it writes into boxes people
    /// then press a button over (the Joinery panel's sizes, the Sizes panel, the kerf, a
    /// material's stock list), so a length it would not read back is a button that never enables:
    /// in millimeters a 3/8" dowel is `~ 9.5 mm`, and the Joinery panel could not make a joint at
    /// all (#43).
    #[test]
    fn whatever_is_written_reads_back_in_every_unit() {
        // 3/8" and 1 1/2" are exact in inches and rounded in millimeters; 10mm and 1/3" are the
        // other way about. Nothing here lands neatly in all three.
        let lengths = [0.375, 1.5, 0.75, 10.0 / 25.4, 1.0 / 3.0, 0.02, 12.0, 123.0, -0.375];
        for units in Units::ALL {
            set_units(units);
            for inches in lengths {
                let shown = format_length(inches);
                let read = parse_length(&shown).unwrap_or_else(|e| panic!("{units:?} wrote {shown:?}, which it will not read: {e}"));
                // To the precision it was written at: a tenth of a millimeter, or a sixteenth.
                let slack = if units == Units::Millimeters { 0.05 / 25.4 } else { 1.0 / 32.0 };
                assert!((read - inches).abs() <= slack, "{units:?}: {inches} shows as {shown:?}, which reads back as {read}");
            }
        }
        set_units(Units::Inches);
    }

    /// A count is a number of pieces, and no unit of the drawing applies to it.
    #[test]
    fn a_count_is_a_number_of_pieces_and_never_a_length() {
        for units in Units::ALL {
            set_units(units);
            assert_eq!(parse_count("2").unwrap(), 2.0, "{units:?}: two dowels are two dowels");
            assert_eq!(parse_count(" 12 ").unwrap(), 12.0);
            // The length reading is what refused the joint: in millimeters `2` is 0.08", which
            // rounds to no dowels at all.
            if units == Units::Millimeters {
                assert!(parse_length("2").unwrap() < 0.1, "which is why a count cannot be read as one");
            }
        }
        set_units(Units::Inches);
        // A unit is refused rather than stripped: that is a size somebody typed in the wrong box.
        assert!(parse_count("2 mm").is_err());
        assert!(parse_count("3/4\"").is_err());
        assert!(parse_count("").is_err());
    }
}
