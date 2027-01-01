use super::{
    field::TextEdit,
    field_geometry::{FieldBox, Placement},
};
use crate::{
    layout::{box_model::Size, style::Align, tree::Kind},
    model::Frame,
};

#[derive(Clone, Copy)]
pub struct FieldStyle {
    pub kind: Kind,
    pub rtl: bool,
    pub align: Align,
    pub line_limit: i64,
    pub placeholder_lines: i64,
    pub has_placeholder: bool,
    pub leading_padding: f64,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct FieldHost {
    pub text_field_inset: f64,
    pub hosts_text_fields: bool,
    pub empty_secret_host: bool,
    pub aligns_by_writing_direction: bool,
    pub is_bare: bool,
}

impl FieldHost {
    pub const PLAIN: Self = Self {
        text_field_inset: 8.0,
        hosts_text_fields: false,
        empty_secret_host: false,
        aligns_by_writing_direction: false,
        is_bare: false,
    };
    const CENTERED_HEIGHT: f64 = 33.0;

    pub(crate) fn omits_plate(self) -> bool {
        self.hosts_text_fields || self.is_bare
    }

    pub(super) fn stands_for_app_fields(self) -> bool {
        self.text_field_inset <= -2.0
    }

    pub(super) fn shown_lines(self, limit: i64, is_hint: bool, is_secure: bool) -> i64 {
        if !self.stands_for_app_fields() {
            limit
        } else if is_hint || is_secure {
            1
        } else {
            limit.max(2)
        }
    }

    pub(super) fn centers_lines(self, height: f64, is_measured: bool) -> bool {
        self.stands_for_app_fields() && (is_measured || height <= Self::CENTERED_HEIGHT)
    }

    pub(super) fn lines_growth(self, height: f64, is_measured: bool) -> f64 {
        let grows = !is_measured && height > 16.0 && self.centers_lines(height, is_measured);
        if grows { Self::CENTERED_HEIGHT - 1.0 - height } else { 0.0 }
    }
}

impl Default for FieldHost {
    fn default() -> Self {
        Self::PLAIN
    }
}

#[derive(Clone, Copy)]
pub struct FieldMode {
    pub kind: Kind,
    pub multiline: bool,
    pub hint: bool,
    pub mirrored: bool,
    pub wraps: bool,
    pub align: Align,
}

impl FieldStyle {
    fn multiline(self) -> bool {
        self.kind == Kind::TextField && self.line_limit > 1
    }

    pub fn plain_area(self, size: Size, host: FieldHost) -> Frame {
        let hinted = self.has_placeholder && host.stands_for_app_fields() && self.align != Align::Start;
        let bare = self.multiline() && host.stands_for_app_fields();
        let hosted = bare || hinted || self.kind == Kind::TextField && host.omits_plate();
        let margin = if bare { 5.0 } else { 0.0 };
        let edge = if self.kind == Kind::TextField && !self.multiline() {
            host.text_field_inset + 2.0
        } else {
            10.0
        };
        let leading = super::swift_max(if hosted { 0.0 } else { edge }, self.leading_padding);
        let trailing = if hosted { 8.0 } else { edge };
        Frame {
            x: if !self.rtl {
                leading
            } else if bare || hinted {
                0.0
            } else {
                trailing
            },
            y: -margin,
            width: super::swift_max(0.0, size.width - leading - trailing),
            height: size.height + 2.0 * margin,
        }
    }

    pub fn mode(
        self,
        edit: &TextEdit,
        prefix_bytes: usize,
        host: FieldHost,
        starts_rtl: impl FnOnce(&str) -> bool,
    ) -> FieldMode {
        let multiline = self.multiline();
        let hint = edit.text().is_empty() && prefix_bytes == 0;
        let by_direction = self.kind == Kind::SearchField
            || self.kind == Kind::TextField && host.aligns_by_writing_direction;
        let mirrored = !multiline
            && if by_direction && !hint {
                !edit.marked().is_some_and(|r| r.start == 0) && starts_rtl(edit.committed_text())
            } else {
                self.rtl
                    && (matches!(self.kind, Kind::SearchField | Kind::TokenField)
                        || self.align == Align::End)
            };
        let wraps = multiline
            || hint
                && self.kind == Kind::TextField
                && self.placeholder_lines != 1
                && self.has_placeholder;
        FieldMode {
            kind: self.kind,
            multiline,
            hint,
            mirrored,
            wraps,
            align: if multiline { self.align } else { Align::Start },
        }
    }
}

impl FieldMode {
    pub fn hint_at_end(self) -> bool {
        self.hint && (self.mirrored || self.align == Align::End)
    }

