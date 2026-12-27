# 12. Themes and reusable styles

Continue from [chapter 11: Documents and media](11-documents-and-media.md).

The notes app already has a stylesheet for its root layout. Add dark and light
palettes there, then give the note heading its own reusable style.

## 1. Declare the palettes

Open `src/layouts/root/style.rs`. Inside `use_root_layout_styles()`, paste
the following at the top of the existing `stylesheet! { ... }` block, before
the `A:active` rule.

```rust
@theme (system);

@theme dark {
    $text: Color::White;
    $surface: Color::Black;
}

@theme light {
    $text: Color::Black;
    $surface: Color::White;
}
```

`@theme (system);` selects the palette matching your OS appearance. The app
uses the first palette, `dark`, if it cannot read that preference. To pick a
fixed palette, replace that directive with `@theme (dark);` or
`@theme (light);`.

## 2. Apply the colors to the notes layout

In the same `stylesheet!` block, replace the existing `.notes-shell` rule
with the following. The two new lines read colors from the active palette.
The padding and responsive layout come from the previous chapter.

```rust
.notes-shell {
    fg: $theme.text;
    bg: $theme.surface;
    padding: TuiSpacing::uniform(1);

    &__actions {
        display: Display::Flex;
        gap: Axes::all(Length::cells(1.0));

        @media (max-width: 60) {
            flex_direction: FlexDirection::Column;
        }
    }
}
```

Leave the `A:active` and `Button:focus` rules in place. Remove this heading rule
from the same stylesheet. You'll register it in the heading component in
the next steps.

```rust
H1 { fg: Color::LightCyan; }
```

## 3. Move the heading into its own module

Create the directory `src/layouts/root/components/note_heading/`. Move
`src/layouts/root/components/note_heading.rs` into it and rename the file to
`component.rs`. The original `note_heading.rs` should be gone after the move.

In that directory, create `mod.rs` with these contents. The existing
`mod note_heading;` in `src/layouts/root/components/mod.rs` will load this file.

```rust
mod component;
mod style;

pub(in crate::layouts::root) use component::NoteHeading;
```

## 4. Define and import the heading mixin

Create `src/layouts/root/components/note_heading/style.rs` with the following
contents.

```rust
use leptatui::prelude::*;

fn note_styles() -> StyleModule {
    stylesheet! {
        $accent: Color::LightCyan;

        @mixin heading {
            fg: $accent;
            modifier: Modifier::BOLD;
        }
    }
}

pub(super) fn use_note_heading_styles() -> () {
    stylesheet! {
        @use note_styles as notes;

        H1 { @include notes.heading; }
    };
}
```

The first `stylesheet!` returns a `StyleModule` containing the local
`$accent` variable and `heading` mixin. The second imports the module under
the alias `notes`, then uses `@include notes.heading;` to apply both
declarations to `H1`.

## 5. Register the stylesheet from the component

Open `src/layouts/root/components/note_heading/component.rs`, the file you
moved in step 3. Add the import below the prelude import and call
`use_note_heading_styles()` before `view!`. The complete component looks
like this.

```rust
use leptatui::prelude::*;

use super::style::use_note_heading_styles;

#[component]
pub(in crate::layouts::root) fn NoteHeading(#[prop(into)] text: String) -> impl IntoView {
    use_note_heading_styles();

    view! { <H1>{text}</H1> }
}
```

## Try the theme

Run the notes app from your project directory.

```sh
cargo run
```

1. Type a line into the draft.
2. Tab to **Preview** and press Enter.
3. Switch your OS between light and dark while the app is running. On systems
   that report appearance changes, the layout colors switch while Preview
   stays open and still shows the draft you typed. The heading uses the
   bold cyan style from the mixin.

In the Leptatui repository, run `cargo run --example theme_switcher` to see
how a button can select a palette by name.

Nested rules express descendant selectors. `&:focus`, `&:active`, `&:insert`,
`&:visual`, and `&:visited` combine supported states with the containing
selector. Beneath a class, `&__element` and `&--modifier` concatenate class
names, useful for component naming conventions. Specificity and source order
choose between rules; inline styles override normal stylesheet rules, while
stylesheet `!important` overrides normal inline declarations. Inheritable
values flow through the tree; do not assume every layout property inherits.

This is the same co-location pattern introduced for the root layout in chapter 6.
A style helper registers rules for its calling component's subtree; keep it
synchronous and terminate `stylesheet!` with a semicolon when returning `()`.
The [stylesheet reference](../reference/stylesheets.md) explains the cascade.

Run `stylesheet_imports`, `style_cascade_showcase`, or
`default_styles_showcase` with `cargo run --example NAME`.

## Complete files for this chapter

Create or replace only the files listed below; retain all other files from
the previous chapter, including its Cargo manifest.

