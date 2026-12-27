//! Focused-descendant discovery and scroll adjustment.

use crate::view::core::render::{
    VerticalSpan, focused_control_span_for_view, resolve_style, reveal_span_offset,
};
use crate::view::{AnyView, StyleMetadata};
use crate::{Axes, Position, component::RenderCtx};

use super::{
    establishes_scrollport,
    geometry::{child_geometry, container_content_area},
    positioning::{child_paint_style, positioned_child_origin, translated_geometry},
};

/// Focused descendant bounds relative to a container content box.
#[derive(Clone, Copy)]
pub(super) struct FocusBounds {
    /// First occupied content column.
    pub(super) left: u32,
    /// Column after the focused bounds.
    pub(super) right: u32,
    /// First occupied content row.
    pub(super) top: u32,
    /// Row after the focused bounds.
    pub(super) bottom: u32,
}

/// Returns the focused control's vertical span inside computed child geometry.
///
/// # Arguments
///
/// * `children` — Child views searched for the focused control.
/// * `metadata` — Container metadata supplying computed content geometry.
/// * `ctx` — Render context used to reproduce inherited style and selector scopes.
///
/// # Returns
///
/// An optional [`VerticalSpan`] relative to the container border box after scrolling.
pub(crate) fn focused_control_span_for_container(
    children: &[AnyView],
    metadata: &StyleMetadata,
    ctx: &mut RenderCtx<'_, '_>,
) -> Option<VerticalSpan> {
    let bounds = projected_container_bounds(children, metadata, ctx)?;
    Some(VerticalSpan {
        top: bounds.top,
        bottom: bounds.bottom,
    })
}

fn projected_container_bounds(
    children: &[AnyView],
    metadata: &StyleMetadata,
    ctx: &mut RenderCtx<'_, '_>,
) -> Option<FocusBounds> {
    let bounds = focused_control_bounds_for_container(children, metadata, ctx)?;
    if children.iter().any(AnyView::__has_scroll_to_anchor_request) {
        return Some(bounds);
    }

    let geometry = ctx.layout_geometry();
    let current = metadata.scroll_offsets();
    let maximum = metadata.max_scroll_offsets();
    let project = |span: VerticalSpan, inset: u16, current, viewport, maximum| {
        let offset = u32::from(reveal_span_offset(current, span, viewport, maximum));
        let limit = if maximum > 0 {
            u32::from(viewport)
        } else {
            u32::MAX
        };
        let translate =
            |edge: u32| u32::from(inset).saturating_add(edge.saturating_sub(offset).min(limit));
        (translate(span.top), translate(span.bottom))
    };
    let (left, right) = project(
        VerticalSpan {
            top: bounds.left,
            bottom: bounds.right,
        },
        geometry.content_box.x.saturating_sub(geometry.border_box.x),
        current.x,
        geometry.viewport.width,
        maximum.x,
    );
    let (top, bottom) = project(
        VerticalSpan {
            top: bounds.top,
            bottom: bounds.bottom,
        },
        geometry.content_box.y.saturating_sub(geometry.border_box.y),
        current.y,
        geometry.viewport.height,
        maximum.y,
    );
    Some(FocusBounds {
        left,
        right,
        top,
        bottom,
    })
}

