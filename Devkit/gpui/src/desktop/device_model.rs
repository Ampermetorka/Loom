use safer_ffi::prelude::*;
use std::fs;

const PLACEHOLDERS: [&str; 12] = ["system product name", "product name", "to be filled", "default string", "o.e.m", "oem", "not applicable", "not specified", "undefined", "invalid", "none", "unknown"];
const PORTABLES: [i64; 6] = [8, 9, 10, 14, 31, 32];
const DESKTOPS: [i64; 9] = [3, 4, 5, 6, 7, 13, 15, 16, 35];

fn device_model(read: impl Fn(&str) -> Option<String>) -> String {
    for field in ["product_name", "product_family", "board_name"] {
        let words = read(field).unwrap_or_default().split_whitespace().collect::<Vec<_>>().join(" ");
        let lower = words.to_lowercase();
        if words.chars().count() > 1 && !PLACEHOLDERS.iter().any(|placeholder| lower.starts_with(placeholder)) {
            return words.chars().take(64).collect();
        }
    }
    let chassis = read("chassis_type").and_then(|kind| kind.trim().parse().ok()).unwrap_or(0);
    let name = if PORTABLES.contains(&chassis) {
        "Laptop"
    } else if DESKTOPS.contains(&chassis) {
        "Desktop"
    } else {
        "Linux"
    };
    name.into()
}

#[ffi_export]
pub fn loom_device_model() -> usize {
    super::files::opened(device_model(|field| fs::read_to_string(format!("/sys/class/dmi/id/{field}")).ok()).into_bytes())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_name_of_the_machine_is_never_empty() {
        let name = |fields: &[(&str, &str)]| {
            device_model(|field| fields.iter().find(|(name, _)| *name == field).map(|(_, value)| value.to_string()))
        };
        assert_eq!(name(&[("product_name", "ThinkPad  X1 Carbon\n")]), "ThinkPad X1 Carbon");
        assert_eq!(name(&[("product_name", "To Be Filled By O.E.M.\n"), ("product_family", "System Product Name"), ("board_name", "B550M")]), "B550M");
        assert_eq!(name(&[("product_name", "Default string"), ("chassis_type", "10\n")]), "Laptop");
        assert_eq!(name(&[("chassis_type", "3")]), "Desktop");
        assert_eq!(name(&[]), "Linux");
        assert!(loom_device_model() > 0);
    }
}
