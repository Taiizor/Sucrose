//! The legacy storage size conversion and auto-unit struct (Skylark `StorageExtension.AutoConvert`, Palila mode: base
//! 1024), which the Network group writes for upload, download and total, with the legacy number text (Skylark
//! `Numeral`). Pure functions, no OS calls.

use serde_json::{Value, json};

/// The index of the unit Bit in the legacy `StorageType` enum.
pub const BIT: usize = 0;
/// The index of the unit Byte.
pub const BYTE: usize = 1;
/// The index of the unit Kilobyte.
pub const KILOBYTE: usize = 2;
/// The index of the unit Yottabyte, the last one.
pub const YOTTABYTE: usize = 9;

/// The legacy `StorageType`, `ShortStorageType` and `LongStorageType` names of each unit, in enum order.
const UNITS: [(&str, &str, &str); 10] = [
    ("Bit", "b", "Bits"),
    ("Byte", "B", "Bytes"),
    ("Kilobyte", "KB", "Kilobytes"),
    ("Megabyte", "MB", "Megabytes"),
    ("Gigabyte", "GB", "Gigabytes"),
    ("Terabyte", "TB", "Terabytes"),
    ("Petabyte", "PB", "Petabytes"),
    ("Exabyte", "EB", "Exabytes"),
    ("Zetabyte", "ZB", "Zetabytes"),
    ("Yottabyte", "YB", "Yottabytes"),
];

/// The legacy `StorageStruct`: a size in the unit that fits it.
#[derive(Debug, Clone, PartialEq)]
pub struct StorageStruct {
    /// The short unit name (`KB`).
    pub short_text: String,
    /// The unit name (`Kilobyte`).
    pub type_text: String,
    /// The long unit name (`Kilobytes`).
    pub long_text: String,
    /// The size in that unit.
    pub value: f64,
    /// The index of the unit in the short enum.
    pub short: usize,
    /// The index of the unit in the long enum.
    pub long: usize,
    /// Whether the value is anything but 1 (the legacy `More`, for a plural).
    pub more: bool,
    /// The index of the unit in the `StorageType` enum.
    pub kind: usize,
}

impl StorageStruct {
    /// The object Newtonsoft writes for the struct: the fields in declaration order, the enums as their numbers.
    #[must_use]
    pub fn json(&self) -> Value {
        json!({})
    }
}

/// `StorageHelper.Convert` in Palila mode: `value` in the unit `input` as the unit `output`, base 1024, a bit being an eighth of a
/// byte. Floating point, so the largest units cannot overflow.
#[must_use]
pub fn convert(value: f64, input: usize, output: usize) -> f64 {
    let _ = (input, output);
    value
}

/// The legacy `Numeral(value, true, true, 2, '0', None)` with the invariant culture: the number as .NET prints it, the
/// thousands grouped by commas and exactly two decimals, cut and not rounded; a text with an E, B, + or - is returned as
/// it is.
#[must_use]
pub fn numeral(value: f64) -> String {
    let _ = value;
    String::new()
}

/// `StorageExtension.AutoConvert(value, Byte, Palila)`: the unit before the first one in which the size has no whole part.
#[must_use]
pub fn auto(bytes: f64) -> StorageStruct {
    let _ = bytes;
    StorageStruct {
        short_text: String::new(),
        type_text: String::new(),
        long_text: String::new(),
        value: 0.0,
        short: 0,
        long: 0,
        more: false,
        kind: 0,
    }
}

