use std::ffi::OsStr;
use std::os::unix::fs::MetadataExt;
use std::path::{Path, PathBuf};
use std::time::SystemTime;

use inotify::{Event, EventMask, Inotify, WatchMask, Watches};

use super::output::log_auto_scale;
use super::{AsciiWm, ErrorSource, output_state};

impl AsciiWm {
    pub fn watch_config(&mut self, path: PathBuf) {
        use smithay::reexports::calloop::{Interest, Mode, PostAction, generic::Generic};
        use std::os::fd::AsFd;

        let path = std::path::absolute(&path).unwrap_or(path);
        let mut inotify = match Inotify::init() {
            Ok(inotify) => inotify,
            Err(e) => {
                tracing::warn!("Config hot-reload disabled: inotify init failed: {e}");
                return;
            }
        };
        let mut stamp = config_stamp(&path);
        let mut target = match arm_config_watches(&mut inotify.watches(), &path) {
            Ok(target) => target,
            Err(e) => {
                tracing::warn!("Config hot-reload disabled: {e}");
                return;
            }
        };
        let watch_fd = match inotify.as_fd().try_clone_to_owned() {
            Ok(fd) => fd,
            Err(e) => {
                tracing::warn!("Config hot-reload disabled: fd clone failed: {e}");
                return;
            }
        };
        let source = Generic::new(watch_fd, Interest::READ, Mode::Level);
        let registered = self
            .loop_handle
            .insert_source(source, move |_, _, data: &mut AsciiWm| {
                let mut buffer = [0u8; 1024];
                let counts = match inotify.read_events(&mut buffer) {
                    Ok(mut events) => events.any(|e| event_counts(&e, &path, target.as_deref())),
                    Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => false,
                    Err(e) => {
                        tracing::warn!("inotify read error: {e}");
                        false
                    }
                };
                if counts {
                    match arm_config_watches(&mut inotify.watches(), &path) {
                        Ok(armed) => target = armed,
                        Err(e) => tracing::warn!("Config hot-reload: {e}"),
                    }
                    let now = config_stamp(&path);
                    if now.is_some() && now != stamp {
                        stamp = now;
                        data.reload_config_from(&path);
                    }
                }
                Ok(PostAction::Continue)
            });
        if let Err(e) = registered {
            tracing::warn!("Config hot-reload disabled: {e}");
        }
    }

    pub fn reload_config(&mut self) {
        self.reload_config_from(&asciiwm::config::config_path());
    }

    pub fn reload_config_from(&mut self, config_path: &Path) {
        let contents = match std::fs::read_to_string(config_path) {
            Ok(c) => c,
            Err(e) => {
                tracing::error!(
                    "Config reload: failed to read {}: {e}",
                    config_path.display()
                );
                self.set_error(
                    ErrorSource::Config,
                    format!("config: failed to read {}: {e}", config_path.display()),
                );
                return;
            }
        };
        self.reload_config_from_contents(&contents);
    }

