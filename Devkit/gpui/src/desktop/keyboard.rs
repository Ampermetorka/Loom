use futures::{StreamExt, channel::mpsc};
use gpui::App;
use resvg::usvg::roxmltree::{Document, Node, ParsingOptions};
use safer_ffi::prelude::*;
use std::{
    cell::Cell,
    collections::HashMap,
    fs,
    sync::{LazyLock, Mutex, MutexGuard, PoisonError},
};

mod wayland;
mod x11;

const RULES: &str = "/usr/share/X11/xkb/rules/evdev.xml";
const EXTRAS: &str = "/usr/share/X11/xkb/rules/evdev.extras.xml";

const CODES: &str = "
aar aa  abk ab  afr af  aka ak  amh am  ara ar  arg an  asm as  ava av  ave ae  aym ay  aze az  bak ba  bam bm  bel be  ben bn  bis bi
bod bo  bos bs  bre br  bul bg  cat ca  ces cs  cha ch  che ce  chu cu  chv cv  cor kw  cos co  cre cr  cym cy  dan da  deu de  div dv
dzo dz  ell el  eng en  epo eo  est et  eus eu  ewe ee  fao fo  fas fa  fij fj  fin fi  fra fr  fry fy  ful ff  gla gd  gle ga  glg gl
glv gv  grn gn  guj gu  hat ht  hau ha  heb he  her hz  hin hi  hmo ho  hrv hr  hun hu  hye hy  ibo ig  ido io  iii ii  iku iu  ile ie
ina ia  ind id  ipk ik  isl is  ita it  jav jv  jaw jw  jpn ja  kal kl  kan kn  kas ks  kat ka  kau kr  kaz kk  khm km  kik ki  kin rw
kir ky  kom kv  kon kg  kor ko  kua kj  kur ku  lao lo  lat la  lav lv  lim li  lin ln  lit lt  ltz lb  lub lu  lug lg  mah mh  mal ml
mar mr  mkd mk  mlg mg  mlt mt  mol mo  mon mn  mri mi  msa ms  mya my  nau na  nav nv  nbl nr  nde nd  ndo ng  nep ne  nld nl  nno nn
nob nb  nor no  nya ny  oci oc  oji oj  ori or  orm om  oss os  pan pa  pli pi  pol pl  por pt  pus ps  que qu  roh rm  ron ro  run rn
rus ru  sag sg  san sa  sin si  slk sk  slv sl  sme se  smo sm  sna sn  snd sd  som so  sot st  spa es  sqi sq  srd sc  srp sr  ssw ss
sun su  swa sw  swe sv  tah ty  tam ta  tat tt  tel te  tgk tg  tgl tl  tha th  tir ti  ton to  tsn tn  tso ts  tuk tk  tur tr  twi tw
uig ug  ukr uk  urd ur  uzb uz  ven ve  vie vi  vol vo  wln wa  wol wo  xho xh  yid yi  yor yo  zha za  zho zh  zul zu
";

type Languages = HashMap<String, Vec<String>>;

#[derive(Clone)]
struct Changes(mpsc::UnboundedSender<()>);

impl Changes {
    fn publish(&self, names: Vec<String>) {
        let mut keyboard = keyboard();
        if keyboard.names != names {
            keyboard.names = names;
            _ = self.0.unbounded_send(());
        }
    }

    fn select(&self, name: &str) {
        let mut keyboard = keyboard();
        if keyboard.selected != name {
            name.clone_into(&mut keyboard.selected);
            _ = self.0.unbounded_send(());
        }
    }
}

struct Watch {
    changed: extern "C" fn(),
    changes: Changes,
    received: mpsc::UnboundedReceiver<()>,
}

#[derive(Default)]
struct Keyboard {
    names: Vec<String>,
    selected: String,
}

impl Keyboard {
    fn languages(&self, languages: &Languages) -> (Vec<String>, Option<String>) {
        let of = |name| languages.get(name).map_or(&[][..], Vec::as_slice);
        let mut all = Vec::new();
        for code in self.names.iter().flat_map(of) {
            if !all.contains(code) {
                all.push(code.clone());
            }
        }
        let selected = self.names.contains(&self.selected).then(|| of(&self.selected).first().cloned()).flatten();
        (all, selected)
    }
}

static KEYBOARD: Mutex<Keyboard> = Mutex::new(Keyboard { names: Vec::new(), selected: String::new() });
static LANGUAGES: LazyLock<Languages> = LazyLock::new(|| installed_languages(|path| fs::read_to_string(path).ok()));

fn installed_languages(read: impl Fn(&str) -> Option<String>) -> Languages {
    let mut found = Languages::new();
    for path in [EXTRAS, RULES] {
        if let Some(rules) = read(path) {
            found.extend(languages(&rules));
        }
    }
    found
}

