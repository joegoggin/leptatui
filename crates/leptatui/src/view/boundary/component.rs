//! Component-boundary storage for render-tree views.
//!
//! This module wraps component values so they can live inside a cloneable view
//! tree while preserving component state and render-scope context between
//! events.

use std::{
    any::TypeId,
    cell::RefCell,
    fmt,
    rc::{Rc, Weak},
};

use crossterm::event::{Event, KeyEvent};

use crate::{
    AvailableSpace, LayoutSize,
    app::{AppControl, Result},
    component::{FocusedControl, KeyControl, RenderCtx},
    context::ContextScope,
};

use crate::view::{AnyView, IntoView, View};

/// Shared mutable component instance stored by a component view boundary.
type SharedComponent = Rc<RefCell<AnyView>>;
/// Lazy factory that creates a shared component instance on first use.
type ComponentFactory = Box<dyn FnOnce() -> SharedComponent>;

/// Shared component boundary stored inside a render tree.
#[derive(Clone)]
pub struct ComponentView {
    inner: Rc<ComponentViewInner>,
}

/// Weak handle to a mounted component boundary.
///
/// The handle lets runner-owned state refer to a screen without extending the
/// lifetime of the render-tree component that owns it.
#[derive(Clone)]
pub(crate) struct WeakComponentView {
    /// Weak reference to the shared component boundary state.
    inner: Weak<ComponentViewInner>,
}

/// Component boundary state shared by cloned views.
struct ComponentViewInner {
    /// Concrete component type represented by this boundary.
    component_type: TypeId,
    /// Whether reconciliation may preserve this boundary by component type.
    preserve_on_reconcile: bool,
    /// Shared mutable component storage, populated lazily for `view!` tags.
    component: RefCell<Option<SharedComponent>>,
    /// Deferred constructor for lazy component tags.
    factory: RefCell<Option<ComponentFactory>>,
    /// Persistent context scope owned by this component subtree.
    context: ContextScope,
    /// Whether surrounding styles are excluded from this component subtree.
    isolate_styles: bool,
}

impl ComponentView {
    /// Creates a component boundary from a component value.
    ///
    /// # Arguments
    ///
    /// * `component` — Component value stored behind this render-tree boundary.
    ///
    /// # Returns
    ///
    /// A [`ComponentView`] containing the provided component.
    pub(crate) fn new<C>(component: C) -> Self
    where
        C: View + 'static,
    {
        Self {
            inner: Rc::new(ComponentViewInner {
                component_type: TypeId::of::<C>(),
                preserve_on_reconcile: false,
                component: RefCell::new(Some(Rc::new(RefCell::new(component.into_view())))),
                factory: RefCell::new(None),
                context: ContextScope::new(),
                isolate_styles: false,
            }),
        }
    }

    /// Creates a component boundary isolated from surrounding styles.
    ///
    /// # Arguments
    ///
    /// * `component` — Component value stored behind the isolated boundary.
    ///
    /// # Returns
    ///
    /// A [`ComponentView`] containing the provided component.
    pub(crate) fn new_style_isolated<C>(component: C) -> Self
    where
        C: View + 'static,
    {
        Self {
            inner: Rc::new(ComponentViewInner {
                component_type: TypeId::of::<C>(),
                preserve_on_reconcile: false,
                component: RefCell::new(Some(Rc::new(RefCell::new(component.into_view())))),
                factory: RefCell::new(None),
                context: ContextScope::new(),
                isolate_styles: true,
            }),
        }
    }

    /// Returns a weak handle to this mounted component boundary.
    ///
    /// # Returns
    ///
    /// A [`WeakComponentView`] that does not keep this component mounted.
    pub(crate) fn downgrade(&self) -> WeakComponentView {
        WeakComponentView {
            inner: Rc::downgrade(&self.inner),
        }
    }

    /// Creates a lazy component boundary from a component constructor.
    pub(crate) fn new_factory<C>(
        preserve_on_reconcile: bool,
        factory: impl FnOnce() -> C + 'static,
    ) -> Self
    where
        C: View + 'static,
    {
        Self {
            inner: Rc::new(ComponentViewInner {
                component_type: TypeId::of::<C>(),
                preserve_on_reconcile,
                component: RefCell::new(None),
                factory: RefCell::new(Some(Box::new(move || {
                    Rc::new(RefCell::new(factory().into_view()))
                }))),
                context: ContextScope::new(),
                isolate_styles: false,
            }),
        }
    }