    pub fn reload_config_from_contents(&mut self, contents: &str) {
        let (mut new_config, config_errors) =
            match asciiwm::config::Config::from_toml_collect_for(contents, self.nested) {
                Ok((c, errs)) => (c, errs),
                Err(e) => {
                    tracing::error!("Config reload: parse error: {e}");
                    self.set_error(ErrorSource::Config, format!("config error: {e}"));
                    return;
                }
            };

        let adopted = self
            .system_keyboard
            .as_ref()
            .and_then(|system| new_config.use_system_keyboard(system));
        let from_system = adopted.is_some();
        self.clear_error(ErrorSource::Keyboard);
        if adopted.is_some_and(|adopted| adopted.unswitched) {
            self.set_error(
                ErrorSource::Keyboard,
                super::errors::UNSWITCHED_LAYOUTS_ERROR,
            );
        }
        if new_config.keyboard_layout != self.config.keyboard_layout {
            let keyboard = self.seat.get_keyboard().unwrap();
            let num_lock = keyboard.modifier_state().num_lock;
            let applied = super::init::xkb_config(&new_config.keyboard_layout)
                .and_then(|xkb| keyboard.set_xkb_config(self, xkb));
            if let Err(err) = applied {
                tracing::warn!("Config reload: error updating keyboard layout: {err:?}");
                let message = if from_system {
                    super::errors::system_layout_error(&self.config.keyboard_layout.layout)
                } else {
                    "keyboard: invalid layout config — keeping previous".to_string()
                };
                self.set_error(ErrorSource::Keyboard, message);
                new_config.keep_keyboard_of(&self.config, self.system_keyboard.as_ref());
            } else {
                tracing::info!("Config reload: keyboard layout updated");
                asciiwm::protocols::virtual_keyboard::seat_keymap_changed(self, &keyboard);
                let mut mods = keyboard.modifier_state();
                if mods.num_lock != num_lock {
                    mods.num_lock = num_lock;
                    keyboard.set_modifier_state(mods);
                }
                let seat = self.seat.clone();
                asciiwm::protocols::virtual_keyboard::restore_seat_keymap(self, &seat);
                keyboard.advertise_modifier_state(self);
            }
        }
        if new_config.autostart != self.config.autostart {
            tracing::info!("Config reload: autostart changes only apply at startup");
        }

        if new_config.repeat_rate != self.config.repeat_rate
            || new_config.repeat_delay != self.config.repeat_delay
        {
            let keyboard = self.seat.get_keyboard().unwrap();
            keyboard.change_repeat_info(new_config.repeat_rate, new_config.repeat_delay);
        }

        if new_config.drift != self.config.drift {
            for output in self.space.outputs() {
                output_state(output).momentum.drift = new_config.drift;
            }
        }

        self.render.background_shader = None;
        self.render.background_shader_period = None;
        self.render.background_is_animated = false;
        self.render.background_uses_camera = false;
        self.render.background_uses_zoom = false;
        self.render.background_uses_velocity = false;
        self.render.background_uses_canvas = false;
        self.render.cached_bg.clear();
        self.render.shared_blur.clear();
        self.render.blur_cache.clear();
        self.render.blur_scratch.clear();
        self.render.tile_shader = None;
        self.render.tile_mirror_shader = None;
        self.render.wallpaper_shader = None;
        self.render.chunk_bg_shader = None;
        self.render.cached_tile_chunks.clear();
        self.render.cached_shader_chunks.clear();

        self.render.border_cache.clear();
        self.render.shadow_cache.clear();
        self.render.cached_outlines.clear();
        self.render.canvas_edge_ids = None;

        let theme_changed = new_config.cursor_theme != self.config.cursor_theme;
        let size_changed = new_config.cursor_size != self.config.cursor_size;
        if theme_changed || size_changed {
            let theme_ok = if theme_changed {
                if let Some(ref theme_name) = new_config.cursor_theme {
                    let theme = xcursor::CursorTheme::load(theme_name);
                    if theme.load_icon("default").is_some() {
                        true
                    } else {
                        tracing::warn!(
                            "Cursor theme '{theme_name}' not found, keeping current theme"
                        );
                        new_config.cursor_theme = self.config.cursor_theme.clone();
                        match &self.config.cursor_theme {
                            Some(t) => {
                                new_config
                                    .child_env
                                    .insert("XCURSOR_THEME".into(), t.clone());
                            }
                            None => {
                                new_config.child_env.remove("XCURSOR_THEME");
                            }
                        }
                        false
                    }
                } else {
                    true
                }
            } else {
                false
            };

            if theme_ok || size_changed {
                self.cursor.cursor_buffers.clear();
            }
        }

        let devices_need_config = new_config.trackpad != self.config.trackpad
            || new_config.mouse_device != self.config.mouse_device;

        if new_config.trackpad.send_events != self.config.trackpad.send_events {
            self.trackpad_send_events = None;
        }

        super::layer_session_env(&mut new_config.child_env, &self.session_env);
        if let Some(display) = self.config.child_env.get("DISPLAY").cloned() {
            new_config.child_env.insert("DISPLAY".into(), display);
        }

        let bookmark_ops: Vec<(String, Option<[f64; 2]>)> = {
            let old = &self.config.navigation_bookmarks;
            let new = &new_config.navigation_bookmarks;
            let mut ops = Vec::new();
            for (name, value) in new {
                if old.get(name) != Some(value) {
                    ops.push((name.clone(), Some(*value)));
                }
            }
            for name in old.keys() {
                if !new.contains_key(name) {
                    ops.push((name.clone(), None));
                }
            }
            ops
        };
        if !bookmark_ops.is_empty() {
            for (name, value) in bookmark_ops {
                match value {
                    Some(v) => self.bookmarks.insert(name, v),
                    None => self.bookmarks.remove(&name),
                };
            }
            self.session_store_mark_dirty();
        }

        let cursor_pan_changed = new_config.edge_pan_cursor != self.config.edge_pan_cursor;

        self.widest_border = self.widest_border.max(new_config.widest_border());
        self.config = new_config;

        if cursor_pan_changed {
            self.set_cursor_edge_pan(self.config.edge_pan_cursor);
        }

        let kde_mode = asciiwm::window_ext::decoration_mode_to_kde_manager(
            &self.config.decorations.default_mode,
        );
        self.kde_decoration_state.set_default_mode(kde_mode);

        if devices_need_config {
            let devices = self.input_devices.clone();
            for mut device in devices {
                self.configure_libinput_device(&mut device);
            }
            tracing::info!("Config reload: input settings applied to all devices");
        }

        for deco in self.decorations.values_mut() {
            deco.width = -1;
        }

        for element in self.stage.windows() {
            if let Some(s) = element.suspended() {
                s.chrome.borrow_mut().label_key = None;
            }
        }

        self.apply_output_rules_after_reload();
        self.reset_canvas_boxes();

        if let Some(msg) = super::errors::summarize_config_errors(&config_errors) {
            self.set_error(ErrorSource::Config, msg);
        } else {
            self.clear_error(ErrorSource::Config);
        }
        self.mark_all_dirty();
        tracing::info!("Config reloaded");
    }

