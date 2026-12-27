use std::path::Path;

use image::{Rgba, RgbaImage};
use smithay::utils::{Physical, Scale, Size};

use super::real::{TempDir, ipc_request};
use super::{Fixture, PositionOfI32, gl, map_window_shm};
use crate::ipc::protocol::{Request, Response, ScreenshotTarget, WindowSelector};

const RING_RGB: [u8; 3] = [0x57, 0x52, 0x79];
const CONTENT_BGRA: [u8; 4] = [0, 0, 255, 255];
const CONTENT_RGB: [u8; 3] = [0xFF, 0x00, 0x00];

fn config_toml(shadow: bool) -> String {
    format!(
        "[background]\n\
         type = \"none\"\n\
         \n\
         [decorations]\n\
         default_mode = \"client\"\n\
         border_width = 2\n\
         border_color = \"#575279\"\n\
         border_color_focused = \"#575279\"\n\
         corner_radius = 0\n\
         shadow = {shadow}\n"
    )
}

const ODD_LOGICAL: (u16, u16) = (1693, 1053);
const ODD_TEXELS: (i32, i32) = (2540, 1580);
const ODD_RING_PX: usize = 3;
const ODD_CONTENT_W: usize = 2539;
const ODD_CONTENT_H: usize = 1579;

fn map_odd_window(f: &mut Fixture, client: super::client::ClientId) {
    let pixels = solid_bgra(ODD_TEXELS.0, ODD_TEXELS.1, CONTENT_BGRA, true);
    map_window_shm(f, client, "pixels", ODD_LOGICAL, ODD_TEXELS, &pixels);
}

