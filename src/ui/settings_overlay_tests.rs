use super::*;

#[test]
fn settings_backdrop_and_done_button_appear_only_while_open() {
    for open in [false, true] {
        let mut cx = Context::new();
        let mut state = SettingsState::from_config(AiConfig::default());
        state.is_open = open;
        state.section = SettingsSection::About;
        state.build(&mut cx);
        settings_overlay(&mut cx);
        let cx = EventContext::new(&mut cx);
        for class in ["settings-overlay", "settings-done"] {
            assert_eq!(cx.get_entities_by_class(class).len(), usize::from(open));
        }
    }
}

#[test]
fn settings_stylesheet_parses() {
    let mut cx = Context::new();
    cx.add_stylesheet(SETTINGS_CSS)
        .expect("settings stylesheet is valid CSS");
}

#[test]
fn ai_section_uses_a_scrollable_content_column_for_all_six_providers() {
    let mut cx = Context::new();
    let mut state = SettingsState::from_config(AiConfig::default());
    state.is_open = true;
    state.section = SettingsSection::Ai;
    state.build(&mut cx);
    settings_overlay(&mut cx);
    let cx = EventContext::new(&mut cx);
    assert_eq!(cx.get_entities_by_class("settings-scroll").len(), 1);
    assert_eq!(cx.get_entities_by_class("radio-row").len(), 6);
    assert_eq!(cx.get_entities_by_class("nav-item").len(), 3);
}
