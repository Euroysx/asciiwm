use smithay::output::{Mode, Output, PhysicalProperties, Scale, Subpixel};
use smithay::reexports::wayland_server::backend::GlobalId;
use smithay::utils::{Size, Transform};

use crate::state::AsciiWm;

pub fn add_output(state: &mut AsciiWm, n: u8, size: (u16, u16)) -> (Output, GlobalId) {
    add_output_with_saved(state, n, size, &std::collections::HashMap::new())
}

pub fn add_output_with_saved(
    state: &mut AsciiWm,
    n: u8,
    size: (u16, u16),
    saved: &std::collections::HashMap<String, (crate::state::CameraSeed, f64)>,
) -> (Output, GlobalId) {
    add_output_full(state, n, size, saved, None, None)
}

pub fn add_output_scaled(
    state: &mut AsciiWm,
    n: u8,
    size: (u16, u16),
    scale: f64,
) -> (Output, GlobalId) {
    add_output_full(
        state,
        n,
        size,
        &std::collections::HashMap::new(),
        Some(Scale::Fractional(scale)),
        None,
    )
}

pub fn add_output_sized(
    state: &mut AsciiWm,
    n: u8,
    size: (u16, u16),
    size_mm: (i32, i32),
) -> (Output, GlobalId) {
    add_output_full(
        state,
        n,
        size,
        &std::collections::HashMap::new(),
        None,
        Some(size_mm),
    )
}

fn add_output_full(
    state: &mut AsciiWm,
    n: u8,
    size: (u16, u16),
    saved: &std::collections::HashMap<String, (crate::state::CameraSeed, f64)>,
    scale: Option<Scale>,
    size_mm: Option<(i32, i32)>,
) -> (Output, GlobalId) {
    let output = Output::new(
        format!("HEADLESS-{n}"),
        PhysicalProperties {
            size: size_mm.unwrap_or((0, 0)).into(),
            subpixel: Subpixel::Unknown,
            make: "asciiwm".to_string(),
            model: "headless".to_string(),
            serial_number: n.to_string(),
        },
    );

    let mode = Mode {
        size: Size::from((i32::from(size.0), i32::from(size.1))),
        refresh: 60_000,
    };
    let scale =
        scale.or_else(|| size_mm.map(|_| Scale::Fractional(state.connect_scale(&output, mode))));
    output.change_current_state(Some(mode), Some(Transform::Normal), scale, None);
    output.set_preferred(mode);
    let global = output.create_global::<AsciiWm>(&state.display_handle);
    state.output_globals.insert(output.name(), global.clone());

    state.output_connected(&output, saved);

    (output, global)
}
