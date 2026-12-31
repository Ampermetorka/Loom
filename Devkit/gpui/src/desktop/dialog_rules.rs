use icu_properties::{CodePointMapData, CodePointSetData, props::{BidiControl, GeneralCategory}};
use icu_segmenter::GraphemeClusterSegmenter;
use std::collections::HashSet;
use super::{clipboard::file_path, pasteboard::windows::file_address};

const PICK_FOLDERS: u32 = 0x20;
const MULTIPLE: u32 = 0x200;

pub(super) struct DialogInput<'a> {
    pub save: bool,
    pub options: u32,
    pub title: &'a str,
    pub button: &'a str,
    pub folder: &'a str,
    pub name: &'a str,
    pub extensions: Option<Vec<&'a str>>,
    pub types: Vec<&'a str>,
}

pub(super) struct DialogFields {
    pub options: u32,
    pub title: String,
    pub button: String,
    pub folder: String,
    pub name: String,
    pub extension: String,
    pub filters: Vec<(String, String)>,
}

impl DialogInput<'_> {
    pub fn fields(self) -> DialogFields {
        let extensions = self.extensions.as_deref().map(usable_extensions);
        let allowed = extensions.as_deref().unwrap_or_default();
        let filter = if !self.save && self.options & PICK_FOLDERS != 0 {
            None
        } else if extensions.is_some() {
            filter_patterns(allowed)
        } else if self.save {
            None
        } else {
            media_filter(&self.types)
        };
        let (name, extension) = if self.save {
            let name = suggested_name(self.name, allowed).unwrap_or_default();
            let extension = allowed.first().map(String::as_str)
                .or_else(|| suffix(&name).filter(|ext| extension_allowed(ext)))
                .unwrap_or_default().to_owned();
            (name, extension)
        } else {
            (String::new(), String::new())
        };
        DialogFields {
            options: if self.save {
                0x84a | if filter.is_some() { 0x4 } else { 0 }
            } else {
                0x1848 | (self.options & (PICK_FOLDERS | MULTIPLE))
            },
            title: label(self.title).into(),
            button: label(self.button).replace('&', "&&"),
            folder: initial_directory(self.folder).unwrap_or_default(),
            name,
            extension,
            filters: filter.into_iter().collect(),
        }
    }
}

fn label(value: &str) -> &str {
    if value.contains('\0') { "" } else { value }
}

fn extension_allowed(value: &str) -> bool {
    let category = CodePointMapData::<GeneralCategory>::new();
    !value.is_empty() && !value.ends_with('.') &&
        !value.chars().any(|c| c == ' ' || disallowed(c) || ";[]".contains(c) || category.get(c) == GeneralCategory::Format)
}

fn extension_key(value: &str) -> String {
    loom_strings::canonical(&value.chars().flat_map(char::to_lowercase).collect::<String>()).into_owned()
}

fn usable_extensions(values: &[&str]) -> Vec<String> {
    let mut keys = HashSet::new();
    values.iter().map(|value| value.trim_start_matches('.')).filter(|value| {
        extension_allowed(value) && keys.insert(extension_key(value))
    }).map(str::to_owned).collect()
}

fn filter_patterns(extensions: &[String]) -> Option<(String, String)> {
    let patterns: Vec<_> = extensions.iter().map(|value| format!("*.{value}")).collect();
    (!patterns.is_empty()).then(|| (patterns.join(", "), patterns.join(";")))
}

fn media_filter(types: &[&str]) -> Option<(String, String)> {
    let groups = [
        ("public.image", "Images", "jpg jpeg jpe jfif png heic heif tiff tif gif webp bmp ico psd svg"),
        ("public.movie", "Videos", "mp4 mpg4 3gp 3gpp 3g2 3gp2 mov qt m4v mkv webm avi"),
        ("public.audio", "Audio", "mp3 wav m4a ogg aac aiff aif flac caf opus oga"),
    ];
    if types.is_empty() || types.iter().any(|kind| !groups.iter().any(|(id, _, _)| id == kind)) {
        return None;
    }
    let mut names = Vec::new();
    let mut patterns = Vec::new();
    for (id, label, extensions) in groups {
        if types.contains(&id) {
            names.push(label);
            patterns.extend(extensions.split_ascii_whitespace().map(|ext| format!("*.{ext}")));
        }
    }
    Some((names.join(", "), patterns.join(";")))
}

pub(super) fn disallowed(c: char) -> bool {
    c.is_control() || "<>:\"/\\|?*".contains(c) || CodePointSetData::new::<BidiControl>().contains(c)
}

fn device_name(value: &str) -> bool {
    let stem = value.split('.').next().unwrap_or("").trim_end_matches(' ').to_ascii_uppercase();
    matches!(stem.as_str(), "CON" | "PRN" | "AUX" | "NUL" | "CONIN$" | "CONOUT$") ||
        stem.strip_prefix("COM").or_else(|| stem.strip_prefix("LPT"))
            .is_some_and(|number| matches!(number, "1" | "2" | "3" | "4" | "5" | "6" | "7" | "8" | "9" | "¹" | "²" | "³"))
}