thread_local! {
    static WATCH: Cell<Option<Watch>> = const { Cell::new(None) };
}

fn keyboard() -> MutexGuard<'static, Keyboard> {
    KEYBOARD.lock().unwrap_or_else(PoisonError::into_inner)
}

fn language(code: &str) -> Option<&str> {
    let code = code.trim_matches(|c: char| c.is_whitespace() || c == '\u{200b}');
    let is_known = code.len() == 3 && code.bytes().all(|byte| byte.is_ascii_lowercase()) && !["und", "mul", "mis", "zxx"].contains(&code);
    is_known.then(|| CODES.split_whitespace().skip_while(|word| *word != code).nth(1).unwrap_or(code))
}

fn children<'a, 'input>(node: Node<'a, 'input>, tag: &'static str) -> impl Iterator<Item = Node<'a, 'input>> {
    node.children().filter(move |child| child.has_tag_name(tag))
}

fn languages(rules: &str) -> Languages {
    fn item(node: Node<'_, '_>) -> (String, Vec<String>) {
        let config = children(node, "configItem").next();
        let text = config.and_then(|config| children(config, "description").next()?.text()).unwrap_or_default();
        let codes = config.into_iter().flat_map(|config| children(config, "languageList")).flat_map(|list| children(list, "iso639Id"));
        (text.into(), codes.filter_map(|code| language(code.text()?)).map(Into::into).collect())
    }
    let mut found = Languages::new();
    let options = ParsingOptions { allow_dtd: true, ..Default::default() };
    let Ok(document) = Document::parse_with_options(rules, options) else { return found };
    for layout in children(document.root_element(), "layoutList").flat_map(|list| children(list, "layout")) {
        let (description, own) = item(layout);
        found.insert(description, own.clone());
        for variant in children(layout, "variantList").flat_map(|list| children(list, "variant")) {
            let (description, codes) = item(variant);
            found.insert(description, if codes.is_empty() { own.clone() } else { codes });
        }
    }
    found
}

pub fn watch(cx: &mut App) {
    let Some(Watch { changed, changes, mut received }) = WATCH.take() else { return };
    changes.select(cx.keyboard_layout().name());
    cx.on_keyboard_layout_change(move |cx| changes.select(cx.keyboard_layout().name())).detach();
    cx.spawn(async move |_| {
        while received.next().await.is_some() {
            while received.try_recv().is_ok() {}
            changed();
        }
    })
    .detach();
}

#[ffi_export]
pub fn loom_keyboard_observe(changed: extern "C" fn()) -> bool {
    let (sender, received) = mpsc::unbounded();
    let changes = Changes(sender);
    let connected = wayland::connect(changes.clone()).or_else(|| x11::connect(changes.clone())).is_some();
    if connected {
        WATCH.set(Some(Watch { changed, changes, received }));
    }
    connected
}

