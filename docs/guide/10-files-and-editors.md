# 10. Files and editors

Continue from [chapter 9: Async data](09-async-data.md).

Save the draft title and body together in `notes-data/note.json` so you can
recover both after restarting the app.

## Connect file loading and saving

Add these dependencies to the existing `[dependencies]` section in `Cargo.toml`.

```toml
serde = { version = "1", features = ["derive"] }
serde_json = "1"
```

Create an empty `src/layouts/root/components/file_toolbar.rs`. In
`src/layouts/root/components/mod.rs`, add this line alongside the existing
module declarations.

```rust
mod file_toolbar;
```

This brings the file into the crate's module tree so rust-analyzer can
analyze it as you type.

Fill in `src/layouts/root/components/file_toolbar.rs`.

```rust
use leptatui::prelude::*;

use crate::draft::Draft;

#[derive(serde::Serialize, serde::Deserialize)]
struct SavedNote {
    title: String,
    body: String,
}

#[component]
pub(crate) fn FileToolbar() -> ViewResult<impl IntoView> {
    let Draft { title, body, status } = expect_context::<Draft>();
    let files =
        use_file_system_with_options("notes-data", FileSystemOptions::new().create_root(true))?;
    let latest_read = RwSignal::new(None::<FileOperation<SavedNote>>);
    let latest_write = RwSignal::new(None::<FileOperation<()>>);
    let read_files = files.clone();
    let save_error = RwSignal::new(String::new());

    view! {
        <Div>
            <Div class="notes-shell__actions">
                <Button on_press=move || {
                    latest_read.set(Some(read_files.read_file_as_json("note.json")));
                }>"Load note"</Button>
                <Button on_press=move || {
                    if let Some(read) = latest_read.get_untracked() {
                        read.value()
                            .with_untracked(|result| {
                                if let Some(Ok(note)) = result {
                                    title.set(note.title.clone());
                                    body.set(note.body.clone());
                                    status.set(String::from("File applied to draft"));
                                }
                            })
                    }
                }>"Use loaded note"</Button>
                <Button on_press=move || {
                    save_error.set(String::new());
                    let note = SavedNote {
                        title: title.get_untracked(),
                        body: body.get_untracked(),
                    };
                    match serde_json::to_string_pretty(&note) {
                        Ok(json) => {
                            latest_write.set(Some(files.write_and_replace_file("note.json", json)));
                        }
                        Err(error) => {
                            latest_write.set(None);
                            save_error.set(format!("Could not encode note: {error}"));
                        }
                    }
                }>"Save note"</Button>
            </Div>
            <Text>{save_error}</Text>
            <Text>
                {move || match latest_read
                    .with(|operation| operation.as_ref().and_then(FileOperation::status))
                {
                    None => String::from("No read yet"),
                    Some(FileOperationStatus::Pending) => String::from("Reading..."),
                    Some(FileOperationStatus::Complete) => String::from("Read complete; choose Use loaded note"),
                    Some(FileOperationStatus::Error(error)) => format!("Read failed: {error}"),
                }}
            </Text>
            <Text>
                {move || match latest_write
                    .with(|operation| operation.as_ref().and_then(FileOperation::status))
                {
                    None => String::from("No save yet"),
                    Some(FileOperationStatus::Pending) => String::from("Saving..."),
                    Some(FileOperationStatus::Complete) => String::from("Saved notes-data/note.json"),
                    Some(FileOperationStatus::Error(error)) => format!("Save failed: {error}"),
                }}
            </Text>
        </Div>
    }
}
```

### Scope file operations to a directory

In the toolbar you just added, `use_file_system_with_options` scopes file
operations to the canonical path of `notes-data`. Initialization can fail,
so the toolbar returns `ViewResult<impl IntoView>` and propagates errors
with `?`. The `create_root(true)` option creates the directory if it is missing.

```rust
let files =
    use_file_system_with_options("notes-data", FileSystemOptions::new().create_root(true))?;
let latest_read = RwSignal::new(None::<FileOperation<SavedNote>>);
let latest_write = RwSignal::new(None::<FileOperation<()>>);
```