    /// Renders the stored component inside its reset context scope.
    ///
    /// # Arguments
    ///
    /// * `ctx` — Rendering context supplied by the view boundary.
    ///
    /// # Returns
    ///
    /// An empty [`Result`] on success.
    ///
    /// # Errors
    ///
    /// Returns [`crate::app::Error::Io`] if the component render path performs
    /// terminal I/O that fails.
    pub(crate) fn render(&self, ctx: &mut RenderCtx<'_, '_>) -> Result<()> {
        self.with_reset_component(|component| {
            self.with_style_scope(ctx, |ctx| component.render(ctx))
        })
    }

    /// Returns intrinsic geometry inside this component boundary.
    ///
    /// # Arguments
    ///
    /// * `known_dimensions` — Exact dimensions supplied by parent layout.
    /// * `available_space` — Soft constraints for unknown dimensions.
    /// * `ctx` — Rendering context containing styles and inherited state.
    ///
    /// # Returns
    ///
    /// A [`LayoutSize`] containing the component's measured geometry.
    pub(crate) fn measure(
        &self,
        known_dimensions: LayoutSize<Option<f32>>,
        available_space: LayoutSize<AvailableSpace>,
        ctx: &mut RenderCtx<'_, '_>,
    ) -> LayoutSize<f32> {
        self.with_reset_component(|component| {
            self.with_style_scope(ctx, |ctx| {
                component
                    .as_view()
                    .measure(known_dimensions, available_space, ctx)
            })
        })
    }

    /// Dispatches an event inside this component's existing context scope.
    ///
    /// Mouse events use custom-only dispatch because built-in mouse behavior
    /// runs once at the outer event boundary. Other events retain component
    /// overrides of [`View::handle_event`].
    ///
    /// # Arguments
    ///
    /// * `event` — Event dispatched through this component boundary.
    ///
    /// # Returns
    ///
    /// An [`AppControl`] value returned by the component.
    ///
    /// # Errors
    ///
    /// Returns [`crate::app::Error::Io`] if the component event path performs
    /// terminal I/O that fails. Returns [`crate::app::Error::LinkOpen`] if an
    /// activated link cannot be opened.
    pub(crate) fn dispatch_event(&self, event: &Event) -> Result<AppControl> {
        self.with_component_mut(|component| match event {
            Event::Mouse(_) => component.__dispatch_event(event),
            _ => component.handle_event(event.clone()),
        })
    }

    /// Dispatches a key event through custom handlers only.
    #[doc(hidden)]
    pub(crate) fn dispatch_key_event(&self, key: KeyEvent) -> Result<KeyControl> {
        self.with_component_mut(|component| component.__dispatch_key_event(key))
    }

    /// Returns the number of focusable controls inside the component boundary.
    #[doc(hidden)]
    pub(crate) fn focusable_count(&self) -> usize {
        self.with_component(|component| component.__focusable_count())
    }

    /// Returns the focused control index while tracking traversal position.
    #[doc(hidden)]
    pub(crate) fn focused_index_inner(&self, index: &mut usize) -> Option<usize> {
        self.with_component(|component| component.__focused_index_inner(index))
    }

    /// Sets focus by flattened control index while tracking traversal position.
    #[doc(hidden)]
    pub(crate) fn set_focus_by_index_inner(&self, target: usize, index: &mut usize) {
        self.with_component_mut(|component| component.__set_focus_by_index_inner(target, index));
    }

    /// Clears last-rendered mouse hit areas inside this component boundary.
    #[doc(hidden)]
    pub(crate) fn clear_hit_areas(&self) {
        self.with_component(|component| component.__clear_hit_areas());
    }