    fn apply_output_rules_after_reload(&mut self) {
        use asciiwm::config::{OutputMode as ConfigOutputMode, OutputPosition};
        use smithay::utils::Transform;

        let mut outputs: Vec<smithay::output::Output> = self.space.outputs().cloned().collect();
        let mut off: Vec<_> = self
            .disabled_outputs
            .values()
            .filter(|o| !outputs.contains(o))
            .cloned()
            .collect();
        off.sort_by_key(|o| o.name());
        outputs.extend(off);
        let mut auto_x: i32 = 0;
        for output in outputs {
            let name = output.name();
            let cfg = self.config.output_config(&name);

            let backend_owned = crate::state::output_state(&output).backend_owned_mode;
            if backend_owned
                && cfg.is_some_and(|c| {
                    c.scale.is_some()
                        || c.transform.is_some()
                        || c.mode != ConfigOutputMode::default()
                })
            {
                tracing::info!(
                    "output {name}: ignoring mode/scale/transform from [[outputs]] — \
                     the backend owns them for this output"
                );
            }

            let want_mode = cfg.map(|c| &c.mode).cloned().unwrap_or_default();
            if !backend_owned && let Some(current) = output.current_mode() {
                let (cur_w, cur_h) = (current.size.w, current.size.h);
                let cur_hz_milli = current.refresh;
                let intent = match &want_mode {
                    ConfigOutputMode::Size(w, h) if (cur_w, cur_h) != (*w, *h) => {
                        Some(crate::state::ModeIntent::Custom {
                            w: *w,
                            h: *h,
                            refresh_mhz: cur_hz_milli,
                        })
                    }
                    ConfigOutputMode::SizeRefresh(w, h, hz)
                        if (cur_w, cur_h) != (*w, *h) || cur_hz_milli != *hz as i32 * 1000 =>
                    {
                        Some(crate::state::ModeIntent::Custom {
                            w: *w,
                            h: *h,
                            refresh_mhz: *hz as i32 * 1000,
                        })
                    }
                    ConfigOutputMode::Preferred | ConfigOutputMode::Max => Some(match &want_mode {
                        ConfigOutputMode::Max => crate::state::ModeIntent::Max,
                        _ => crate::state::ModeIntent::Preferred,
                    }),
                    _ => None,
                };
                if let Some(intent) = intent {
                    self.pending_mode_changes.insert(name.clone(), intent);
                }
            }

            let (want_scale, automatic) = self.wanted_scale(&output, output.current_mode());
            let cur_scale = output.current_scale().fractional_scale();
            let new_scale = if !backend_owned && (cur_scale - want_scale).abs() > f64::EPSILON {
                if automatic && let Some(mode) = output.current_mode() {
                    log_auto_scale(&output, mode, want_scale);
                }
                Some(smithay::output::Scale::Fractional(want_scale))
            } else {
                None
            };

            let want_transform = cfg.and_then(|c| c.transform).unwrap_or(Transform::Normal);
            let new_transform = if !backend_owned && output.current_transform() != want_transform {
                Some(want_transform)
            } else {
                None
            };

            let want_position: smithay::utils::Point<i32, smithay::utils::Logical> =
                match cfg.map(|c| &c.position) {
                    Some(OutputPosition::Fixed(x, y)) => (*x, *y).into(),
                    _ => (auto_x, 0).into(),
                };
            let cur_position = crate::state::output_state(&output).layout_position;
            let new_position = if cur_position != want_position {
                let mut os = crate::state::output_state(&output);
                os.layout_position = want_position;
                Some(want_position)
            } else {
                None
            };

            if new_scale.is_some() || new_transform.is_some() || new_position.is_some() {
                output.change_current_state(None, new_transform, new_scale, new_position);
                self.output_geometry_changed(&output);
            }

            auto_x += crate::state::output_logical_size(&output).w;
        }
        self.update_scale_gap_error();
    }
}

