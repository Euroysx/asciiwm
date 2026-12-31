use crate::ipc::dispatch;
use crate::ipc::protocol::{Reply, Request, Response};

use super::{Fixture, config, map_window};

fn stage(glow: &str) -> Fixture {
    let mut f = Fixture::with_config(config(&format!(
        "[decorations]\ntitle_bar_style = \"ascii\"\ntitle_bar_glow = \"{glow}\"\n\
         [[window_rules]]\napp_id = \"app\"\ndecoration = \"server\"\n"
    )));
    f.add_output(1, (1920, 1080));
    let id = f.add_client();
    map_window(&mut f, id, "app", (600, 400));
    f
}

fn beat(f: &mut Fixture, levels: Vec<f32>, hit: f32, color: Option<&str>) -> Reply {
    let color = color.map(str::to_string);
    dispatch(Request::Beat { levels, hit, color }, f.state())
}

fn awake(f: &mut Fixture) -> bool {
    f.state().title_glow.beat.alive()
}

#[test]
fn a_beat_wakes_the_title_bars_and_they_come_to_rest() {
    let mut f = stage("#ff8000");
    assert!(!f.state().decorations.is_empty());
    assert_eq!(beat(&mut f, vec![0.5; 16], 1.0, None), Ok(Response::Ok));
    assert!(awake(&mut f) && f.state().title_glow.alive);
    for _ in 0..80 {
        std::thread::sleep(std::time::Duration::from_millis(16));
        f.state().tick_all_animations();
    }
    assert!(!awake(&mut f) && !f.state().title_glow.alive);
}

#[test]
fn without_the_mouse_glow_a_beat_brings_its_own_color() {
    let mut f = stage("none");
    assert_eq!(beat(&mut f, vec![], 1.0, None), Ok(Response::Ok));
    assert!(!awake(&mut f));
    assert_eq!(beat(&mut f, vec![], 1.0, Some("#9fe8ff")), Ok(Response::Ok));
    assert!(awake(&mut f));
    let decorations = &f.state().config.decorations;
    assert_eq!(decorations.beat_glow, Some([0x9f, 0xe8, 0xff, 0xff]));
    assert_eq!(decorations.title_bar_glow, None);
}

#[test]
fn a_locked_screen_ignores_the_beat() {
    let mut f = stage("#ff8000");
    let id = f.add_client();
    f.client(id).lock_session();
    f.roundtrip(id);
    assert!(f.state().session_lock.is_locked());
    assert_eq!(beat(&mut f, vec![], 1.0, None), Ok(Response::Ok));
    assert!(!awake(&mut f));
}

#[test]
fn wrong_beats_are_refused() {
    let mut f = stage("#ff8000");
    assert!(beat(&mut f, vec![0.1; 65], 0.0, None).is_err());
    assert!(beat(&mut f, vec![f32::NAN], 0.0, None).is_err());
    assert!(beat(&mut f, vec![], f32::INFINITY, None).is_err());
    assert!(beat(&mut f, vec![], 1.0, Some("blue")).is_err());
    assert!(!awake(&mut f));
}
