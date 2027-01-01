use safer_ffi::prelude::*;

const NAMELESS: &str = "PC";
const PLACEHOLDERS: [&str; 16] = [
    "allseries", "defaultstring", "invalid", "na", "none", "notapplicable", "notavailable", "notdefined", "notspecified", "oem",
    "systemmanufacturer", "systemproductname", "systemversion", "type1productconfigid", "undefined", "unknown",
];
const COMPANIES: [&str; 11] = ["co", "computer", "corp", "corporation", "electronics", "gmbh", "inc", "international", "limited", "ltd", "technology"];

#[derive(Default)]
struct Firmware {
    vendor: String,
    product: String,
    version: String,
    board_vendor: String,
    board: String,
}

fn letters(text: &str) -> String {
    text.to_lowercase().chars().filter(|letter| letter.is_alphanumeric()).collect()
}

fn words(text: &str) -> Vec<&str> {
    let known = letters(text);
    if !known.contains(char::is_alphabetic) || known.starts_with("tobefilled") || PLACEHOLDERS.contains(&known.as_str()) {
        return Vec::new();
    }
    let separates = |letter: char| letter.is_whitespace() || letter.is_control() || letter == '_';
    let mut words: Vec<_> = text.split(separates).filter(|word| !word.is_empty()).collect();
    words.dedup_by_key(|word| word.to_lowercase());
    words
}

fn title(model: &[&str], vendor: &str) -> Option<String> {
    let first = model.first()?.to_lowercase();
    let vendor = vendor.replace(',', " ");
    let mut maker = words(&vendor);
    while maker.len() > 1 && maker.last().is_some_and(|word| COMPANIES.contains(&letters(word).as_str())) {
        maker.pop();
    }
    let brand = maker.first().map(|word| word.to_lowercase());
    if brand.is_some_and(|brand| brand.starts_with(&first) || first.starts_with(&brand)) {
        maker.clear();
    }
    maker.extend(model);
    Some(maker.join(" "))
}

impl Firmware {
    fn name(&self) -> String {
        let has_sold_name = self.vendor.to_lowercase().starts_with("lenovo") && self.version.trim() != "1.0";
        let sold = if has_sold_name { words(&self.version) } else { Vec::new() };
        let model = if sold.is_empty() { words(&self.product) } else { sold };
        title(&model, &self.vendor).or_else(|| title(&words(&self.board), &self.board_vendor)).unwrap_or_else(|| NAMELESS.to_owned())
    }
}

#[cfg(target_os = "windows")]
fn registered(read: impl Fn(&str) -> Option<String>) -> Firmware {
    let text = |name| read(name).unwrap_or_default();
    Firmware {
        vendor: text("SystemManufacturer"),
        product: text("SystemProductName"),
        version: text("SystemVersion"),
        board_vendor: text("BaseBoardManufacturer"),
        board: text("BaseBoardProduct"),
    }
}

#[cfg(target_os = "windows")]
fn firmware() -> Firmware {
    let key = windows_registry::LOCAL_MACHINE.open(r"HARDWARE\DESCRIPTION\System\BIOS").ok();
    registered(|name| key.as_ref()?.get_string(name).ok())
}

#[cfg(target_os = "linux")]
fn described(root: &std::path::Path, people: Option<&str>) -> Firmware {
    use std::{fs::File, io::Read};
    let contents = |path: &str, limit| {
        let mut text = Vec::new();
        _ = File::open(root.join(path)).and_then(|file| file.take(limit).read_to_end(&mut text));
        String::from_utf8_lossy(&text).into_owned()
    };
    let line = |path: &str| contents(path, 128).split(['\0', '\n', '\r']).find(|line| !line.is_empty()).unwrap_or_default().to_owned();
    let firmware = |name| line(&format!("sys/class/dmi/id/{name}"));
    let product = [firmware("product_name"), line("proc/device-tree/model")].into_iter().find(|name| !name.is_empty());
    let host = || host_name(&contents("etc/machine-info", 4096), people?);
    Firmware {
        vendor: firmware("sys_vendor"),
        product: product.or_else(host).unwrap_or_default(),
        version: firmware("product_version"),
        board_vendor: firmware("board_vendor"),
        board: firmware("board_name"),
    }
}

