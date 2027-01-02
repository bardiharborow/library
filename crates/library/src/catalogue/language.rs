//! Language codes.

/// Pairs of an ISO 639-1 code and the ISO 639-2 code that MARC uses for the same language.
const CODES: &str = "aa aar ab abk af afr ak aka am amh ar ara an arg as asm av ava ae ave ay aym \
    az aze ba bak bm bam be bel bn ben bi bis bo tib bs bos br bre bg bul ca cat cs cze ch cha ce \
    che cu chu cv chv kw cor co cos cr cre cy wel da dan de ger dv div dz dzo el gre en eng eo epo \
    et est eu baq ee ewe fo fao fa per fj fij fi fin fr fre fy fry ff ful gd gla ga gle gl glg gv \
    glv gn grn gu guj ht hat ha hau he heb hz her hi hin ho hmo hr hrv hu hun hy arm ig ibo is ice \
    io ido ii iii iu iku ie ile ia ina id ind ik ipk it ita jv jav ja jpn kl kal kn kan ks kas ka \
    geo kr kau kk kaz km khm ki kik rw kin ky kir kv kom kg kon ko kor kj kua ku kur lo lao la lat \
    lv lav li lim ln lin lt lit lb ltz lu lub lg lug mk mac mh mah ml mal mi mao mr mar ms may mg \
    mlg mt mlt mn mon my bur na nau nv nav nr nbl nd nde ng ndo ne nep nl dut nn nno nb nob no nor \
    ny nya oc oci oj oji or ori om orm os oss pa pan pi pli pl pol pt por ps pus qu que rm roh ro \
    rum rn run ru rus sg sag sa san si sin sk slo sl slv se sme sm smo sn sna sd snd so som st sot \
    es spa sq alb sc srd sr srp ss ssw su sun sw swa sv swe ty tah ta tam tt tat te tel tg tgk tl \
    tgl th tha ti tir to ton tn tsn ts tso tk tuk tr tur tw twi ug uig uk ukr ur urd uz uzb ve ven \
    vi vie vo vol wa wln wo wol xh xho yi yid yo yor za zha zh chi zu zul";

/// Pairs of a terminological ISO 639-2 code and the bibliographic one that MARC uses instead.
const TERMINOLOGICAL: &str = "bod tib ces cze cym wel deu ger ell gre eus baq fas per fra fre hye \
    arm isl ice kat geo mkd mac mri mao msa may mya bur nld dut ron rum slk slo sqi alb zho chi";

/// English names of common languages, by their ISO 639-2 code.
const NAMES: &[(&str, &str)] = &[
    ("ara", "Arabic"),
    ("arm", "Armenian"),
    ("baq", "Basque"),
    ("bel", "Belarusian"),
    ("ben", "Bengali"),
    ("bos", "Bosnian"),
    ("bul", "Bulgarian"),
    ("cat", "Catalan"),
    ("chi", "Chinese"),
    ("cze", "Czech"),
    ("dan", "Danish"),
    ("dut", "Dutch"),
    ("eng", "English"),
    ("epo", "Esperanto"),
    ("est", "Estonian"),
    ("fin", "Finnish"),
    ("fre", "French"),
    ("geo", "Georgian"),
    ("ger", "German"),
    ("gla", "Scottish Gaelic"),
    ("gle", "Irish"),
    ("glg", "Galician"),
    ("grc", "Ancient Greek"),
    ("gre", "Greek"),
    ("guj", "Gujarati"),
    ("heb", "Hebrew"),
    ("hin", "Hindi"),
    ("hrv", "Croatian"),
    ("hun", "Hungarian"),
    ("ice", "Icelandic"),
    ("ind", "Indonesian"),
    ("ita", "Italian"),
    ("jpn", "Japanese"),
    ("kan", "Kannada"),
    ("kor", "Korean"),
    ("lat", "Latin"),
    ("lav", "Latvian"),
    ("lit", "Lithuanian"),
    ("ltz", "Luxembourgish"),
    ("mac", "Macedonian"),
    ("mal", "Malayalam"),
    ("mao", "Māori"),
    ("mar", "Marathi"),
    ("may", "Malay"),
    ("mlt", "Maltese"),
    ("mon", "Mongolian"),
    ("mul", "Multiple languages"),
    ("nep", "Nepali"),
    ("nno", "Norwegian Nynorsk"),
    ("nob", "Norwegian Bokmål"),
    ("nor", "Norwegian"),
    ("pan", "Punjabi"),
    ("per", "Persian"),
    ("pol", "Polish"),
    ("por", "Portuguese"),
    ("roh", "Romansh"),
    ("rum", "Romanian"),
    ("rus", "Russian"),
    ("san", "Sanskrit"),
    ("slo", "Slovak"),
    ("slv", "Slovenian"),
    ("spa", "Spanish"),
    ("srp", "Serbian"),
    ("swa", "Swahili"),
    ("swe", "Swedish"),
    ("tam", "Tamil"),
    ("tel", "Telugu"),
    ("tgl", "Tagalog"),
    ("tha", "Thai"),
    ("tib", "Tibetan"),
    ("tur", "Turkish"),
    ("ukr", "Ukrainian"),
    ("urd", "Urdu"),
    ("vie", "Vietnamese"),
    ("wel", "Welsh"),
    ("yid", "Yiddish"),
    ("zxx", "No language"),
];

