use safer_ffi::prelude::*;
use windows::{
    Security::Authorization::AppCapabilityAccess::AppCapability,
    core::{HSTRING, Result},
};

type Status = extern "C" fn(u32, i32);

pub(super) fn capability(name: &str) -> Result<AppCapability> {
    AppCapability::Create(&HSTRING::from(name))
}

/// The access to `name`, or -1 when this Windows doesn't answer.
#[ffi_export]
pub fn loom_capability_access(name: char_p::Ref<'_>) -> i32 {
    capability(name.to_str()).and_then(|it| it.CheckAccess()).map_or(-1, |status| status.0)
}

#[ffi_export]
pub fn loom_capability_request(id: u32, name: char_p::Ref<'_>, reply: Status) {
    let asked = capability(name.to_str())
        .and_then(|it| it.RequestAccessAsync())
        .and_then(|answer| answer.when(move |status| reply(id, status.map_or(-1, |status| status.0))));
    if asked.is_err() {
        reply(id, -1);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn windows_tells_the_access_to_every_device() {
        for name in [c"webcam", c"microphone", c"location"] {
            let access = loom_capability_access(name.into());
            assert!((0..=4).contains(&access), "{name:?}: {access}");
        }
    }
}