Each operation starts immediately and returns a reactive handle. The load
handler reads and parses `note.json` into a `SavedNote` with
`read_file_as_json`. The save handler serializes both draft fields before
replacing the file. The toolbar keeps each handle to display progress and
results. A parse error appears in the read status. **Use loaded note**
updates the draft only when loading succeeded.

```rust
latest_read.set(Some(read_files.read_file_as_json("note.json")));
latest_write.set(Some(files.write_and_replace_file("note.json", json)));
```

Use `status()` to show whether an operation is pending, complete, or failed.
Use `value()` when you need the result itself, as **Use loaded note** does
when it copies the saved title and body into the draft. The toolbar keeps
separate handles for the read and write so both statuses can stay visible.
Call `dispatch(())` on either handle to retry the same operation.

Relative paths resolve inside the root. Absolute paths and symlink targets
must remain inside it. Leading `~` expands to the user's home and still obeys
the boundary. Recursive root deletion is prohibited. The
[filesystem reference](../reference/files-and-editors.md) and
`cargo run --example file_system_showcase` cover path resolution, metadata,
directory listings, binary/text reads, directory creation, writes, append,
atomic replacement, copy, rename, deletion, retries, and expected failures.

### Replace the mock toolbar

Connect the `FileToolbar` you just built to `NotesApp` so you can save and
reload the title and body.

#### Expose `FileToolbar`

Replace all of `src/layouts/root/components/mod.rs` to export `FileToolbar`
from the components module and drop the `DataToolbar` declaration and export.

```rust
mod file_toolbar;
mod note_heading;

pub(crate) use file_toolbar::FileToolbar;
pub(super) use note_heading::NoteHeading;
```

Replace all of `src/layouts/root/mod.rs` to re-export `FileToolbar` from the
root layout module.

```rust
mod component;
mod components;
mod style;

pub(crate) use component::RootLayout;
pub(crate) use components::FileToolbar;
```

Replace all of `src/layouts/mod.rs` to make the toolbar available as
`crate::layouts::FileToolbar`.

```rust
mod root;

pub(crate) use root::FileToolbar;
pub(crate) use root::RootLayout;
```

#### Use `FileToolbar` in `NotesApp`

In `src/app.rs`, replace the imports for `DataToolbar` and `RootLayout` with
this import.

```rust
use crate::layouts::{FileToolbar, RootLayout};
```

Replace the `view!` block in `NotesApp`. The new `<FileToolbar />` goes
between the navigation links and the routes, where `<DataToolbar />` was.

```rust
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
            <Routes fallback=NotFound>
                <Route path="/edit" view=NoteEditor />
                <Route path="/preview" view=NotePreview />
                <Route path="/notes/:id" view=NoteDetails />
                <Route path="/required-file" view=RequiredFile />
            </Routes>
        </RootLayout>
    </Router>
}
```

#### Remove the mock toolbar and service

`FileToolbar` uses the filesystem hook to read and write the note. Replace
all of `src/main.rs` with this version, which drops `mod services;`.

```rust
mod app;
mod draft;
mod layouts;
mod pages;

use leptatui::prelude::*;

use crate::app::NotesApp;

#[tokio::main]
async fn main() -> leptatui::app::Result<()> {
    App::new(view! { <NotesApp /> }).run().await
}
```

Delete the old toolbar and service files.

- `src/layouts/root/components/data_toolbar.rs`
- `src/services/mod.rs`
- `src/services/notes.rs`

#### Verify that the note persists

1. Run `cargo run`, change the title and body, and activate **Save note**. Wait for
   **Saved notes-data/note.json**.
2. Activate **Load note** and wait for the read to complete. Choose
   **Use loaded note** and check that both saved fields appear in the draft.
3. Restart the app, then load and apply the note again. Check that the draft
   contains the title and body you saved before restarting.

If you load before the file exists, the toolbar displays a missing-file
error and preserves the current draft.

## Choose a file

Create an empty `src/layouts/root/components/file_picker.rs`. In
`src/layouts/root/components/mod.rs`, add this line alongside the existing
module declarations.

```rust
mod file_picker;
```


Fill in `src/layouts/root/components/file_picker.rs`. The selector displays
the chosen path without replacing the draft.

