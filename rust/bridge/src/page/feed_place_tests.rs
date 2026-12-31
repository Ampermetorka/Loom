use super::*;

const FEED: &str = r##"
import scroll
state posts = []
func height(p) = p.text + p.picture
ScrollView {
    List(spacing: 0) {
        for p in posts key p.id {
            VStack(spacing: 0) {
                Rect().frame(height: p.text).fillWidth()
                if p.picture > 0 { Rect().frame(height: p.picture).fillWidth() }
            }.fillWidth().id("post\(p.id)")
        }HINT
    }
}.id("feed").fillWidth().fillHeight()
on show(id, offset) { scroll.to("post\(id)", "top", false, offset) }
"##;
const HEIGHT: f64 = 400.;

#[derive(Clone, Copy)]
struct Post {
    id: i64,
    text: i64,
    picture: i64,
}

fn post(id: i64) -> Post {
    Post { id, text: 40 + id * 37 % 90, picture: if id % 3 == 0 { 180 } else { 0 } }
}

struct Feed {
    id: u64,
    posts: Vec<Post>,
}

impl Feed {
    fn open(hinted: bool, posts: Vec<Post>) -> Self {
        let hint = if hinted { ".rowHeight(height(p))" } else { "" };
        let feed = Self { id: motion_tests::test_page(&FEED.replace("HINT", hint)), posts };
        feed.publish(0.);
        feed
    }

    fn turn(&self, events: &[Event<'_>], distance: f64) {
        let handle = find::<PageHandle>(self.id).unwrap();
        let mut guard = handle.lock().unwrap();
        let live = guard.as_mut().unwrap();
        let feed = live.page.named_instance("feed").unwrap();
        for tick in 0..3 {
            let surface = Surface {
                now: live.surface.now + 1. / 60.,
                viewport: Size { width: 340., height: HEIGHT },
                ..live.surface
            };
            let scroll = [Scroll { instance: feed, distance }];
            let moves = if tick == 0 && distance != 0. { &scroll[..] } else { &[] };
            perform(live, surface, if tick == 0 { events } else { &[] }, moves, Output::Advance).unwrap();
        }
    }

    fn publish(&self, distance: f64) {
        let fields: Vec<_> = self.posts.iter().map(|p| {
            [("id", Input::Int(p.id)), ("picture", Input::Int(p.picture)), ("text", Input::Int(p.text))]
        }).collect();
        let records: Vec<_> = fields.iter().map(|f| Input::Record(f)).collect();
        self.turn(&[Event::Set(SlotId(0), Input::List(&records))], distance);
    }

    fn show(&self, id: i64, offset: f64) {
        self.turn(&[Event::Handler("show", &[Input::Int(id), Input::Double(offset)])], 0.);
    }

    fn top(&self, id: i64) -> Option<f64> {
        let handle = find::<PageHandle>(self.id).unwrap();
        let mut guard = handle.lock().unwrap();
        let page = &mut guard.as_mut().unwrap().page;
        page.named_instance(&format!("post{id}")).and_then(|at| page.inspected_frame(at).ok()).map(|frame| frame.y)
    }

    fn shown(&self) -> Vec<(i64, f64)> {
        self.posts.iter().filter_map(|p| {
            let top = self.top(p.id)?;
            (top < HEIGHT && top + (p.text + p.picture) as f64 > 0.).then_some((p.id, top))
        }).collect()
    }

    fn edit(&mut self, change: impl FnOnce(&mut Vec<Post>)) {
        change(&mut self.posts);
        self.publish(0.);
    }
}

impl Drop for Feed {
    fn drop(&mut self) {
        crate::free(self.id);
    }
}

fn read(hinted: bool) -> Feed {
    let feed = Feed::open(hinted, (100..300).map(post).collect());
    feed.show(200, 25.);
    assert_eq!(feed.top(200), Some(-25.), "hinted: {hinted}");
    feed
}

#[test]
fn new_posts_above_leave_the_read_post_in_place() {
    for hinted in [true, false] {
        for added in [1, 7, 60] {
            let mut feed = read(hinted);
            let before = feed.shown();
            assert!(before.len() > 2);
            feed.edit(|posts| drop(posts.splice(0..0, (100 - added..100).map(post))));
            assert_eq!(feed.shown(), before, "{added} posts, hinted: {hinted}");
        }
    }
}

#[test]
fn posts_that_arrive_during_a_scroll_do_not_change_its_distance() {
    for hinted in [true, false] {
        for distance in [30., -30.] {
            let [mut feed, still] = [(); 2].map(|()| read(hinted));
            still.turn(&[], distance);
            feed.posts.splice(0..0, (93..100).map(post));
            feed.publish(distance);
            assert_eq!(still.top(200), Some(-25. - distance));
            assert_eq!(feed.shown(), still.shown(), "by {distance}, hinted: {hinted}");
        }
    }
}

#[test]
fn a_post_above_that_changes_its_height_leaves_the_read_post_in_place() {
    for hinted in [true, false] {
        for id in [101, 190, 199] {
            for (text, picture) in [(0, 220), (300, 0), (-20, 0)] {
                let mut feed = read(hinted);
                let before = feed.shown();
                feed.edit(|posts| {
                    let changed = posts.iter_mut().find(|p| p.id == id).unwrap();
                    changed.text += text;
                    changed.picture += picture;
                });
                assert_eq!(feed.shown(), before, "post {id} by {text} and {picture}, hinted: {hinted}");
            }
        }
    }
}

#[test]
fn the_read_post_grows_down_from_its_top() {
    for hinted in [true, false] {
        let mut feed = read(hinted);
        feed.edit(|posts| posts.iter_mut().find(|p| p.id == 200).unwrap().text += 120);
        assert_eq!(feed.top(200), Some(-25.));
        assert_eq!(feed.top(201), Some((post(200).text + 120) as f64 - 25.));
    }
}

#[test]
fn a_feed_opened_again_returns_to_the_saved_post() {
    for hinted in [true, false] {
        let saved = read(hinted).shown();
        let feed = Feed::open(hinted, (60..300).map(post).collect());
        feed.show(200, 25.);
        assert_eq!(feed.shown(), saved, "hinted: {hinted}");
    }
}
