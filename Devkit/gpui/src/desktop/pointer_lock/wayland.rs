use super::LoomPointerMove;
use crate::desktop::wayland_queue::{PATIENCE, catch_up, wait};
use gpui::Window;
use raw_window_handle::{HasDisplayHandle, HasWindowHandle};
use std::{cell::RefCell, collections::VecDeque, time::Instant};
use wayland_client::{
    Connection, Dispatch, EventQueue, Proxy, QueueHandle, WEnum, delegate_noop,
    protocol::{
        wl_callback::{self, WlCallback},
        wl_pointer::{self, WlPointer},
        wl_registry::{self, WlRegistry},
        wl_seat::{self, Capability, WlSeat},
        wl_surface::WlSurface,
    },
};
use wayland_protocols::wp::{
    pointer_constraints::zv1::client::{
        zwp_locked_pointer_v1::{self, ZwpLockedPointerV1},
        zwp_pointer_constraints_v1::{Lifetime, ZwpPointerConstraintsV1},
    },
    relative_pointer::zv1::client::{
        zwp_relative_pointer_manager_v1::ZwpRelativePointerManagerV1,
        zwp_relative_pointer_v1::{self, ZwpRelativePointerV1},
    },
};

thread_local! {
    static DESK: RefCell<Option<Desk>> = const { RefCell::new(None) };
}

struct Desk {
    connection: Connection,
    surface: Option<WlSurface>,
    scale: f32,
    client: Option<Client>,
}

struct Client {
    queue: EventQueue<State>,
    state: State,
}

struct Held {
    lock: ZwpLockedPointerV1,
    motion: ZwpRelativePointerV1,
    is_followed: bool,
}

struct Pointer {
    pointer: WlPointer,
    entered: Option<(u32, WlSurface)>,
}

#[derive(Default)]
struct State {
    constraints: Option<(u32, ZwpPointerConstraintsV1)>,
    motions: Option<(u32, ZwpRelativePointerManagerV1)>,
    seat: Option<(u32, WlSeat)>,
    waiting: VecDeque<(u32, u32)>,
    pointer: Option<Pointer>,
    held: Option<Held>,
    question: u32,
    answer: Option<u32>,
    is_locked: bool,
    way: (f64, f64),
}

impl State {
    fn clear_held(&mut self) {
        self.is_locked = false;
        if let Some(held) = self.held.take() {
            held.lock.destroy();
            held.motion.destroy();
        }
    }

    fn drop_pointer(&mut self) {
        self.clear_held();
        if let Some(Pointer { pointer, .. }) = self.pointer.take().filter(|p| p.pointer.version() >= wl_pointer::REQ_RELEASE_SINCE) {
            pointer.release();
        }
    }
}

impl Dispatch<WlRegistry, ()> for State {
    fn event(state: &mut Self, registry: &WlRegistry, event: wl_registry::Event, _: &(), _: &Connection, queue: &QueueHandle<Self>) {
        match event {
            wl_registry::Event::Global { name, interface, .. } if interface == ZwpPointerConstraintsV1::interface().name => {
                if let Some((_, old)) = state.constraints.take() {
                    old.destroy();
                }
                state.constraints = Some((name, registry.bind(name, 1, queue, ())));
            }
            wl_registry::Event::Global { name, interface, .. } if interface == ZwpRelativePointerManagerV1::interface().name => {
                if let Some((_, old)) = state.motions.take() {
                    old.destroy();
                }
                state.motions = Some((name, registry.bind(name, 1, queue, ())));
            }
            wl_registry::Event::Global { name, interface, version } if interface == WlSeat::interface().name => {
                state.waiting.push_back((name, version));
            }
            wl_registry::Event::GlobalRemove { name } => {
                state.waiting.retain(|(id, _)| *id != name);
                if let Some((_, old)) = state.constraints.take_if(|(id, _)| *id == name) {
                    old.destroy();
                } else if let Some((_, old)) = state.motions.take_if(|(id, _)| *id == name) {
                    old.destroy();
                } else if let Some((_, seat)) = state.seat.take_if(|(id, _)| *id == name) {
                    state.drop_pointer();
                    if seat.version() >= wl_seat::REQ_RELEASE_SINCE {
                        seat.release();
                    }
                }
            }
            _ => {}
        }
        if state.seat.is_none()
            && let Some((name, version)) = state.waiting.pop_front()
        {
            state.seat = Some((name, registry.bind(name, version.min(wl_seat::REQ_RELEASE_SINCE), queue, ())));
        }
    }
}

