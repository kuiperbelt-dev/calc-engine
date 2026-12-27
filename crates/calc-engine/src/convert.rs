//! The units a converter offers, and conversion between them. The factors are the engine's: a conversion is an
//! expression it evaluates, so a converter and a typed line always agree.

use crate::answer::Answer;
use crate::context::Context;
use crate::error::EvalError;
use crate::eval::evaluate;

#[derive(Debug, PartialEq, Eq)]
pub struct Unit {
    /// The short form people type and read: "km", "°C", "USD".
    pub code: &'static str,
    pub name: &'static str,
    /// The unit as expressions write it.
    expr: &'static str,
    /// Fuel used per distance rather than distance per fuel, so converting to or from it inverts.
    inverse: bool,
    /// Other spellings a typed line may use.
    aliases: &'static [&'static str],
}

#[derive(Debug, PartialEq, Eq)]
pub struct Category {
    pub id: &'static str,
    pub name: &'static str,
    pub units: &'static [Unit],
}

const fn unit(
    code: &'static str,
    name: &'static str,
    expr: &'static str,
    aliases: &'static [&'static str],
) -> Unit {
    Unit {
        code,
        name,
        expr,
        inverse: false,
        aliases,
    }
}

const fn money(code: &'static str, name: &'static str) -> Unit {
    unit(code, name, code, &[])
}

macro_rules! category {
    ($id:literal, $name:literal, [$($unit:expr),+ $(,)?]) => {
        Category { id: $id, name: $name, units: &[$($unit),+] }
    };
}