fn arm_config_watches(watches: &mut Watches, path: &Path) -> Result<Option<PathBuf>, String> {
    let mut armed = None;
    while let Some(dir) = path.ancestors().skip(1).find(|dir| dir.is_dir())
        && armed != Some(dir)
    {
        let mask = WatchMask::CREATE
            | WatchMask::CLOSE_WRITE
            | WatchMask::MOVED_TO
            | WatchMask::MOVE_SELF
            | WatchMask::MASK_ADD;
        watches
            .add(dir, mask)
            .map_err(|e| format!("cannot watch {dir:?}: {e}"))?;
        armed = Some(dir);
    }
    if armed.is_none() {
        return Err("config path has no parent directory".into());
    }
    let target = std::fs::canonicalize(path).ok();
    if let Some(dir) = target.as_deref().and_then(Path::parent)
        && let Err(e) = watches.add(
            dir,
            WatchMask::CLOSE_WRITE | WatchMask::MOVED_TO | WatchMask::MASK_ADD,
        )
    {
        tracing::warn!("Config hot-reload: cannot watch {dir:?}, edits there are missed: {e}");
    }
    Ok(target)
}

fn event_counts(event: &Event<&OsStr>, path: &Path, target: Option<&Path>) -> bool {
    let Some(name) = event.name else {
        return true;
    };
    let file = [Some(path), target]
        .into_iter()
        .flatten()
        .find(|file| file.file_name() == Some(name));
    if event.mask.contains(EventMask::CREATE)
        && file.is_some_and(|file| {
            std::fs::symlink_metadata(file).is_ok_and(|m| m.is_file() && m.nlink() == 1)
        })
    {
        return false;
    }
    if event.mask.contains(EventMask::CLOSE_WRITE) && name.as_encoded_bytes().starts_with(b"#") {
        return true;
    }
    file.is_some() || path.components().any(|c| c.as_os_str() == name)
}

fn config_stamp(path: &Path) -> Option<(u64, u64, SystemTime, u64)> {
    let meta = std::fs::metadata(path).ok()?;
    Some((meta.dev(), meta.ino(), meta.modified().ok()?, meta.len()))
}
