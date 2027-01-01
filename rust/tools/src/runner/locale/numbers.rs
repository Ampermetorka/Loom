use super::{English, Region, russian_locale};

const SYMBOLS: [(&str, &str); 21] = [
    ("AUD", "A$"),
    ("BRL", "R$"),
    ("CAD", "CA$"),
    ("CNY", "CN¥"),
    ("EUR", "€"),
    ("GBP", "£"),
    ("HKD", "HK$"),
    ("ILS", "₪"),
    ("INR", "₹"),
    ("KRW", "₩"),
    ("MXN", "MX$"),
    ("NZD", "NZ$"),
    ("PHP", "₱"),
    ("TWD", "NT$"),
    ("VND", "₫"),
    ("XAF", "FCFA\u{a0}"),
    ("XCD", "EC$"),
    ("XCG", "Cg.\u{a0}"),
    ("XOF", "F\u{202f}CFA\u{a0}"),
    ("XPF", "CFPF\u{a0}"),
    ("XXX", "¤"),
];

fn currency_digits(code: &str) -> i32 {
    match code {
        "ADP" | "AFN" | "ALL" | "BIF" | "BYR" | "CLP" | "COP" | "DJF" | "ESP" | "GNF" | "IDR"
        | "IQD" | "IRR" | "ISK" | "ITL" | "JPY" | "KMF" | "KPW" | "KRW" | "LAK" | "LBP" | "LUF"
        | "MGA" | "MGF" | "MMK" | "MRO" | "PKR" | "PYG" | "RSD" | "RWF" | "SLL" | "SOS" | "STD"
        | "SYP" | "TMM" | "TRL" | "UGX" | "UYI" | "VND" | "VUV" | "XAF" | "XOF" | "XPF" | "YER"
        | "ZMK" | "ZWD" => 0,
        "BHD" | "JOD" | "KWD" | "LYD" | "OMR" | "TND" => 3,
        "CLF" | "UYW" => 4,
        _ => 2,
    }
}

#[derive(Clone, Copy)]
pub(super) struct NumberSeparators {
    pub(super) decimal: &'static str,
    pub(super) grouping: &'static str,
    min_grouped_digits: i32,
    percent_suffix: &'static str,
    minus: &'static str,
    digits: &'static [char; 10],
}

impl NumberSeparators {
    const ENGLISH: Self = Self {
        decimal: ".",
        grouping: ",",
        min_grouped_digits: 4,
        percent_suffix: "%",
        minus: "-",
        digits: &['0', '1', '2', '3', '4', '5', '6', '7', '8', '9'],
    };
    const DOT_GROUPING: Self = Self {
        decimal: ",",
        grouping: ".",
        min_grouped_digits: 4,
        ..Self::ENGLISH
    };
    const DOT_GROUPING_FROM_FIVE: Self = Self {
        min_grouped_digits: 5,
        ..Self::DOT_GROUPING
    };
    const NONBREAKING_SPACE_GROUPING: Self = Self {
        decimal: ",",
        grouping: "\u{a0}",
        min_grouped_digits: 4,
        ..Self::ENGLISH
    };
    const NONBREAKING_SPACE_GROUPING_FROM_FIVE: Self = Self {
        min_grouped_digits: 5,
        ..Self::NONBREAKING_SPACE_GROUPING
    };
    const NARROW_NONBREAKING_SPACE_GROUPING: Self = Self {
        decimal: ",",
        grouping: "\u{202f}",
        min_grouped_digits: 4,
        ..Self::ENGLISH
    };

    const fn with_percent_suffix(self, percent_suffix: &'static str) -> Self {
        Self {
            percent_suffix,
            ..self
        }
    }

