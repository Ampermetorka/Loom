use super::{as_string, items, named, time_fields::word};
use crate::model::Value;
use crate::session::Session;
use crate::values::{Error, Result, Values};

const SERIES_LIMIT: usize = 256;
const BASE_DEPTH: usize = 32;

type Said = (String, String);

#[derive(Default)]
struct Options {
    title: String,
    error: String,
    loading: bool,
}

fn options(values: Values<'_>, value: Value, depth: usize) -> Result<Options> {
    if depth > BASE_DEPTH {
        return Err(Error::Limit("chart options depth"));
    }
    let mut found = match named(values, value, "_base")? {
        Some(base) => options(values, base, depth + 1)?,
        None => Options::default(),
    };
    let text = |name| named(values, value, name)?.map_or(Ok(None), |v| as_string(values, v));
    if let Some(title) = text("title")? {
        found.title = title;
    }
    if let Some(error) = text("error")? {
        found.error = error;
    }
    if let Some(loading) = named(values, value, "loading")? {
        found.loading = values.truth(loading)?;
    }
    Ok(found)
}

fn type_name(raw: &str) -> &'static str {
    match raw {
        "area" | "filled" | "lineArea" => "area",
        "stackedArea" | "stacked_area" => "stackedArea",
        "bars" | "groupedBars" | "grouped_bars" => "bars",
        "stackedBars" | "stacked_bars" | "bar" => "stackedBars",
        "percent" | "percentArea" | "percent_area" => "percent",
        "step" | "stepBars" | "step_bars" | "hourlyStep" | "twoAxisStep" => "step",
        "pie" => "pie",
        _ => "line",
    }
}

pub fn plot(session: &Session<'_>, value: Value, kind: &str, count: Option<usize>) -> Result<Said> {
    let found = options(session.values(), value, 0)?;
    let label = if found.title.is_empty() { "Chart".to_owned() } else { found.title };
    let said = if !found.error.is_empty() {
        found.error
    } else if found.loading {
        word(session, "Loading")
    } else {
        let name = type_name(kind);
        count.map_or_else(|| name.to_owned(), |count| format!("{name}, {count} series"))
    };
    Ok((label, said))
}

pub fn range(span: loom_charts::Span) -> Said {
    let percent = |v: f64| (v * 100.0).round() as i64;
    ("Chart range".to_owned(), format!("{}%–{}%", percent(span.lower), percent(span.upper)))
}

pub fn legend(values: Values<'_>, series: Value) -> Result<Said> {
    let mut names = Vec::new();
    for (index, &item) in items(values, series)?.iter().take(SERIES_LIMIT).enumerate() {
        if !matches!(item, Value::Record(_)) {
            continue;
        }
        let mut name = None;
        for key in ["name", "title", "id"] {
            if name.is_none() && let Some(found) = named(values, item, key)? {
                name = as_string(values, found)?;
            }
        }
        names.push(name.unwrap_or_else(|| format!("y{index}")));
    }
    Ok(shown(&names))
}

pub fn shown(names: &[String]) -> Said {
    ("Chart series".to_owned(), names.join(", "))
}
