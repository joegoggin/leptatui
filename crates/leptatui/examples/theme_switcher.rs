//! Named light and dark palettes with signal-based switching.

use leptatui::prelude::*;

/// Renders the currently active theme mode.
///
/// # Returns
///
/// A [`View`] containing the active theme status text.
#[component]
fn ThemeStatus() -> impl IntoView {
    let mode = expect_context::<ReadSignal<&'static str>>();

    view! { <Text class="theme-status">{format!("Active theme: {}", mode.get())}</Text> }
}

/// Renders the interactive theme switching demo.
///
/// # Returns
///
/// A [`View`] containing themed content and toggle controls.
#[component]
fn ThemeDemo() -> impl IntoView {
    let mode = RwSignal::new("light");
    provide_context(mode.read_only());

    stylesheet! {
        @theme (mode.read_only());
        @theme light {
            $text: Color::Black;
            $muted: Color::DarkGray;
            $surface: Color::White;
            $accent: Color::Blue;
            $focus_text: Color::Black;
            $focus_surface: Color::Yellow;
        }
        @theme dark {
            $text: Color::White;
            $muted: Color::Gray;
            $surface: Color::Black;
            $accent: Color::LightCyan;
            $focus_text: Color::Black;
            $focus_surface: Color::LightCyan;
        }

        .app-panel {
            fg: $theme.text;
            bg: $theme.surface;
            border_type: BorderType::Rounded;
            padding: TuiSpacing::uniform(1);

            @media (max-width: 60) {
                padding: TuiSpacing::ZERO;
            }

            .title { fg: $theme.accent; modifier: Modifier::BOLD; }
            .theme-status { fg: $theme.text; }
            .body { fg: $theme.muted; }
            .theme-button {
                fg: $theme.text;
                bg: $theme.surface;

                @media (max-width: 60) {
                    padding: TuiSpacing::ZERO;
                }
            }
            .danger { fg: Color::LightRed; }

            Button {
                &:focus {
                    fg: $theme.focus_text;
                    bg: $theme.focus_surface;
                    modifier: Modifier::BOLD;
                    border_type: BorderType::Thick;
                }
            }
        }

        .controls {
            display: Display::Flex;

            @media (max-width: 60) {
                flex_direction: FlexDirection::Column;
            }
        }
    }

    view! {
        <Block class="app-panel">
            <Div>
                <Text class="title">"Theme variables"</Text>
                <ThemeStatus />
                <Text class="body">
                    "The same stylesheet resolves against the selected palette."
                </Text>
                <Div class="controls">
                    <Button
                        class="theme-button"
                        on_press=move || {
                            mode.update(|current| {
                                *current = if *current == "light" { "dark" } else { "light" };
                            });
                            AppControl::Continue
                        }
                    >
                        "Toggle theme"
                    </Button>
                    <Button class="theme-button danger" on_press=|| AppControl::Exit>
                        "Quit"
                    </Button>
                </Div>
            </Div>
        </Block>
    }
}

/// Runs the theme switching example.
///
/// # Returns
///
/// An empty [`Result`] on successful app shutdown.
///
/// # Errors
///
/// Returns [`Error`] if the terminal app fails to initialize, render, or
/// process events.
#[tokio::main]
async fn main() -> leptatui::app::Result<()> {
    let view = view! { <ThemeDemo /> };
    App::new(view).run().await
}