/// Returns the focused control's two-axis bounds inside computed child geometry.
///
/// # Arguments
///
/// * `children` — Child views searched for the focused control.
/// * `metadata` — Container metadata supplying computed content geometry.
/// * `ctx` — Render context used to reproduce inherited style and selector scopes.
///
/// # Returns
///
/// An optional [`FocusBounds`] relative to the container content box.
pub(super) fn focused_control_bounds_for_container(
    children: &[AnyView],
    metadata: &StyleMetadata,
    ctx: &mut RenderCtx<'_, '_>,
) -> Option<FocusBounds> {
    let style = resolve_style(metadata, ctx);
    let (content_area, layout_offset) = container_content_area(metadata, ctx);
    let offsets = metadata.scroll_offsets();
    let sticky_scrollport = if establishes_scrollport(
        style
            .overflow
            .unwrap_or_else(|| Axes::new(crate::Overflow::Visible, crate::Overflow::Auto)),
    ) {
        Some(ctx.layout_geometry().viewport.into())
    } else {
        ctx.sticky_scrollport()
    };
    ctx.with_area_inherited_style_and_selector_ancestor(
        content_area,
        style.inherited_values(),
        metadata.clone(),
        |ctx| {
            children
                .iter()
                .filter(|child| child.__has_scroll_to_anchor_request())
                .chain(
                    children
                        .iter()
                        .filter(|child| !child.__has_scroll_to_anchor_request()),
                )
                .find_map(|child| {
                    let (position, _, insets, _) = child_paint_style(child, ctx);
                    if position == Position::Fixed {
                        return None;
                    }
                    let geometry = child_geometry(
                        child,
                        content_area,
                        ctx.layout_geometry().clip,
                        layout_offset,
                        ctx,
                    );
                    let (left, top) = positioned_child_origin(
                        geometry.border_box,
                        offsets,
                        position,
                        sticky_scrollport,
                        insets,
                        ctx.viewport_size(),
                    );
                    // Keep a child's box and insets intact when its current painted origin
                    // is negative. Its scroll translation is applied to the parent offset.
                    let geometry = if position == Position::Sticky {
                        translated_geometry(geometry, left.max(0), top.max(0))
                    } else {
                        geometry
                    };
                    let x_offset = content_offset(left, content_area.x, offsets.x);
                    let y_offset = content_offset(top, content_area.y, offsets.y);
                    with_child_geometry(child, geometry, ctx, |ctx| {
                        let bounds = focused_bounds_for_child(child, ctx)?;
                        Some(FocusBounds {
                            left: x_offset.saturating_add(bounds.left),
                            right: x_offset.saturating_add(bounds.right),
                            top: y_offset.saturating_add(bounds.top),
                            bottom: y_offset.saturating_add(bounds.bottom),
                        })
                    })
                })
        },
    )
}

/// Finds a target inside a transparent fragment using the same geometry as paint.
pub(crate) fn focused_fragment_bounds(
    children: &[AnyView],
    ctx: &mut RenderCtx<'_, '_>,
) -> Option<FocusBounds> {
    let assigned = ctx.layout_geometry();
    let geometries = super::fragment_child_geometries(children, ctx);
    children
        .iter()
        .zip(geometries)
        .find_map(|(child, geometry)| {
            if child_paint_style(child, ctx).0 == Position::Fixed {
                return None;
            }
            let x = u32::from(geometry.border_box.x.saturating_sub(assigned.border_box.x));
            let y = u32::from(geometry.border_box.y.saturating_sub(assigned.border_box.y));
            let bounds = with_child_geometry(child, geometry, ctx, |ctx| {
                focused_bounds_for_child(child, ctx)
            })?;
            Some(FocusBounds {
                left: x.saturating_add(bounds.left),
                right: x.saturating_add(bounds.right),
                top: y.saturating_add(bounds.top),
                bottom: y.saturating_add(bounds.bottom),
            })
        })
}

fn focused_bounds_for_child(child: &AnyView, ctx: &mut RenderCtx<'_, '_>) -> Option<FocusBounds> {
    use crate::View;
    if let Some(fragment) = child
        .as_view()
        .as_any()
        .downcast_ref::<crate::__private::Fragment>()
    {
        return focused_fragment_bounds(fragment.children(), ctx);
    }
    let view = child.as_view();
    if view.__is_layout_transparent() {
        let area = ctx.area();
        let clip = ctx.layout_geometry().clip;
        let mut bounds = None;
        view.__visit_retained_children(ctx, &mut |nested, ctx| {
            if bounds.is_none() && child_paint_style(nested, ctx).0 != Position::Fixed {
                let geometry = child_geometry(nested, area, clip, (0, 0), ctx);
                let geometry = translated_geometry(geometry, i32::from(area.x), i32::from(area.y));
                bounds = with_child_geometry(nested, geometry, ctx, |ctx| {
                    focused_bounds_for_child(nested, ctx)
                });
            }
        });
        if bounds.is_some() {
            return bounds;
        }
    }

    if let Some(metadata) = child.style_metadata()
        && !metadata.is_layout_hidden()
        && (child.downcast_ref::<crate::DivView>().is_some()
            || child.downcast_ref::<crate::BlockView>().is_some()
            || child.downcast_ref::<crate::FormView>().is_some()
            || child.downcast_ref::<crate::ListItemView>().is_some())
    {
        return projected_container_bounds(view.children(), metadata, ctx);
    }

    if !child.__has_scroll_to_anchor_request() {
        let rect = child
            .downcast_ref::<crate::ParagraphView>()
            .and_then(|view| view.focused_inline_link_rect(ctx))
            .or_else(|| {
                child
                    .downcast_ref::<crate::HeadingView>()
                    .and_then(|view| view.focused_inline_link_rect(ctx))
            });
        if let Some(rect) = rect {
            let area = ctx.area();
            return Some(FocusBounds {
                left: u32::from(rect.x.saturating_sub(area.x)),
                right: u32::from(rect.right().saturating_sub(area.x)),
                top: u32::from(rect.y.saturating_sub(area.y)),
                bottom: u32::from(rect.bottom().saturating_sub(area.y)),
            });
        }
    }

    focused_or_anchor_span_for_view(child, ctx).map(|span| FocusBounds {
        left: 0,
        right: u32::from(ctx.area().width),
        top: span.top,
        bottom: span.bottom,
    })
}