    /// Returns the focused control index under a terminal position.
    ///
    /// # Arguments
    ///
    /// * `column` — Zero-based terminal column to hit test.
    /// * `row` — Zero-based terminal row to hit test.
    /// * `index` — Running flattened focus index to inspect and advance.
    ///
    /// # Returns
    ///
    /// An [`Option`] containing the flattened index and global paint ordinal
    /// of the frontmost control under the position.
    #[doc(hidden)]
    pub(crate) fn focusable_index_at_position_inner(
        &self,
        column: u16,
        row: u16,
        index: &mut usize,
    ) -> Option<(usize, u64)> {
        self.with_component(|component| {
            component.__focusable_index_at_position_inner(column, row, index)
        })
    }

    /// Returns the focused control's vertical span inside this component boundary.
    #[doc(hidden)]
    pub(crate) fn focused_control_span(&self, ctx: &mut RenderCtx<'_, '_>) -> Option<(u32, u32)> {
        self.with_component(|component| {
            self.with_style_scope(ctx, |ctx| component.__focused_button_span(ctx))
        })
    }

    /// Activates the focused control inside the component boundary, if any.
    ///
    /// # Returns
    ///
    /// A [`Result`] containing the focused control's activation result, if any.
    ///
    /// # Errors
    ///
    /// Returns [`crate::app::Error::LinkOpen`] if a focused link cannot be opened.
    #[doc(hidden)]
    pub(crate) fn activate_focused_button(&self) -> Result<Option<AppControl>> {
        self.with_component(|component| component.__activate_focused_button())
    }

    /// Handles a key on the focused input inside this component boundary, if any.
    ///
    /// # Arguments
    ///
    /// * `key` — Key event to forward to the component boundary.
    ///
    /// # Returns
    ///
    /// An [`Option`] containing the key control result when an input handles
    /// the key.
    #[doc(hidden)]
    pub(crate) fn handle_focused_input_key(&self, key: KeyEvent) -> Option<KeyControl> {
        self.with_component_mut(|component| component.__handle_focused_input_key(key))
    }

    /// Emits any expired pending insert-mode key inside this component boundary.
    #[doc(hidden)]
    pub(crate) fn flush_pending_input(&self) -> Option<AppControl> {
        self.with_component_mut(|component| component.__flush_pending_input())
    }

    /// Returns the focused built-in control inside this component boundary.
    ///
    /// # Returns
    ///
    /// An [`Option`] containing focused control metadata when a supported
    /// built-in control is focused.
    #[doc(hidden)]
    pub(crate) fn focused_control(&self) -> Option<FocusedControl> {
        self.with_component(|component| component.__focused_control())
    }

    /// Handles form-owned submit or cancel keys inside this component boundary.
    ///
    /// # Arguments
    ///
    /// * `key` — Key event to evaluate for nested form behavior.
    ///
    /// # Returns
    ///
    /// An [`Option`] containing key traversal control when a nested form
    /// handles the key.
    #[doc(hidden)]
    pub(crate) fn handle_form_key(&self, key: KeyEvent) -> Option<KeyControl> {
        self.with_component_mut(|component| component.__handle_form_key(key))
    }

    /// Scrolls the first overflowing layout inside this component boundary.
    ///
    /// # Arguments
    ///
    /// * `delta` — Signed horizontal and vertical cell deltas.
    ///
    /// # Returns
    ///
    /// A [`bool`] indicating whether an offset changed.
    #[doc(hidden)]
    pub(crate) fn scroll_first_overflowing(&self, delta: crate::Axes<i16>) -> bool {
        self.with_component_mut(|component| component.__scroll_first_overflowing(delta))
    }

    /// Scrolls the first overflowing layout inside this component boundary to the top.
    #[doc(hidden)]
    pub(crate) fn scroll_first_overflowing_to_top(&self) -> bool {
        self.with_component_mut(|component| component.__scroll_first_overflowing_to_top())
    }

    /// Scrolls the first overflowing layout inside this component boundary to the bottom.
    #[doc(hidden)]
    pub(crate) fn scroll_first_overflowing_to_bottom(&self) -> bool {
        self.with_component_mut(|component| component.__scroll_first_overflowing_to_bottom())
    }