#[cfg(target_os = "linux")]
fn host_name(info: &str, people: &str) -> Option<String> {
    let name: String = info.lines().rev().find_map(|line| line.strip_prefix("PRETTY_HOSTNAME="))?.chars().take(64).collect();
    let name = name.trim_matches(['"', '\'', ' ']);
    let lower = name.to_lowercase();
    let people = people.to_lowercase();
    let mut people = people.split(|letter: char| !letter.is_alphanumeric()).filter(|word| word.chars().count() > 2 && *word != "root");
    let is_personal = lower.contains("'s ") || lower.contains("\u{2019}s ") || people.any(|word| lower.contains(word));
    (!is_personal).then(|| name.to_owned())
}

#[cfg(target_os = "linux")]
fn people(status: &str, accounts: &str) -> Option<String> {
    let id = status.lines().find_map(|line| line.strip_prefix("Uid:"))?.split_whitespace().next()?;
    let account = accounts.lines().map(|line| line.split(':').collect::<Vec<_>>()).find(|account| account.get(2) == Some(&id))?;
    Some(format!("{} {}", account[0], account.get(4)?))
}

#[cfg(target_os = "linux")]
fn firmware() -> Firmware {
    use super::process_usage::read;
    let account = people(&read("/proc/self/status"), &read("/etc/passwd"));
    let names = ["USER", "LOGNAME"].map(|name| std::env::var(name).unwrap_or_default());
    described("/".as_ref(), account.map(|account| format!("{account} {}", names.join(" "))).as_deref())
}