/// Converts a tag such as `en-GB` to an ISO 639-2 code. Empty if there isn't one.
pub fn from_tag(tag: &str) -> String {
    let code = tag
        .split(['-', '_'])
        .next()
        .unwrap_or_default()
        .trim()
        .to_ascii_lowercase();
    match code.len() {
        2 => second_of_pair(CODES, &code).unwrap_or_default().to_owned(),
        3 if is_code(&code) => second_of_pair(TERMINOLOGICAL, &code)
            .map(str::to_owned)
            .unwrap_or(code),
        _ => String::new(),
    }
}

/// Converts an ISO 639-2 code to a tag for HTML and OPDS, which prefer two letters.
pub fn to_tag(code: &str) -> &str {
    let mut words = CODES.split_ascii_whitespace();
    while let (Some(short), Some(long)) = (words.next(), words.next()) {
        if long == code {
            return short;
        }
    }
    code
}

/// The English name for an ISO 639-2 code. Empty if it isn't a common language.
pub fn name(code: &str) -> &'static str {
    NAMES
        .iter()
        .find(|(known, _)| *known == code)
        .map_or("", |(_, name)| name)
}

/// The ISO 639-2 code for an English name, such as `english`. Empty if it isn't a common language.
pub fn from_name(name: &str) -> String {
    let name = name.trim();
    let found = NAMES
        .iter()
        .find(|(_, known)| known.eq_ignore_ascii_case(name));
    found.map_or("", |(code, _)| code).to_owned()
}

/// Whether this has the form of an ISO 639-2 code.
pub fn is_code(code: &str) -> bool {
    code.len() == 3 && code.bytes().all(|b| b.is_ascii_lowercase())
}

fn second_of_pair(pairs: &'static str, first: &str) -> Option<&'static str> {
    let mut words = pairs.split_ascii_whitespace();
    while let (Some(key), Some(value)) = (words.next(), words.next()) {
        if key == first {
            return Some(value);
        }
    }
    None
}

/// Whether this looks like a BCP 47 tag, such as `zh-Hant`.
pub fn is_tag(text: &str) -> bool {
    let mut parts = text.split('-');
    let primary = parts.next().unwrap_or_default();
    (2..=3).contains(&primary.len())
        && primary.bytes().all(|b| b.is_ascii_alphabetic())
        && parts.all(|p| (1..=8).contains(&p.len()) && p.bytes().all(|b| b.is_ascii_alphanumeric()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tags_convert_to_marc_codes_and_back() {
        for (tag, code) in [
            ("en-GB", "eng"),
            ("de", "ger"),
            ("deu", "ger"),
            ("FR_ca", "fre"),
            ("grc", "grc"),
            ("xx", ""),
            ("english", ""),
            ("", ""),
        ] {
            assert_eq!(from_tag(tag), code, "{tag}");
        }
        assert_eq!(to_tag("ger"), "de");
        assert_eq!(to_tag("grc"), "grc");
        assert_eq!(name("ger"), "German");
        assert_eq!(name("tlh"), "");
        assert!(is_code("eng"));
        assert!(!is_code("ENG"));
        assert!(!is_code("en"));
    }

    #[test]
    fn code_tables_are_complete_pairs() {
        for (table, length) in [(CODES, 2), (TERMINOLOGICAL, 3)] {
            let words: Vec<_> = table.split_ascii_whitespace().collect();
            for pair in words.chunks(2) {
                assert_eq!((pair[0].len(), pair[1].len()), (length, 3), "{pair:?}");
            }
        }
    }
}