    /// Returns whether this component boundary contains an overflowing scroll target.
    #[doc(hidden)]
    pub(crate) fn has_overflowing_scroll_target(&self) -> bool {
        self.with_component(|component| component.__has_overflowing_scroll_target())
    }

    /// Scrolls the innermost overflowing layout under a terminal position.
    ///
    /// # Arguments
    ///
    /// * `column` — Zero-based terminal column to hit test.
    /// * `row` — Zero-based terminal row to hit test.
    /// * `delta` — Signed horizontal and vertical cell deltas.
    ///
    /// # Returns
    ///
    /// A [`bool`] indicating whether a positioned layout consumed the scroll.
    #[doc(hidden)]
    pub(crate) fn scroll_overflowing_at_position(
        &self,
        column: u16,
        row: u16,
        delta: crate::Axes<i16>,
    ) -> bool {
        self.with_component_mut(|component| {
            component.__scroll_overflowing_at_position(column, row, delta)
        })
    }

    /// Moves focus to the control under a terminal position.
    ///
    /// # Arguments
    ///
    /// * `column` — Zero-based terminal column to hit test.
    /// * `row` — Zero-based terminal row to hit test.
    ///
    /// # Returns
    ///
    /// A [`bool`] indicating whether a focusable control was found.
    #[doc(hidden)]
    pub(crate) fn focus_control_at_position(&self, column: u16, row: u16) -> bool {
        self.with_component_mut(|component| component.__focus_control_at_position(column, row))
    }

    /// Moves the first eligible Markdown boundary through cached history.
    ///
    /// # Arguments
    ///
    /// * `back` — Whether to move backward instead of forward.
    ///
    /// # Returns
    ///
    /// A [`bool`] indicating whether a Markdown boundary changed pages.
    #[doc(hidden)]
    pub(crate) fn navigate_markdown_history(&self, back: bool) -> bool {
        self.with_component_mut(|component| component.__navigate_markdown_history(back))
    }

    /// Returns whether these component boundaries contain the same component type.
    ///
    /// # Arguments
    ///
    /// * `other` — Component boundary considered as reconciliation input.
    ///
    /// # Returns
    ///
    /// A [`bool`] indicating whether descendant reconciliation may proceed.
    pub(crate) fn can_reconcile_from(&self, other: &Self) -> bool {
        self.inner.component_type == other.inner.component_type
    }

    /// Returns whether reconciliation may preserve the complete previous instance.
    ///
    /// # Arguments
    ///
    /// * `other` — Compatible previous component boundary.
    ///
    /// # Returns
    ///
    /// A [`bool`] indicating whether the previous component instance may be reused.
    fn can_preserve_instance_from(&self, other: &Self) -> bool {
        Rc::ptr_eq(&self.inner, &other.inner)
            || (self.inner.preserve_on_reconcile && other.inner.preserve_on_reconcile)
    }

    /// Reads the materialized component inside its persistent context scope.
    fn with_component<R>(&self, read: impl FnOnce(&AnyView) -> R) -> R {
        let component = self.component();

        self.inner.context.with(|| {
            let component = component.borrow();
            read(&component)
        })
    }

    /// Mutates the materialized component inside its persistent context scope.
    fn with_component_mut<R>(&self, write: impl FnOnce(&mut AnyView) -> R) -> R {
        let component = self.component();

        self.inner.context.with(|| {
            let mut component = component.borrow_mut();
            write(&mut component)
        })
    }

    /// Reads the materialized component inside a reset context scope.
    fn with_reset_component<R>(&self, read: impl FnOnce(&AnyView) -> R) -> R {
        let component = self.component();

        self.inner.context.with_reset(|| {
            let component = component.borrow();
            read(&component)
        })
    }

