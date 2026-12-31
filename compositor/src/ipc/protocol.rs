use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(untagged)]
pub enum WindowSelector {
    Id(u64),
    AppId(String),
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum Request {
    Camera(Option<(f64, f64)>),
    Zoom(Option<f64>),
    Landing,
    Layout {
        short: bool,
    },
    Cursor,
    State,
    Bindings,
    DebugCounters,
    Subscribe,
    Focus(Option<WindowSelector>),
    Move {
        #[serde(default)]
        window: Option<WindowSelector>,
        #[serde(default)]
        to: Option<(i64, i64)>,
    },
    Resize {
        #[serde(default)]
        window: Option<WindowSelector>,
        #[serde(default)]
        to: Option<(i32, i32)>,
    },
    Opacity {
        #[serde(default)]
        window: Option<WindowSelector>,
        #[serde(default)]
        value: Option<f64>,
    },
    Pin {
        #[serde(default)]
        window: Option<WindowSelector>,
        #[serde(default)]
        value: Option<bool>,
    },
    Close(Option<WindowSelector>),
    Suspend(Option<WindowSelector>),
    Relaunch(Option<WindowSelector>),
    RelaunchCommand {
        #[serde(default)]
        window: Option<WindowSelector>,
        #[serde(default)]
        pids: Vec<u32>,
        #[serde(default)]
        command: Option<Vec<String>>,
        #[serde(default)]
        label: Option<String>,
        #[serde(default)]
        clear: bool,
    },
    Action(String),
    Bookmark {
        #[serde(default)]
        name: Option<String>,
        #[serde(default)]
        to: Option<(f64, f64)>,
        #[serde(default)]
        delete: bool,
    },
    Screenshot {
        target: ScreenshotTarget,
        scale: f64,
        path: String,
    },
    Beat {
        #[serde(default)]
        levels: Vec<f32>,
        #[serde(default)]
        hit: f32,
        #[serde(default)]
        color: Option<String>,
    },
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum ScreenshotTarget {
    Viewport,
    Window {
        #[serde(default)]
        window: Option<WindowSelector>,
    },
    All,
    Region {
        x: i64,
        y: i64,
        w: i32,
        h: i32,
        from_screen: bool,
    },
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum Response {
    Camera {
        x: f64,
        y: f64,
    },
    Zoom(f64),
    Landing {
        x: f64,
        y: f64,
        zoom: f64,
    },
    Layout(String),
    Cursor {
        x: f64,
        y: f64,
        output: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        canvas: Option<CanvasPoint>,
    },
    State(Box<StateInfo>),
    DebugCounters(BTreeMap<String, usize>),
    Bindings(BindingsInfo),
    Focused(Option<FocusedWindow>),
    Position {
        x: i64,
        y: i64,
    },
    Size {
        width: i32,
        height: i32,
    },
    Opacity(f64),
    Pin(bool),
    Screenshot {
        path: String,
        width: u32,
        height: u32,
    },
    RelaunchCommand(Option<RelaunchCommandInfo>),
    Bookmarks(BTreeMap<String, [f64; 2]>),
    Bookmark {
        x: f64,
        y: f64,
    },
    Ok,
}

pub type Reply = Result<Response, String>;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RelaunchCommandInfo {
    pub command: Vec<String>,
    pub label: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct BindingInfo {
    pub trigger: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub context: Option<String>,
    pub action: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct BindingsInfo {
    pub mod_key: String,
    pub keys: Vec<BindingInfo>,
    pub taps: Vec<BindingInfo>,
    pub mouse: Vec<BindingInfo>,
    #[serde(default)]
    pub gestures: Vec<BindingInfo>,
    #[serde(default)]
    pub touch: Vec<BindingInfo>,
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct CanvasPoint {
    pub x: f64,
    pub y: f64,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct FocusedWindow {
    pub id: u64,
    pub app_id: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct StateInfo {
    pub camera: (f64, f64),
    pub zoom: f64,
    #[serde(default)]
    pub canvas: CanvasInfo,
    #[serde(default)]
    pub layout: String,
    #[serde(default)]
    pub layout_short: String,
    #[serde(default)]
    pub caps_lock: bool,
    #[serde(default)]
    pub num_lock: bool,
    pub windows: Vec<WindowInfo>,
    #[serde(default)]
    pub fullscreen: Vec<OutputFullscreen>,
    #[serde(default)]
    pub pinned: Vec<OutputPinned>,
    #[serde(default)]
    pub layers: Vec<String>,
    #[serde(default)]
    pub canvas_layers: Vec<CanvasLayerInfo>,
    #[serde(default)]
    pub outputs: Vec<OutputInfo>,
    #[serde(default)]
    pub active_bookmark: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Default, Serialize, Deserialize)]
pub struct CanvasInfo {
    pub mode: CanvasMode,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub position: Option<[i64; 2]>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub size: Option<[i64; 2]>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum CanvasMode {
    #[default]
    Infinite,
    Fixed,
    Windows,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct OutputInfo {
    pub name: String,
    pub camera: (f64, f64),
    pub zoom: f64,
    pub size: [i32; 2],
    pub active: bool,
    #[serde(default)]
    pub active_bookmark: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum Event {
    State(StateInfo),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum WindowMode {
    #[default]
    Normal,
    Fit,
    Fill,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct WindowInfo {
    pub id: u64,
    pub app_id: String,
    pub title: String,
    pub position: [i64; 2],
    pub size: [i32; 2],
    pub is_focused: bool,
    pub is_widget: bool,
    #[serde(default)]
    pub suspended: bool,
    #[serde(default)]
    pub mode: WindowMode,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pid: Option<u32>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct OutputFullscreen {
    pub id: u64,
    pub output: String,
    pub app_id: String,
    pub title: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pid: Option<u32>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct OutputPinned {
    pub id: u64,
    pub output: String,
    pub app_id: String,
    pub title: String,
    pub position: [i32; 2],
    pub size: [i32; 2],
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pid: Option<u32>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct CanvasLayerInfo {
    pub app_id: String,
    pub position: [i64; 2],
    pub size: [i32; 2],
}

pub fn socket_path(wayland_display: &str) -> Result<PathBuf, String> {
    let dir = std::env::var_os("XDG_RUNTIME_DIR")
        .filter(|dir| !dir.is_empty())
        .ok_or("XDG_RUNTIME_DIR is not set, so there is no IPC socket directory")?;
    Ok(socket_path_in(Path::new(&dir), wayland_display))
}

pub fn socket_path_in(runtime_dir: &Path, wayland_display: &str) -> PathBuf {
    runtime_dir
        .join("asciiwm")
        .join(format!("ipc-{wayland_display}.sock"))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn roundtrip<T>(value: &T)
    where
        T: Serialize + for<'de> Deserialize<'de> + PartialEq + std::fmt::Debug,
    {
        let json = serde_json::to_string(value).unwrap();
        let back: T = serde_json::from_str(&json).unwrap();
        assert_eq!(value, &back);
    }

    #[test]
    fn request_roundtrip() {
        for r in [
            Request::Camera(None),
            Request::Camera(Some((100.0, -200.0))),
            Request::Zoom(Some(2.0)),
            Request::Landing,
            Request::Layout { short: false },
            Request::Layout { short: true },
            Request::Cursor,
            Request::State,
            Request::Bindings,
            Request::DebugCounters,
            Request::Beat {
                levels: vec![0.5, 0.25],
                hit: 1.0,
                color: Some("#9fe8ff".into()),
            },
            Request::Subscribe,
            Request::Focus(None),
            Request::Focus(Some(WindowSelector::AppId("alacritty".into()))),
            Request::Focus(Some(WindowSelector::Id(5))),
            Request::Move {
                window: None,
                to: None,
            },
            Request::Move {
                window: None,
                to: Some((0, 0)),
            },
            Request::Move {
                window: Some(WindowSelector::Id(3)),
                to: None,
            },
            Request::Move {
                window: Some(WindowSelector::AppId("foot".into())),
                to: Some((100, 200)),
            },
            Request::Resize {
                window: None,
                to: None,
            },
            Request::Resize {
                window: None,
                to: Some((800, 600)),
            },
            Request::Resize {
                window: Some(WindowSelector::Id(3)),
                to: None,
            },
            Request::Resize {
                window: Some(WindowSelector::AppId("foot".into())),
                to: Some((800, 600)),
            },
            Request::Opacity {
                window: None,
                value: None,
            },
            Request::Opacity {
                window: None,
                value: Some(0.5),
            },
            Request::Opacity {
                window: Some(WindowSelector::Id(3)),
                value: None,
            },
            Request::Opacity {
                window: Some(WindowSelector::AppId("foot".into())),
                value: Some(0.75),
            },
            Request::Pin {
                window: None,
                value: None,
            },
            Request::Pin {
                window: Some(WindowSelector::Id(3)),
                value: Some(true),
            },
            Request::Pin {
                window: Some(WindowSelector::AppId("foot".into())),
                value: Some(false),
            },
            Request::Close(None),
            Request::Close(Some(WindowSelector::Id(7))),
            Request::Suspend(None),
            Request::Suspend(Some(WindowSelector::Id(4))),
            Request::Relaunch(None),
            Request::Relaunch(Some(WindowSelector::AppId("foot".into()))),
            Request::Action("switch-layout next".into()),
            Request::RelaunchCommand {
                window: None,
                pids: vec![42, 7],
                command: Some(vec!["kitty".into(), "claude".into()]),
                label: None,
                clear: false,
            },
            Request::RelaunchCommand {
                window: Some(WindowSelector::Id(5)),
                pids: vec![],
                command: Some(vec!["kitty".into(), "nvim".into()]),
                label: Some("notes".into()),
                clear: false,
            },
            Request::RelaunchCommand {
                window: Some(WindowSelector::Id(3)),
                pids: vec![],
                command: None,
                label: None,
                clear: true,
            },
            Request::Bookmark {
                name: None,
                to: None,
                delete: false,
            },
            Request::Bookmark {
                name: Some("home".into()),
                to: None,
                delete: false,
            },
            Request::Bookmark {
                name: Some("home".into()),
                to: Some((100.0, -200.0)),
                delete: false,
            },
            Request::Bookmark {
                name: Some("home".into()),
                to: None,
                delete: true,
            },
            Request::Screenshot {
                target: ScreenshotTarget::Viewport,
                scale: 1.0,
                path: "/tmp/view.png".into(),
            },
            Request::Screenshot {
                target: ScreenshotTarget::Window { window: None },
                scale: 2.0,
                path: "/tmp/shot.png".into(),
            },
            Request::Screenshot {
                target: ScreenshotTarget::Window {
                    window: Some(WindowSelector::Id(2)),
                },
                scale: 2.0,
                path: "/tmp/shot.png".into(),
            },
            Request::Screenshot {
                target: ScreenshotTarget::Region {
                    x: -100,
                    y: 200,
                    w: 640,
                    h: 480,
                    from_screen: true,
                },
                scale: 1.0,
                path: "/tmp/region.png".into(),
            },
        ] {
            roundtrip(&r);
        }
    }

    #[test]
    fn selector_wire_forms_parse() {
        assert_eq!(
            serde_json::from_str::<Request>(r#"{"Focus":"term"}"#).unwrap(),
            Request::Focus(Some(WindowSelector::AppId("term".into())))
        );
        assert_eq!(
            serde_json::from_str::<Request>(r#"{"Focus":5}"#).unwrap(),
            Request::Focus(Some(WindowSelector::Id(5)))
        );
        assert_eq!(
            serde_json::from_str::<Request>(r#"{"Focus":null}"#).unwrap(),
            Request::Focus(None)
        );
        assert_eq!(
            serde_json::from_str::<Request>(r#"{"Move":{}}"#).unwrap(),
            Request::Move {
                window: None,
                to: None
            }
        );
        assert_eq!(
            serde_json::from_str::<Request>(r#"{"Resize":{}}"#).unwrap(),
            Request::Resize {
                window: None,
                to: None
            }
        );
        assert_eq!(
            serde_json::from_str::<Request>(r#"{"Opacity":{}}"#).unwrap(),
            Request::Opacity {
                window: None,
                value: None
            }
        );
        assert_eq!(
            serde_json::from_str::<Request>(r#"{"Opacity":{"window":5,"value":0.5}}"#).unwrap(),
            Request::Opacity {
                window: Some(WindowSelector::Id(5)),
                value: Some(0.5)
            }
        );
        assert_eq!(
            serde_json::from_str::<Request>(r#"{"Pin":{}}"#).unwrap(),
            Request::Pin {
                window: None,
                value: None
            }
        );
        assert_eq!(
            serde_json::from_str::<Request>(r#"{"Pin":{"window":5,"value":true}}"#).unwrap(),
            Request::Pin {
                window: Some(WindowSelector::Id(5)),
                value: Some(true)
            }
        );
        assert_eq!(
            serde_json::from_str::<ScreenshotTarget>(r#"{"Window":{}}"#).unwrap(),
            ScreenshotTarget::Window { window: None }
        );
    }

    fn sample_state() -> StateInfo {
        StateInfo {
            camera: (0.0, 0.0),
            zoom: 1.0,
            canvas: CanvasInfo {
                mode: CanvasMode::Fixed,
                position: Some([0, 0]),
                size: Some([8000, 6000]),
            },
            layout: "English (US)".into(),
            layout_short: "us".into(),
            caps_lock: false,
            num_lock: true,
            windows: vec![WindowInfo {
                id: 1,
                app_id: "foo".into(),
                title: "bar".into(),
                position: [10, -20],
                size: [640, 480],
                is_focused: true,
                is_widget: false,
                suspended: false,
                mode: WindowMode::Normal,
                pid: Some(4242),
            }],
            fullscreen: vec![OutputFullscreen {
                id: 2,
                output: "DP-1".into(),
                app_id: "mpv".into(),
                title: "video".into(),
                pid: Some(4343),
            }],
            pinned: vec![OutputPinned {
                id: 3,
                output: "HDMI-A-1".into(),
                app_id: "pavucontrol".into(),
                title: "Volume".into(),
                position: [20, 40],
                size: [320, 240],
                pid: Some(4444),
            }],
            layers: vec!["waybar".into()],
            canvas_layers: vec![CanvasLayerInfo {
                app_id: "drift-clock".into(),
                position: [0, 200],
                size: [311, 136],
            }],
            outputs: vec![OutputInfo {
                name: "DP-1".into(),
                camera: (-960.0, -600.0),
                zoom: 1.0,
                size: [1920, 1200],
                active: true,
                active_bookmark: Some("home".into()),
            }],
            active_bookmark: Some("home".into()),
        }
    }

    #[test]
    fn reply_roundtrip() {
        let replies: Vec<Reply> = vec![
            Ok(Response::Camera { x: 1.0, y: 2.0 }),
            Ok(Response::Zoom(1.5)),
            Ok(Response::Landing {
                x: 1.0,
                y: 2.0,
                zoom: 0.5,
            }),
            Ok(Response::Cursor {
                x: 2600.5,
                y: 12.0,
                output: "DP-1".into(),
                canvas: Some(CanvasPoint { x: -40.5, y: 310.0 }),
            }),
            Ok(Response::Cursor {
                x: 2600.5,
                y: 12.0,
                output: "DP-1".into(),
                canvas: None,
            }),
            Ok(Response::State(Box::new(sample_state()))),
            Ok(Response::Bindings(BindingsInfo {
                mod_key: "super".into(),
                keys: vec![BindingInfo {
                    trigger: "super+Return".into(),
                    context: None,
                    action: "exec-terminal".into(),
                }],
                taps: vec![],
                mouse: vec![BindingInfo {
                    trigger: "super+left".into(),
                    context: Some("on-window".into()),
                    action: "move-window".into(),
                }],
                gestures: vec![BindingInfo {
                    trigger: "super+3-finger-swipe".into(),
                    context: None,
                    action: "focus-nearest".into(),
                }],
                touch: vec![BindingInfo {
                    trigger: "1-finger-swipe".into(),
                    context: Some("on-canvas".into()),
                    action: "pan-viewport".into(),
                }],
            })),
            Ok(Response::DebugCounters(
                [("stage_entries".to_string(), 2usize)]
                    .into_iter()
                    .collect(),
            )),
            Ok(Response::Focused(None)),
            Ok(Response::Focused(Some(FocusedWindow {
                id: 5,
                app_id: Some("foot".into()),
            }))),
            Ok(Response::Size {
                width: 800,
                height: 600,
            }),
            Ok(Response::Opacity(0.5)),
            Ok(Response::Pin(true)),
            Ok(Response::RelaunchCommand(Some(RelaunchCommandInfo {
                command: vec!["kitty".into(), "claude".into()],
                label: Some("notes".into()),
            }))),
            Ok(Response::RelaunchCommand(Some(RelaunchCommandInfo {
                command: vec!["kitty".into()],
                label: None,
            }))),
            Ok(Response::RelaunchCommand(None)),
            Ok(Response::Bookmark {
                x: 100.0,
                y: -200.0,
            }),
            Ok(Response::Bookmarks(
                [("home".to_string(), [0.0, 0.0])].into_iter().collect(),
            )),
            Ok(Response::Ok),
            Err("no focused window".into()),
        ];
        for reply in &replies {
            let json = serde_json::to_string(reply).unwrap();
            let back: Reply = serde_json::from_str(&json).unwrap();
            assert_eq!(reply, &back);
        }
    }

    #[test]
    fn event_roundtrip() {
        roundtrip(&Event::State(sample_state()));
    }

    #[test]
    fn state_response_wire_shape() {
        let json = serde_json::to_value(Response::State(Box::new(sample_state()))).unwrap();
        let obj = json
            .get("State")
            .expect("State serializes as {\"State\":{...}}");
        for key in [
            "camera",
            "zoom",
            "canvas",
            "layout",
            "layout_short",
            "windows",
            "fullscreen",
            "pinned",
            "layers",
            "canvas_layers",
            "outputs",
        ] {
            assert!(obj.get(key).is_some(), "missing key {key}");
        }
        assert_eq!(obj["windows"][0]["mode"], "Normal");
    }

    #[test]
    fn canvas_wire_contract() {
        let mut state = sample_state();
        let json = serde_json::to_value(&state).unwrap();
        assert_eq!(
            json["canvas"].to_string(),
            r#"{"mode":"Fixed","position":[0,0],"size":[8000,6000]}"#
        );

        state.canvas = CanvasInfo::default();
        let json = serde_json::to_value(&state).unwrap();
        assert_eq!(json["canvas"].to_string(), r#"{"mode":"Infinite"}"#);

        state.canvas.mode = CanvasMode::Windows;
        let json = serde_json::to_value(&state).unwrap();
        assert_eq!(json["canvas"].to_string(), r#"{"mode":"Windows"}"#);

        let older: StateInfo =
            serde_json::from_str(r#"{"camera":[0.0,0.0],"zoom":1.0,"windows":[]}"#).unwrap();
        assert_eq!(older.canvas, CanvasInfo::default());
    }

    #[test]
    fn window_pid_wire_contract() {
        let mut state = sample_state();
        let json = serde_json::to_value(&state).unwrap();
        assert_eq!(json["windows"][0]["pid"], 4242);

        state.windows[0].pid = None;
        let json = serde_json::to_value(&state).unwrap();
        assert!(json["windows"][0].get("pid").is_none());

        let older: WindowInfo = serde_json::from_str(
            r#"{"id":1,"app_id":"foot","title":"~","position":[0,0],"size":[1,1],
                "is_focused":false,"is_widget":false}"#,
        )
        .unwrap();
        assert_eq!(older.pid, None);
    }

    #[test]
    fn cursor_canvas_wire_contract() {
        let reply: Reply = Ok(Response::Cursor {
            x: 2600.5,
            y: 12.0,
            output: "DP-1".into(),
            canvas: Some(CanvasPoint { x: -40.5, y: 310.0 }),
        });
        assert_eq!(
            serde_json::to_string(&reply).unwrap(),
            r#"{"Ok":{"Cursor":{"x":2600.5,"y":12.0,"output":"DP-1","canvas":{"x":-40.5,"y":310.0}}}}"#
        );

        let locked: Reply = Ok(Response::Cursor {
            x: 2600.5,
            y: 12.0,
            output: "DP-1".into(),
            canvas: None,
        });
        let json = serde_json::to_string(&locked).unwrap();
        assert_eq!(
            json,
            r#"{"Ok":{"Cursor":{"x":2600.5,"y":12.0,"output":"DP-1"}}}"#
        );

        let parsed: Reply = serde_json::from_str(&json).unwrap();
        assert_eq!(parsed, locked);
    }

    #[test]
    fn canvas_positions_round_trip_far_past_i32() {
        let far = 9_000_000_000_000_001_i64;
        let request = Request::Move {
            window: None,
            to: Some((far, -far)),
        };
        let json = serde_json::to_string(&request).unwrap();
        assert!(
            json.contains("[9000000000000001,-9000000000000001]"),
            "{json}"
        );
        assert_eq!(serde_json::from_str::<Request>(&json).unwrap(), request);
        roundtrip(&Request::Screenshot {
            target: ScreenshotTarget::Region {
                x: -far,
                y: far,
                w: 640,
                h: 480,
                from_screen: false,
            },
            scale: 1.0,
            path: "/abs/shot.png".into(),
        });

        let reply: Reply = Ok(Response::Position { x: far, y: -far });
        assert_eq!(
            serde_json::to_string(&reply).unwrap(),
            r#"{"Ok":{"Position":{"x":9000000000000001,"y":-9000000000000001}}}"#
        );
        roundtrip(&reply);

        let mut state = sample_state();
        state.windows[0].position = [far, -far];
        state.canvas_layers[0].position = [-far, far];
        roundtrip(&state);
    }

    #[test]
    fn small_positions_keep_their_wire_text() {
        assert_eq!(
            serde_json::to_string(&Ok::<_, String>(Response::Position { x: 100, y: 200 })).unwrap(),
            r#"{"Ok":{"Position":{"x":100,"y":200}}}"#
        );
        assert_eq!(
            serde_json::from_str::<Request>(r#"{"Move":{"window":5,"to":[100,200]}}"#).unwrap(),
            Request::Move {
                window: Some(WindowSelector::Id(5)),
                to: Some((100, 200)),
            }
        );
        let json = serde_json::to_string(&sample_state()).unwrap();
        assert!(json.contains(r#""position":[10,-20]"#), "{json}");
        assert!(json.contains(r#""position":[0,200]"#), "{json}");
    }

    #[test]
    fn relaunch_command_wire_contract() {
        let reply = |command: &[&str], label: Option<&str>| -> String {
            let info = RelaunchCommandInfo {
                command: command.iter().map(|w| w.to_string()).collect(),
                label: label.map(String::from),
            };
            serde_json::to_string(&Ok::<_, String>(Response::RelaunchCommand(Some(info)))).unwrap()
        };
        assert_eq!(
            reply(&["kitty", "claude"], Some("notes")),
            r#"{"Ok":{"RelaunchCommand":{"command":["kitty","claude"],"label":"notes"}}}"#
        );
        assert_eq!(
            reply(&["kitty"], None),
            r#"{"Ok":{"RelaunchCommand":{"command":["kitty"],"label":null}}}"#
        );
        assert_eq!(
            serde_json::to_string(&Ok::<_, String>(Response::RelaunchCommand(None))).unwrap(),
            r#"{"Ok":{"RelaunchCommand":null}}"#
        );
        assert_eq!(
            serde_json::from_str::<Request>(
                r#"{"RelaunchCommand":{"window":5,"command":["kitty","claude"],"label":"notes"}}"#
            )
            .unwrap(),
            Request::RelaunchCommand {
                window: Some(WindowSelector::Id(5)),
                pids: vec![],
                command: Some(vec!["kitty".into(), "claude".into()]),
                label: Some("notes".into()),
                clear: false,
            }
        );
    }

    #[test]
    fn window_mode_wire_strings() {
        assert_eq!(serde_json::to_value(WindowMode::Fit).unwrap(), "Fit");
        assert_eq!(serde_json::to_value(WindowMode::Fill).unwrap(), "Fill");
    }

    #[test]
    fn event_payload_matches_state_reply() {
        let response = serde_json::to_value(Response::State(Box::new(sample_state()))).unwrap();
        let event = serde_json::to_value(Event::State(sample_state())).unwrap();
        assert_eq!(response.get("State"), event.get("State"));
        assert!(response.get("State").is_some());
    }

    #[test]
    fn state_reply_without_new_fields_parses() {
        let old = r#"{"Ok":{"State":{"camera":[0.0,0.0],"zoom":1.0,"windows":[
            {"id":1,"app_id":"foo","title":"","position":[0,0],"size":[1,1],
             "is_focused":false,"is_widget":false}]}}}"#;
        let reply: Reply = serde_json::from_str(old).unwrap();
        let Ok(Response::State(info)) = reply else {
            panic!("expected a State reply");
        };
        assert!(info.layout.is_empty());
        assert!(info.outputs.is_empty());
        assert_eq!(info.windows.len(), 1);
        assert_eq!(info.windows[0].mode, WindowMode::Normal);
    }

    #[test]
    fn bindings_reply_without_gesture_and_touch_lists_parses() {
        let old = r#"{"Ok":{"Bindings":{"mod_key":"super","keys":[],"taps":[],"mouse":[]}}}"#;
        let reply: Reply = serde_json::from_str(old).unwrap();
        let Ok(Response::Bindings(info)) = reply else {
            panic!("expected a Bindings reply");
        };
        assert!(info.gestures.is_empty());
        assert!(info.touch.is_empty());
    }

    #[test]
    fn socket_path_uses_wayland_display() {
        assert_eq!(
            socket_path_in(Path::new("/run/user/1000"), "wayland-1"),
            PathBuf::from("/run/user/1000/asciiwm/ipc-wayland-1.sock")
        );
    }
}
