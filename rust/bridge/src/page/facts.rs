//! What the host needs to know about a document before it reads any element, counted once when the page
//! opens. The bits are those of `loom_page.h`.

use loom_compiler::{NodeKind, PropKey};
use loom_runtime::{model::PropertyValue, session::Session};

const WATCHES_CHANGES: u32 = 1 << 0;
const PAGES: u32 = 1 << 1;
const DECLINES_FOCUS: u32 = 1 << 2;
const LOADS_MORE: u32 = 1 << 3;
const BINDS_GEOMETRY: u32 = 1 << 4;
const BLOCKS_PAGING: u32 = 1 << 5;
const SWALLOWS_SCROLL: u32 = 1 << 6;
const HAS_DRAG_THRESHOLDS: u32 = 1 << 7;
const BUSY: u32 = 1 << 8;
const ALWAYS_BUSY: u32 = 1 << 9;
const HAS_TRANSITIONS: u32 = 1 << 10;
const HAS_OPACITY: u32 = 1 << 11;
const HAS_ADJUSTABLES: u32 = 1 << 12;
const HEARS_HOVER: u32 = 1 << 13;
const HEARS_SCRUB: u32 = 1 << 14;
const HEARS_PRESS: u32 = 1 << 15;
const TAKES_DROPS: u32 = 1 << 16;
const HEARS_PINCH: u32 = 1 << 17;
const HEARS_SCROLL: u32 = 1 << 18;
const HEARS_LOOK: u32 = 1 << 19;

pub(super) fn of(session: &Session<'_>) -> u32 {
    let (document, values) = (session.document(), session.values());
    let mut facts = 0;
    for node in &document.tree.nodes {
        let mut pager = false;
        for property in node
            .properties
            .slice(&document.tree.properties)
            .into_iter()
            .flatten()
        {
            facts |= match property.key {
                key if key == PropKey::ChangeOf as u16 => WATCHES_CHANGES,
                key if key == PropKey::Pager as u16 => {
                    pager = true;
                    0
                }
                key if key == PropKey::TakesFocus as u16 => DECLINES_FOCUS,
                key if key == PropKey::LoadMore as u16 => LOADS_MORE,
                key if key == PropKey::ScrollBinding as u16 => BINDS_GEOMETRY,
                key if key == PropKey::GeometryBinding as u16 => BINDS_GEOMETRY,
                key if key == PropKey::BlocksPaging as u16 => BLOCKS_PAGING,
                key if key == PropKey::SwallowsScroll as u16 => SWALLOWS_SCROLL,
                key if key == PropKey::DragThreshold as u16 => HAS_DRAG_THRESHOLDS,
                key if key == PropKey::Busy as u16 => match property.value {
                    PropertyValue::Constant(value) if values.truth(value) == Ok(true) => {
                        BUSY | ALWAYS_BUSY
                    }
                    _ => BUSY,
                },
                key if key == PropKey::Transition as u16 => HAS_TRANSITIONS,
                key if key == PropKey::Opacity as u16 => HAS_OPACITY,
                key if key == PropKey::OnAccessibilityAdjust as u16 => HAS_ADJUSTABLES,
                key if key == PropKey::OnHover as u16 => HEARS_HOVER,
                key if key == PropKey::OnScrub as u16 => HEARS_SCRUB,
                key if key == PropKey::OnPress as u16 => HEARS_PRESS,
                key if key == PropKey::OnDrop as u16 || key == PropKey::OnDropHover as u16 => {
                    TAKES_DROPS
                }
                key if key == PropKey::OnMagnify as u16 || key == PropKey::OnRotate as u16 => {
                    HEARS_PINCH
                }
                key if key == PropKey::OnScroll as u16 => HEARS_SCROLL,
                key if key == PropKey::OnLook as u16 => HEARS_LOOK,
                _ => 0,
            };
        }
        if pager && node.kind == NodeKind::Hscroll as u8 {
            facts |= PAGES;
        }
    }
    facts
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::page::{
        app_tests::{measure, sent},
        host,
        motion_tests::test_document,
        open_with_facts,
    };
    use loom_runtime::session::Input::{Bool, Int, List, Null, Record, Text};

    fn facts(source: &str) -> u32 {
        let surface = [Int(0), Int(0), Int(0), Int(1), Int(1), Int(0), Null, Int(0)];
        let config = [
            List(&surface),
            List(&[]),
            List(&[]),
            Record(&[]),
            Null,
            Bool(true),
            Text("drawsPins"),
        ];
        let asker = host::Asker::new(1, measure);
        let opened = open_with_facts(
            Some(&test_document(source)),
            2,
            Some(&sent("LPI1", &config)),
            asker,
        );
        assert_eq!(opened.answer.state, crate::DONE);
        opened.facts
    }

    #[test]
    fn an_opening_tells_what_the_document_uses() {
        assert_eq!(facts(r#"Text("plain")"#), 0);
        assert_eq!(facts(r#"Text("a").opacity(0.5)"#), HAS_OPACITY);
        assert_eq!(facts(r#"Rect().blocksPaging()"#), BLOCKS_PAGING);
        assert_eq!(facts(r#"Rect().swallowsScroll()"#), SWALLOWS_SCROLL);
        assert_eq!(facts(r#"Text("a").busy(true)"#), BUSY | ALWAYS_BUSY);
        assert_eq!(facts("state wait = false\nText(\"a\").busy(wait)"), BUSY);
        assert_eq!(
            facts("state n = 0\nText(\"a\").onHover() { n = 1 }.onPress() { n = 2 }"),
            HEARS_HOVER | HEARS_PRESS
        );
        assert_eq!(facts(r#"Pager { Text("a") }"#), PAGES);
    }
}
