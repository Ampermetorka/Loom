use crate::activity::with_activity;
use jni::{
    Env, EnvUnowned, jni_sig, jni_str,
    objects::{JClass, JObject, JValue},
    sys,
};
use std::{
    cell::Cell,
    ffi::{c_char, c_void},
    mem,
    sync::OnceLock,
    time::Duration,
};

type Borrow = unsafe extern "C" fn(*mut sys::JNIEnv, sys::jobject) -> *mut c_void;
type Increase = unsafe extern "C" fn(*mut c_void, bool, bool, *const c_char) -> i32;

pub(crate) extern "system" fn raise<'local>(mut env: EnvUnowned<'local>, _class: JClass<'local>, session: JObject<'local>) {
    let _ = env
        .with_env(|env| -> jni::errors::Result<()> {
            if !session.is_null() && env.is_instance_of(&session, jni_str!("android/os/PerformanceHintManager$Session"))? {
                increase(env, &session);
            }
            Ok(())
        })
        .into_outcome();
}

fn increase(env: &Env<'_>, session: &JObject<'_>) {
    static HINT: OnceLock<Option<(Borrow, Increase)>> = OnceLock::new();
    unsafe {
        let Some((borrow, increase)) = HINT.get_or_init(|| {
            let borrow = libc::dlsym(libc::RTLD_DEFAULT, c"APerformanceHint_borrowSessionFromJava".as_ptr());
            let increase = libc::dlsym(libc::RTLD_DEFAULT, c"APerformanceHint_notifyWorkloadIncrease".as_ptr());
            if borrow.is_null() || increase.is_null() {
                return None;
            }
            Some((mem::transmute::<*mut c_void, Borrow>(borrow), mem::transmute::<*mut c_void, Increase>(increase)))
        }) else {
            return;
        };
        let native = borrow(env.get_raw(), session.as_raw());
        if !native.is_null() {
            increase(native, true, false, c"Loom motion".as_ptr());
        }
    }
}

#[derive(Clone, Copy, Default, PartialEq)]
enum State {
    #[default]
    Idle,
    Display,
    Active,
}

#[derive(Default)]
pub struct Motion(Cell<State>);

impl Motion {
    pub fn start(&self, interval: Duration) {
        if self.0.get() != State::Idle {
            return;
        }
        let started = with_activity(|env, activity| {
            let target = JValue::Long(interval.as_nanos() as i64);
            env.call_method(activity, jni_str!("beginMotion"), jni_sig!("(J)V"), &[target]).map(drop)
        });
        if started.is_some() {
            self.0.set(State::Active);
        }
    }

    pub fn report(&self, interval: Duration, elapsed: Duration) {
        if self.0.get() == State::Active {
            let enabled = with_activity(|env, activity| {
                let args = [JValue::Long(interval.as_nanos() as i64), JValue::Long(elapsed.as_nanos().max(1) as i64)];
                env.call_method(activity, jni_str!("reportFrame"), jni_sig!("(JJ)Z"), &args)?.z()
            });
            if enabled != Some(true) {
                self.0.set(State::Display);
            }
        }
    }

    pub fn stop(&self) {
        if self.0.replace(State::Idle) != State::Idle {
            with_activity(|env, activity| env.call_method(activity, jni_str!("endMotion"), jni_sig!("()V"), &[]).map(drop));
        }
    }
}