```rust
use leptatui::prelude::*;

#[component]
pub(crate) fn FilePicker() -> impl IntoView {
    let selector = use_file_selector();
    let open = selector.clone();

    view! {
        <Div>
            <Button on_press=move || {
                open.select_with_options(
                    FileSelectorOptions::new().starting_directory("notes-data").extensions(["json"]),
                );
            }>"Choose JSON file"</Button>
            <Text>
                {move || match selector.get_file() {
                    Some(path) => format!("Selected: {}", path.display()),
                    None => String::from("No file selected"),
                }}
            </Text>
        </Div>
    }
}
```

Make `FilePicker` available to the shell through these module files.

Add the `FilePicker` re-export to `src/layouts/root/components/mod.rs`.
The full file should now look like this.

```rust
mod file_picker;
mod file_toolbar;
mod note_heading;

pub(crate) use file_picker::FilePicker;
pub(crate) use file_toolbar::FileToolbar;
pub(super) use note_heading::NoteHeading;
```

`src/layouts/root/mod.rs`

```rust
mod component;
mod components;
mod style;

pub(crate) use component::RootLayout;
pub(crate) use components::FilePicker;
pub(crate) use components::FileToolbar;
```

`src/layouts/mod.rs`

```rust
mod root;

pub(crate) use root::FilePicker;
pub(crate) use root::FileToolbar;
pub(crate) use root::RootLayout;
```

In `src/app.rs`, add this import.

```rust
use crate::layouts::{FilePicker, FileToolbar, RootLayout};
```

Replace the `view!` block in `NotesApp` with the following.

```rust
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
            <Routes fallback=NotFound>
                <Route path="/edit" view=NoteEditor />
                <Route path="/preview" view=NotePreview />
                <Route path="/notes/:id" view=NoteDetails />
                <Route path="/required-file" view=RequiredFile />
            </Routes>
        </RootLayout>
    </Router>
}
```

The text below the button reads `selector.get_file()`. Leptatui updates the
text when you choose a file, showing its resolved path in place of **No file
selected**. Press Enter to confirm your choice or Esc or Ctrl+C to cancel.
Reopening or canceling the picker keeps the last selected path. Press `q` to
exit the app.

The example opens the picker in `notes-data` and filters for JSON files.
Calling `select()` with no options opens it in the current directory and
accepts any file extension. Call `clear()` to reset the selection.

Choosing a file only shows its path. If you later use `FileSystem` to read
or write that file, its path must be inside the directory you configured as
the filesystem root.

Run `cargo run` and save a draft with **Save note**. Activate **Choose JSON
file**, select `note.json`, and check that the path appears below the button.

## Open an external editor

Create an empty `src/layouts/root/components/editor_tools.rs`. In
`src/layouts/root/components/mod.rs`, add this line alongside the existing
module declarations.

```rust
mod editor_tools;
```

Fill in `src/layouts/root/components/editor_tools.rs`. The first button
edits the draft body through a temporary file. The second edits the saved
JSON file. Save a note before trying the saved-file button.

```rust
use leptatui::prelude::*;

use crate::draft::Draft;

#[component]
pub(crate) fn EditorTools() -> impl IntoView {
    let Draft { body, .. } = expect_context::<Draft>();
    let editor = use_editor();
    let text_editor = editor.clone();
    let file_editor = editor.clone();
    view! {
        <Div>
            <Button on_press=move || {
                text_editor.edit_text(body);
            }>"Edit draft externally"</Button>
            <Button on_press=move || {
                file_editor.edit_file("notes-data/note.json");
            }>"Edit saved file externally"</Button>
            <Text>
                {move || match editor.status() {
                    None => String::from("Editor idle"),
                    Some(EditorStatus::Pending) => String::from("Editor open"),
                    Some(EditorStatus::Complete) => String::from("Editor complete"),
                    Some(EditorStatus::Error(error)) => format!("Editor failed: {error}"),
                }}
            </Text>
        </Div>
    }
}
```

Make `EditorTools` available to the shell through these module files.

Add the `EditorTools` re-export to `src/layouts/root/components/mod.rs`.
The full file should now look like this.

```rust
mod editor_tools;
mod file_picker;
mod file_toolbar;
mod note_heading;

pub(crate) use editor_tools::EditorTools;
pub(crate) use file_picker::FilePicker;
pub(crate) use file_toolbar::FileToolbar;
pub(super) use note_heading::NoteHeading;
```