    pub(super) fn named(name: &str) -> Option<Self> {
        let identifier = name
            .strip_suffix(".UTF-8")
            .or_else(|| name.strip_suffix(".utf8"))
            .unwrap_or(name);
        match identifier {
            "ar" => Some(Self {
                minus: "\u{200e}-",
                percent_suffix: "\u{200e}%\u{200e}",
                ..Self::ENGLISH
            }),
            "ar_EG" | "ar-EG" => Some(Self {
                decimal: "٫",
                grouping: "٬",
                minus: "\u{61c}-",
                percent_suffix: "٪\u{61c}",
                digits: &['٠', '١', '٢', '٣', '٤', '٥', '٦', '٧', '٨', '٩'],
                ..Self::ENGLISH
            }),
            "fa" | "fa_IR" | "fa-IR" => Some(Self {
                decimal: "٫",
                grouping: "٬",
                minus: "\u{200e}−",
                percent_suffix: "٪",
                digits: &['۰', '۱', '۲', '۳', '۴', '۵', '۶', '۷', '۸', '۹'],
                ..Self::ENGLISH
            }),
            "he" | "he_IL" | "he-IL" => Some(Self {
                minus: "\u{200e}-",
                ..Self::ENGLISH
            }),
            "de" | "de_DE" | "de-DE" => Some(Self::DOT_GROUPING.with_percent_suffix("\u{a0}%")),
            "nl" | "nl_NL" | "nl-NL" | "pt" | "pt_BR" | "pt-BR" => Some(Self::DOT_GROUPING),
            "es" | "es_ES" | "es-ES" => {
                Some(Self::DOT_GROUPING_FROM_FIVE.with_percent_suffix("\u{a0}%"))
            }
            "it" | "it_IT" | "it-IT" => Some(Self::DOT_GROUPING_FROM_FIVE),
            "fr" | "fr_FR" | "fr-FR" => {
                Some(Self::NARROW_NONBREAKING_SPACE_GROUPING.with_percent_suffix("\u{a0}%"))
            }
            "fr_CA" | "fr-CA" => {
                Some(Self::NONBREAKING_SPACE_GROUPING.with_percent_suffix("\u{a0}%"))
            }
            "hu" | "hu_HU" | "hu-HU" => Some(Self::NONBREAKING_SPACE_GROUPING_FROM_FIVE),
            "ja" | "ja_JP" | "ja-JP" | "ko" | "ko_KR" | "ko-KR"
            | "zh" | "zh_CN" | "zh-CN" | "zh_Hans" | "zh-Hans" | "zh_Hans_CN"
            | "zh-Hans-CN" => Some(Self::ENGLISH),
            "uk" | "uk_UA" | "uk-UA" => Some(Self::NONBREAKING_SPACE_GROUPING),
            "sv" | "sv_SE" | "sv-SE" => Some(Self {
                minus: "−",
                percent_suffix: "\u{a0}%",
                ..Self::NONBREAKING_SPACE_GROUPING
            }),
            "en_RU" | "en-RU" => Some(Self::NONBREAKING_SPACE_GROUPING.with_percent_suffix("\u{a0}%")),
            "en_DE" | "en-DE" => Some(Self::DOT_GROUPING.with_percent_suffix("\u{a0}%")),
            "en_UA" | "en-UA" => Some(Self::NONBREAKING_SPACE_GROUPING),
            "en_CA" | "en-CA" => Some(Self::ENGLISH),
            _ if russian_locale(name) => Some(Self::NONBREAKING_SPACE_GROUPING.with_percent_suffix("\u{a0}%")),
            _ if identifier.split_once(['_', '-']).is_some() => {
                let (code, region) = identifier.split_once(['_', '-'])?;
                if code == "en" {
                    return English::named(name).map(|_| Self::ENGLISH);
                }
                let region = Region::named(region)?;
                let base = Self::named(code)?;
                if code == "fa" {
                    return Some(base);
                }
                let (decimal, grouping) = match region {
                    Region::Us | Region::Gb => (".", ","),
                    Region::De => (",", "."),
                    Region::Ru | Region::Ua => (",", "\u{a0}"),
                };
                let mut made = Self { decimal, grouping, ..base };
                if code == "es" && region == Region::Us {
                    made.percent_suffix = "%";
                    made.min_grouped_digits = 4;
                }
                if code == "ru" && region == Region::Ua {
                    made.min_grouped_digits = 5;
                }
                Some(made)
            }
            _ => English::named(name).map(|_| Self::ENGLISH),
        }
    }

    pub(super) fn percent_suffix(self) -> &'static str {
        self.percent_suffix
    }
}

pub(super) struct Decimal {
    negative: bool,
    digits: Vec<u8>,
    point: i32,
}