/// Converts one final terminal coordinate back into parent content coordinates.
///
/// # Arguments
///
/// * `position` — Signed final terminal coordinate on one axis.
/// * `content_start` — Parent content-box start on the same axis.
/// * `scroll_offset` — Parent scroll offset on the same axis.
///
/// # Returns
///
/// A `u32` content coordinate suitable for retained scroll calculations.
fn content_offset(position: i32, content_start: u16, scroll_offset: u16) -> u32 {
    let offset = position
        .saturating_sub(i32::from(content_start))
        .saturating_add(i32::from(scroll_offset))
        .max(0);
    u32::try_from(offset).unwrap_or(u32::MAX)
}

/// Runs focused-descendant discovery with one child's final painted geometry.
///
/// # Arguments
///
/// * `child` — Child view searched for focused or anchor content.
/// * `geometry` — Final translated geometry assigned to the child.
/// * `ctx` — Parent render context reproducing style ancestry.
/// * `find` — Callback performing focused-descendant discovery.
///
/// # Returns
///
/// An `R` value returned by `find`.
fn with_child_geometry<R>(
    child: &AnyView,
    geometry: crate::LayoutGeometry,
    ctx: &mut RenderCtx<'_, '_>,
    find: impl FnOnce(&mut RenderCtx<'_, '_>) -> R,
) -> R {
    if let Some(metadata) = child.style_metadata() {
        ctx.with_layout_geometry(geometry, metadata, find)
    } else {
        ctx.with_area(geometry.border_box, find)
    }
}

/// Moves the horizontal offset just enough to reveal focused bounds.
///
/// # Arguments
///
/// * `metadata` — Container metadata owning the retained offsets.
/// * `bounds` — Focused descendant bounds in content coordinates.
/// * `viewport_width` — Visible content width after gutters.
/// * `maximum` — Largest permitted horizontal offset.
pub(super) fn scroll_horizontal_bounds_into_view(
    metadata: &StyleMetadata,
    bounds: FocusBounds,
    viewport_width: u16,
    maximum: u16,
) {
    let mut offsets = metadata.scroll_offsets();
    offsets.x = reveal_span_offset(
        offsets.x,
        VerticalSpan {
            top: bounds.left,
            bottom: bounds.right,
        },
        viewport_width,
        maximum,
    );
    metadata.set_scroll_offsets(offsets);
}

/// Returns the focused-control or scroll-anchor span for one child view.
///
/// # Arguments
///
/// * `view` — Child view searched for the focused control or scroll anchor.
/// * `ctx` — Render context defining the child's retained area.
///
/// # Returns
///
/// An optional [`VerticalSpan`] when the child contains a focused control or
/// requests anchor scrolling.
fn focused_or_anchor_span_for_view(
    view: &AnyView,
    ctx: &mut RenderCtx<'_, '_>,
) -> Option<VerticalSpan> {
    if view
        .style_metadata()
        .is_some_and(StyleMetadata::scroll_to_anchor_requested)
    {
        return Some(VerticalSpan {
            top: 0,
            bottom: u32::from(ctx.area().height),
        });
    }

    focused_control_span_for_view(view, ctx)
}