impl Dispatch<WlSeat, ()> for State {
    fn event(state: &mut Self, seat: &WlSeat, event: wl_seat::Event, _: &(), _: &Connection, queue: &QueueHandle<Self>) {
        if state.seat.as_ref().map(|(_, current)| current) != Some(seat) {
            return;
        }
        let wl_seat::Event::Capabilities { capabilities: WEnum::Value(capabilities) } = event else { return };
        if !capabilities.contains(Capability::Pointer) {
            state.drop_pointer();
        } else if state.pointer.is_none() {
            state.pointer = Some(Pointer { pointer: seat.get_pointer(queue, ()), entered: None });
        }
    }
}

impl Dispatch<WlPointer, ()> for State {
    fn event(state: &mut Self, pointer: &WlPointer, event: wl_pointer::Event, _: &(), _: &Connection, _: &QueueHandle<Self>) {
        let Some(current) = state.pointer.as_mut().filter(|current| &current.pointer == pointer) else { return };
        match event {
            wl_pointer::Event::Enter { serial, surface, .. } => current.entered = Some((serial, surface)),
            wl_pointer::Event::Leave { .. } => current.entered = None,
            _ => {}
        }
    }
}

impl Dispatch<ZwpLockedPointerV1, ()> for State {
    fn event(state: &mut Self, lock: &ZwpLockedPointerV1, event: zwp_locked_pointer_v1::Event, _: &(), _: &Connection, _: &QueueHandle<Self>) {
        if state.held.as_ref().map(|held| &held.lock) != Some(lock) {
            return;
        }
        match event {
            zwp_locked_pointer_v1::Event::Locked => (state.is_locked, state.way) = (true, (0., 0.)),
            zwp_locked_pointer_v1::Event::Unlocked => state.is_locked = false,
            _ => {}
        }
    }
}

impl Dispatch<ZwpRelativePointerV1, ()> for State {
    fn event(state: &mut Self, motion: &ZwpRelativePointerV1, event: zwp_relative_pointer_v1::Event, _: &(), _: &Connection, _: &QueueHandle<Self>) {
        if state.held.as_ref().map(|held| &held.motion) != Some(motion) {
            return;
        }
        if let zwp_relative_pointer_v1::Event::RelativeMotion { dx, dy, .. } = event
            && state.is_locked
        {
            state.way = (state.way.0 + dx, state.way.1 + dy);
        }
    }
}

impl Dispatch<WlCallback, u32> for State {
    fn event(state: &mut Self, _: &WlCallback, _: wl_callback::Event, question: &u32, _: &Connection, _: &QueueHandle<Self>) {
        state.answer = Some(*question);
    }
}

delegate_noop!(State: ZwpPointerConstraintsV1);
delegate_noop!(State: ZwpRelativePointerManagerV1);

impl Client {
    fn new(connection: &Connection, end: Instant) -> Self {
        let queue = connection.new_event_queue();
        connection.display().get_registry(&queue.handle(), ());
        let mut client = Self { queue, state: State::default() };
        for _ in 0..2 {
            client.sync(connection, end);
        }
        client
    }

    fn sync(&mut self, connection: &Connection, end: Instant) -> Option<()> {
        self.state.question = self.state.question.wrapping_add(1);
        let question = self.state.question;
        connection.display().sync(&self.queue.handle(), question);
        wait(&mut self.queue, &mut self.state, end, |state| state.answer.take_if(|answer| *answer == question)).map(drop)
    }

    fn lock(&mut self, connection: &Connection, surface: &WlSurface, end: Instant) -> Option<()> {
        if self.state.held.is_some() {
            self.unlock();
        }
        self.sync(connection, end)?;
        let State { constraints: Some((_, constraints)), motions: Some((_, motions)), pointer: Some(Pointer { pointer, entered }), .. } = &self.state
        else {
            return None;
        };
        entered.as_ref().filter(|(_, entered)| entered.id().protocol_id() == surface.id().protocol_id())?;
        let queue = self.queue.handle();
        let held = Held {
            lock: constraints.lock_pointer(surface, pointer, None, Lifetime::Oneshot, &queue, ()),
            motion: motions.get_relative_pointer(pointer, &queue, ()),
            is_followed: false,
        };
        self.state.held = Some(held);
        if self.sync(connection, end).is_none() || !self.state.is_locked {
            self.unlock();
            return None;
        }
        Some(())
    }

    fn catch_up(&mut self) -> bool {
        catch_up(&mut self.queue, &mut self.state).is_some() && self.state.is_locked
    }

    fn conceal(&mut self) {
        if self.state.held.is_some()
            && let Some(Pointer { pointer, entered: Some((serial, _)) }) = &self.state.pointer
        {
            pointer.set_cursor(*serial, None, 0, 0);
            self.catch_up();
        }
    }

    fn unlock(&mut self) {
        if self.state.held.is_some() {
            self.state.clear_held();
            self.catch_up();
        }
    }
}

fn with<T>(ask: impl FnOnce(&mut Client) -> T) -> Option<T> {
    DESK.with_borrow_mut(|desk| desk.as_mut()?.client.as_mut().map(ask))
}