impl From<i64> for Decimal {
    fn from(value: i64) -> Self {
        let digits = value.unsigned_abs().to_string().into_bytes();
        Self {
            negative: value < 0,
            point: digits.len() as i32,
            digits,
        }
    }
}

impl From<f64> for Decimal {
    fn from(value: f64) -> Self {
        let mut text = format!("{:e}", value.abs());
        loom_numbers::even_tie(value, &mut text);
        let (digits, exponent) = text.split_once('e').unwrap_or((&text, "0"));
        Self {
            negative: value.is_sign_negative(),
            digits: digits.bytes().filter(u8::is_ascii_digit).collect(),
            point: exponent.parse::<i32>().unwrap_or(0) + 1,
        }
    }
}

impl Decimal {
    fn round(&mut self, places: i32) {
        let keep = self.point + places;
        if keep >= self.digits.len() as i32 {
            return;
        }
        if keep < 0 {
            self.digits.clear();
            return;
        }
        let keep = keep as usize;
        let dropped = self.digits.split_off(keep);
        let rest = dropped[1..].iter().any(|&d| d != b'0');
        let odd = self.digits.last().is_some_and(|d| d % 2 == 1);
        if dropped[0] < b'5' || dropped[0] == b'5' && !rest && !odd {
            return;
        }
        for digit in self.digits.iter_mut().rev() {
            if *digit < b'9' {
                *digit += 1;
                return;
            }
            *digit = b'0';
        }
        self.digits.insert(0, b'1');
        self.point += 1;
    }

    fn at(&self, index: i32) -> usize {
        usize::try_from(index)
            .ok()
            .and_then(|index| self.digits.get(index))
            .map_or(0, |&digit| usize::from(digit - b'0'))
    }

    pub(super) fn write(self, least: i32, most: i32, before: &str, after: &str) -> String {
        self.write_separated(least, most, before, after, NumberSeparators::ENGLISH)
    }

    pub(super) fn write_separated(
        mut self,
        least: i32,
        most: i32,
        before: &str,
        after: &str,
        separators: NumberSeparators,
    ) -> String {
        self.round(most);
        let first = self.digits.iter().take_while(|&&d| d == b'0').count() as i32;
        let whole = (self.point - first).max(1);
        let grouping = if whole >= separators.min_grouped_digits {
            separators.grouping
        } else {
            ""
        };
        let mut text = String::from(if self.negative { separators.minus } else { "" });
        text.push_str(before);
        for left in (0..whole).rev() {
            text.push(separators.digits[self.at(self.point - 1 - left)]);
            if left > 0 && left % 3 == 0 {
                text.push_str(grouping);
            }
        }
        let mut shown = most;
        while shown > least && self.at(self.point + shown - 1) == 0 {
            shown -= 1;
        }
        if shown > 0 {
            text.push_str(separators.decimal);
            text.extend((0..shown).map(|i| separators.digits[self.at(self.point + i)]));
        }
        text.push_str(after);
        text
    }

    pub(super) fn currency(self, code: &str, english: English) -> String {
        let digits = currency_digits(code);
        let named = SYMBOLS.iter().find(|(name, _)| *name == code);
        let symbol = match (code, english) {
            ("USD", English::American) => "$".to_owned(),
            ("USD", _) => "US$".to_owned(),
            ("JPY", English::American) => "¥".to_owned(),
            ("JPY", _) => "JP¥".to_owned(),
            _ => named.map_or_else(
                || format!("{code}\u{a0}"),
                |(_, symbol)| (*symbol).to_owned(),
            ),
        };
        if english != English::Russia {
            return self.write(digits, digits, &symbol, "");
        }
        let separators = NumberSeparators::NONBREAKING_SPACE_GROUPING;
        let after = format!("\u{a0}{}", symbol.trim_end_matches('\u{a0}'));
        self.write_separated(digits, digits, "", &after, separators)
    }
}

pub(super) fn scaled(bytes: f64) -> (f64, usize) {
    let powers = [1.0, 1e3, 1e6, 1e9, 1e12, 1e15];
    let mut index = if bytes < 1.0 {
        0
    } else {
        (bytes.log10() / 3.0).min(5.0) as usize
    };
    if index < 5 && (bytes / powers[index] * 10.0).round_ties_even() >= 10_000.0 {
        index += 1;
    }
    (bytes / powers[index], index)
}