static CATEGORIES: &[Category] = &[
    category!(
        "length",
        "Length",
        [
            unit("mm", "Millimeter", "mm", &["millimeters", "millimetres"]),
            unit(
                "cm",
                "Centimeter",
                "cm",
                &["cms", "centimeters", "centimetres"]
            ),
            unit("m", "Meter", "m", &["meters", "metres", "metre"]),
            unit("km", "Kilometer", "km", &["kilometers", "kilometres"]),
            unit("in", "Inch", "inches", &["inches", "\""]),
            unit("ft", "Foot", "ft", &["feet", "'"]),
            unit("yd", "Yard", "yd", &["yards"]),
            unit("mi", "Mile", "mi", &["miles"]),
            unit("nmi", "Nautical mile", "nautical_mile", &["nautical miles"]),
        ]
    ),
    category!(
        "currency",
        "Currency",
        [
            money("EUR", "Euro"),
            money("USD", "US dollar"),
            money("GBP", "Pound sterling"),
            money("JPY", "Japanese yen"),
            money("CHF", "Swiss franc"),
            money("CAD", "Canadian dollar"),
            money("AUD", "Australian dollar"),
            money("NZD", "New Zealand dollar"),
            money("CNY", "Chinese yuan"),
            money("HKD", "Hong Kong dollar"),
            money("SGD", "Singapore dollar"),
            money("INR", "Indian rupee"),
            money("KRW", "South Korean won"),
            money("SEK", "Swedish krona"),
            money("NOK", "Norwegian krone"),
            money("DKK", "Danish krone"),
            money("ISK", "Icelandic krona"),
            money("PLN", "Polish zloty"),
            money("CZK", "Czech koruna"),
            money("HUF", "Hungarian forint"),
            money("RON", "Romanian leu"),
            money("BGN", "Bulgarian lev"),
            money("TRY", "Turkish lira"),
            money("ILS", "Israeli shekel"),
            money("ZAR", "South African rand"),
            money("BRL", "Brazilian real"),
            money("MXN", "Mexican peso"),
            money("IDR", "Indonesian rupiah"),
            money("MYR", "Malaysian ringgit"),
            money("PHP", "Philippine peso"),
            money("THB", "Thai baht"),
        ]
    ),
    category!(
        "area",
        "Area",
        [
            unit(
                "cm^2",
                "Square centimeter",
                "cm^2",
                &["cm2", "cm²", "sq cm"]
            ),
            unit("m^2", "Square meter", "m^2", &["m2", "m²", "sq m"]),
            unit("km^2", "Square kilometer", "km^2", &["km2", "km²", "sq km"]),
            unit("hectare", "Hectare", "hectares", &["ha", "hectares"]),
            unit("in^2", "Square inch", "inches^2", &["in2", "in²", "sq in"]),
            unit("ft^2", "Square foot", "ft^2", &["ft2", "ft²", "sq ft"]),
            unit("acre", "Acre", "acres", &["acres"]),
            unit("mi^2", "Square mile", "mile^2", &["mi2", "mi²", "sq mi"]),
        ]
    ),
    category!(
        "data",
        "Data",
        [
            unit("bit", "Bit", "bits", &["bits"]),
            unit("B", "Byte", "bytes", &["byte", "bytes"]),
            unit("kB", "Kilobyte", "kB", &["kilobytes"]),
            unit("MB", "Megabyte", "MB", &["megabytes"]),
            unit("GB", "Gigabyte", "GB", &["gigabytes"]),
            unit("TB", "Terabyte", "TB", &["terabytes"]),
            unit("KiB", "Kibibyte", "KiB", &["kibibytes"]),
            unit("MiB", "Mebibyte", "MiB", &["mebibytes"]),
            unit("GiB", "Gibibyte", "GiB", &["gibibytes"]),
            unit("TiB", "Tebibyte", "TiB", &["tebibytes"]),
            unit("Mbit", "Megabit", "megabits", &["megabits", "Mb"]),
            unit("Gbit", "Gigabit", "gigabits", &["gigabits", "Gb"]),
        ]
    ),
    category!(
        "energy",
        "Energy",
        [
            unit("J", "Joule", "J", &["joules"]),
            unit("kJ", "Kilojoule", "kJ", &["kilojoules"]),
            unit("MJ", "Megajoule", "MJ", &["megajoules"]),
            unit("cal", "Calorie", "cal", &["calories"]),
            unit("kcal", "Kilocalorie", "kcal", &["kilocalories"]),
            unit("Wh", "Watt hour", "Wh", &["watt hours"]),
            unit("kWh", "Kilowatt hour", "kWh", &["kilowatt hours"]),
            unit("BTU", "British thermal unit", "BTU", &["btu"]),
        ]
    ),
    category!(
        "fuel",
        "Fuel economy",
        [
            unit("km/L", "Kilometers per liter", "km/L", &["kpl"]),
            unit("mpg", "Miles per US gallon", "mpg", &[]),
            Unit {
                code: "L/100km",
                name: "Liters per 100 km",
                expr: "L",
                inverse: true,
                aliases: &["L/100 km", "l/100km"],
            },
        ]
    ),
    category!(
        "mass",
        "Mass",
        [
            unit("mg", "Milligram", "mg", &["milligrams"]),
            unit("g", "Gram", "g", &["grams"]),
            unit("kg", "Kilogram", "kg", &["kgs", "kilograms"]),
            unit("t", "Tonne", "tonne", &["tonne", "tonnes"]),
            unit("oz", "Ounce", "oz", &["ounces"]),
            unit("lb", "Pound", "lb", &["lbs", "pounds"]),
            unit("st", "Stone", "stone", &["stone"]),
        ]
    ),
    category!(
        "pressure",
        "Pressure",
        [
            unit("Pa", "Pascal", "Pa", &["pascals"]),
            unit("kPa", "Kilopascal", "kPa", &["kilopascals"]),
            unit("bar", "Bar", "bar", &["bars"]),
            unit("atm", "Atmosphere", "atm", &["atmospheres"]),
            unit("psi", "Pound per square inch", "psi", &[]),
            unit("mmHg", "Millimeter of mercury", "mmHg", &[]),
        ]
    ),
    category!(
        "speed",
        "Speed",
        [
            unit("m/s", "Meters per second", "m/s", &[]),
            unit("km/h", "Kilometers per hour", "km/h", &["kph"]),
            unit("mph", "Miles per hour", "mph", &[]),
            unit("ft/s", "Feet per second", "ft/s", &[]),
            unit("kn", "Knot", "knot", &["knot", "knots"]),
        ]
    ),
    category!(
        "temperature",
        "Temperature",
        [
            unit("°C", "Celsius", "degC", &["degC", "celsius"]),
            unit("°F", "Fahrenheit", "degF", &["degF", "fahrenheit"]),
            unit("K", "Kelvin", "K", &["kelvin"]),
        ]
    ),
    category!(
        "time",
        "Time",
        [
            unit("ms", "Millisecond", "ms", &["milliseconds"]),
            unit("s", "Second", "s", &["sec", "seconds"]),
            unit("min", "Minute", "min", &["mins", "minutes"]),
            unit("h", "Hour", "hours", &["hr", "hour", "hours"]),
            unit("day", "Day", "days", &["days"]),
            unit("week", "Week", "weeks", &["weeks"]),
            unit("month", "Month", "months", &["months"]),
            unit("year", "Year", "years", &["years"]),
        ]
    ),
    category!(
        "volume",
        "Volume",
        [
            unit("mL", "Milliliter", "mL", &["ml", "milliliters"]),
            unit("L", "Liter", "L", &["l", "liters", "litres"]),
            unit("m^3", "Cubic meter", "m^3", &["m3", "m³"]),
            unit("tsp", "Teaspoon", "tsp", &["teaspoons"]),
            unit("tbsp", "Tablespoon", "tbsp", &["tablespoons"]),
            unit("fl oz", "Fluid ounce", "floz", &["floz", "fluid ounces"]),
            unit("cup", "Cup", "cup", &["cups"]),
            unit("pt", "Pint", "pint", &["pint", "pints"]),
            unit("qt", "Quart", "quart", &["quart", "quarts"]),
            unit("gal", "Gallon", "gallon", &["gallon", "gallons"]),
        ]
    ),
    category!(
        "angle",
        "Angle",
        [
            unit("°", "Degree", "degrees", &["deg", "degrees"]),
            unit("rad", "Radian", "radians", &["radians"]),
            unit("grad", "Gradian", "grad", &["gradians"]),
            unit("arcmin", "Arcminute", "arcmin", &["arcminutes"]),
            unit("arcsec", "Arcsecond", "arcsec", &["arcseconds"]),
            unit("turn", "Turn", "turn", &["turns"]),
        ]
    ),
];