fn suffix(value: &str) -> Option<&str> {
    let (stem, suffix) = value.rsplit_once('.')?;
    (!stem.is_empty()).then_some(suffix)
}

fn preferred_suffix<'a>(name: &'a str, extensions: &[String]) -> Option<&'a str> {
    let keys: HashSet<_> = extensions.iter().map(|extension| extension_key(extension)).collect();
    let longest = extensions.iter().map(String::len).max()? * 4;
    name.rmatch_indices('.')
        .take_while(|(index, _)| name.len() - index - 1 <= longest)
        .filter(|(index, _)| keys.contains(&extension_key(&name[index + 1..])))
        .last()
        .map(|(index, _)| &name[index..])
}

fn suggested_name(wished: &str, extensions: &[String]) -> Option<String> {
    let mut name = String::new();
    let mut start = 0;
    for end in GraphemeClusterSegmenter::new().segment_str(wished).skip(1) {
        let cluster = &wished[start..end];
        if cluster.chars().any(disallowed) {
            name.push('_');
        } else {
            name.push_str(cluster);
        }
        start = end;
    }
    name.truncate(name.trim_end_matches(['.', ' ']).len());
    if name.is_empty() { return None; }
    if let Some(first) = extensions.first() && preferred_suffix(&name, extensions).is_none() {
        name.push('.');
        name.push_str(first);
    }
    if device_name(&name) {
        name.insert(0, '_');
    }
    if name.encode_utf16().count() <= 255 { return Some(name); }

    let tail = preferred_suffix(&name, extensions)
        .or_else(|| suffix(&name).map(|ext| &name[name.len() - ext.len() - 1..])).unwrap_or("");
    let limit = 255usize.checked_sub(tail.encode_utf16().count())?;
    let stem = &name[..name.len() - tail.len()];
    let end = GraphemeClusterSegmenter::new().segment_str(stem)
        .take_while(|&end| stem[..end].encode_utf16().count() <= limit).last().filter(|&end| end != 0)?;
    let mut shortened = format!("{}{tail}", &stem[..end]);
    shortened.truncate(shortened.trim_end_matches(['.', ' ']).len());
    if shortened.is_empty() || device_name(&shortened) { return None; }
    Some(shortened)
}

fn initial_directory(address: &str) -> Option<String> {
    if let Some(rest) = address.get(5..).and_then(|rest| rest.strip_prefix("//")) {
        let server = rest.split('/').next().unwrap_or_default().to_ascii_lowercase();
        if server.contains(['@', ':', '\\']) || ["%40", "%3a", "%5c"].iter().any(|escaped| server.contains(escaped)) {
            return None;
        }
    }
    let mut path = file_path(address.as_bytes())?;
    if path.len() > 3 && path.ends_with('\\') {
        path.pop();
    }
    Some(path)
}

pub(super) fn selection(paths: Vec<String>, save: bool, options: u32) -> Option<Vec<String>> {
    if paths.is_empty() || (paths.len() > 1 && (save || options & MULTIPLE == 0)) {
        return None;
    }
    let folder = |address: String| if options & PICK_FOLDERS == 0 || address.ends_with('/') { address } else { address + "/" };
    paths.iter().map(|path| file_address(path).map(folder)).collect()
}

fn mime_extension(value: &str) -> Option<String> {
    let value = value.trim().trim_start_matches('.').to_lowercase();
    (!value.is_empty() && !value.contains("..") && !value.contains(['/', '\\', '\0'])).then_some(value)
}

fn mime_type(value: &str) -> Option<String> {
    let value = value.trim().to_lowercase();
    let (main, sub) = value.split_once('/')?;
    let token = |text: &str| !text.is_empty() && text.bytes().all(|byte| byte.is_ascii_alphanumeric() || b"!#$&^_.+-".contains(&byte));
    (!value.contains("..") && token(main) && token(sub)).then_some(value)
}