#[derive(Clone, Copy)]
pub(super) enum FileSize {
    English,
    EnglishRussia,
    Swedish,
    Italian,
    Dutch,
    Spanish,
    Portuguese,
    Ukrainian,
    Russian,
    German,
    French,
    CanadianFrench,
    Japanese,
    Hungarian,
    Korean,
    Chinese,
}

impl FileSize {
    pub(super) fn named(name: &str) -> Option<Self> {
        let identifier = name
            .strip_suffix(".UTF-8")
            .or_else(|| name.strip_suffix(".utf8"))
            .unwrap_or(name);
        match identifier {
            "ru" | "ru_RU" | "ru-RU" => Some(Self::Russian),
            "de" | "de_DE" | "de-DE" => Some(Self::German),
            "fr" | "fr_FR" | "fr-FR" => Some(Self::French),
            "fr_CA" | "fr-CA" => Some(Self::CanadianFrench),
            "ja" | "ja_JP" | "ja-JP" => Some(Self::Japanese),
            "hu" | "hu_HU" | "hu-HU" => Some(Self::Hungarian),
            "ko" | "ko_KR" | "ko-KR" => Some(Self::Korean),
            "zh" | "zh_CN" | "zh-CN" | "zh_Hans" | "zh-Hans" | "zh_Hans_CN"
            | "zh-Hans-CN" => Some(Self::Chinese),
            "sv" | "sv_SE" | "sv-SE" => Some(Self::Swedish),
            "it" | "it_IT" | "it-IT" => Some(Self::Italian),
            "nl" | "nl_NL" | "nl-NL" => Some(Self::Dutch),
            "es" | "es_ES" | "es-ES" => Some(Self::Spanish),
            "pt" | "pt_BR" | "pt-BR" => Some(Self::Portuguese),
            "uk" | "uk_UA" | "uk-UA" => Some(Self::Ukrainian),
            "en_CA" | "en-CA" => Some(Self::English),
            _ => English::named(identifier).map(|english| match english {
                English::Russia => Self::EnglishRussia,
                _ => Self::English,
            }),
        }
    }

    fn separators(self) -> NumberSeparators {
        match self {
            Self::Russian | Self::CanadianFrench | Self::Swedish | Self::Ukrainian | Self::EnglishRussia => {
                NumberSeparators::NONBREAKING_SPACE_GROUPING
            }
            Self::Hungarian => NumberSeparators::NONBREAKING_SPACE_GROUPING_FROM_FIVE,
            Self::German | Self::Dutch | Self::Portuguese => NumberSeparators::DOT_GROUPING,
            Self::Italian | Self::Spanish => NumberSeparators::DOT_GROUPING_FROM_FIVE,
            Self::French => NumberSeparators::NARROW_NONBREAKING_SPACE_GROUPING,
            Self::English | Self::Japanese | Self::Korean | Self::Chinese => NumberSeparators::ENGLISH,
        }
    }

    fn unit(self, exponent: usize, count: f64) -> &'static str {
        if exponent == 0 {
            let tenths = (count * 10.0).round_ties_even() as u32;
            let whole = tenths / 10;
            return match self {
                Self::Ukrainian if !tenths.is_multiple_of(10) => "байта",
                Self::Ukrainian if (11..=14).contains(&(whole % 100)) => "байтів",
                Self::Ukrainian if whole % 10 == 1 => "байт",
                Self::Ukrainian if (2..=4).contains(&(whole % 10)) => "байти",
                Self::Ukrainian => "байтів",
                Self::Russian if !tenths.is_multiple_of(10) => "байта",
                Self::Russian if (12..=14).contains(&(whole % 100)) => "байт",
                Self::Russian if (2..=4).contains(&(whole % 10)) => "байта",
                Self::Russian => "байт",
                Self::French | Self::CanadianFrench if whole < 2 => "octet",
                Self::French | Self::CanadianFrench => "octets",
                Self::German => "Byte",
                Self::Japanese => "バイト",
                Self::Hungarian => "bájt",
                Self::Korean => "바이트",
                Self::Chinese => "字节",
                Self::Swedish | Self::Italian | Self::Dutch => "byte",
                Self::Portuguese if whole < 2 => "byte",
                Self::English | Self::EnglishRussia | Self::Spanish if tenths == 10 => "byte",
                Self::English | Self::EnglishRussia | Self::Spanish | Self::Portuguese => "bytes",
            };
        }
        match self {
            Self::Russian | Self::Ukrainian => ["кБ", "МБ", "ГБ", "ТБ", "ПБ"][exponent.min(5) - 1],
            Self::French | Self::CanadianFrench => {
                ["ko", "Mo", "Go", "To", "Po"][exponent.min(5) - 1]
            }
            _ => ["kB", "MB", "GB", "TB", "PB"][exponent.min(5) - 1],
        }
    }
}