pub fn pressed(window: &Window) {
    DESK.with_borrow_mut(|desk| {
        if desk.is_none() {
            let connection = window.display_handle().ok().and_then(loom_wayland_window::connection);
            *desk = connection.map(|connection| Desk { connection, surface: None, scale: 1., client: None });
        }
        if let Some(desk) = desk {
            desk.scale = window.scale_factor();
            desk.surface = HasWindowHandle::window_handle(window).ok().and_then(|window| loom_wayland_window::surface(&desk.connection, window));
        }
    });
}

pub fn lock() -> bool {
    let end = Instant::now() + PATIENCE;
    DESK.with_borrow_mut(|desk| {
        let Desk { connection, surface, client, .. } = desk.as_mut()?;
        let surface = surface.as_ref().filter(|surface| surface.is_alive())?;
        client.get_or_insert_with(|| Client::new(connection, end)).lock(connection, surface, end)
    })
    .is_some()
}

pub fn is_held() -> bool {
    with(|client| client.state.held.is_some()).unwrap_or_default()
}

pub fn starts_following() -> bool {
    with(|client| client.state.held.as_mut().is_some_and(|held| !std::mem::replace(&mut held.is_followed, true))).unwrap_or_default()
}

pub fn has_news() -> bool {
    with(|client| !client.catch_up() || client.state.way != (0., 0.)).unwrap_or_default()
}

pub fn step() -> (LoomPointerMove, bool) {
    let scale = DESK.with_borrow(|desk| desk.as_ref().map_or(1., |desk| desk.scale));
    with(|client| {
        let is_locked = client.catch_up();
        let (dx, dy) = std::mem::take(&mut client.state.way);
        (LoomPointerMove { dx: dx as f32 * scale, dy: dy as f32 * scale }, is_locked)
    })
    .unwrap_or_default()
}

pub fn conceal() {
    with(Client::conceal);
}

pub fn unlock() {
    with(Client::unlock);
}

pub fn leave() {
    DESK.take();
}

#[cfg(test)]
mod sway_tests;
#[cfg(test)]
mod tests;

#[cfg(test)]
mod seat_replace_tests {
    use super::*;
    use crate::desktop::wayland_queue::fake::{Request, receive};
    use std::{os::unix::net::UnixStream, time::Duration};
    use wayland_client::protocol::wl_compositor::WlCompositor;

    struct Page;

    delegate_noop!(Page: ignore WlRegistry);
    delegate_noop!(Page: WlCompositor);
    delegate_noop!(Page: ignore WlSurface);

    struct Fixture {
        server: UnixStream,
        connection: Connection,
        queue: EventQueue<State>,
        registry: WlRegistry,
        _page_queue: EventQueue<Page>,
        surface: WlSurface,
        state: State,
    }

    impl Fixture {
        fn new() -> Self {
            let (client, server) = UnixStream::pair().unwrap();
            server.set_read_timeout(Some(Duration::from_millis(50))).unwrap();
            let connection = Connection::from_socket(client).unwrap();
            let queue = connection.new_event_queue();
            let registry = connection.display().get_registry(&queue.handle(), ());
            let page_queue = connection.new_event_queue::<Page>();
            let page_handle = page_queue.handle();
            let compositor: WlCompositor = connection.display().get_registry(&page_handle, ()).bind(0, 6, &page_handle, ());
            let surface = compositor.create_surface(&page_handle, ());
            let mut fixture = Self { server, connection, queue, registry, _page_queue: page_queue, surface, state: State::default() };
            let _ = fixture.drain();
            fixture
        }

        fn drain(&mut self) -> Vec<Request> {
            let _ = self.connection.flush();
            std::iter::from_fn(|| receive(&mut self.server)).collect()
        }

        fn registry_event(&mut self, event: wl_registry::Event) {
            let handle = self.queue.handle();
            <State as Dispatch<WlRegistry, ()>>::event(&mut self.state, &self.registry, event, &(), &self.connection, &handle);
        }

        fn seat_event(&mut self, seat: &WlSeat, capabilities: Capability) {
            let handle = self.queue.handle();
            <State as Dispatch<WlSeat, ()>>::event(
                &mut self.state,
                seat,
                wl_seat::Event::Capabilities { capabilities: WEnum::Value(capabilities) },
                &(),
                &self.connection,
                &handle,
            );
        }

        fn bound_version(&self, requests: &[Request], target: u32) -> Option<u32> {
            requests.iter().find_map(|(object, opcode, args)| {
                if *object != self.registry.id().protocol_id() || *opcode != wl_registry::REQ_BIND_OPCODE {
                    return None;
                }
                let name = *args.first()?;
                let len = usize::try_from(*args.get(1)?).ok()?;
                let version = *args.get(2 + len.div_ceil(4))?;
                (name == target).then_some(version)
            })
        }
    }

