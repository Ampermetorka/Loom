pub const OTHER: u32 = 0;
pub const CANCELLED: u32 = 1;
pub const INTERRUPTED: u32 = 2;
const SCHEMES: [&str; 9] = ["http", "https", "file", "about", "data", "blob", "javascript", "ws", "wss"];

#[derive(Default)]
pub struct WebPage {
    pub url: Option<String>,
    pub shown: Option<String>,
    title: String,
    can_go_back: bool,
}

impl WebPage {
    pub fn moves(&mut self, address: &Option<String>) -> bool {
        let moves = self.url != *address;
        self.url.clone_from(address);
        moves
    }

    pub fn renames(&mut self, title: &str) -> bool {
        let renames = self.title != title;
        title.clone_into(&mut self.title);
        renames
    }

    pub fn turns(&mut self, can_go_back: bool) -> bool {
        std::mem::replace(&mut self.can_go_back, can_go_back) != can_go_back
    }
}

pub fn loads(scheme: &str) -> bool {
    SCHEMES.iter().any(|known| scheme.eq_ignore_ascii_case(known))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_the_schemes_of_a_browser_load() {
        assert!(["HTTPS", "http", "file", "about", "data", "blob", "javascript", "ws", "wss"].iter().all(|scheme| loads(scheme)));
        assert!(["tonsite", "", "ftp", "tg"].iter().all(|scheme| !loads(scheme)));
    }

    #[test]
    fn only_a_change_is_told() {
        let mut page = WebPage::default();
        let address = Some("a".to_owned());
        assert_eq!([page.moves(&None), page.moves(&address), page.moves(&address), page.moves(&None)], [false, true, false, true]);
        assert_eq!([page.renames(""), page.renames("a"), page.renames("a")], [false, true, false]);
        assert_eq!([page.turns(false), page.turns(true), page.turns(true), page.turns(false)], [false, true, false, true]);
    }
}