pub(super) fn file_size(count: f64, exponent: usize, locale: FileSize) -> String {
    let number = Decimal::from(count).write_separated(0, 1, "", "", locale.separators());
    let separator = match (locale, exponent) {
        (FileSize::French, 0) | (FileSize::CanadianFrench, _) => "\u{a0}",
        (FileSize::French, _) => "\u{202f}",
        (FileSize::German, 0) if number == "1" => "\u{a0}",
        (FileSize::German, 3) => "\u{a0}",
        (FileSize::Japanese | FileSize::Chinese, 0) | (FileSize::Korean, _) => "",
        _ => " ",
    };
    format!("{number}{separator}{}", locale.unit(exponent, count))
}

pub(super) fn plural(count: i64, unit: &str) -> String {
    let number = Decimal::from(count).write(0, 0, "", "");
    format!("{number} {unit}{}", if count == 1 { "" } else { "s" })
}

pub(super) fn short_duration(seconds: f64, locale: FullDuration) -> String {
    let total = seconds as i64;
    let mut rest = total;
    let mut smallest = 1;
    let mut shown = 0;
    for length in [86_400, 3_600, 60, 1] {
        if rest >= length && shown < 2 {
            smallest = length;
            shown += 1;
        }
        rest %= length;
    }
    let mut rest = (total + smallest / 2) / smallest * smallest;
    let mut parts = Vec::new();
    let units = locale.short_units(rest / 86_400);
    for (length, unit) in [86_400, 3_600, 60, 1].into_iter().zip(units) {
        if rest >= length || length == 1 && parts.is_empty() {
            parts.push(Decimal::from(rest / length).write(0, 0, "", unit));
        }
        rest %= length;
    }
    locale.join_short(parts)
}

#[derive(Clone, Copy)]
pub(super) enum FullDuration {
    English,
    Russian,
    Spanish,
    German,
    French,
    CanadianFrench,
    Japanese,
    Korean,
    Chinese,
    Hungarian,
    Italian,
    Portuguese,
    Dutch,
    Ukrainian,
    Swedish,
    CanadianEnglish,
}

impl FullDuration {
    pub(super) fn named(name: &str) -> Option<Self> {
        let identifier = name
            .strip_suffix(".UTF-8")
            .or_else(|| name.strip_suffix(".utf8"))
            .unwrap_or(name);
        if NumberSeparators::named(identifier).is_none() && English::named(identifier).is_none() {
            return None;
        }
        let code = identifier.split(['_', '-']).next().unwrap_or(identifier);
        match code {
            "ru" => Some(Self::Russian),
            "es" => Some(Self::Spanish),
            "de" => Some(Self::German),
            "fr" if matches!(identifier, "fr_CA" | "fr-CA") => Some(Self::CanadianFrench),
            "fr" => Some(Self::French),
            "ja" => Some(Self::Japanese),
            "ko" => Some(Self::Korean),
            "zh" => Some(Self::Chinese),
            "hu" => Some(Self::Hungarian),
            "it" => Some(Self::Italian),
            "pt" => Some(Self::Portuguese),
            "nl" => Some(Self::Dutch),
            "uk" => Some(Self::Ukrainian),
            "sv" => Some(Self::Swedish),
            "en" if matches!(identifier, "en_CA" | "en-CA") => Some(Self::CanadianEnglish),
            _ => English::named(identifier)
                .filter(|&english| english != English::Russia)
                .map(|_| Self::English),
        }
    }

    pub(super) fn write(self, seconds: i64) -> String {
        let mut rest = seconds;
        let mut parts = Vec::new();
        for (length, unit) in [(3_600, 0), (60, 1), (1, 2)] {
            if rest >= length || length == 1 && parts.is_empty() {
                let count = rest / length;
                parts.push(self.full_part(count, unit));
            }
            rest %= length;
        }
        self.join_full(parts)
    }