Delete these superseded files: `src/layouts/root/components/note_heading.rs`.

The project now contains:

```text
└── src/
    ├── app.rs
    ├── draft.rs
    ├── layouts/
    │   ├── mod.rs
    │   └── root/
    │       ├── component.rs
    │       ├── components/
    │       │   ├── editor_tools.rs
    │       │   ├── file_picker.rs
    │       │   ├── file_toolbar.rs
    │       │   ├── mod.rs
    │       │   └── note_heading/
    │       │       ├── component.rs
    │       │       ├── mod.rs
    │       │       └── style.rs
    │       ├── mod.rs
    │       └── style.rs
    ├── main.rs
    └── pages/
        ├── edit/
        │   ├── mod.rs
        │   └── page.rs
        ├── mod.rs
        ├── not_found/
        │   ├── mod.rs
        │   └── page.rs
        ├── note_details/
        │   ├── mod.rs
        │   └── page.rs
        ├── preview/
        │   ├── mod.rs
        │   └── page.rs
        └── required_file/
            ├── mod.rs
            └── page.rs
```

Run `cargo run` in your application project. Ctrl+Q quits.

### `src/app.rs`

```rust
use leptatui::prelude::*;

use crate::draft::Draft;
use crate::layouts::{EditorTools, FilePicker, FileToolbar, RootLayout};
use crate::pages::{NotFound, NoteDetails, NoteEditor, NotePreview, RequiredFile};

#[component]
pub(crate) fn NotesApp() -> impl IntoView {
    use_key_event(KeyEventKind::Press, |key| {
        if key.code == KeyCode::Char('q') && key.modifiers.contains(KeyModifiers::CONTROL) {
            return KeyControl::Exit;
        }
        KeyControl::Pass
    });

    let title = RwSignal::new(String::from("First note"));
    let body = RwSignal::new(String::from("Learn to build a terminal application."));
    let status = RwSignal::new(String::from("Editing"));

    provide_context(Draft {
        title,
        body,
        status,
    });

    view! {
        <Router initial_path="/edit">
            <RootLayout>
                <Div class="notes-shell__actions">
                    <A href="/edit">"Edit"</A>
                    <A href="/preview">"Preview"</A>
                    <A href="/notes/1?line=3">"Note details"</A>
                    <A href="/notes/abc">"Invalid note"</A>
                    <A href="/required-file">"Read note.md"</A>
                </Div>
                <FileToolbar />
                <FilePicker />
                <EditorTools />
                <Routes fallback=NotFound>
                    <Route path="/edit" view=NoteEditor />
                    <Route path="/preview" view=NotePreview />
                    <Route path="/notes/:id" view=NoteDetails />
                    <Route path="/required-file" view=RequiredFile />
                </Routes>
            </RootLayout>
        </Router>
    }
}
```

### `src/layouts/root/components/note_heading/component.rs`

```rust
use leptatui::prelude::*;

use super::style::use_note_heading_styles;

#[component]
pub(in crate::layouts::root) fn NoteHeading(#[prop(into)] text: String) -> impl IntoView {
    use_note_heading_styles();

    view! { <H1>{text}</H1> }
}
```

### `src/layouts/root/components/note_heading/mod.rs`

```rust
mod component;
mod style;

pub(in crate::layouts::root) use component::NoteHeading;
```

### `src/layouts/root/components/note_heading/style.rs`

```rust
use leptatui::prelude::*;

fn note_styles() -> StyleModule {
    stylesheet! {
        $accent: Color::LightCyan;

        @mixin heading {
            fg: $accent;
            modifier: Modifier::BOLD;
        }
    }
}

pub(super) fn use_note_heading_styles() -> () {
    stylesheet! {
        @use note_styles as notes;

        H1 { @include notes.heading; }
    };
}
```

### `src/layouts/root/style.rs`

```rust
use leptatui::prelude::*;

pub(super) fn use_root_layout_styles() {
    stylesheet! {
        @theme (system);

        @theme dark {
            $text: Color::White;
            $surface: Color::Black;
        }

        @theme light {
            $text: Color::Black;
            $surface: Color::White;
        }

        A:active { fg: Color::LightGreen; }

        Button:focus { fg: Color::Yellow; }

        .notes-shell {
            fg: $theme.text;
            bg: $theme.surface;
            padding: TuiSpacing::uniform(1);

            &__actions {
                display: Display::Flex;
                gap: Axes::all(Length::cells(1.0));

                @media (max-width: 60) {
                    flex_direction: FlexDirection::Column;
                }
            }
        }
    };
}
```

[Previous: Documents and media](11-documents-and-media.md) · [Documentation index](../README.md) · [Next: Extending Leptatui](13-extending-leptatui.md)
