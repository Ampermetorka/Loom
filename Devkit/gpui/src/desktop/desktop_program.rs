use safer_ffi::prelude::*;

#[derive_ReprC]
#[repr(C)]
pub struct LoomDesktopProgram<'a> {
    pub(super) executable: char_p::Ref<'a>,
    pub(super) home: char_p::Ref<'a>,
    pub(super) scheme: char_p::Ref<'a>,
    pub(super) handler_file: char_p::Ref<'a>,
    pub(super) installed_file: char_p::Ref<'a>,
    pub(super) handler_title: char_p::Ref<'a>,
    pub(super) share_file: char_p::Ref<'a>,
    pub(super) share_title: char_p::Ref<'a>,
    pub(super) share_option: char_p::Ref<'a>,
    pub(super) share_marker: char_p::Ref<'a>,
    pub(super) share_icon: Option<char_p::Ref<'a>>,
}