    pub fn place(
        self,
        area: Frame,
        block: Size,
        end_x: f64,
        scroll: f64,
        shift: f64,
        rounding: f64,
    ) -> Placement {
        FieldBox {
            area,
            multiline: self.multiline,
            mirrored: self.mirrored,
            hint: self.hint,
            margin: 5.0,
            scroll,
            shift,
            rounding: if self.kind == Kind::TextField {
                rounding
            } else {
                0.0
            },
        }
        .place(block.width, block.height, end_x)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn plain() -> FieldStyle {
        FieldStyle {
            kind: Kind::TextField,
            rtl: false,
            align: Align::Start,
            line_limit: 1,
            placeholder_lines: 1,
            has_placeholder: false,
            leading_padding: 0.0,
        }
    }

    #[test]
    fn the_host_sets_the_inset_of_single_line_fields() {
        let size = Size {
            width: 34.0,
            height: 28.0,
        };
        for (inset, start) in [(8.0, 10.0), (0.0, 2.0), (4.0, 6.0)] {
            let host = FieldHost {
                text_field_inset: inset,
                ..FieldHost::PLAIN
            };
            let code = plain().plain_area(size, host);
            let note = FieldStyle {
                line_limit: 3,
                ..plain()
            }
            .plain_area(size, host);
            assert_eq!(code.x, start);
            assert_eq!(code.width, 34.0 - start * 2.0);
            assert_eq!(note.x, 10.0);
            let edit = TextEdit::new("+44", 0, false);
            let shape = Size {
                width: 26.0,
                height: 16.0,
            };
            let mode = plain().mode(&edit, 0, host, |_| false);
            let placement = mode.place(code, shape, 26.0, 0.0, 0.0, 0.0);
            assert_eq!(placement.text_width <= code.width, start == 2.0);
        }
    }

    #[test]
    fn hosted_fields_use_logical_padding_and_eight_points_on_the_trailing_edge() {
        let size = Size {
            width: 34.0,
            height: 28.0,
        };
        let host = FieldHost {
            text_field_inset: 4.0,
            hosts_text_fields: true,
            aligns_by_writing_direction: true,
            ..FieldHost::PLAIN
        };
        let style = FieldStyle {
            leading_padding: 3.0,
            ..plain()
        };
        assert_eq!(
            style.plain_area(size, host),
            Frame {
                x: 3.0,
                y: 0.0,
                width: 23.0,
                height: 28.0
            }
        );
        assert_eq!(
            FieldStyle { rtl: true, ..style }.plain_area(size, host).x,
            8.0
        );
    }

    #[test]
    fn the_text_of_a_field_of_the_app_starts_at_its_edge() {
        let size = Size { width: 200.0, height: 40.0 };
        for (hosts_text_fields, edges) in [(true, [[0.0, 192.0], [0.0, 192.0], [30.0, 192.0]]), (false, [[10.0, 190.0], [10.0, 190.0], [30.0, 190.0]])] {
            let host = FieldHost { text_field_inset: 8.0, hosts_text_fields, ..FieldHost::PLAIN };
            let shown = [(1, 0.0), (4, 0.0), (4, 30.0)].map(|(line_limit, leading_padding)| {
                let area = FieldStyle { line_limit, leading_padding, ..plain() }.plain_area(size, host);
                [area.x, area.x + area.width]
            });
            assert_eq!(shown, edges);
        }
    }

    #[test]
    fn marking_at_the_start_defers_alignment_until_the_text_is_committed() {
        let mut edit = TextEdit::new("שלום", 0, false);
        let host = FieldHost {
            text_field_inset: 8.0,
            hosts_text_fields: false,
            aligns_by_writing_direction: true,
            ..FieldHost::PLAIN
        };
        let is_rtl = |s: &str| s == "שלום";
        assert!(plain().mode(&edit, 0, host, is_rtl).mirrored);
        edit.mark_range(Some(1..2), "x", None);
        assert!(plain().mode(&edit, 0, host, is_rtl).mirrored);
        edit.mark_range(Some(0..1), "x", None);
        assert!(
            !plain()
                .mode(&edit, 0, host, |_| panic!(
                    "marked prefix must keep its direction"
                ))
                .mirrored
        );
    }
}