/// The text of a size: the legacy number text, a space and the unit name.
#[must_use]
pub fn format(storage: &StorageStruct) -> String {
    let _ = (UNITS, storage);
    String::new()
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::{BYTE, KILOBYTE, YOTTABYTE, auto, convert, format, numeral};

    // The values below are worked out by hand from the Skylark sources: StorageExtension.AutoDetect and Convert
    // (Skylark.Standard/Extension/Storage), StorageHelper.Convert (Palila mode, base 1024) and Skylark.Helper.Numeric.Numeral.

    #[test]
    fn a_zero_stays_a_byte_and_one_is_a_byte_that_is_not_more() {
        // AutoDetect skips its loop for a value that is not above 0.
        let zero = auto(0.0);
        assert_eq!((zero.type_text.as_str(), zero.value, zero.more), ("Byte", 0.0, true));
        assert_eq!((zero.short_text.as_str(), zero.long_text.as_str()), ("B", "Bytes"));
        assert_eq!((zero.short, zero.long, zero.kind), (1, 1, 1));
        // Numeral(1, ...) is "1", so More is false.
        let one = auto(1.0);
        assert_eq!((one.type_text.as_str(), one.value, one.more), ("Byte", 1.0, false));
    }

    #[test]
    fn the_unit_is_the_last_one_that_still_gives_a_whole_part() {
        // 1023 B in KB is 0.999, whose integer text is "0": the unit before it, Byte, stays.
        let almost = auto(1023.0);
        assert_eq!(
            (almost.type_text.as_str(), almost.value, almost.more),
            ("Byte", 1023.0, true)
        );
        let kilo = auto(1024.0);
        assert_eq!(
            (kilo.type_text.as_str(), kilo.value, kilo.more),
            ("Kilobyte", 1.0, false)
        );
        // 1 000 000 B is 976.5625 KB and 0.95 MB.
        let nearly_mega = auto(1_000_000.0);
        assert_eq!(
            (nearly_mega.type_text.as_str(), nearly_mega.value, nearly_mega.more),
            ("Kilobyte", 976.5625, true)
        );
        let mega = auto(1.5 * 1024.0 * 1024.0);
        assert_eq!(
            (mega.type_text.as_str(), mega.value, mega.more),
            ("Megabyte", 1.5, false)
        );
        let giga = auto(3.0 * 1024.0 * 1024.0 * 1024.0);
        assert_eq!(
            (giga.type_text.as_str(), giga.value, giga.more),
            ("Gigabyte", 3.0, true)
        );
        let two = auto(2048.0);
        assert_eq!((two.type_text.as_str(), two.value, two.more), ("Kilobyte", 2.0, true));
        // A fraction of a byte per second (PDH gives them) stays a byte.
        let half = auto(0.5);
        assert_eq!((half.type_text.as_str(), half.value, half.more), ("Byte", 0.5, true));
    }

    #[test]
    fn a_figure_so_small_that_it_prints_in_exponent_form_never_reads_as_zero() {
        // .NET prints 1E-07 for 1e-7; the text contains an E, so Numeral returns it unchanged and it is not "0": the loop
        // never breaks and the unit ends at Yottabyte, as the C# code does.
        let tiny = auto(1e-7);
        assert_eq!(
            (tiny.type_text.as_str(), tiny.short_text.as_str(), tiny.kind),
            ("Yottabyte", "YB", 9)
        );
        // A negative value is not above 0: Byte, and its text has a minus sign, so More is true.
        let negative = auto(-5.0);
        assert_eq!(
            (negative.type_text.as_str(), negative.value, negative.more),
            ("Byte", -5.0, true)
        );
    }

    #[test]
    fn the_struct_is_written_with_the_keys_of_the_legacy_struct_and_numeric_enums() {
        let value = auto(1536.0).json();
        assert_eq!(
            value,
            json!({
                "ShortText": "KB",
                "TypeText": "Kilobyte",
                "LongText": "Kilobytes",
                "Value": 1.5,
                "Short": 2,
                "Long": 2,
                "More": false,
                "Type": 2
            })
        );
        let keys: Vec<&str> = value
            .as_object()
            .expect("an object")
            .keys()
            .map(String::as_str)
            .collect();
        assert_eq!(
            keys,
            [
                "ShortText",
                "TypeText",
                "LongText",
                "Value",
                "Short",
                "Long",
                "More",
                "Type"
            ]
        );
    }

    #[test]
    fn conversions_use_base_1024_and_a_bit_is_an_eighth_of_a_byte() {
        assert!((convert(1536.0, BYTE, KILOBYTE) - 1.5).abs() < f64::EPSILON);
        assert!((convert(8.0, 0, BYTE) - 1.0).abs() < f64::EPSILON);
        assert!((convert(1.0, BYTE, 0) - 8.0).abs() < f64::EPSILON);
        assert!((convert(8192.0, 0, KILOBYTE) - 1.0).abs() < f64::EPSILON);
        assert!((convert(1.0, KILOBYTE, 0) - 8192.0).abs() < f64::EPSILON);
        assert!((convert(5.0, 0, 0) - 5.0).abs() < f64::EPSILON);
    }

    #[test]
    fn the_largest_stored_size_neither_overflows_nor_wraps() {
        // PERF-07: UploadValue and DownloadValue go up to 99999999 in any unit, Yottabyte included.
        let bytes = convert(99_999_999.0, YOTTABYTE, BYTE);
        assert!(bytes.is_finite());
        assert!((bytes / (99_999_999.0 * 1024_f64.powi(8)) - 1.0).abs() < 1e-12);
        assert!(bytes > convert(99_999_999.0, YOTTABYTE - 1, BYTE));
    }

    #[test]
    fn a_number_is_written_with_two_truncated_decimals_and_grouped_thousands() {
        assert_eq!(numeral(1.5), "1.50");
        assert_eq!(numeral(0.0), "0.00");
        assert_eq!(numeral(10.0), "10.00");
        assert_eq!(numeral(976.5625), "976.56");
        assert_eq!(numeral(1023.999), "1,023.99", "the decimals are cut, not rounded");
        assert_eq!(numeral(1_234_567.891), "1,234,567.89");
        assert_eq!(numeral(123_456_789_012_345.0), "123,456,789,012,345.00");
        assert_eq!(numeral(0.5), "0.50");
    }

    #[test]
    fn a_number_that_prints_in_exponent_form_or_with_a_sign_is_left_as_it_is() {
        // Numeral returns a text that holds E, B, + or - unchanged.
        assert_eq!(numeral(1e-7), "1E-07");
        assert_eq!(numeral(1.5e-5), "1.5E-05");
        assert_eq!(numeral(1e15), "1E+15");
        assert_eq!(numeral(-1.5), "-1.5");
    }

    #[test]
    fn the_formatted_text_is_the_number_a_space_and_the_unit_name() {
        assert_eq!(format(&auto(1536.0)), "1.50 Kilobyte");
        assert_eq!(format(&auto(0.0)), "0.00 Byte");
        assert_eq!(format(&auto(1_000_000.0)), "976.56 Kilobyte");
        assert_eq!(format(&auto(3.0 * 1024.0 * 1024.0 * 1024.0)), "3.00 Gigabyte");
    }
}
