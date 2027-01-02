//! What the labels on copies and shelves say.

use std::fmt::Write;

use crate::catalogue::record::normalize_isbn;

/// Makes what a scanner or a person typed comparable. Zeros at the start count.
pub fn normalize(text: &str) -> String {
    text.chars()
        .filter(|c| !c.is_control())
        .collect::<String>()
        .trim()
        .to_owned()
}

/// Why a code can't be on a label.
pub fn problem(code: &str) -> Option<&'static str> {
    if code.is_empty() {
        Some("Enter a barcode.")
    } else if code.chars().count() > 64 {
        Some("A barcode can have up to 64 characters.")
    } else if code.len() == 13 && normalize_isbn(code).is_some() {
        Some(
            "This is an ISBN, which every copy of the edition has. Scan the library’s own label instead.",
        )
    } else {
        None
    }
}

/// Widths of bars and gaps for each symbol of Code 128.
const SYMBOLS: [&str; 107] = [
    "212222", "222122", "222221", "121223", "121322", "131222", "122213", "122312", "132212",
    "221213", "221312", "231212", "112232", "122132", "122231", "113222", "123122", "123221",
    "223211", "221132", "221231", "213212", "223112", "312131", "311222", "321122", "321221",
    "312212", "322112", "322211", "212123", "212321", "232121", "111323", "131123", "131321",
    "112313", "132113", "132311", "211313", "231113", "231311", "112133", "112331", "132131",
    "113123", "113321", "133121", "313121", "211331", "231131", "213113", "213311", "213131",
    "311123", "311321", "331121", "312113", "312311", "332111", "314111", "221411", "431111",
    "111224", "111422", "121124", "121421", "141122", "141221", "112214", "112412", "122114",
    "122411", "142112", "142211", "241211", "221114", "413111", "241112", "134111", "111242",
    "121142", "121241", "114212", "124112", "124211", "411212", "421112", "421211", "212141",
    "214121", "412121", "111143", "111341", "131141", "114113", "114311", "411113", "411311",
    "113141", "114131", "311141", "411131", "211412", "211214", "211232", "2331112",
];
const START_B: usize = 104;
const STOP: usize = 106;

/// A barcode in Code 128 as the path of an SVG image that is 40 high, and its width. Codes with other
/// characters than ASCII can only be read by people.
pub fn bars(code: &str) -> Option<(String, usize)> {
    let values: Option<Vec<usize>> = code
        .bytes()
        .map(|byte| {
            (b' '..=b'~')
                .contains(&byte)
                .then(|| usize::from(byte - b' '))
        })
        .collect();
    let values = values.filter(|values| !values.is_empty())?;
    let check = values
        .iter()
        .enumerate()
        .fold(START_B, |sum, (index, value)| sum + (index + 1) * value)
        % 103;
    let mut path = String::new();
    // Scanners need white space on both sides.
    let mut x = 10;
    let symbols = std::iter::once(START_B).chain(values).chain([check, STOP]);
    for symbol in symbols {
        for (index, width) in SYMBOLS.get(symbol)?.bytes().enumerate() {
            let width = usize::from(width - b'0');
            if index % 2 == 0 {
                let _ = write!(path, "M{x} 0h{width}v40h-{width}z");
            }
            x += width;
        }
    }
    Some((path, x + 10))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn isbns_are_not_barcodes() {
        assert_eq!(normalize(" 000042\r\n"), "000042");
        assert_eq!(problem("000042"), None);
        for code in ["", "9780141439587", &"1".repeat(65)] {
            assert!(problem(code).is_some(), "{code}");
        }
        assert_eq!(problem("9780141439588"), None);
    }

    #[test]
    fn symbols_are_distinct_and_equally_wide() {
        let distinct: std::collections::HashSet<_> = SYMBOLS.iter().collect();
        assert_eq!(distinct.len(), SYMBOLS.len());
        for symbol in SYMBOLS.iter().take(106) {
            let widths: Vec<u8> = symbol.bytes().map(|width| width - b'0').collect();
            assert_eq!(widths.iter().sum::<u8>(), 11, "{symbol}");
            // The bars of every symbol have an even width together.
            assert_eq!(widths.iter().step_by(2).sum::<u8>() % 2, 0, "{symbol}");
        }
    }

    #[test]
    fn codes_are_drawn() {
        let (path, width) = bars("PJJ123C").unwrap();
        // This well-known example has the checksum 54 in code set A, which starts with 103.
        let values = "PJJ123C".bytes().map(|byte| usize::from(byte - b' '));
        assert_eq!(
            values
                .enumerate()
                .fold(104, |sum, (i, v)| sum + (i + 1) * v)
                % 103,
            55
        );
        // Start, seven characters, the checksum and the stop symbol
        assert_eq!(width, 20 + 11 * 9 + 13);
        assert!(path.starts_with("M10 0h2v40h-2zM13 0h1"));
        assert!(bars("é").is_none());
    }
}
