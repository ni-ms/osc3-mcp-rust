use vizia_plug::vizia::prelude::*;

pub const TABSWITCHER_THEME: &str = r#"
.tabbar {
  background-color: transparent;
  border-width: 0px;
  padding: 0px;
  alignment: left;
  min-width: 0px;
}
.tabbar-inner { gap: 4px; alignment: left; width: auto; min-width: 0px; }
button.tab {
  background-color: transparent;
  color: #6A7184;
  border-width: 1px;
  border-color: transparent;
  corner-radius: 7px;
  padding-left: 12px;
  padding-right: 12px;
  font-size: 11px;
  font-weight: 600;
  alignment: center;
  min-width: 0px;
}
button.tab .tab-label {
  width: 1s;
  min-width: 0px;
  text-align: center;
  alignment: center;
  overflow: hidden;
  text-wrap: nowrap;
}
button.tab:hover { background-color: #EAECF3; color: #1F2433; }
button.tab.active { background-color: #FFFFFF; color: #4B63D6; border-color: #D4D9E8; }
"#;

#[derive(Clone, Debug, Data, PartialEq)]
pub struct TabDefinition {
    pub id: String,
    pub label: String,
    pub width: Option<f32>,
    pub flex: bool,
}

impl TabDefinition {
    pub fn new(id: impl Into<String>, label: impl Into<String>) -> Self {
        Self {
            id: id.into(),
            label: label.into(),
            width: None,
            flex: false,
        }
    }

    pub fn with_width(mut self, width: f32) -> Self {
        self.width = Some(width);
        self
    }

    pub fn with_flex(mut self) -> Self {
        self.flex = true;
        self
    }
}

#[derive(Lens, Clone, Data)]
pub struct TabSwitcherData {
    pub active_tab_id: String,
    pub tabs: Vec<TabDefinition>,
}

pub enum TabSwitcherEvent {
    SetActiveTab(String),
    #[cfg(test)]
    SetTabs(Vec<TabDefinition>),
}

impl Model for TabSwitcherData {
    fn event(&mut self, _cx: &mut EventContext, event: &mut Event) {
        event.map(|tab_event, _| match tab_event {
            TabSwitcherEvent::SetActiveTab(tab_id) => {
                if self.tabs.iter().any(|t| t.id == *tab_id) {
                    self.active_tab_id = tab_id.clone();
                }
            }
            #[cfg(test)]
            TabSwitcherEvent::SetTabs(tabs) => {
                self.tabs = tabs.clone();
                if !self.tabs.iter().any(|t| t.id == self.active_tab_id)
                    && let Some(first) = self.tabs.first()
                {
                    self.active_tab_id = first.id.clone();
                }
            }
        });
    }
}

impl TabSwitcherData {
    pub fn new(tabs: Vec<TabDefinition>) -> Self {
        let mut active_tab_id = tabs.first().map(|t| t.id.clone()).unwrap_or_default();
        // Debug builds can open on another tab for screenshot checks:
        // TONEMORPH_START_TAB=ai cargo run
        #[cfg(debug_assertions)]
        if let Ok(start) = std::env::var("TONEMORPH_START_TAB") {
            if tabs.iter().any(|t| t.id == start) {
                active_tab_id = start;
            }
        }
        Self {
            active_tab_id,
            tabs,
        }
    }

    pub fn get_active_tab_index(&self) -> usize {
        self.tabs
            .iter()
            .position(|t| t.id == self.active_tab_id)
            .unwrap_or(0)
    }
}

pub struct TabSwitcher;

impl TabSwitcher {
    pub fn build<F>(
        cx: &mut Context,
        tabs: Vec<TabDefinition>,
        content_builder: F,
    ) -> Handle<'_, impl View>
    where
        F: 'static + Fn(&mut Context, &str, usize),
    {
        TabSwitcherData::new(tabs).build(cx);

        VStack::new(cx, |cx| {
            Self::bar(cx);
            Self::content(cx, content_builder);
        })
    }

    pub(super) fn bar(cx: &mut Context) {
        HStack::new(cx, |cx| {
            Binding::new(cx, TabSwitcherData::active_tab_id, |cx, active_lens| {
                let active_id = active_lens.get(cx).clone();
                Binding::new(cx, TabSwitcherData::tabs, move |cx, tabs_lens| {
                    let tabs_vec = tabs_lens.get(cx).clone();

                    HStack::new(cx, |cx| {
                        for tab in tabs_vec.iter() {
                            let is_active = tab.id == active_id;
                            Self::tab_button(cx, tab.clone(), is_active);
                        }
                    })
                    .class("tabbar-inner");
                });
            });
        })
        .height(Pixels(36.0))
        .class("tabbar");
    }

    pub(super) fn content(
        cx: &mut Context,
        content_builder: impl Fn(&mut Context, &str, usize) + 'static,
    ) {
        Binding::new(
            cx,
            TabSwitcherData::active_tab_id,
            move |cx, active_tab_id| {
                let data = cx.data::<TabSwitcherData>().unwrap();
                let active_index = data.get_active_tab_index();
                let active_id = active_tab_id.get(cx);
                VStack::new(cx, |cx| {
                    content_builder(cx, &active_id, active_index);
                })
                .class("tabcontent")
                .width(Stretch(1.0))
                .height(Stretch(1.0))
                .min_width(Pixels(0.0))
                .min_height(Pixels(0.0));
            },
        );
    }

    fn tab_button(cx: &mut Context, tab: TabDefinition, is_active: bool) -> Handle<'_, impl View> {
        let tab_id_for_press = tab.id.clone();
        let width = tab.width.unwrap_or(120.0);
        let flex = tab.flex;

        let mut handle = Button::new(cx, |cx| {
            VStack::new(cx, |cx| {
                Label::new(cx, &tab.label)
                    .class("tab-label")
                    .width(Stretch(1.0))
                    .height(Auto);
                // Shown only where CSS colours it (the in-card tabs).
                Element::new(cx)
                    .class("tab-underline")
                    .height(Pixels(2.0))
                    .width(Stretch(1.0));
            })
            .alignment(Alignment::Center)
            .gap(Pixels(3.0))
            .width(Stretch(1.0))
            .height(Stretch(1.0))
        })
            .class("tab")
            .height(Stretch(1.0))
            .cursor(CursorIcon::Hand)
            .on_press(move |cx| cx.emit(TabSwitcherEvent::SetActiveTab(tab_id_for_press.clone())));

        handle = if flex {
            handle.width(Stretch(1.0)).min_width(Pixels(0.0))
        } else {
            handle.width(Pixels(width))
        };

        if is_active {
            handle = handle.class("active");
        }

        handle
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn change(data: &mut TabSwitcherData, event: TabSwitcherEvent) {
        let mut context = Context::new();
        data.event(&mut EventContext::new(&mut context), &mut Event::new(event));
    }
    #[test]
    fn tabs_start_on_first_and_ignore_invalid_selection() {
        let mut data = TabSwitcherData::new(vec![
            TabDefinition::new("osc", "Oscillator"),
            TabDefinition::new("ai", "AI"),
        ]);
        assert_eq!(data.get_active_tab_index(), 0);
        change(&mut data, TabSwitcherEvent::SetActiveTab("ai".into()));
        assert_eq!(data.get_active_tab_index(), 1);
        change(&mut data, TabSwitcherEvent::SetActiveTab("invalid".into()));
        assert_eq!(data.active_tab_id, "ai");
    }
    #[test]
    fn replacing_tabs_selects_first_when_active_tab_disappears() {
        let mut data = TabSwitcherData::new(vec![TabDefinition::new("old", "Old")]);
        change(
            &mut data,
            TabSwitcherEvent::SetTabs(vec![TabDefinition::new("new", "New")]),
        );
        assert_eq!(data.active_tab_id, "new");
        change(
            &mut data,
            TabSwitcherEvent::SetTabs(vec![
                TabDefinition::new("other", "Other"),
                TabDefinition::new("new", "Renamed"),
            ]),
        );
        assert_eq!(data.get_active_tab_index(), 1);
        change(&mut data, TabSwitcherEvent::SetTabs(vec![]));
        assert_eq!(data.get_active_tab_index(), 0);
    }
}

#[cfg(test)]
#[path = "tab_switcher_tests.rs"]
mod view_tests;