pub(super) fn solid_bgra(w: i32, h: i32, color: [u8; 4], blank_last_col_row: bool) -> Vec<u8> {
    let mut buf = vec![0u8; (w * h * 4) as usize];
    for y in 0..h {
        for x in 0..w {
            if blank_last_col_row && (x == w - 1 || y == h - 1) {
                continue;
            }
            let i = ((y * w + x) * 4) as usize;
            buf[i..i + 4].copy_from_slice(&color);
        }
    }
    buf
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Px {
    Clear,
    Shadow,
    Ring,
    Content,
    Other,
}

fn premultiplied(p: Rgba<u8>, rgb: [u8; 3]) -> bool {
    let a = f32::from(p[3]);
    (0..3).all(|i| (f32::from(p[i]) - a * f32::from(rgb[i]) / 255.0).abs() <= 2.0)
}

fn classify(p: Rgba<u8>) -> Px {
    if p[3] == 0 {
        Px::Clear
    } else if p[0] == 0 && p[1] == 0 && p[2] == 0 {
        Px::Shadow
    } else if premultiplied(p, RING_RGB) {
        Px::Ring
    } else if premultiplied(p, CONTENT_RGB) {
        Px::Content
    } else {
        Px::Other
    }
}

fn runs_of(line: &[Px], want: Px) -> Vec<(usize, usize)> {
    let mut runs = Vec::new();
    let mut start = None;
    for (i, px) in line.iter().enumerate() {
        match (*px == want, start) {
            (true, None) => start = Some(i),
            (false, Some(s)) => {
                runs.push((s, i - 1));
                start = None;
            }
            _ => {}
        }
    }
    if let Some(s) = start {
        runs.push((s, line.len() - 1));
    }
    runs
}

fn row(img: &RgbaImage, y: u32) -> Vec<Rgba<u8>> {
    (0..img.width()).map(|x| *img.get_pixel(x, y)).collect()
}

fn column(img: &RgbaImage, x: u32) -> Vec<Rgba<u8>> {
    (0..img.height()).map(|y| *img.get_pixel(x, y)).collect()
}

fn assert_ring_hugs_content(line: &[Rgba<u8>], ring_px: usize, content_px: usize, axis: &str) {
    let classes: Vec<Px> = line.iter().map(|p| classify(*p)).collect();

    if let Some(i) = classes
        .iter()
        .position(|c| !matches!(c, Px::Clear | Px::Ring | Px::Content))
    {
        panic!(
            "{axis}: pixel {i} is neither clear, ring, nor content: {:?}",
            line[i]
        );
    }

    let rings = runs_of(&classes, Px::Ring);
    assert_eq!(rings.len(), 2, "{axis}: ring runs are {rings:?}");
    for (start, end) in &rings {
        assert_eq!(end - start + 1, ring_px, "{axis}: ring run {start}..={end}");
        for (i, px) in line.iter().enumerate().take(*end + 1).skip(*start) {
            assert_eq!(
                px[3], 255,
                "{axis}: ring pixel {i} is only partly covered: {px:?}"
            );
        }
    }

    let content = runs_of(&classes, Px::Content);
    assert_eq!(content.len(), 1, "{axis}: content runs are {content:?}");
    let (start, end) = content[0];
    assert_eq!(end - start + 1, content_px, "{axis}: content run");
    assert_eq!(
        start,
        rings[0].1 + 1,
        "{axis}: background shows between the ring and the content"
    );
    assert_eq!(
        rings[1].0,
        end + 1,
        "{axis}: background shows between the content and the ring"
    );
}

fn only_window_id(f: &mut Fixture, ipc: &Path) -> u64 {
    let reply = ipc_request(f, ipc, &Request::State);
    let Ok(Response::State(info)) = reply else {
        panic!("expected a State reply, got {reply:?}");
    };
    assert_eq!(info.windows.len(), 1, "one window is mapped");
    info.windows[0].id
}

fn capture_window(
    f: &mut Fixture,
    ipc: &Path,
    dir: &Path,
    name: &str,
    id: u64,
    scale: f64,
) -> RgbaImage {
    let path = dir.join(name);
    let reply = ipc_request(
        f,
        ipc,
        &Request::Screenshot {
            target: ScreenshotTarget::Window {
                window: Some(WindowSelector::Id(id)),
            },
            scale,
            path: path.to_string_lossy().into_owned(),
        },
    );
    let Ok(Response::Screenshot { width, height, .. }) = reply else {
        panic!("expected a Screenshot reply, got {reply:?}");
    };
    let img = image::open(&path)
        .expect("open the written capture")
        .to_rgba8();
    assert_eq!(
        (img.width(), img.height()),
        (width, height),
        "the reply's dimensions describe the PNG"
    );
    img
}

#[test]
#[ignore = "needs Mesa surfaceless EGL; run with --include-ignored"]
fn ci_has_a_surfaceless_renderer_for_the_pixel_tests() {
    if std::env::var("CI").as_deref() != Ok("true") {
        return;
    }
    let _gl = gl::lock();
    assert!(
        gl::surfaceless_renderer("ci guard").is_some(),
        "no surfaceless EGL renderer on CI: every pixel test would be skipped"
    );
}

#[test]
#[ignore = "needs Mesa surfaceless EGL; run with --include-ignored"]
fn odd_window_at_fractional_capture_scale_has_no_gap_before_the_ring() {
    let _gl = gl::lock();
    let Some(renderer) = gl::surfaceless_renderer("odd window") else {
        return;
    };

    let temp = TempDir::new();
    let mut f = Fixture::with_config(super::config(&config_toml(false)));
    f.add_output(1, (2560, 1600));
    gl::install(&mut f, renderer);
    let ipc = f.start_ipc(temp.path());

    let client = f.add_client();
    map_odd_window(&mut f, client);
    let id = only_window_id(&mut f, &ipc);

    let img = capture_window(&mut f, &ipc, temp.path(), "odd-1.5.png", id, 1.5);
    assert_eq!((img.width(), img.height()), (2546, 1586));

    assert_ring_hugs_content(
        &row(&img, img.height() / 2),
        ODD_RING_PX,
        ODD_CONTENT_W,
        "middle row at 1.5x",
    );
    assert_ring_hugs_content(
        &column(&img, img.width() / 2),
        ODD_RING_PX,
        ODD_CONTENT_H,
        "middle column at 1.5x",
    );

    for y in 0..img.height() {
        for x in 0..img.width() {
            let edge = x == img.width() - 1 || y == img.height() - 1;
            let clear = img.get_pixel(x, y)[3] == 0;
            assert_eq!(clear, edge, "pixel ({x}, {y}) is {:?}", img.get_pixel(x, y));
        }
    }

    let img = capture_window(&mut f, &ipc, temp.path(), "odd-1.0.png", id, 1.0);
    assert_eq!((img.width(), img.height()), (1697, 1057));
    assert_ring_hugs_content(&row(&img, img.height() / 2), 2, 1693, "middle row at 1x");
    assert_ring_hugs_content(
        &column(&img, img.width() / 2),
        2,
        1053,
        "middle column at 1x",
    );

    gl::uninstall(&mut f);
}

#[test]
#[ignore = "needs Mesa surfaceless EGL; run with --include-ignored"]
fn square_ring_at_radius_zero_and_the_shadow_stays_outside() {
    let _gl = gl::lock();
    let Some(renderer) = gl::surfaceless_renderer("square ring") else {
        return;
    };

    let temp = TempDir::new();
    let mut f = Fixture::with_config(super::config(&config_toml(true)));
    f.add_output(1, (2560, 1600));
    gl::install(&mut f, renderer);
    let ipc = f.start_ipc(temp.path());

    let pixels = solid_bgra(504, 304, CONTENT_BGRA, false);
    let client = f.add_client();
    let _surface = map_window_shm(&mut f, client, "pixels", (504, 304), (504, 304), &pixels);
    let id = only_window_id(&mut f, &ipc);

    for (scale, file) in [(1.0, "square-1.0.png"), (1.5, "square-1.5.png")] {
        let img = capture_window(&mut f, &ipc, temp.path(), file, id, scale);
        let mid_row: Vec<Px> = row(&img, img.height() / 2)
            .iter()
            .map(|p| classify(*p))
            .collect();
        let mid_col: Vec<Px> = column(&img, img.width() / 2)
            .iter()
            .map(|p| classify(*p))
            .collect();
        let horizontal = runs_of(&mid_row, Px::Ring);
        let vertical = runs_of(&mid_col, Px::Ring);
        assert_eq!(horizontal.len(), 2, "{scale}x: ring runs across the row");
        assert_eq!(vertical.len(), 2, "{scale}x: ring runs down the column");
        let (left, right) = (horizontal[0].0 as u32, horizontal[1].1 as u32);
        let (top, bottom) = (vertical[0].0 as u32, vertical[1].1 as u32);

        for (x, y) in [(left, top), (right, bottom)] {
            let p = *img.get_pixel(x, y);
            assert_eq!(
                classify(p),
                Px::Ring,
                "{scale}x: corner ({x}, {y}) is {p:?}"
            );
            assert_eq!(p[3], 255, "{scale}x: corner ({x}, {y}) is {p:?}");
        }

        let diagonal = img.get_pixel(left - 1, top - 1)[3];
        let beside = img.get_pixel(left - 1, top + 1)[3];
        assert!(
            diagonal <= beside,
            "{scale}x: shadow bulges at the corner ({diagonal} > {beside})"
        );
        assert!(beside > 0, "{scale}x: no shadow outside the ring at all");
    }

    let reply = ipc_request(
        &mut f,
        &ipc,
        &Request::Opacity {
            window: Some(WindowSelector::Id(id)),
            value: Some(0.5),
        },
    );
    assert_eq!(reply, Ok(Response::Opacity(0.5)), "the opacity round-trips");

    let img = capture_window(&mut f, &ipc, temp.path(), "square-half.png", id, 1.0);
    let centre = *img.get_pixel(img.width() / 2, img.height() / 2);
    assert!(
        centre[0].abs_diff(128) <= 2
            && centre[1] == 0
            && centre[2] == 0
            && centre[3].abs_diff(128) <= 2,
        "the window centre at opacity 0.5 is {centre:?}"
    );

    gl::uninstall(&mut f);
}

#[test]
#[ignore = "needs Mesa surfaceless EGL; run with --include-ignored"]
fn live_frame_agrees_with_the_capture_at_fractional_output_scale() {
    let _gl = gl::lock();
    let Some(renderer) = gl::surfaceless_renderer("live frame") else {
        return;
    };

    let mut f = Fixture::with_config(super::config(&config_toml(false)));
    let output = f.add_output_scaled(1, (2560, 1600), 1.5);
    gl::install(&mut f, renderer);

    let client = f.add_client();
    map_odd_window(&mut f, client);
    super::tick_until_settled(&mut f);

    let mut backend = f
        .state()
        .backend
        .take()
        .expect("the fixture has a renderer");
    let bytes = {
        let renderer = backend.renderer();
        let elements = crate::render::compose_frame(f.state(), renderer, &output, Vec::new());
        let refs: Vec<&crate::render::OutputRenderElements> = elements.iter().collect();
        crate::render::render_elements_to_rgba(
            renderer,
            Size::<i32, Physical>::from((2560, 1600)),
            Scale::from(1.5),
            &refs,
        )
    };
    f.state().backend = Some(backend);
    let img = RgbaImage::from_raw(2560, 1600, bytes.expect("render the live frame"))
        .expect("the frame fills the buffer");

    let (mut x0, mut y0, mut x1, mut y1) = (u32::MAX, u32::MAX, 0, 0);
    for y in 0..img.height() {
        for x in 0..img.width() {
            if classify(*img.get_pixel(x, y)) == Px::Content {
                x0 = x0.min(x);
                y0 = y0.min(y);
                x1 = x1.max(x);
                y1 = y1.max(y);
            }
        }
    }
    assert!(x0 < x1 && y0 < y1, "the live frame drew no window content");

    assert_ring_hugs_content(
        &row(&img, (y0 + y1) / 2),
        ODD_RING_PX,
        ODD_CONTENT_W,
        "live middle row",
    );
    assert_ring_hugs_content(
        &column(&img, (x0 + x1) / 2),
        ODD_RING_PX,
        ODD_CONTENT_H,
        "live middle column",
    );

    let output_name = output.name();
    f.state().render.remove_output(&output_name);
    gl::uninstall(&mut f);
}

fn map_shadowed_window(f: &mut Fixture) -> smithay::utils::Rectangle<i32, smithay::utils::Logical> {
    let pixels = solid_bgra(304, 204, CONTENT_BGRA, false);
    let client = f.add_client();
    map_window_shm(f, client, "pixels", (304, 204), (304, 204), &pixels);
    super::tick_until_settled(f);
    let window = super::window_by_app_id(f, "pixels").expect("the window mapped");
    let loc = f
        .state()
        .stage
        .position_of_i32(&window)
        .expect("on the stage");
    let mut frame = smithay::utils::Rectangle::new(loc, window.geometry().size);
    frame.loc -= (2, 2).into();
    frame.size += (4, 4).into();
    frame
}

fn max_alpha(line: &[Rgba<u8>], n: usize) -> u8 {
    line.iter().take(n).map(|p| p[3]).max().unwrap_or(0)
}

#[test]
#[ignore = "needs Mesa surfaceless EGL; run with --include-ignored"]
fn a_client_side_window_just_off_screen_still_casts_its_shadow_in() {
    let _gl = gl::lock();
    let Some(renderer) = gl::surfaceless_renderer("shadow past the left edge") else {
        return;
    };

    let mut f = Fixture::with_config(super::config(&config_toml(true)));
    let output = f.add_output(1, (800, 600));
    gl::install(&mut f, renderer);
    let frame = map_shadowed_window(&mut f);

    {
        let mut os = crate::state::output_state(&output);
        os.camera = smithay::utils::Point::from((
            f64::from(frame.loc.x + frame.size.w + 3),
            f64::from(frame.loc.y - 100),
        ));
    }
    let mut backend = f
        .state()
        .backend
        .take()
        .expect("the fixture has a renderer");
    let bytes = {
        let renderer = backend.renderer();
        let elements = crate::render::compose_frame(f.state(), renderer, &output, Vec::new());
        let refs: Vec<&crate::render::OutputRenderElements> = elements.iter().collect();
        crate::render::render_elements_to_rgba(
            renderer,
            Size::<i32, Physical>::from((800, 600)),
            Scale::from(1.0),
            &refs,
        )
    };
    f.state().backend = Some(backend);
    let img = RgbaImage::from_raw(800, 600, bytes.expect("render the frame")).unwrap();

    let mid = (100 + frame.size.h / 2) as u32;
    assert!(
        max_alpha(&row(&img, mid), 8) > 0,
        "the shadow shows along the left edge"
    );

    f.state().render.remove_output(&output.name());
    gl::uninstall(&mut f);
}

#[test]
#[ignore = "needs Mesa surfaceless EGL; run with --include-ignored"]
fn a_frame_renders_a_server_decorated_window_wider_than_any_buffer() {
    let _gl = gl::lock();
    let Some(renderer) = gl::surfaceless_renderer("huge window") else {
        return;
    };

    let mut f = Fixture::with_config(super::config(
        "[[window_rules]]\napp_id = \"huge\"\ndecoration = \"server\"\n",
    ));
    let output = f.add_output_scaled(1, (2560, 1600), 2.0);
    gl::install(&mut f, renderer);

    let client = f.add_client();
    let window = f.client(client).create_window();
    let surface = window.surface.clone();
    window.set_app_id("huge");
    window.commit();
    f.roundtrip(client);
    let window = f.client(client).window(&surface);
    window.viewport.set_destination(30_000_000, 300);
    window.attach_new_buffer();
    window.ack_last_and_commit();
    f.double_roundtrip(client);
    super::tick_until_settled(&mut f);

    let mut backend = f
        .state()
        .backend
        .take()
        .expect("the fixture has a renderer");
    let bytes = {
        let renderer = backend.renderer();
        let elements = crate::render::compose_frame(f.state(), renderer, &output, Vec::new());
        let refs: Vec<&crate::render::OutputRenderElements> = elements.iter().collect();
        crate::render::render_elements_to_rgba(
            renderer,
            Size::<i32, Physical>::from((2560, 1600)),
            Scale::from(2.0),
            &refs,
        )
    };
    f.state().backend = Some(backend);
    assert!(bytes.is_ok(), "the frame rendered");

    let output_name = output.name();
    f.state().render.remove_output(&output_name);
    gl::uninstall(&mut f);
}

#[test]
#[ignore = "needs Mesa surfaceless EGL; run with --include-ignored"]
fn a_canvas_capture_beside_a_client_side_window_includes_its_shadow() {
    let _gl = gl::lock();
    let Some(renderer) = gl::surfaceless_renderer("shadow into a capture") else {
        return;
    };

    let temp = TempDir::new();
    let mut f = Fixture::with_config(super::config(&config_toml(true)));
    f.add_output(1, (800, 600));
    gl::install(&mut f, renderer);
    let frame = map_shadowed_window(&mut f);

    let region = asciiwm::canvas::CanvasRect::new(
        (frame.loc.x + frame.size.w + 3, frame.loc.y).into(),
        (40, frame.size.h).into(),
    );
    let path = temp.path().join("beside.png");
    let mut backend = f
        .state()
        .backend
        .take()
        .expect("the fixture has a renderer");
    let captured = crate::render::capture_region_to_png(
        f.state(),
        backend.renderer(),
        region,
        1.0,
        false,
        None,
        &path,
    );
    f.state().backend = Some(backend);
    captured.expect("capture the region");
    let img = image::open(&path).expect("open the capture").to_rgba8();

    assert!(
        max_alpha(&row(&img, img.height() / 2), 8) > 0,
        "the shadow shows along the capture's left edge"
    );

    gl::uninstall(&mut f);
}