#[ffi_export]
pub fn loom_device_model(found: extern "C" fn(char_p::Raw)) {
    if let Ok(name) = char_p::Box::try_from(firmware().name()) {
        found(name.as_ref().into());
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn computer([vendor, product, version]: [&str; 3], [board_vendor, board]: [&str; 2]) -> String {
        let [vendor, product, version, board_vendor, board] = [vendor, product, version, board_vendor, board].map(str::to_owned);
        Firmware { vendor, product, version, board_vendor, board }.name()
    }

    #[test]
    fn a_computer_is_named_as_it_is_sold() {
        for (firmware, name) in [
            (["Dell Inc.", "XPS 13 9310", ""], "Dell XPS 13 9310"),
            (["HP", "HP EliteBook 840 G8 Notebook PC", ""], "HP EliteBook 840 G8 Notebook PC"),
            (["LENOVO", "20XW004AUS", "ThinkPad X1 Carbon Gen 9"], "LENOVO ThinkPad X1 Carbon Gen 9"),
            (["LENOVO", "82B1", "Lenovo Legion 5 15ARH05H"], "Lenovo Legion 5 15ARH05H"),
            (["LENOVO", "82JU", "INVALID"], "LENOVO 82JU"),
            (["LENOVO", "82JU", "1.0"], "LENOVO 82JU"),
            (["ASUSTeK COMPUTER INC.", "ASUS TUF Gaming A15 FA506IU_FA506IU", "1.0"], "ASUS TUF Gaming A15 FA506IU"),
            (["Micro-Star International Co.,Ltd.", "GS65 Stealth Thin 8RF", "REV:1.0"], "Micro-Star GS65 Stealth Thin 8RF"),
            (["QEMU", "Standard PC (Q35 + ICH9, 2009)", "pc-q35-8.2"], "QEMU Standard PC (Q35 + ICH9, 2009)"),
        ] {
            assert_eq!(computer(firmware, [""; 2]), name);
        }
    }

    #[test]
    fn a_computer_built_from_parts_is_named_after_its_board() {
        let asus = "ASUSTeK COMPUTER INC.";
        assert_eq!(computer(["To Be Filled By O.E.M."; 3], ["ASRock", "B450M Pro4"]), "ASRock B450M Pro4");
        assert_eq!(computer(["System manufacturer", "System Product Name", "System Version"], [asus, "PRIME B450M-A"]), "ASUSTeK PRIME B450M-A");
        assert_eq!(computer(["ASUS", "All Series", ""], [asus, "Z97-A"]), "ASUSTeK Z97-A");
    }

    #[test]
    fn firmware_without_a_name_still_gives_one() {
        for text in ["", "\n", "\0", "Default string", "To be filled by O.E.M.", "O.E.M.", "N/A", "Not Applicable", "0123456789"] {
            assert_eq!(computer([text; 3], [text; 2]), "PC", "{text}");
        }
    }

    #[cfg(target_os = "windows")]
    #[test]
    fn the_registry_names_the_computer() {
        let name = |values: &[(&str, &str)]| {
            registered(|wanted| values.iter().find(|(name, _)| *name == wanted).map(|(_, value)| (*value).to_owned())).name()
        };
        let sold = [("SystemManufacturer", "LENOVO"), ("SystemProductName", "20XW004AUS"), ("SystemVersion", "ThinkPad X1 Carbon Gen 9")];
        assert_eq!(name(&sold), "LENOVO ThinkPad X1 Carbon Gen 9");
        let board = [("SystemProductName", "System Product Name"), ("BaseBoardManufacturer", "ASRock"), ("BaseBoardProduct", "B450M Pro4")];
        assert_eq!(name(&board), "ASRock B450M Pro4");
        assert_eq!(name(&[]), "PC");
        let Firmware { vendor, product, version, board_vendor, board } = firmware();
        assert!([vendor, product, version, board_vendor, board].iter().any(|text| !text.is_empty()));
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn linux_names_the_computer_from_its_files() {
        use crate::desktop::test_folder::TestFolder;
        let name = |files: &[(&str, &str)]| {
            let root = TestFolder::new();
            for (path, text) in files {
                root.write(path, text);
            }
            described(root.path("").as_ref(), Some("maria Maria Petrova")).name()
        };
        let [vendor, product, version, serial] = ["sys_vendor", "product_name", "product_version", "product_serial"].map(|name| format!("sys/class/dmi/id/{name}"));
        let [board_vendor, board] = ["board_vendor", "board_name"].map(|name| format!("sys/class/dmi/id/{name}"));
        let info = "etc/machine-info";
        assert_eq!(name(&[(&vendor, "Dell Inc.\n"), (&product, "XPS 13 9310\n"), (&serial, "SN12345\n")]), "Dell XPS 13 9310");
        assert_eq!(name(&[(&vendor, "LENOVO\n"), (&product, "20XW004AUS\n"), (&version, "ThinkPad X1 Carbon Gen 9\n")]), "LENOVO ThinkPad X1 Carbon Gen 9");
        assert_eq!(name(&[(&product, "System Product Name\n"), (&board_vendor, "ASRock\n"), (&board, "B450M Pro4\n")]), "ASRock B450M Pro4");
        assert_eq!(name(&[(&vendor, "QEMU\n"), (&product, "Standard PC (Q35 + ICH9, 2009)\n")]), "QEMU Standard PC (Q35 + ICH9, 2009)");
        assert_eq!(name(&[("proc/device-tree/model", "Raspberry Pi 5 Model B Rev 1.0\0")]), "Raspberry Pi 5 Model B Rev 1.0");
        assert_eq!(name(&[(info, "CHASSIS=laptop\nPRETTY_HOSTNAME=\"Living Room PC\"\n")]), "Living Room PC");
        for personal in ["Maria's ThinkPad", "Petrova laptop", "maria-desktop", "Ann\u{2019}s machine"] {
            assert_eq!(name(&[(info, &format!("PRETTY_HOSTNAME=\"{personal}\"\n"))]), "PC", "{personal}");
        }
        assert_eq!(name(&[]), "PC");
        assert!(name(&[(&product, &"Very Long Model ".repeat(40))]).chars().count() <= 128);
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn a_host_name_is_used_only_when_the_names_of_its_person_are_known() {
        use crate::desktop::test_folder::TestFolder;
        let accounts = "root:x:0:0:root:/root:/bin/sh\nmaria:x:1000:1000:Maria Petrova,,,:/home/maria:/bin/sh\n";
        let status = |id| format!("Name:\ttelegram\nUid:\t{id}\t0\t0\t0\n");
        assert_eq!(people(&status(1000), accounts).as_deref(), Some("maria Maria Petrova,,,"));
        assert_eq!(people(&status(1001), accounts), None);
        let root = TestFolder::new();
        root.write("etc/machine-info", "PRETTY_HOSTNAME=\"Living Room PC\"\n");
        assert_eq!(described(root.path("").as_ref(), None).name(), "PC");
    }

    #[test]
    fn this_computer_has_a_name() {
        assert!(!firmware().name().is_empty());
    }
}