#[ffi_export]
pub fn loom_keyboard_languages(found: extern "C" fn(char_p::Raw, bool)) {
    let (all, selected) = keyboard().languages(&LANGUAGES);
    for language in all {
        let is_selected = selected.as_ref() == Some(&language);
        if let Ok(language) = char_p::Box::try_from(language) {
            found(language.as_ref().into(), is_selected);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const RULES: &str = r#"<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE xkbConfigRegistry SYSTEM "xkb.dtd">
<xkbConfigRegistry version="1.1"><layoutList>
<layout><configItem><name>us</name><description>English (US)</description><languageList><iso639Id>eng</iso639Id></languageList></configItem><variantList>
<variant><configItem><name>intl</name><description>English (intl.)</description></configItem></variant>
<variant><configItem><name>rus</name><description>Russian (US, phonetic)</description><languageList><iso639Id>rus</iso639Id></languageList></configItem></variant>
</variantList></layout>
<layout><configItem><name>ca</name><description>French (Canada)</description><languageList>
<iso639Id>und</iso639Id><iso639Id>fra</iso639Id><iso639Id>eng</iso639Id></languageList></configItem></layout>
<layout><configItem><name>custom</name><description>A user-defined custom Layout</description></configItem></layout>
</layoutList></xkbConfigRegistry>"#;

    fn read(rules: &str, names: &[&str], selected: &str) -> (String, Option<String>) {
        let keyboard = Keyboard { names: names.iter().map(|name| (*name).into()).collect(), selected: selected.into() };
        let (all, selected) = keyboard.languages(&languages(rules));
        (all.join(","), selected)
    }

    #[test]
    fn each_language_comes_once_in_the_order_of_the_layouts() {
        let names = ["English (US)", "Russian (US, phonetic)", "French (Canada)"];
        assert_eq!(read(RULES, &names, names[1]), ("en,ru,fr".into(), Some("ru".into())));
        assert_eq!(read(RULES, &[names[2], names[0]], names[0]), ("fr,en".into(), Some("en".into())));
        assert_eq!(read(RULES, &[], names[0]), (String::new(), None));
    }

    #[test]
    fn another_layout_changes_only_the_selected_language() {
        let names = ["English (US)", "French (Canada)"];
        assert_eq!(read(RULES, &names, names[0]), ("en,fr".into(), Some("en".into())));
        assert_eq!(read(RULES, &names, names[1]), ("en,fr".into(), Some("fr".into())));
    }

    #[test]
    fn a_variant_has_its_own_languages_or_those_of_its_layout() {
        assert_eq!(read(RULES, &["Russian (US, phonetic)"], ""), ("ru".into(), None));
        assert_eq!(read(RULES, &["English (intl.)"], "English (intl.)"), ("en".into(), Some("en".into())));
    }

    #[test]
    fn an_unknown_layout_has_no_language() {
        let names = ["My own", "", "French (Canada)", "A user-defined custom Layout", "English (US)"];
        assert_eq!(read(RULES, &names, names[2]), ("fr,en".into(), Some("fr".into())));
        for selected in ["My own", "", "A user-defined custom Layout", "elsewhere"] {
            assert_eq!(read(RULES, &names, selected), ("fr,en".into(), None));
        }
    }

    #[test]
    fn broken_rules_name_nothing() {
        for rules in [RULES.replace("</layout>", "</variant>").as_str(), &RULES[..RULES.len() - 10], "<xkbConfigRegistry><layout>", "<rules/>", ""] {
            assert!(languages(rules).is_empty(), "{rules}");
        }
    }

    #[test]
    fn comments_and_attributes_are_skipped() {
        let rules = RULES.replace("<configItem>", r#"<configItem popularity="standard"><shortDescription/>"#);
        let rules = rules.replace("<languageList>", "<languageList><!-- > <iso639Id>spa</iso639Id> -->");
        assert_eq!(read(&rules, &["English (US)"], ""), ("en".into(), None));
    }

    #[test]
    fn the_last_of_two_layouts_with_one_name_counts() {
        let rules = RULES.replace("French (Canada)", "English (US)");
        assert_eq!(read(&rules, &["English (US)"], ""), ("fr,en".into(), None));
    }

    #[test]
    fn a_language_has_its_short_code_when_there_is_one() {
        for (code, short) in [("eng", Some("en")), (" zul\n", Some("zu")), ("\u{200b}aar", Some("aa")), ("kab", Some("kab")), ("und", None), ("mul", None), ("ENG", None), ("en", None), ("", None)] {
            assert_eq!(language(code), short, "{code}");
        }
        let words: Vec<_> = CODES.split_whitespace().collect();
        assert!(words.chunks(2).all(|pair| [pair[0].len(), pair[1].len()] == [3, 2]) && words.chunks(2).is_sorted());
    }

    #[test]
    fn extra_variants_supplement_the_main_keyboard_rules() {
        let extra = r#"<xkbConfigRegistry><layoutList><layout>
<configItem><description>German</description><languageList><iso639Id>deu</iso639Id></languageList></configItem>
<variantList>
<variant><configItem><description>German (Neo, QWERTZ)</description></configItem></variant>
<variant><configItem><description>Russian (Germany, transliteration)</description><languageList><iso639Id>rus</iso639Id></languageList></configItem></variant>
</variantList></layout>
<layout><configItem><description>English (US)</description></configItem></layout>
</layoutList></xkbConfigRegistry>"#;
        let found = installed_languages(|path| match path {
            super::RULES => Some(RULES.into()),
            EXTRAS => Some(extra.into()),
            _ => None,
        });
        assert_eq!(found["German (Neo, QWERTZ)"], ["de"]);
        assert_eq!(found["Russian (Germany, transliteration)"], ["ru"]);
        assert_eq!(found["English (US)"], ["en"]);
        for extra in [None, Some("<broken>".into())] {
            let found = installed_languages(|path| if path == EXTRAS { extra.clone() } else { Some(RULES.into()) });
            assert_eq!(found, languages(RULES));
        }
    }

    #[test]
    fn a_keyboard_from_the_extra_rules_supplies_the_search_language() {
        let Ok(extra) = fs::read_to_string(EXTRAS) else { return };
        let selected = "Russian (Germany, transliteration)";
        if extra.contains(selected) {
            let keyboard = Keyboard { names: vec![selected.into()], selected: selected.into() };
            assert_eq!(keyboard.languages(&LANGUAGES), (vec!["ru".into()], Some("ru".into())));
        }
    }

    #[test]
    fn the_installed_rules_are_read() {
        if let Ok(rules) = fs::read_to_string(super::RULES) {
            assert_eq!(read(&rules, &["English (US)", "German", "Russian"], "Russian"), ("en,de,ru".into(), Some("ru".into())));
        }
    }
}