    fn full_part(self, count: i64, unit: usize) -> String {
        let separators = match self {
            Self::German | Self::Portuguese | Self::Dutch => NumberSeparators::DOT_GROUPING,
            Self::Spanish | Self::Italian => NumberSeparators::DOT_GROUPING_FROM_FIVE,
            Self::French => NumberSeparators::NARROW_NONBREAKING_SPACE_GROUPING,
            Self::CanadianFrench | Self::Swedish => NumberSeparators::NONBREAKING_SPACE_GROUPING,
            Self::Hungarian => NumberSeparators::NONBREAKING_SPACE_GROUPING_FROM_FIVE,
            _ => NumberSeparators::ENGLISH,
        };
        let number = Decimal::from(count).write_separated(0, 0, "", "", separators);
        match self {
            Self::English | Self::CanadianEnglish => plural(count, ["hour", "minute", "second"][unit]),
            Self::Russian => {
                let names = [
                    ["час", "часа", "часов"],
                    ["минута", "минуты", "минут"],
                    ["секунда", "секунды", "секунд"],
                ];
                let form = match (count % 100, count % 10) {
                    (11..=14, _) => 2,
                    (_, 1) => 0,
                    (_, 2..=4) => 1,
                    _ => 2,
                };
                let number = Decimal::from(count).write_separated(
                    0,
                    0,
                    "",
                    "",
                    NumberSeparators::NONBREAKING_SPACE_GROUPING,
                );
                format!("{number} {}", names[unit][form])
            }
            Self::Spanish => {
                let names = ["hora", "minuto", "segundo"];
                format!("{number} {}{}", names[unit], if count == 1 { "" } else { "s" })
            }
            Self::German => {
                let names = [
                    ["Stunde", "Stunden"],
                    ["Minute", "Minuten"],
                    ["Sekunde", "Sekunden"],
                ];
                format!("{number} {}", names[unit][usize::from(count != 1)])
            }
            Self::French | Self::CanadianFrench => {
                let names = [
                    ["\u{a0}heure", "\u{a0}heures"],
                    [" minute", " minutes"],
                    ["\u{a0}seconde", "\u{a0}secondes"],
                ];
                format!("{number}{}", names[unit][usize::from(count != 1)])
            }
            Self::Japanese => format!("{number} {}", ["時間", "分", "秒"][unit]),
            Self::Korean => format!("{number}{}", ["시간", "분", "초"][unit]),
            Self::Chinese => format!("{number}{}", ["小时", "分钟", "秒钟"][unit]),
            Self::Hungarian => format!("{number} {}", ["óra", "perc", "másodperc"][unit]),
            Self::Italian => {
                let names = [
                    ["ora", "ore"],
                    ["minuto", "minuti"],
                    ["secondo", "secondi"],
                ];
                format!("{number} {}", names[unit][usize::from(count != 1)])
            }
            Self::Portuguese => {
                let names = ["hora", "minuto", "segundo"];
                format!("{number} {}{}", names[unit], if count == 1 { "" } else { "s" })
            }
            Self::Dutch => {
                let names = ["uur", "minuut", "seconde"];
                let plural = ["uur", "minuten", "seconden"];
                format!("{number} {}", if count == 1 { names[unit] } else { plural[unit] })
            }
            Self::Swedish => {
                let names = [
                    ["timme", "timmar"],
                    ["minut", "minuter"],
                    ["sekund", "sekunder"],
                ];
                format!("{number} {}", names[unit][usize::from(count != 1)])
            }
            Self::Ukrainian => {
                let names = [
                    ["година", "години", "годин"],
                    ["хвилина", "хвилини", "хвилин"],
                    ["секунда", "секунди", "секунд"],
                ];
                let form = match (count % 100, count % 10) {
                    (11..=14, _) => 2,
                    (_, 1) => 0,
                    (_, 2..=4) => 1,
                    _ => 2,
                };
                let number = Decimal::from(count).write_separated(
                    0,
                    0,
                    "",
                    "",
                    NumberSeparators::NONBREAKING_SPACE_GROUPING,
                );
                format!("{number} {}", names[unit][form])
            }
        }
    }

