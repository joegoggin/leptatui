# Standard components reference

Start with [Building a screen](../guide/02-building-a-screen.md), [Editing notes](../guide/04-editing-notes.md), and [Documents and media](../guide/11-documents-and-media.md).

## On this page

- [Standard Components](#standard-components)
- [Semantic Documents](#semantic-documents)
- [Markdown Readers](#markdown-readers)

## Standard Components

Leptatui's standard view set includes layout containers (`Block`, `Div`),
plain and semantic text, nested lists, responsive tables,
syntax-highlighted code blocks, CommonMark documents, buttons, controlled form
controls, images, and progress bars.
Use them through `leptatui::prelude::*` as PascalCase `view!` tags.
Direct constructors remain low-level APIs; prefer markup for application UI.

`view!` tracks data expressions automatically, including text, attributes, and
custom component data props. Write `<Input value=title ... />` directly;
updates change the retained control and preserve its editing state. Signal
reads inside event handlers run only for events and do not subscribe rendering.
Values computed before `view!` remain snapshots.

Custom components declare data props with ordinary value types such as `String`.
`#[component]` automatically wraps each data parameter in `Prop<T>` inside the
body. Render the handle directly, as in `<H1>{text}</H1>`, or read it with `.get()`
or `.with()` inside view expressions. Explicit `Prop<T>` declarations are also
supported without double wrapping. Component setup runs once. Use
`#[prop(callback)]` for retained event callbacks and `#[prop(static)]` for
intentional setup-only inputs such as a router's initial location. These inputs
retain their declared types without automatic wrapping. Structural `Children`
inputs become lazy, repeatable handles inside the component body: render them
with `{children}` or call them with `{children()}`. Both forms preserve the
original child nodes and their local state.

`View` is an open, object-safe trait. Built-in builders retain concrete return
types such as `TextView`, `DivView`, `InputView`, and `TextAreaView`, so their
type-specific configuration remains available without pattern matching.
Containers accept homogeneous collections or heterogeneous tuples through
`IntoViews`. Braced `Vec<V>` expressions inside `Div`, `Form`, `ListItem`, or
component children render in source order without an extra layout box. Computed
collections update through a transparent reactive boundary.
Type erasure occurs only when children enter the tree as `AnyView` values.
Application-defined views can implement `View` directly,
optionally implement `StyledView` or `ContainerView`, and use
`RenderCtx::resolve_style` to participate in the normal stylesheet cascade.
Custom selector names are created with `ViewType::new("Name")`, and the same
name can be used as a `stylesheet!` type selector.

`Link` opens URLs and local paths with the operating system's configured
handler. Use
`<Link href="https://example.com">"Project site"</Link>` anywhere in a view.
Links are blue and underlined by default, then magenta and underlined after a
successful visit during the current app session. Use Tab and Shift+Tab to move
focus and Enter or Space to activate the focused link. Moving the pointer over
a link focuses it, and left-clicking activates it. Empty and `#fragment` targets
remain visible but are intentionally not focusable.

`Input` and `TextArea` require a `RwSignal<String>` as `value` and update it
automatically on edits. Pass the signal itself (`value=name`), rather than
`name.get()` or a string. Their optional zero-argument `on_input` callback runs
after the signal has been updated and can read its current text. External signal
writes update the control without invoking the callback. Both support optional
`placeholder` text. Wrap editable controls in `Form` to centralize submit and
cancel behavior. Focused inputs submit with Enter. Focused text areas submit
with plain Enter in normal mode and insert a newline with Enter in insert mode.
Ctrl+Enter submits text areas in either mode. Pressing Esc from editable normal
mode cancels the nearest form when it has an `on_cancel` handler.

Editable controls start in a compact Vim-style normal mode. Use `i`, `a`, `I`,
or `A` to enter insert mode; Esc or `jk` returns to normal mode. Normal and
visual mode support common movement (`h`, `j`, `k`, `l`, `0`, `$`, `w`, `b`,
`e`, `gg`, `G`), selection (`v`, `V`), delete/yank/paste (`x`, `d`, `dd`,
`y`, `yy`, `p`), line opening (`o`, `O` for text areas), undo (`u`), and redo
(Ctrl+R).

`Image` renders a path-backed terminal image when the active terminal exposes a
supported graphics protocol. Otherwise it renders deterministic fallback text,
preferring the view's `alt` text when provided. `ProgressBar` renders a gauge
with a clamped `0.0..=1.0` value and optional `label`.

To migrate older code, replace `value={name.get()}` with `value=name`, remove
callbacks that only called `name.set(...)`, and change remaining `on_input`
closures to `move || { ... }`. Read `name.get()` inside the callback when needed.

## Callback return values

`Button::on_press`, `Input::on_input`, `TextArea::on_input`, and
`Form::on_submit` / `Form::on_cancel` accept callbacks returning `()` or
`AppControl`. This applies to both `view!` attributes and Rust builder methods.

```rust
use leptatui::prelude::*;

let actions = view! {
    <Div>
        <Button on_press=|| {
            // Update application state here; no control return is needed.
        }>"Save"</Button>
        <Button on_press=|| AppControl::Exit>"Quit"</Button>
    </Div>
};
```

A unit return keeps the app running, just like `AppControl::Continue`.
Return `AppControl::Exit` to quit. Each closure must have one return type;
a handler that conditionally exits must return `AppControl` on every path:

```rust
use leptatui::prelude::*;

let should_quit = false;
let button = view! {
    <Button on_press=move || {
        if should_quit {
            AppControl::Exit
        } else {
            AppControl::Continue
        }
    }>"Maybe quit"</Button>
};
```

Raw keyboard handlers registered with `use_key_event` still return
`KeyControl` to choose whether the key propagates. Custom component callback
props retain their declared types: a prop typed `fn() -> AppControl` still
requires `AppControl`. Stored aliases such as `ButtonAction`, `FormAction`,
and `EditableAction` also retain their `AppControl` return type; builder
methods wrap unit-returning callbacks when registering them.

Callbacks that never return, such as a closure whose only expression is
`panic!()`, need an explicit return annotation such as `|| -> () { panic!("failed") }`.

## Semantic Documents

Semantic document views include `H1` through `H6`, `Paragraph`, ordered and
unordered lists, responsive tables, and `CodeBlock`. Lists contain block-based
`ListItem` children, while tables use `TableHead` or `TableBody`, `TableRow`,
and inline-text `TableCell` values.

Use nested `view!` tags and `stylesheet!` declarations. Semantic view names
are also stylesheet type selectors:

```rust
use leptatui::prelude::*;

#[component]
fn Guide() -> impl IntoView {
    stylesheet! {
        H1 { fg: Color::LightCyan; }
        OrderedList { fg: Color::LightGreen; }
        TableHead { fg: Color::LightCyan; }
        CodeBlock { fg: Color::LightBlue; }
    }

    view! {
        <Div>
            <H1>"Leptatui guide"</H1>
            <OrderedList start=3>
                <ListItem>
                    <Paragraph>"Compose block-oriented list items."</Paragraph>
                    <UnorderedList>
                        <ListItem><Paragraph>"Nest list types freely."</Paragraph></ListItem>
                    </UnorderedList>
                </ListItem>
            </OrderedList>
            <Table>
                <TableHead>
                    <TableRow>
                        <TableCell>"Component"</TableCell>
                        <TableCell alignment={CellAlignment::Center}>"Status"</TableCell>
                    </TableRow>
                </TableHead>
                <TableBody>
                    <TableRow>
                        <TableCell>"CodeBlock"</TableCell>
                        <TableCell alignment={CellAlignment::Right}>"Ready"</TableCell>
                    </TableRow>
                </TableBody>
            </Table>
            <CodeBlock
                language="rust"
                line_numbers=true
            >"fn main() {}"</CodeBlock>
        </Div>
    }
}
```

Headings, paragraphs, list items, table cells, and code lines wrap to the
available width and contribute their wrapped height to parent layouts. Code
blocks do not scroll horizontally. A recognized `language` selects a bundled
syntax grammar; an unknown language keeps the source readable as plain text.
Syntax colors use the terminal's ANSI palette, code-block backgrounds use the
terminal's `DarkGray` palette entry, and line numbers are disabled unless
requested. Table cells accept inline Ratatui text rather than nested block views
in the v1 API.

## Markdown Readers

Use the `source` prop to render in-memory CommonMark. The tag tracks reactive
reads in `source` and `line_numbers`. Line numbers default to `false`.

```rust
use leptatui::prelude::*;

let source = "# Guide\n\n```rust\nfn main() {}\n```";
let document = view! { <Markdown source=source line_numbers=true /> };
```

Use one of `source` or `src`. The `editable` prop is available with `src`.
The `markdown` and `markdown_with_options` helpers also render in-memory text.

For synchronous UTF-8 path loading, use `markdown_file` or
`markdown_file_with_options`. The path-backed `Markdown` tag instead loads
asynchronously through `use_file_system()` at the containing volume root:

```rust
use leptatui::prelude::*;

let default_file = markdown_file("README.md");
let configured_file = markdown_file_with_options(
    "README.md",
    MarkdownOptions::default().line_numbers(true),
);
let tagged_file = view! {
    <Markdown src="README.md" editable=true line_numbers=true />
};
```

`editable` defaults to `false`. When enabled, the element consumes an
unmodified `e` to open its original `src` through `use_editor()` and an
unmodified `r` to refetch that source. A successful editor session also
refetches the source. Each refetch replaces the Markdown view, resetting its
local navigation history, focus, and scroll state. Editor and reload failures
use the same standard error screen as the initial asynchronous read. If a view
contains multiple editable Markdown elements, normal view-tree traversal gives
the first eligible element the shortcut.

Markdown preserves blank source lines between blocks as empty terminal rows.
Headings on adjacent source lines use compact spacing.
Headings and paragraphs share the default white foreground. Ordered
lists and table headers are cyan, unordered lists are green, and code blocks
use terminal-native syntax on dark gray. Markdown code blocks default to one
row of vertical padding and two columns of horizontal padding. Markdown links are blue and use white
on dark gray when focused. Visited Markdown links are magenta and underlined.
Active route anchors are light cyan and bold. Authored stylesheet rules and
inline styles override these defaults through the normal cascade.

On graphics-capable terminals, standalone and Markdown headings use
progressively smaller glyphs from H1 to H6. Consecutive graphical Markdown
headings use an even gap between
the visible glyphs, with one terminal row added for each blank source line. Body text and code keep the terminal font size.
Leptatui reads local Ghostty font and theme settings at startup, including
inside tmux. Graphical headings use the saved terminal palette.
Restart Leptatui after changing the saved configuration. Per-window overrides
may differ from the saved font. When discovery or font lookup fails, enlarged
headings use the system sans-serif font.
Headings with links and headings on terminals without graphics or usable
system fonts use ordinary terminal text.

The compatibility promise is CommonMark plus tables. Optional GFM task lists,
strikethrough, footnotes, and other extensions are deferred. Markdown links
retain their inline labels and are navigable with the same focus and activation
controls as standalone `Link` views, including pointer focus and left-click
activation. The mouse wheel scrolls overflowing document content under the
pointer. In a file-backed reader, relative and absolute `.md` or `.markdown`
targets open inside the same app boundary. Non-empty fragments scroll to
GitHub-style heading anchors; duplicate headings receive `-1`, `-2`, and later
suffixes. Use Shift+H and Shift+L to move backward and forward through cached
pages, restoring each page's focus and scroll state.
URLs and other local files use the system handler. Standalone links and
in-memory Markdown keep that external behavior. Empty destinations and a bare
`#` remain inactive.
A local image on its own line, separated from surrounding text by blank lines,
renders as graphics on supported terminals. Relative paths resolve from the
Markdown file's directory or the working directory for in-memory text. Use
`![Trail map](images/trail.png)` with a local image file. Remote images, linked
images, and images inside text or table cells use descriptive text. Local
images also fall back to text when the file or terminal graphics are
unavailable. Soft line breaks flow as spaces and explicit hard breaks start
a new line. Raw HTML and unsupported blocks remain readable fallbacks.
Synchronous file readers render unreadable paths and invalid UTF-8 as a
path-aware in-app page. The asynchronous `Markdown` tag shows its loading state
and then raises a `ViewError`, producing the standard interactive error screen.

```rust
use leptatui::prelude::*;

#[component]
fn StandardControls() -> impl IntoView {
    let name = RwSignal::new(String::from("Ada Lovelace"));
    let notes = RwSignal::new(String::from("Sketch the first program."));
    let progress = RwSignal::new(0.4);

    view! {
        <Div>
            <Form on_submit=|| {}>
                <Input value=name placeholder="Name" />
                <TextArea value=notes placeholder="Notes" />
            </Form>
            <Image
                src="crates/leptatui/examples/assets/showcase.jpg"
                alt="Image fallback text"
            />
            <ProgressBar value=progress.get() label="Progress" />
        </Div>
    }
}
```

Buttons, inputs, and text areas default to white text with rounded borders and
one cell of horizontal padding. Focused controls use bold white text on the
terminal surface background with thick borders; insert-mode inputs and text
areas use yellow foregrounds, while both visual modes use magenta foregrounds.
Tables default to white and progress bars to light green on dark gray. Links are
blue and underlined until visited, then magenta and underlined. These remain
low-precedence defaults.

[Documentation index](../README.md) · [Feature index](features.md)