pub(super) fn association(value: &str, extension_to_mime: bool, read: impl FnOnce(&str, &str) -> Option<String>) -> Option<String> {
    if extension_to_mime {
        let extension = mime_extension(value)?;
        let value = read(&format!(".{extension}"), "Content Type")?;
        mime_type(&value)
    } else {
        let mime = mime_type(value)?;
        let value = read(&format!(r"MIME\Database\Content Type\{mime}"), "Extension")?;
        mime_extension(&value)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn open() -> DialogInput<'static> {
        DialogInput { save: false, options: 0, title: "", button: "", folder: "", name: "", extensions: None, types: vec![] }
    }

    #[test]
    fn dialog_rules_lookup_mime_associations_with_normalized_keys_and_values() {
        assert_eq!(association(" .JPG\n", true, |key, name| {
            assert_eq!((key, name), (".jpg", "Content Type"));
            Some(" IMAGE/JPEG\n".into())
        }).as_deref(), Some("image/jpeg"));
        assert_eq!(association(" IMAGE/JPEG\n", false, |key, name| {
            assert_eq!((key, name), (r"MIME\Database\Content Type\image/jpeg", "Extension"));
            Some(" .JPG\n".into())
        }).as_deref(), Some("jpg"));
        for invalid in ["", "...", "../jpg", r"a\b", "j\0pg", "a..b"] {
            assert_eq!(association(invalid, true, |_, _| panic!("invalid extension queried the registry")), None);
            assert_eq!(association("image/jpeg", false, |_, _| Some(invalid.into())), None);
        }
        for invalid in ["", "image", "image/", "/jpeg", "a/b/c", "image/..", r"image\jpg", "image/j\0pg", "a/ b"] {
            assert_eq!(association(invalid, false, |_, _| panic!("invalid MIME type queried the registry")), None);
            assert_eq!(association("jpg", true, |_, _| Some(invalid.into())), None);
        }
    }

    #[test]
    fn dialog_rules_choose_windows_flags_and_only_filter_files() {
        assert_eq!(open().fields().options, 0x1848);
        let folder = DialogInput { options: PICK_FOLDERS | MULTIPLE, extensions: Some(vec!["png"]), ..open() }.fields();
        assert_eq!(folder.options, 0x1a68);
        assert!(folder.filters.is_empty());

        let save = DialogInput { save: true, options: PICK_FOLDERS | MULTIPLE, ..open() }.fields();
        assert_eq!(save.options, 0x84a);
        assert!(save.extension.is_empty());
        let typed = DialogInput { save: true, name: "palette", extensions: Some(vec!["tgskin"]), ..open() }.fields();
        assert_eq!(typed.options, 0x84e);
        assert_eq!(typed.name, "palette.tgskin");
        assert_eq!(typed.extension, "tgskin");
    }

    #[test]
    fn dialog_rules_escape_labels_but_keep_title_literal() {
        let fields = DialogInput { title: "Pick 100%20 & open", button: "Save 100% & close", ..open() }.fields();
        assert_eq!(fields.title, "Pick 100%20 & open");
        assert_eq!(fields.button, "Save 100% && close");
        let empty = DialogInput { title: "a\0b", ..open() }.fields();
        assert!(empty.title.is_empty());
        assert!(empty.button.is_empty());
    }

    #[test]
    fn dialog_rules_convert_drive_and_share_folders_without_dropping_authority_fields() {
        for (url, path) in [
            ("file:///C:/Users/Example/", r"C:\Users\Example"),
            ("file:///C:/", r"C:\"),
            ("file://LOCALHOST/D:/My%20Files/", r"D:\My Files"),
            ("file:///D:/100%2520/", r"D:\100%20"),
            ("file://localhost/share/folder/", r"\\localhost\share\folder"),
            ("file://server/share/folder/", r"\\server\share\folder"),
        ] {
            assert_eq!(initial_directory(url).as_deref(), Some(path), "{url}");
        }
        for url in [
            "https://example.test/dir", "file:///home/test", "file://account@localhost/C:/test",
            "file://server:8080/share/folder", "file:///C:/x%2fy", "file:///C:/x%5Cy",
            "file:///C:/x%00y", "file:///C:/x?y", "file:///C:/x#y",
        ] {
            assert_eq!(initial_directory(url), None, "{url}");
        }
    }

    #[test]
    fn dialog_rules_normalize_filters_keep_explicit_priority_and_group_media() {
        let explicit = DialogInput {
            extensions: Some(vec![".png", "JPG", "PNG", "*.bad", "", "mp4", "a;b", "a/b", "zip.", "a\0b", "%20"]),
            types: vec!["public.image"],
            ..open()
        }.fields();
        assert_eq!(explicit.filters, [("*.png, *.JPG, *.mp4, *.%20".into(), "*.png;*.JPG;*.mp4;*.%20".into())]);
        let equivalent = DialogInput { extensions: Some(vec!["Étxt", "e\u{301}txt"]), ..open() }.fields();
        assert_eq!(equivalent.filters, [("*.Étxt".into(), "*.Étxt".into())]);
        assert!(DialogInput { extensions: Some(vec!["..", "a;b"]), types: vec!["public.image"], ..open() }.fields().filters.is_empty());
        assert!(DialogInput { extensions: Some(vec![""]), types: vec!["public.image"], ..open() }.fields().filters.is_empty());
        assert!(DialogInput { types: vec!["public.image", "unknown"], ..open() }.fields().filters.is_empty());
        let images = DialogInput { types: vec!["public.image"], ..open() }.fields().filters;
        let movies = DialogInput { types: vec!["public.movie"], ..open() }.fields().filters;
        let both = DialogInput { types: vec!["public.movie", "public.image", "public.image"], ..open() }.fields().filters;
        assert_eq!(both[0], ("Images, Videos".into(), format!("{};{}", images[0].1, movies[0].1)));
        for alias in ["*.heif", "*.heic", "*.ico", "*.psd", "*.svg"] {
            assert!(images[0].1.split(';').any(|ext| ext == alias));
            assert!(!movies[0].1.split(';').any(|ext| ext == alias));
        }
        assert!(movies[0].1.split(';').any(|ext| ext == "*.qt"));
        assert!(!images[0].1.split(';').any(|ext| ext == "*.qt"));
    }

    #[test]
    fn dialog_rules_suggest_a_valid_name_and_type() {
        for (wished, exts, expected) in [
            ("", "txt", None), (" ... ", "txt", None), ("draft", "txt", Some("draft.txt")),
            ("draft.TXT", "txt", Some("draft.TXT")),
            ("photo.Kpg", "kpg", Some("photo.Kpg")),
            ("photo.E\u{301}xt", "éxt", Some("photo.E\u{301}xt")),
            ("report.ΟΣ", "οσ", Some("report.ΟΣ")), ("report.οσ", "ΟΣ", Some("report.οσ")),
            ("a<b>c:d\"e/f\\g|h?i*j", "txt", Some("a_b_c_d_e_f_g_h_i_j.txt")),
            ("Deck *️⃣2️⃣", "tgskin", Some("Deck _2️⃣.tgskin")), ("draft. . ", "png", Some("draft.png")),
            ("CON", "txt", Some("_CON.txt")), ("con.txt", "", Some("_con.txt")),
            ("LpT9.archive.log", "", Some("_LpT9.archive.log")), ("COM¹", "tgskin", Some("_COM¹.tgskin")),
            ("com².txt", "txt", Some("_com².txt")), ("lpt³.archive.log", "", Some("_lpt³.archive.log")),
            ("nul  .txt", "txt", Some("_nul  .txt")), ("AUX.\u{301}log", "", Some("_AUX.\u{301}log")),
            ("conin$", "", Some("_conin$")), ("CONOUT$", "", Some("_CONOUT$")),
            ("COM10", "txt", Some("COM10.txt")), ("LPT⁴.txt", "", Some("LPT⁴.txt")),
            (" COM1.txt", "", Some(" COM1.txt")), ("my.COM¹.txt", "", Some("my.COM¹.txt")),
            ("console", "txt", Some("console.txt")), ("東京", "pdf", Some("東京.pdf")),
            ("a\u{7}b", "", Some("a_b")), ("\u{2066}invoice\u{2069}\u{202e}fdp.exe. ", "", Some("_invoice__fdp.exe")),
        ] {
            let extensions = usable_extensions(&exts.split('\n').collect::<Vec<_>>());
            assert_eq!(suggested_name(wished, &extensions).as_deref(), expected, "{wished}");
        }

        for (name, expected) in [
            ("photo.jpg", "jpg"), ("Annual.DOCX", "DOCX"), ("a.tar.gz", "gz"), ("data.fozz", "fozz"),
            ("Makefile", ""), (".gitignore", ""), ("name.", ""), ("Report v1.2 final", ""), ("", ""),
        ] {
            let fields = DialogInput { save: true, name, ..open() }.fields();
            assert_eq!(fields.extension, expected, "{name}");
        }
        let typed = DialogInput { save: true, name: "photo.jpg", extensions: Some(vec!["png"]), ..open() }.fields();
        assert_eq!(typed.extension, "png");

        let combining = DialogInput { save: true, name: "note", extensions: Some(vec![".\u{301}txt", "\u{301}txt"]), ..open() }.fields();
        assert_eq!(combining.extension, "\u{301}txt");
        assert_eq!(combining.name, "note.\u{301}txt");
        assert_eq!(combining.filters[0].1, "*.\u{301}txt");
        let compound = DialogInput { save: true, name: "archive.", extensions: Some(vec![".zip.", "tar.gz", "txt.."]), ..open() }.fields();
        assert_eq!(compound.extension, "tar.gz");
        assert_eq!(compound.name, "archive.tar.gz");
        assert_eq!(compound.filters[0].1, "*.tar.gz");
    }

    #[test]
    fn dialog_rules_fit_a_save_name_without_cutting_a_grapheme_or_suffix() {
        let stem = "😀".repeat(125);
        for (suffix, exts, expected) in [
            ("a.PNG", "png", "a.PNG"), ("😀b", "png", ".png"), ("a    long", "", "a"),
            ("ab👨‍👩‍👧‍👦.zip", "", "a.zip"), ("long.\u{301}txt", "", ".\u{301}txt"),
            ("ab.Kpg", "kpg", "a.Kpg"),
        ] {
            let extensions = usable_extensions(&exts.split('\n').collect::<Vec<_>>());
            assert_eq!(suggested_name(&format!("{stem}{suffix}"), &extensions), Some(format!("{stem}{expected}")));
        }
        assert!(suggested_name(&format!("CONtent.{}", "x".repeat(251)), &[]).is_none());
        assert!(suggested_name(&format!("a.{}", "x".repeat(254)), &[]).is_none());
    }

    #[test]
    fn dialog_rules_reject_extensions_with_format_controls() {
        for control in ['\u{200b}', '\u{200c}', '\u{200d}', '\u{feff}', '\u{200e}', '\u{202e}', '\u{2067}'] {
            let invalid = format!("p{control}ng");
            let fields = DialogInput {
                save: true, name: "photo", extensions: Some(vec![&invalid, "jpg"]), ..open()
            }.fields();
            assert_eq!(fields.name, "photo.jpg");
            assert_eq!(fields.extension, "jpg");
            assert_eq!(fields.filters[0].1, "*.jpg");
        }
    }

    #[test]
    fn dialog_rules_bound_suffix_matching_and_preserve_inner_dots() {
        let name = format!("a{}x.txt", ".".repeat(1_000_000));
        let expected = format!("a{}.txt", ".".repeat(250));
        let inner_dot = "a".repeat(250);
        for extensions in [vec![], vec!["txt".to_owned()]] {
            assert_eq!(suggested_name(&name, &extensions).as_deref(), Some(expected.as_str()));
            assert_eq!(suggested_name(&format!("{inner_dot}.x.txt"), &extensions), Some(format!("{inner_dot}..txt")));
        }
        assert_eq!(preferred_suffix("photo.cafe\u{301}", &["CAFÉ".to_owned()]), Some(".cafe\u{301}"));
    }

    #[test]
    fn dialog_rules_keep_unicode_drive_and_share_boundaries_in_both_directions() {
        let paths = [
            (r"\\?\UNC\server\́share\a%2F.txt", "file:////server/%CC%81share/a%252F.txt"),
            (r"\\?\D:\̈file.txt", "file:///D:/%CC%88file.txt"),
            (r"\\?\C:\Users\Example\Отчёт №1.txt", "file:///C:/Users/Example/%D0%9E%D1%82%D1%87%D1%91%D1%82%20%E2%84%961.txt"),
        ];
        for (native, url) in paths {
            assert_eq!(selection(vec![native.into()], false, 0), Some(vec![url.to_owned()]));
        }
        for native in [r"C:\́album", r"D:\photos\️2026", r"\\server\́share\#100%", r"\\server\share\̈folder"] {
            let urls = selection(vec![native.into()], false, PICK_FOLDERS).unwrap();
            assert!(urls[0].ends_with('/'));
            assert_eq!(initial_directory(&urls[0]).as_deref(), Some(native));
        }
        let long = format!("{}daily.txt", "folder\\".repeat(50));
        for prefix in [r"\\fileserver\team\", r"C:\"] {
            let native = format!("{prefix}{long}");
            let urls = selection(vec![native.clone()], true, 0).unwrap();
            assert_eq!(initial_directory(&urls[0]), Some(native));
        }
    }

    #[test]
    fn dialog_rules_reject_the_entire_selection_when_one_path_or_the_count_is_invalid() {
        for invalid in [
            "", r"relative\file.txt", "C:relative.txt", "C:/bad.txt", r"\\.\PhysicalDrive0",
            r"\\?\Volume{01234567}\file.txt", r"\\server", r"\\server\",
            r"\\server\\́file", r"\\.\́share\file", "https://example.test/a",
        ] {
            assert_eq!(selection(vec![invalid.into()], false, 0), None, "{invalid}");
            assert_eq!(selection(vec![r"C:\valid.txt".into(), invalid.into()], false, MULTIPLE), None, "{invalid}");
        }
        let pair = vec![r"\\?\uNc\fileserver\share\a b.txt".into(), r"C:\b.txt".into()];
        assert!(selection(vec![], false, MULTIPLE).is_none());
        assert!(selection(pair.clone(), false, 0).is_none());
        assert!(selection(pair.clone(), true, MULTIPLE).is_none());
        assert_eq!(selection(pair.clone(), false, MULTIPLE), Some(vec![
            "file:////fileserver/share/a%20b.txt".into(), "file:///C:/b.txt".into(),
        ]));
        let too_long = format!(r"C:\{}", "x".repeat(32765));
        assert_eq!(selection(vec![too_long], true, 0), None);
    }

    #[test]
    fn dialog_rules_offer_one_compound_type_when_opening_and_saving() {
        let fields = |save| DialogInput {
            save, name: "archive.", extensions: Some(vec![".zip.", "tar.gz", "txt.."]), ..open()
        }.fields();
        let (opened, saved) = (fields(false), fields(true));
        assert_eq!(opened.filters, [("*.tar.gz".into(), "*.tar.gz".into())]);
        assert_eq!(saved.filters, opened.filters);
        assert_eq!((saved.name.as_str(), saved.extension.as_str()), ("archive.tar.gz", "tar.gz"));
    }

    #[test]
    fn dialog_rules_offer_every_picture_and_film_for_a_photo() {
        let fields = DialogInput { types: vec!["public.image", "public.movie"], ..open() }.fields();
        let patterns = "*.jpg;*.jpeg;*.jpe;*.jfif;*.png;*.heic;*.heif;*.tiff;*.tif;*.gif;*.webp;*.bmp;*.ico;*.psd;*.svg;\
            *.mp4;*.mpg4;*.3gp;*.3gpp;*.3g2;*.3gp2;*.mov;*.qt;*.m4v;*.mkv;*.webm;*.avi";
        assert_eq!(fields.filters, [("Images, Videos".into(), patterns.into())]);
        assert_eq!(fields.options & MULTIPLE, 0);
    }

    #[test]
    fn dialog_rules_keep_the_type_of_a_long_name_without_adding_a_filter() {
        let long = format!("{}.mp4", "я".repeat(300));
        for (name, extension) in [(long.as_str(), "mp4"), ("Отчёт №1.DOCX", "DOCX")] {
            let fields = DialogInput { save: true, name, ..open() }.fields();
            assert_eq!(fields.extension, extension);
            assert!(fields.name.ends_with(&format!(".{extension}")) && fields.name.encode_utf16().count() <= 255);
            assert!(fields.filters.is_empty());
        }
        let typed = DialogInput { save: true, name: "photo.jpg", extensions: Some(vec!["png"]), ..open() }.fields();
        assert_eq!(typed.filters, [("*.png".into(), "*.png".into())]);
    }

    #[test]
    fn dialog_rules_drop_a_label_with_a_nul_before_a_combining_mark() {
        let fields = |title, button| DialogInput { save: true, title, button, ..open() }.fields();
        let marked = fields("m\0\u{301}sg", "S&\u{301}ave");
        assert_eq!((marked.title.as_str(), marked.button.as_str()), ("", "S&&\u{301}ave"));
        assert_eq!(fields("", "Save\0\u{301}").button, "");
    }

    #[test]
    fn dialog_rules_return_every_chosen_file_in_order() {
        let chosen = |paths: &[&str], save, options| selection(paths.iter().map(|path| (*path).to_owned()).collect(), save, options);
        assert_eq!(chosen(&[r"C:\b.txt", "C:\\\u{430}.txt", r"C:\b.txt"], false, MULTIPLE).unwrap(),
            ["file:///C:/b.txt", "file:///C:/%D0%B0.txt", "file:///C:/b.txt"]);
        for folder in [r"C:\Folder", r"C:\Folder\"] {
            assert_eq!(chosen(&[folder], false, PICK_FOLDERS).unwrap(), ["file:///C:/Folder/"]);
        }
        assert_eq!(chosen(&[r"C:\out.txt"], true, 0).unwrap(), ["file:///C:/out.txt"]);
        assert_eq!(chosen(&[r"\\?\uNc\server\share\"], false, 0).unwrap(), ["file:////server/share/"]);
        for invalid in ["C:\\bad\0name.txt", "\\\\server\\\u{301}share\\bad\0"] {
            assert_eq!(chosen(&[invalid], false, 0), None);
            assert_eq!(chosen(&[r"C:\ok.txt", invalid], false, MULTIPLE), None);
        }
    }

    #[test]
    fn dialog_rules_look_up_only_a_plain_extension_or_type() {
        assert_eq!(association("video/mp4", false, |_, _| Some(".MP4".into())).as_deref(), Some("mp4"));
        for invalid in [" ", "."] {
            assert_eq!(association(invalid, true, |_, _| panic!("invalid extension queried the registry")), None);
            assert_eq!(association("image/jpeg", false, |_, _| Some(invalid.into())), None);
        }
        for invalid in [" ", r"image/j\pg"] {
            assert_eq!(association(invalid, false, |_, _| panic!("invalid MIME type queried the registry")), None);
            assert_eq!(association("jpg", true, |_, _| Some(invalid.into())), None);
        }
    }

    #[test]
    fn dialog_rules_replace_only_bidi_controls_in_a_name() {
        let suggestion = |name: &str, extensions: &[&str]| suggested_name(name, &usable_extensions(extensions));
        for control in "\u{61c}\u{200e}\u{200f}\u{202a}\u{202b}\u{202c}\u{202d}\u{202e}\u{2066}\u{2067}\u{2068}\u{2069}".chars() {
            assert_eq!(suggestion(&format!("photo_{control}gnp.js"), &[]).as_deref(), Some("photo__gnp.js"), "{control:?}");
        }
        let kept = ["تقرير.pdf", "מסמך.pdf", "می\u{200c}خواهم.txt", "👨\u{200d}👩\u{200d}👧\u{200d}👦.png", "e\u{301}te\u{301}.txt"];
        for name in kept {
            assert_eq!(suggestion(name, &[]).as_deref(), Some(name));
        }
        assert_eq!(suggestion("photo\u{202e}gnp", &["sh"]).as_deref(), Some("photo_gnp.sh"));
        assert_eq!(suggestion("photo.png\u{202e}", &["png"]).as_deref(), Some("photo.png_.png"));
        assert_eq!(suggestion("photo", &["\u{202e}gnp"]).as_deref(), Some("photo"));
        assert_eq!(filter_patterns(&usable_extensions(&["\u{202e}gnp"])), None);
        let long = "a".repeat(260);
        assert_eq!(suggestion(&format!("{long}\u{202e}gnp.js"), &[]), Some(format!("{}.js", "a".repeat(252))));
        assert_eq!(suggestion(&format!(".{long}"), &[]), Some(format!(".{}", "a".repeat(254))));
    }

    #[test]
    fn dialog_rules_count_an_extension_once_in_every_case_windows_ignores() {
        let offered = [".PNG", "png", "é", "É", "e\u{301}", "tar.gz", "a b", "a\u{7f}", "a\u{85}"];
        assert_eq!(usable_extensions(&offered), ["PNG", "é", "tar.gz"]);
        for name in ["note.É", "note.e\u{301}"] {
            assert_eq!(suggested_name(name, &usable_extensions(&["é"])).as_deref(), Some(name));
        }
    }

    #[test]
    fn dialog_rules_media_filter_keeps_dialog_order_and_refuses_unknown_types() {
        let names = |types: &[&str]| media_filter(types).map(|(names, _)| names);
        assert_eq!(names(&["public.movie", "public.image", "public.audio", "public.movie"]).as_deref(), Some("Images, Videos, Audio"));
        assert_eq!(names(&["public.audio", "public.image", "public.audio"]).as_deref(), Some("Images, Audio"));
        assert_eq!(names(&["public.audio", "public.audio"]).as_deref(), Some("Audio"));
        assert_eq!(names(&["public.image", "public.image"]).as_deref(), Some("Images"));
        for refused in [&["public.movie", "Public.image"][..], &["public.image", "public.png"], &["public.movie "], &[]] {
            assert_eq!(names(refused), None, "{refused:?}");
        }
    }

    #[test]
    fn dialog_rules_finish_with_a_name_and_an_extension_of_a_million_letters() {
        for text in ["a.".repeat(1_000_000), "\u{301}".repeat(1_000_000)] {
            let name = suggested_name(&text, &usable_extensions(&["png", &text]));
            assert!(name.is_none_or(|name| name.encode_utf16().count() <= 255));
        }
    }

    #[test]
    fn dialog_rules_keep_eighteen_distinct_extensions() {
        let numbered: Vec<String> = (0..17).map(|number| format!("e{number:02}")).collect();
        let offered: Vec<&str> = numbered.iter().map(String::as_str).chain(["E00", "E16", "e17"]).collect();
        let kept = usable_extensions(&offered);
        assert_eq!(kept.len(), 18);
        assert_eq!(kept[16..], ["e16", "e17"]);
    }

    #[test]
    fn dialog_rules_edge_cases_of_names() {
        let long = "x".repeat(70);
        let typed = format!("фото.{long}");
        for (wished, extension, expected) in [
            ("\r\n", "png", "_.png"),
            ("CON.txt", "png", "_CON.txt.png"),
            ("com1  .a", "b", "_com1  .a.b"),
            ("LPT9 ", "png", "_LPT9.png"),
            ("conin$", "png", "_conin$.png"),
            ("conout$", "png", "_conout$.png"),
            ("COM¹", "png", "_COM¹.png"),
            ("фото.PNG", "png", "фото.PNG"),
            ("photo.\u{212a}pg", "kpg", "photo.\u{212a}pg"),
            (&typed, &long, &typed),
        ] {
            assert_eq!(suggested_name(wished, &usable_extensions(&[extension])).as_deref(), Some(expected), "{wished:?}");
        }
    }

    #[test]
    fn dialog_rules_give_the_recorded_answers_for_short_names() {
        let extensions = usable_extensions(&["png", "tar.gz"]);
        assert_eq!(filter_patterns(&extensions).unwrap().0, "*.png, *.tar.gz");
        for (wished, expected) in [
            ("photo", "photo.png"), ("con", "_con.png"), ("com1", "_com1.png"), ("lpt9", "_lpt9.png"), ("nul ", "_nul.png"),
            ("aux.", "_aux.png"), (".hidden", ".hidden.png"), ("a/b", "a_b.png"), ("a\\b", "a_b.png"), ("a:b", "a_b.png"),
            ("a\0b", "a_b.png"), ("\t", "_.png"), ("é", "é.png"), ("e\u{301}", "e\u{301}.png"), ("각", "각.png"), ("😀", "😀.png"),
            ("👨\u{200d}👩\u{200d}👧", "👨\u{200d}👩\u{200d}👧.png"), ("🇦🇧", "🇦🇧.png"), ("ｃｏｎ", "ｃｏｎ.png"),
        ] {
            assert_eq!(suggested_name(wished, &extensions).as_deref(), Some(expected), "{wished:?}");
        }
        for wished in ["", ".", "..", " "] {
            assert_eq!(suggested_name(wished, &extensions), None, "{wished:?}");
        }
        assert_eq!(suggested_name("con .txt", &[]).as_deref(), Some("_con .txt"));
    }

    #[test]
    fn dialog_rules_give_the_recorded_answers_for_extension_lists() {
        let many = [
            "png", "PNG", "jpg", ".jpg", "..gz", "tar.gz", "gz", "é", "É", "e\u{301}", "txt", "", ".", "a.", "a b", "a;b", "[x]", "a/b", "con", "K",
            "\u{212a}", "ǅ", "İ", "ß", "각", "😀",
        ];
        let names = "*.png, *.jpg, *.gz, *.tar.gz, *.é, *.txt, *.con, *.K, *.ǅ, *.İ, *.ß, *.각, *.😀";
        for (offered, filter, added) in [
            (&["png"][..], Some("*.png"), ""), (&["é", "É", "e\u{301}"], Some("*.é"), ".é"), (&[], None, ""), (&many, Some(names), ""),
        ] {
            let extensions = usable_extensions(offered);
            assert_eq!(filter_patterns(&extensions).map(|(names, _)| names).as_deref(), filter);
            for (wished, start) in [("a.PNG", "a.PNG"), ("con.PNG", "_con.PNG"), ("é.PNG", "é.PNG")] {
                assert_eq!(suggested_name(wished, &extensions), Some(format!("{start}{added}")));
            }
        }
    }

    #[test]
    fn dialog_rules_give_the_recorded_answers_for_special_letters() {
        let answers = |letter: char| {
            let extensions = usable_extensions(&[&format!("x{letter}"), &format!("y.{letter}"), &letter.to_string()]);
            (suggested_name(&format!("a{letter}b.{letter}"), &extensions), filter_patterns(&extensions).map(|(names, _)| names))
        };
        for (letter, name) in [
            (' ', "a b"), ('.', "a.b"), ('/', "a_b._"), ('\u{7f}', "a_b._"), ('\u{1f}', "a_b._"), ('\u{200e}', "a_b._"),
            ('\u{202e}', "a_b._"), ('\u{2066}', "a_b._"),
        ] {
            assert_eq!(answers(letter), (Some(name.into()), None), "{letter:?}");
        }
        for letter in "\u{600}\u{200d}\u{feff}\u{ad}\u{e0041}".chars() {
            assert_eq!(answers(letter), (Some(format!("a{letter}b.{letter}")), None), "{letter:?}");
        }
        for letter in "\u{301}\u{d4e}_\u{1100}\u{1161}\u{1f3fd}".chars() {
            let expected = (Some(format!("a{letter}b.{letter}")), Some(format!("*.x{letter}, *.y.{letter}, *.{letter}")));
            assert_eq!(answers(letter), expected, "{letter:?}");
        }
        assert_eq!(suggested_name("a\0b.\0", &usable_extensions(&["x", "y.", ""])).as_deref(), Some("a_b._.x"));
    }

    #[test]
    fn dialog_rules_give_the_recorded_answers_for_long_names() {
        let archive = usable_extensions(&["gz", "tar.gz"]);
        for (letter, longest) in [("a", 248), ("é", 248), ("😀", 124), ("e\u{301}", 124)] {
            for count in [62, 63, 127, 128, 248, 249, 256] {
                let expected = format!("{}.tar.gz", letter.repeat(count.min(longest)));
                assert_eq!(suggested_name(&format!("{}.tar.gz", letter.repeat(count)), &archive), Some(expected), "{letter} {count}");
            }
        }
        let (a, b, c) = (|count| "a".repeat(count), |count| "b".repeat(count), |count| "c".repeat(count));
        for (wished, extension, expected) in [
            (format!("a.{}", b(254)), String::new(), None),
            (format!("{}.{}", a(200), b(100)), c(1), Some(format!("{}.{}.c", a(200), b(52)))),
            (a(300), c(260), None),
            (format!("{}.", a(300)), String::new(), Some(a(255))),
            (format!(".a{}", b(300)), String::new(), Some(format!(".a{}", b(253)))),
            (format!("{}.b", a(300)), c(1), Some(format!("{}.c", a(253)))),
            (format!("{}.b.b", a(300)), c(100), Some(format!("{}.{}", a(154), c(100)))),
            (format!("{}.png", a(251)), "png".into(), Some(format!("{}.png", a(251)))),
            (format!("{}.png", a(252)), "png".into(), Some(format!("{}.png", a(251)))),
            (format!("con{}x.png", " ".repeat(300)), "png".into(), None),
        ] {
            assert_eq!(suggested_name(&wished, &usable_extensions(&[&extension])), expected, "{wished}");
        }
    }

    #[test]
    fn dialog_rules_replace_a_next_line_control_that_swift_kept_in_a_name() {
        let extensions = usable_extensions(&["x\u{85}", "y.\u{85}", "\u{85}"]);
        assert!(extensions.is_empty());
        assert_eq!(suggested_name("a\u{85}b.\u{85}", &extensions).as_deref(), Some("a_b._"));
    }

    #[test]
    fn dialog_rules_drop_an_extension_with_a_joined_last_dot_that_swift_kept() {
        assert!(usable_extensions(&["a\u{d4e}."]).is_empty());
        let extensions = usable_extensions(&["x\u{d4e}.", "y."]);
        assert!(extensions.is_empty());
        assert_eq!(suggested_name("a\u{7f}b", &extensions).as_deref(), Some("a_b"));
    }
}