    /// Runs a render-context operation with this boundary's style policy.
    ///
    /// # Arguments
    ///
    /// * `ctx` — Parent rendering context supplied to this boundary.
    /// * `render` — Operation to run with inherited or isolated styles.
    ///
    /// # Returns
    ///
    /// An `R` value returned by `render`.
    fn with_style_scope<'buffer, R>(
        &self,
        ctx: &mut RenderCtx<'_, 'buffer>,
        render: impl FnOnce(&mut RenderCtx<'_, 'buffer>) -> R,
    ) -> R {
        if self.inner.isolate_styles {
            ctx.with_style_isolation(render)
        } else {
            render(ctx)
        }
    }

    /// Returns the shared mutable component, materializing lazy boundaries once.
    fn component(&self) -> SharedComponent {
        if let Some(component) = self.inner.component.borrow().as_ref() {
            return Rc::clone(component);
        }

        let factory = self
            .inner
            .factory
            .borrow_mut()
            .take()
            .expect("lazy component factory should be available");
        let component = factory();

        *self.inner.component.borrow_mut() = Some(component.clone());
        component
    }
}

impl WeakComponentView {
    /// Returns the mounted component when it is still alive.
    ///
    /// # Returns
    ///
    /// An optional [`ComponentView`] sharing the mounted component state.
    pub(crate) fn upgrade(&self) -> Option<ComponentView> {
        self.inner.upgrade().map(|inner| ComponentView { inner })
    }
}

impl fmt::Debug for ComponentView {
    /// Formats the component boundary without borrowing the stored component.
    ///
    /// # Arguments
    ///
    /// * `f` — Formatter receiving the debug representation.
    ///
    /// # Returns
    ///
    /// A [`fmt::Result`] indicating whether formatting succeeded.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("ComponentView").finish()
    }
}

impl PartialEq for ComponentView {
    fn eq(&self, other: &Self) -> bool {
        Rc::ptr_eq(&self.inner, &other.inner)
    }
}

impl View for ComponentView {
    crate::view::core::events::impl_builtin_event_dispatch!();

    fn render(&self, ctx: &mut RenderCtx<'_, '_>) -> Result<()> {
        ComponentView::render(self, ctx)
    }

    fn measure(
        &self,
        known_dimensions: LayoutSize<Option<f32>>,
        available_space: LayoutSize<AvailableSpace>,
        ctx: &mut RenderCtx<'_, '_>,
    ) -> LayoutSize<f32> {
        ComponentView::measure(self, known_dimensions, available_space, ctx)
    }

    fn as_any(&self) -> &dyn std::any::Any {
        self
    }

    fn as_any_mut(&mut self) -> &mut dyn std::any::Any {
        self
    }

    fn __visit_startup(&self, visitor: &mut dyn FnMut(&AnyView)) {
        self.with_component(|component| visitor(component));
    }

    fn __visit_layout_children(
        &self,
        ctx: &mut RenderCtx<'_, '_>,
        visitor: &mut dyn FnMut(&AnyView, &mut RenderCtx<'_, '_>),
    ) {
        self.with_reset_component(|component| {
            self.with_style_scope(ctx, |ctx| visitor(component, ctx));
        });
    }

    fn __visit_retained_children(
        &self,
        ctx: &mut RenderCtx<'_, '_>,
        visitor: &mut dyn FnMut(&AnyView, &mut RenderCtx<'_, '_>),
    ) {
        self.with_component(|component| {
            self.with_style_scope(ctx, |ctx| visitor(component, ctx));
        });
    }

    fn __is_layout_transparent(&self) -> bool {
        true
    }

    fn reconcile(&mut self, previous: &dyn View) {
        let Some(previous) = previous.as_any().downcast_ref::<Self>() else {
            return;
        };
        if !self.can_reconcile_from(previous) {
            return;
        }

        if self.can_preserve_instance_from(previous) {
            self.inner = previous.inner.clone();
            return;
        }

        let component = self.component();
        let previous_component = previous.component();
        self.inner.context.with(|| {
            component
                .borrow_mut()
                .reconcile_from(&previous_component.borrow());
        });
    }

    fn can_reconcile_from(&self, previous: &dyn View) -> bool {
        previous
            .as_any()
            .downcast_ref::<Self>()
            .is_some_and(|previous| ComponentView::can_reconcile_from(self, previous))
    }

    fn __dispatch_event(&mut self, event: &Event) -> Result<AppControl> {
        self.dispatch_event(event)
    }

    fn __dispatch_key_event(&mut self, key: KeyEvent) -> Result<KeyControl> {
        self.dispatch_key_event(key)
    }