    fn join_full(self, parts: Vec<String>) -> String {
        let conjunction = match self {
            Self::Spanish => Some(" y "),
            Self::German => Some(" und "),
            Self::French | Self::CanadianFrench => Some(" et "),
            Self::Hungarian => Some(" és "),
            Self::Italian | Self::Portuguese => Some(" e "),
            Self::Dutch => Some(" en "),
            Self::Ukrainian => Some(" і "),
            _ => None,
        };
        match self {
            Self::Russian if parts.len() == 2 => parts.join(" "),
            Self::German if parts.len() == 2 => parts.join(", "),
            Self::Japanese | Self::Korean => parts.join(" "),
            Self::Chinese => parts.concat(),
            _ => match conjunction {
                Some(conjunction) if parts.len() == 2 => parts.join(conjunction),
                Some(conjunction) if parts.len() > 2 => {
                    format!("{}{}{}", parts[..parts.len() - 1].join(", "), conjunction, parts.last().unwrap())
                }
                _ => parts.join(", "),
            },
        }
    }

    fn short_units(self, days: i64) -> [&'static str; 4] {
        match self {
            Self::English => ["d", "h", "m", "s"],
            Self::Russian => [" д.", " ч", " мин", " с"],
            Self::CanadianEnglish | Self::German => ["d", "h", "min", "s"],
            Self::French => ["j", "h", "min", "s"],
            Self::CanadianFrench => ["j", "h", "m", "s"],
            Self::Spanish => [" d", " h", " min", " s"],
            Self::Italian => [" g", " h", " min", " s"],
            Self::Portuguese if days == 1 => [" dia", "h", "min", "s"],
            Self::Portuguese => [" dias", "h", "min", "s"],
            Self::Dutch => [" d", " u", " m", " s"],
            Self::Hungarian => [" nap", " ó", " p", " mp"],
            Self::Ukrainian => ["\u{202f}д", "\u{202f}г", "\u{202f}хв", "\u{202f}с"],
            Self::Swedish => ["\u{202f}d", "\u{202f}h", "\u{202f}m", "\u{202f}s"],
            Self::Japanese => ["日", "時間", "分", "秒"],
            Self::Korean => ["일", "시간", "분", "초"],
            Self::Chinese => ["天", "小时", "分钟", "秒"],
        }
    }