/// The categories in the order a list shows them.
pub fn categories() -> &'static [Category] {
    CATEGORIES
}

/// Codes that name another unit when the case of their first letter changes: "mJ" is not "MJ". The data units are
/// left out, as nobody means a millibyte.
const MILLI_OR_MEGA: [&str; 5] = ["mm", "mg", "ms", "mL", "MJ"];

/// Whether `text` is `code` with milli and mega exchanged.
fn other_prefix(text: &str, code: &str) -> bool {
    MILLI_OR_MEGA.contains(&code) && text != code && text.get(1..) == code.get(1..)
}

/// A unit by its code or another spelling. A code matches exactly before anything matches ignoring case, so
/// "Mb" and "MB" stay apart.
pub fn find_unit(text: &str) -> Option<(&'static Category, &'static Unit)> {
    let all = || {
        CATEGORIES
            .iter()
            .flat_map(|c| c.units.iter().map(move |u| (c, u)))
    };
    let text = text.trim();
    all()
        .find(|(_, u)| u.code == text || u.aliases.contains(&text))
        .or_else(|| {
            all().find(|(_, u)| {
                u.code.eq_ignore_ascii_case(text) && !other_prefix(text, u.code)
                    || u.name.eq_ignore_ascii_case(text)
            })
        })
}

/// `amount` (a number or an expression) of `from`, in `to`.
pub fn convert(amount: &str, from: &Unit, to: &Unit, ctx: &Context) -> Result<Answer, EvalError> {
    let amount = amount.trim();
    let expr = if from.inverse == to.inverse {
        format!("({amount}) {} to {}", from.expr, to.expr)
    } else {
        // Between distance per fuel and fuel per distance: what 100 km over this gives.
        format!("(100 km)/(({amount}) {}) to {}", from.expr, to.expr)
    };
    evaluate(&expr, ctx)
}

/// A typed line that converts between two listed units of one category.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Conversion {
    pub category: &'static Category,
    pub amount: String,
    pub from: &'static Unit,
    pub to: &'static Unit,
}

/// Whether an amount is numbers and signs only. "2 km + 3" and "5'6" hold units, so what follows them is not the
/// unit of the whole amount. An `e` between digits is an exponent.
fn is_plain_amount(amount: &str) -> bool {
    let b = amount.as_bytes();
    let digit = |i: Option<usize>| i.and_then(|i| b.get(i)).is_some_and(u8::is_ascii_digit);
    amount.char_indices().all(|(i, c)| match c {
        'e' | 'E' => {
            let signed = matches!(b.get(i + 1), Some(b'+' | b'-'));
            digit(i.checked_sub(1)) && digit(Some(i + 1 + usize::from(signed)))
        }
        // Swiss digit groups.
        '\'' => digit(i.checked_sub(1)) && (1..=3).all(|n| digit(Some(i + n))),
        '"' | '°' => false,
        c => !c.is_alphabetic(),
    })
}

/// Reads "250 USD to EUR" or "5 mi in km". None when the line is anything else.
pub fn parse_conversion(line: &str) -> Option<Conversion> {
    let line = line.trim();
    let lower = line.to_ascii_lowercase();
    // ASCII lowercasing keeps byte positions.
    let (at, len) = [" to ", " in "]
        .iter()
        .filter_map(|w| lower.rfind(w).map(|i| (i, w.len())))
        .max_by_key(|(i, _)| *i)?;
    let (category, to) = find_unit(&line[at + len..])?;
    let left = line[..at].trim();
    // The source unit is the longest tail of the left side that names a unit of the target's category and
    // leaves an amount before it.
    let (amount, from) = left.char_indices().find_map(|(i, c)| {
        let amount = left[..i].trim();
        let ends_amount = amount.ends_with(|c: char| c.is_ascii_digit() || c == ')' || c == '.');
        let starts_unit = !c.is_whitespace()
            && (!c.is_alphabetic() || !amount.ends_with(|c: char| c.is_alphabetic()));
        if !ends_amount || !starts_unit || !is_plain_amount(amount) {
            return None;
        }
        let (cat, from) = find_unit(&left[i..])?;
        (cat.id == category.id).then(|| (amount.to_string(), from))
    })?;
    Some(Conversion {
        category,
        amount,
        from,
        to,
    })
}
