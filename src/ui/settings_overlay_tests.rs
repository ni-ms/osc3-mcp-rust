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
