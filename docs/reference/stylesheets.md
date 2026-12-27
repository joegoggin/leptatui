# Stylesheet reference

Start with [Styling and layout](../guide/06-styling-and-layout.md) and [Themes and reusable styles](../guide/12-themes-and-reusable-styles.md).

## On this page

- [Rules and component scope](#rules-and-component-scope)
- [Modules, mixins, and themes](#modules-mixins-and-themes)

## Rules and component scope

Write rules as `Selector { ... }` and terminate every declaration and
`@include` with `;`, including the final item in a block. The previous `=>`
rule syntax and comma-separated declarations are no longer accepted. Rule,
media, and mixin blocks do not need trailing punctuation. Rust expressions
inside declaration values retain their normal syntax, including commas in
function calls and collections.

Styles live with components. Invoke `stylesheet!` directly inside a
`#[component]` body, or call a synchronous helper that invokes it, to register
those rules for that component subtree, including descendant components. The
helper must run during component setup, before the component returns its view.
The same macro still returns a `Stylesheet` value for direct construction and
tests. It supports flat terminal selectors and nested rules that lower into
explicit descendant selectors. Use `&:focus`, `&:active`,
`&:insert`, `&:visual`, or `&:visited` inside a nested rule to combine a
pseudo-class with the current terminal selector. `:insert` matches `Input` and
`TextArea` views whose retained Vim mode is `Insert`; `:visual` matches either
character-wise Visual or Visual Line mode; `:visited` matches links whose
destination was opened during the current app session. Matching rules use
CSS-style specificity and source order; inline styles override normal
stylesheet declarations, and stylesheet declarations marked `!important`
override normal inline styles.

Larger components can keep their Rust stylesheet in a sibling `style.rs`.
Styled child components use a directory containing `component.rs`, `style.rs`,
and `mod.rs`; routed pages use the equivalent `page.rs`, `style.rs`, and
`mod.rs`. Components without local rules can omit `style.rs` and remain in a
flat module.

```text
example_card/
├── component.rs
├── mod.rs
└── style.rs
```

```rust
// example_card/mod.rs
mod component;
mod style;

pub use component::ExampleCard;

// example_card/component.rs
use leptatui::prelude::*;

use super::style::use_example_card_styles;

/// Renders an example card with co-located styles.
#[component]
pub fn ExampleCard() -> impl IntoView {
    use_example_card_styles();

    view! {
        <Div class="example-card">
            <Text class="example-card__content">"Example card"</Text>
        </Div>
    }
}

// example_card/style.rs
use leptatui::prelude::*;

/// Registers the example card stylesheet with the active component.
pub(super) fn use_example_card_styles() {
    stylesheet! {
        .example-card {
            &__content { fg: Color::LightCyan; }
        }
    };
}
```

The trailing semicolon in the helper keeps its return type as `()`;
`stylesheet!` remains value-producing for direct stylesheet construction.

```rust
#[component]
fn Panel() -> impl IntoView {
    stylesheet! {
        .panel {
            bg: Color::Black;

            Text { fg: Color::White; }

            Button {
                &:focus { bg: Color::Yellow !important; }
            }
        }
    }

    view! { <Block class="panel"><Button>"Save"</Button></Block> }
}
```

Nested class rules also support BEM-style `&__element` and `&--modifier`
suffixes. These concatenate with the nearest parent class rather than creating
a descendant selector, and may be chained or combined with the supported
pseudo-classes. Parent suffixes require a class selector; they cannot be used at
the top level or beneath a type or id selector.

```rust
#[component]
fn ExamplePage() -> impl IntoView {
    stylesheet! {
        .example-page {
            &__button {
                &:focus { bg: Color::Black; }
                &--submit { fg: Color::Green; }
                &--cancel { fg: Color::Red; }
            }
        }
    }

    view! {
        <Div class="example-page">
            <Button class="example-page__button example-page__button--submit">
                "Submit"
            </Button>
            <Button class="example-page__button example-page__button--cancel">
                "Cancel"
            </Button>
        </Div>
    }
}
```

Stylesheets support media queries nested within selector blocks for responsive
terminal UIs. Direct declarations apply to the containing selector, while
nested rules retain its selector path. Width and height values are terminal-cell
counts from the root viewport. Top-level media blocks remain supported for
backward compatibility.

```rust
#[component]
fn ResponsivePanel() -> impl IntoView {
    stylesheet! {
        .panel {
            padding: TuiSpacing::uniform(1);

            @media (max-width: 80) {
                padding: TuiSpacing::ZERO;
                Text { fg: Color::Yellow; }
            }
        }
        .actions {
            display: Display::Flex;

            @media (max-width: 80) {
                flex_direction: FlexDirection::Column;
            }
        }
        Button:focus {
            @media (min-width: 81) and (min-height: 24) {
                bg: Color::Yellow;
            }
        }
    }

    view! {
        <Block class="panel">
            <Div>
                <Text>"Devtools"</Text>
                <Div class="actions">
                    <Button>"Inspect"</Button>
                    <Button>"Quit"</Button>
                </Div>
            </Div>
        </Block>
    }
}
```

## Modules, mixins, and themes

Reusable declaration groups can be declared with `@mixin` and expanded in rule
bodies with `@include`.

```rust
#[component]
fn MixedPanel() -> impl IntoView {
    stylesheet! {
        @mixin panel_chrome {
            bg: Color::Black;
            padding: TuiSpacing::uniform(1);
        }

        @mixin focused_control {
            fg: Color::Black;
            bg: Color::Yellow;
        }

        .panel {
            @include panel_chrome;

            Text { fg: Color::White; }

            Button {
                &:focus { @include focused_control; }
            }
        }
    }

    view! { <Block class="panel"><Button>"Save"</Button></Block> }
}
```

Variables and mixins can also live in helper functions and be imported with
`@use`. Imports use the helper function name as their namespace by default, or
can be renamed with `as`. A `stylesheet!` invocation with variables or mixins
but no rules returns a `StyleModule`.

```rust
fn color_variables() -> StyleModule {
    stylesheet! {
        $fg: Color::Black;
        $bg: Color::White;
    }
}

fn button_mixins() -> StyleModule {
    stylesheet! {
        @use color_variables;

        @mixin primary {
            fg: color_variables.$fg;
            bg: color_variables.$bg;
            borders: Borders::ALL;
            border_type: BorderType::Rounded;
            padding: TuiSpacing::uniform(1);
        }

        @mixin inverted {
            @include primary;
            fg: color_variables.$bg;
            bg: color_variables.$fg;
        }
    }
}

#[component]
fn Actions() -> impl IntoView {
    stylesheet! {
        @use button_mixins as button;

        .submit { @include button.primary; }
        .quit { @include button.inverted; }
        .actions { display: Display::Flex; }
    }

    view! {
        <Div class="actions">
            <Button class="submit">"Submit"</Button>
            <Button class="quit">"Quit"</Button>
        </Div>
    }
}
```

### Named themes

Place `@theme` directives after any imports and before variables, mixins, and
rules. Palette entries take Rust color expressions. Use `$theme.name` in
foreground and background declarations, including inside mixins.

```rust
stylesheet! {
    @theme (system);
    @theme light {
        $text: Color::Black;
        $surface: Color::White;
    }
    @theme dark {
        $text: Color::White;
        $surface: Color::Black;
    }

    .panel { fg: $theme.text; bg: $theme.surface; }
};
```

The nearest stylesheet with palettes supplies the active palette for its
component subtree. A palette-only invocation can register themes at the app
root for use in descendant stylesheets.

- `@theme (system);` selects `light` or `dark` from the OS appearance.
  Managed apps redraw on appearance changes where the platform supports them.
- `@theme (dark);` selects the declared `dark` palette. A bare name can select
  any palette declared in the same stylesheet, including one defined after the
  selector. `system` is reserved for OS appearance in this position.
- `@theme (active_theme.read_only());` selects the palette named by a
  `ReadSignal<&'static str>`. Run `cargo run --example theme_switcher` to
  try manual switching. If a signal variable shares a palette name, use a
  Rust expression such as `@theme (std::convert::identity(dark));` to read
  the signal.
- Omit the selector to use the first palette. The first palette is also the
  fallback when the selected name is unavailable.

For programmatic styling, `ThemeVariables`, `ReadSignal<ThemeVariables>`
context, and `theme_color("name")` remain available.

[Documentation index](../README.md) · [Feature index](features.md)