    fn __flush_pending_input(&mut self) -> Option<AppControl> {
        self.flush_pending_input()
    }

    fn __focusable_count(&self) -> usize {
        self.focusable_count()
    }

    fn __focused_index_inner(&self, index: &mut usize) -> Option<usize> {
        self.focused_index_inner(index)
    }

    fn __set_focus_by_index_inner(&mut self, target: usize, index: &mut usize) {
        self.set_focus_by_index_inner(target, index);
    }

    fn __clear_hit_areas(&self) {
        self.clear_hit_areas();
    }

    fn __focusable_index_at_position_inner(
        &self,
        column: u16,
        row: u16,
        index: &mut usize,
    ) -> Option<(usize, u64)> {
        self.focusable_index_at_position_inner(column, row, index)
    }

    fn __focused_control_span(&self, ctx: &mut RenderCtx<'_, '_>) -> Option<(u32, u32)> {
        self.focused_control_span(ctx)
    }

    fn __activate_focused_button(&self) -> Result<Option<AppControl>> {
        self.activate_focused_button()
    }

    fn __handle_focused_input_key(&mut self, key: KeyEvent) -> Option<KeyControl> {
        self.handle_focused_input_key(key)
    }

    fn __focused_control(&self) -> Option<FocusedControl> {
        self.focused_control()
    }

    fn __handle_form_key(&mut self, key: KeyEvent) -> Option<KeyControl> {
        self.handle_form_key(key)
    }

    fn __scroll_first_overflowing(&mut self, delta: crate::Axes<i16>) -> bool {
        self.scroll_first_overflowing(delta)
    }

    fn __scroll_first_overflowing_to_top(&mut self) -> bool {
        self.scroll_first_overflowing_to_top()
    }

    fn __scroll_first_overflowing_to_bottom(&mut self) -> bool {
        self.scroll_first_overflowing_to_bottom()
    }

    fn __has_overflowing_scroll_target(&self) -> bool {
        self.has_overflowing_scroll_target()
    }

    fn __focus_control_at_position(&mut self, column: u16, row: u16) -> bool {
        self.focus_control_at_position(column, row)
    }

    fn __scroll_overflowing_at_position(
        &mut self,
        column: u16,
        row: u16,
        delta: crate::Axes<i16>,
    ) -> bool {
        self.scroll_overflowing_at_position(column, row, delta)
    }

    fn __scroll_target_at_position(
        &self,
        column: u16,
        row: u16,
        delta: crate::Axes<i16>,
    ) -> Option<u64> {
        self.with_component(|component| component.__scroll_target_at_position(column, row, delta))
    }

    fn __scroll_target_by_paint_order(&mut self, order: u64, delta: crate::Axes<i16>) -> bool {
        self.with_component_mut(|component| component.__scroll_target_by_paint_order(order, delta))
    }

    fn __set_scroll_to_top_key_pending(&self, pending: bool) -> bool {
        self.with_component(|component| component.__set_scroll_to_top_key_pending(pending))
    }

    fn __take_scroll_to_top_key_pending(&self) -> bool {
        self.with_component(AnyView::__take_scroll_to_top_key_pending)
    }

    fn __navigate_markdown_history(&mut self, back: bool) -> bool {
        self.navigate_markdown_history(back)
    }
}

/// Wraps a stateful view in a component boundary.
///
/// # Arguments
///
/// * `component` — View implementation that owns component state and context.
///
/// # Returns
///
/// An [`AnyView`] containing the component boundary.
pub fn component(component: impl View + 'static) -> AnyView {
    ComponentView::new(component).into_view()
}

/// Creates a lazy component boundary from a generated component constructor.
///
/// # Arguments
///
/// * `preserve_on_reconcile` — Whether matching generated component types may
///   retain the previous boundary.
/// * `factory` — Deferred component constructor.
///
/// # Returns
///
/// An [`AnyView`] containing the lazy component boundary.
pub(crate) fn component_factory<C>(
    preserve_on_reconcile: bool,
    factory: impl FnOnce() -> C + 'static,
) -> AnyView
where
    C: View + 'static,
{
    ComponentView::new_factory(preserve_on_reconcile, factory).into_view()
}