    fn sent_pos(requests: &[Request], object: u32, opcode: u16) -> Option<usize> {
        requests.iter().position(|(target, op, _)| *target == object && *op == opcode)
    }

    #[test]
    fn replacement_seat_announced_before_active_seat_is_removed_is_bound() {
        let mut fixture = Fixture::new();
        fixture.registry_event(wl_registry::Event::Global { name: 1, interface: "wl_seat".into(), version: 7 });
        let first_seat = fixture.state.seat.as_ref().unwrap().1.clone();
        let after_first = fixture.drain();
        assert_eq!(fixture.bound_version(&after_first, 1), Some(wl_seat::REQ_RELEASE_SINCE));

        fixture.seat_event(&first_seat, Capability::Pointer);
        let first_pointer = fixture.state.pointer.as_ref().unwrap().pointer.clone();
        fixture.state.pointer.as_mut().unwrap().entered = Some((11, fixture.surface.clone()));
        fixture.state.is_locked = true;
        let _ = fixture.drain();

        fixture.registry_event(wl_registry::Event::Global { name: 10, interface: "wl_seat".into(), version: 7 });
        let after_announce = fixture.drain();
        assert_eq!(fixture.state.seat.as_ref().map(|(id, _)| *id), Some(1));
        assert_eq!(fixture.bound_version(&after_announce, 10), None);

        fixture.registry_event(wl_registry::Event::GlobalRemove { name: 1 });
        let after_remove = fixture.drain();
        assert_eq!(fixture.state.seat.as_ref().map(|(id, _)| *id), Some(10));
        let replacement = fixture.state.seat.as_ref().unwrap().1.clone();
        assert_eq!(fixture.bound_version(&after_remove, 10), Some(wl_seat::REQ_RELEASE_SINCE));
        assert_eq!(replacement.version(), wl_seat::REQ_RELEASE_SINCE);
        assert!(fixture.state.pointer.is_none());
        assert!(!fixture.state.is_locked);
        assert!(!first_pointer.is_alive());
        assert!(!first_seat.is_alive());
        let ptr_release = sent_pos(&after_remove, first_pointer.id().protocol_id(), wl_pointer::REQ_RELEASE_OPCODE).unwrap();
        let seat_release = sent_pos(&after_remove, first_seat.id().protocol_id(), wl_seat::REQ_RELEASE_OPCODE).unwrap();
        assert!(ptr_release < seat_release);

        fixture.seat_event(&first_seat, Capability::Pointer);
        assert!(fixture.state.pointer.is_none());
        fixture.seat_event(&replacement, Capability::Pointer);
        assert!(fixture.state.pointer.is_some());

        fixture.registry_event(wl_registry::Event::GlobalRemove { name: 10 });
        assert!(fixture.state.seat.is_none());
        assert!(fixture.state.pointer.is_none());
    }

    #[test]
    fn waiting_seat_removed_before_active_seat_is_removed_is_skipped() {
        let mut fixture = Fixture::new();
        fixture.registry_event(wl_registry::Event::Global { name: 1, interface: "wl_seat".into(), version: 7 });
        let first_seat = fixture.state.seat.as_ref().unwrap().1.clone();
        let _ = fixture.drain();

        fixture.registry_event(wl_registry::Event::Global { name: 10, interface: "wl_seat".into(), version: 7 });
        fixture.registry_event(wl_registry::Event::Global { name: 11, interface: "wl_seat".into(), version: 6 });
        fixture.registry_event(wl_registry::Event::GlobalRemove { name: 10 });
        let after_waiting_remove = fixture.drain();
        assert_eq!(fixture.state.seat.as_ref().map(|(id, _)| *id), Some(1));
        assert_eq!(fixture.bound_version(&after_waiting_remove, 10), None);
        assert_eq!(fixture.bound_version(&after_waiting_remove, 11), None);
        assert!(first_seat.is_alive());

        fixture.registry_event(wl_registry::Event::GlobalRemove { name: 1 });
        let after_active_remove = fixture.drain();
        assert_eq!(fixture.state.seat.as_ref().map(|(id, _)| *id), Some(11));
        assert_eq!(fixture.bound_version(&after_active_remove, 10), None);
        assert_eq!(fixture.bound_version(&after_active_remove, 11), Some(wl_seat::REQ_RELEASE_SINCE));

        fixture.registry_event(wl_registry::Event::Global { name: 12, interface: "wl_seat".into(), version: 5 });
        fixture.registry_event(wl_registry::Event::GlobalRemove { name: 12 });
        fixture.registry_event(wl_registry::Event::GlobalRemove { name: 11 });
        let after_final_remove = fixture.drain();
        assert!(fixture.state.seat.is_none());
        assert_eq!(fixture.bound_version(&after_final_remove, 12), None);
    }
}
