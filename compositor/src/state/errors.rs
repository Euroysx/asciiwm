use super::AsciiWm;

pub fn summarize_config_errors(warnings: &[String]) -> Option<String> {
    let first = warnings.first()?;
    Some(match warnings.len() {
        1 => first.clone(),
        n => format!("{first} (+{} more)", n - 1),
    })
}

pub fn system_layout_error(in_use: &str) -> String {
    format!(
        "keyboard: the system's keyboard layout is not valid, using {in_use}; \
         [input.keyboard] layout in the config replaces it"
    )
}

pub const UNSWITCHED_LAYOUTS_ERROR: &str = "keyboard: the system's layouts have no key to switch them; bind switch-layout in [keybindings] or set layout in [input.keyboard]";

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum ErrorSource {
    Config,
    Background,
    Keyboard,
    Outputs,
}

impl AsciiWm {
    pub fn set_error(&mut self, source: ErrorSource, message: impl Into<String>) {
        let message = message.into();
        if self.errors.get(&source) != Some(&message) {
            self.errors.insert(source, message);
            self.mark_all_dirty();
        }
    }

    pub fn clear_error(&mut self, source: ErrorSource) {
        if self.errors.remove(&source).is_some() {
            self.mark_all_dirty();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::summarize_config_errors;

    #[test]
    fn summarize_empty_is_none() {
        assert_eq!(summarize_config_errors(&[]), None);
    }

    #[test]
    fn summarize_single_is_verbatim() {
        let w = vec!["bad thing".to_string()];
        assert_eq!(summarize_config_errors(&w), Some("bad thing".to_string()));
    }

    #[test]
    fn summarize_multiple_appends_count() {
        let w = ["a", "b", "c"].map(String::from).to_vec();
        assert_eq!(summarize_config_errors(&w), Some("a (+2 more)".to_string()));
    }
}
