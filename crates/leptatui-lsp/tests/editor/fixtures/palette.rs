
pub mod alternate {
    pub fn palette() -> leptatui::StyleModule {
        leptatui::stylesheet! { $different: leptatui::Color::Blue; }
    }
}

pub fn dynamic_palette() -> leptatui::StyleModule { palette().variable("runtime", leptatui::Color::Blue) }

pub fn palette() -> leptatui::StyleModule {
    leptatui::stylesheet! {
        $accent: leptatui::Color::Red;
        @mixin chrome { fg: $accent; }
    }
}
