pub mod dictionary_view;
pub mod history_view;
pub mod rules_view;
pub mod settings_view;
pub mod text_view;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NavTab {
    TextView,
    History,
    Dictionary,
    Rules,
    Settings,
}

impl NavTab {
    pub const ALL: [NavTab; 5] = [
        NavTab::TextView,
        NavTab::History,
        NavTab::Dictionary,
        NavTab::Rules,
        NavTab::Settings,
    ];

    pub fn label(self) -> &'static str {
        match self {
            NavTab::TextView => "Text View",
            NavTab::History => "History",
            NavTab::Dictionary => "Dictionary",
            NavTab::Rules => "Rules",
            NavTab::Settings => "Settings",
        }
    }
}
