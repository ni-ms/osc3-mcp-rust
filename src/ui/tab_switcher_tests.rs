use super::*;

#[test]
fn tab_bar_marks_one_active_tab_and_builds_its_content() {
    let mut cx = Context::new();
    TabSwitcher::build(
        &mut cx,
        vec![
            TabDefinition::new("osc", "Oscillator"),
            TabDefinition::new("ai", "AI"),
        ],
        |_, id, index| {
            assert_eq!((id, index), ("osc", 0));
        },
    );
    let cx = EventContext::new(&mut cx);
    assert_eq!(cx.get_entities_by_class("tab").len(), 2);
    assert_eq!(cx.get_entities_by_class("active").len(), 1);
}