    fn join_short(self, parts: Vec<String>) -> String {
        match self {
            Self::Dutch => parts.join(", "),
            Self::Japanese | Self::Chinese => parts.concat(),
            _ => parts.join(" "),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hungarian_groups_numbers_from_five_digits() {
        for name in ["hu", "hu_HU", "hu-HU", "hu_HU.UTF-8"] {
            let separators = NumberSeparators::named(name).expect(name);
            for (number, expected) in [
                (999_i64, "999"),
                (1_000, "1000"),
                (-1_000, "-1000"),
                (1_234, "1234"),
                (10_000, "10\u{a0}000"),
                (-99_999, "-99\u{a0}999"),
                (1_234_567, "1\u{a0}234\u{a0}567"),
            ] {
                let text = Decimal::from(number).write_separated(0, 3, "", "", separators);
                assert_eq!(text, expected, "{name}");
            }
            for (number, places, expected) in [
                (999.9995, 3, "1000"),
                (1_234.5, 3, "1234,5"),
                (9_999.9999, 3, "10\u{a0}000"),
                (12_345.678, 1, "12\u{a0}345,7"),
            ] {
                let text = Decimal::from(number).write_separated(0, places, "", "", separators);
                assert_eq!(text, expected, "{name}");
            }
            for (fraction, places, expected) in [
                (10.0, 0, "1000%"),
                (12.3456, 0, "1235%"),
                (12.3456, 1, "1234,6%"),
                (100.0, 0, "10\u{a0}000%"),
            ] {
                let text = Decimal::from(fraction * 100.0).write_separated(
                    0,
                    places,
                    "",
                    separators.percent_suffix(),
                    separators,
                );
                assert_eq!(text, expected, "{name}");
            }
        }
        let hungarian = FileSize::named("hu_HU").unwrap();
        for (bytes, expected) in [
            (1e18, "1000 PB"),
            (1.23456e18, "1234,6 PB"),
            (1e21, "1\u{a0}000\u{a0}000 PB"),
        ] {
            let (count, exponent) = scaled(bytes);
            assert_eq!(file_size(count, exponent, hungarian), expected);
        }
    }

    #[test]
    fn canadian_french_groups_numbers_with_a_no_break_space() {
        for name in ["fr_CA", "fr-CA", "fr_CA.UTF-8"] {
            let separators = NumberSeparators::named(name).expect(name);
            for (number, expected) in [
                (999_i64, "999"),
                (1_000, "1\u{a0}000"),
                (-1_000, "-1\u{a0}000"),
                (1_234_567, "1\u{a0}234\u{a0}567"),
            ] {
                let text = Decimal::from(number).write_separated(0, 3, "", "", separators);
                assert_eq!(text, expected, "{name}");
            }
            for (number, places, expected) in [
                (999.9995, 3, "1\u{a0}000"),
                (1_234.5, 3, "1\u{a0}234,5"),
                (12_345.678, 1, "12\u{a0}345,7"),
            ] {
                let text = Decimal::from(number).write_separated(0, places, "", "", separators);
                assert_eq!(text, expected, "{name}");
            }
            for (fraction, places, expected) in [
                (0.5, 0, "50\u{a0}%"),
                (10.0, 0, "1\u{a0}000\u{a0}%"),
                (12.3456, 1, "1\u{a0}234,6\u{a0}%"),
                (1e6, 0, "100\u{a0}000\u{a0}000\u{a0}%"),
            ] {
                let text = Decimal::from(fraction * 100.0).write_separated(
                    0,
                    places,
                    "",
                    separators.percent_suffix(),
                    separators,
                );
                assert_eq!(text, expected, "{name}");
            }
        }
        for name in ["fr", "fr_FR", "fr-FR"] {
            let separators = NumberSeparators::named(name).expect(name);
            let text = Decimal::from(1_234_567_i64).write_separated(0, 3, "", "", separators);
            assert_eq!(text, "1\u{202f}234\u{202f}567", "{name}");
        }
    }

    #[test]
    fn ukrainian_full_durations_join_the_last_two_units() {
        let duration = FullDuration::named("uk_UA").unwrap();
        assert_eq!(duration.write(3_600), "1 година");
        assert_eq!(duration.write(3_601), "1 година і 1 секунда");
        assert_eq!(duration.write(3_661), "1 година, 1 хвилина і 1 секунда");
        assert_eq!(duration.write(3_600_061), "1\u{a0}000 годин, 1 хвилина і 1 секунда");
    }

    #[test]
    fn full_durations_group_thousands_of_hours_as_the_locale_does() {
        for (name, thousand, many) in [
            ("de_DE", "1.000 Stunden", "277.777 Stunden"),
            ("es_ES", "1000 horas", "277.777 horas"),
            (
                "fr_FR",
                "1\u{202f}000\u{a0}heures",
                "277\u{202f}777\u{a0}heures",
            ),
            (
                "fr_CA",
                "1\u{a0}000\u{a0}heures",
                "277\u{a0}777\u{a0}heures",
            ),
            ("hu_HU", "1000 óra", "277\u{a0}777 óra"),
            ("it_IT", "1000 ore", "277.777 ore"),
            ("nl_NL", "1.000 uur", "277.777 uur"),
            ("pt_BR", "1.000 horas", "277.777 horas"),
            ("en_US", "1,000 hours", "277,777 hours"),
            ("ja_JP", "1,000 時間", "277,777 時間"),
            ("ru_RU", "1\u{a0}000 часов", "277\u{a0}777 часов"),
        ] {
            let duration = FullDuration::named(name).expect(name);
            assert_eq!(duration.write(3_600_000), thousand, "{name}");
            assert_eq!(duration.write(999_997_200), many, "{name}");
            assert!(duration.write(3_596_400).starts_with("999"), "{name}");
        }
        let spanish = FullDuration::named("es").unwrap();
        assert_eq!(spanish.write(8_640_000), "2400 horas");
        assert_eq!(spanish.write(86_400_000), "24.000 horas");
        assert_eq!(spanish.write(3_600_001), "1000 horas y 1 segundo");
    }
}