`src/layouts/root/mod.rs`

```rust
mod component;
mod components;
mod style;

pub(crate) use component::RootLayout;
pub(crate) use components::EditorTools;
pub(crate) use components::FilePicker;
pub(crate) use components::FileToolbar;
```

`src/layouts/mod.rs`

```rust
mod root;

pub(crate) use root::EditorTools;
pub(crate) use root::FilePicker;
pub(crate) use root::FileToolbar;
pub(crate) use root::RootLayout;
```

In `src/app.rs`, add this import.

```rust
use crate::layouts::{EditorTools, FilePicker, FileToolbar, RootLayout};

```

Replace the `view!` block in `NotesApp` with the following.

```rust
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
```

Leptatui checks `VISUAL` first, then `EDITOR`, and uses `vi` if neither is
set. To open Neovim, for example, set `VISUAL="nvim -f"` before launching
the app.

When you activate either editor button, the editor takes over the terminal.
Close it to return to the app where you left off. The text below the buttons
reads `editor.status()` and shows whether the editor is open, finished, or
failed. Call `clear()` to reset the status after an edit completes.

**Edit draft externally** applies your changes to the draft body after a
successful edit. If the edit fails, the draft keeps its previous text.
After editing the saved JSON file, choose **Load note**, then **Use loaded
note** to bring those changes into the draft.

For another synchronous terminal integration, call
`use_app_handle().suspend_terminal(move || { /* synchronous work */ })` from
an event callback after obtaining the handle during setup. Work runs on the
app thread while the terminal is restored; do not run it directly during
normal rendering. Run `cargo run --example external_editor` or explore the
[Markdown editor application](../../examples/markdown-editor/README.md).

Run `cargo run` and activate **Edit draft externally**. Change the text,
save, and exit the editor. Check that the draft shows your changes and the
editor status reads **Editor complete**.

Activate **Save note** and wait for the save to complete. Choose **Edit saved
file externally**, change the `title` and `body` strings, then save and exit
the editor. Keep the file valid JSON.
Activate **Load note**, wait for the read to finish, and choose **Use loaded
note**. Check that both changes appear in the draft.

## Complete files for this chapter

Create or replace only the files listed below; retain all other files from
the previous chapter. Use the Cargo manifest from [chapter 1](01-getting-started.md)
with the `serde` and `serde_json` dependencies added above.

Delete these superseded files: `src/layouts/root/components/data_toolbar.rs`, `src/services/mod.rs`, `src/services/notes.rs`.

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
    │       │   └── note_heading.rs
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

### `src/layouts/mod.rs`

```rust
mod root;

pub(crate) use root::EditorTools;
pub(crate) use root::FilePicker;
pub(crate) use root::FileToolbar;
pub(crate) use root::RootLayout;
```

### `src/layouts/root/components/editor_tools.rs`

```rust
use leptatui::prelude::*;

use crate::draft::Draft;

#[component]
pub(crate) fn EditorTools() -> impl IntoView {
    let Draft { body, .. } = expect_context::<Draft>();
    let editor = use_editor();
    let text_editor = editor.clone();
    let file_editor = editor.clone();

    view! {
        <Div>
            <Button on_press=move || {
                text_editor.edit_text(body);
            }>"Edit draft externally"</Button>
            <Button on_press=move || {
                file_editor.edit_file("notes-data/note.json");
            }>"Edit saved file externally"</Button>
            <Text>
                {move || match editor.status() {
                    None => String::from("Editor idle"),
                    Some(EditorStatus::Pending) => String::from("Editor open"),
                    Some(EditorStatus::Complete) => String::from("Editor complete"),
                    Some(EditorStatus::Error(error)) => format!("Editor failed: {error}"),
                }}
            </Text>
        </Div>
    }
}
```

### `src/layouts/root/components/file_picker.rs`

```rust
use leptatui::prelude::*;

#[component]
pub(crate) fn FilePicker() -> impl IntoView {
    let selector = use_file_selector();
    let open = selector.clone();

    view! {
        <Div>
            <Button on_press=move || {
                open.select_with_options(
                    FileSelectorOptions::new().starting_directory("notes-data").extensions(["json"]),
                );
            }>"Choose JSON file"</Button>
            <Text>
                {move || match selector.get_file() {
                    Some(path) => format!("Selected: {}", path.display()),
                    None => String::from("No file selected"),
                }}
            </Text>
        </Div>
    }
}
```

### `src/layouts/root/components/file_toolbar.rs`

```rust
use leptatui::prelude::*;

use crate::draft::Draft;

#[derive(serde::Serialize, serde::Deserialize)]
struct SavedNote {
    title: String,
    body: String,
}

#[component]
pub(crate) fn FileToolbar() -> ViewResult<impl IntoView> {
    let Draft { title, body, status } = expect_context::<Draft>();
    let files =
        use_file_system_with_options("notes-data", FileSystemOptions::new().create_root(true))?;
    let latest_read = RwSignal::new(None::<FileOperation<SavedNote>>);
    let latest_write = RwSignal::new(None::<FileOperation<()>>);
    let read_files = files.clone();
    let save_error = RwSignal::new(String::new());

    view! {
        <Div>
            <Div class="notes-shell__actions">
                <Button on_press=move || {
                    latest_read.set(Some(read_files.read_file_as_json("note.json")));
                }>"Load note"</Button>
                <Button on_press=move || {
                    if let Some(read) = latest_read.get_untracked() {
                        read.value()
                            .with_untracked(|result| {
                                if let Some(Ok(note)) = result {
                                    title.set(note.title.clone());
                                    body.set(note.body.clone());
                                    status.set(String::from("File applied to draft"));
                                }
                            })
                    }
                }>"Use loaded note"</Button>
                <Button on_press=move || {
                    save_error.set(String::new());
                    let note = SavedNote {
                        title: title.get_untracked(),
                        body: body.get_untracked(),
                    };
                    match serde_json::to_string_pretty(&note) {
                        Ok(json) => {
                            latest_write.set(Some(files.write_and_replace_file("note.json", json)));
                        }
                        Err(error) => {
                            latest_write.set(None);
                            save_error.set(format!("Could not encode note: {error}"));
                        }
                    }
                }>"Save note"</Button>
            </Div>
            <Text>{save_error}</Text>
            <Text>
                {move || match latest_read
                    .with(|operation| operation.as_ref().and_then(FileOperation::status))
                {
                    None => String::from("No read yet"),
                    Some(FileOperationStatus::Pending) => String::from("Reading..."),
                    Some(FileOperationStatus::Complete) => String::from("Read complete; choose Use loaded note"),
                    Some(FileOperationStatus::Error(error)) => format!("Read failed: {error}"),
                }}
            </Text>
            <Text>
                {move || match latest_write
                    .with(|operation| operation.as_ref().and_then(FileOperation::status))
                {
                    None => String::from("No save yet"),
                    Some(FileOperationStatus::Pending) => String::from("Saving..."),
                    Some(FileOperationStatus::Complete) => String::from("Saved notes-data/note.json"),
                    Some(FileOperationStatus::Error(error)) => format!("Save failed: {error}"),
                }}
            </Text>
        </Div>
    }
}
```

### `src/layouts/root/components/mod.rs`

```rust
mod editor_tools;
mod file_picker;
mod file_toolbar;
mod note_heading;

pub(crate) use editor_tools::EditorTools;
pub(crate) use file_picker::FilePicker;
pub(crate) use file_toolbar::FileToolbar;
pub(super) use note_heading::NoteHeading;
```

### `src/layouts/root/mod.rs`

```rust
mod component;
mod components;
mod style;

pub(crate) use component::RootLayout;
pub(crate) use components::EditorTools;
pub(crate) use components::FilePicker;
pub(crate) use components::FileToolbar;
```

### `src/main.rs`

```rust
mod app;
mod draft;
mod layouts;
mod pages;

use leptatui::prelude::*;

use crate::app::NotesApp;

#[tokio::main]
async fn main() -> leptatui::app::Result<()> {
    App::new(view! { <NotesApp /> }).run().await
}
```

[Previous: Async data](09-async-data.md) · [Documentation index](../README.md) · [Next: Documents and media](11-documents-and-media.md)
