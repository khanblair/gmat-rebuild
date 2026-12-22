//! Pure row helpers for `ResourceTree`: labels, icons and the content of group and resource rows.

use gpui_kit::{
    IntoElement, ParentElement, Styled,
    assets::IconName as LucideIcon,
    component::{Icon, Sizable as _, Theme, h_flex},
    div, px,
};

use crate::{
    components::resource_tree_model::{ResourceGroup, ResourceItem, ResourceRow},
    tokens::{ICON_SMALL, SPACE_1, TYPE_DENSE_SIZE},
};

/// The fixed Lucide icon for each group, as recorded in `docs/ui-registry.md`.
pub(super) fn group_icon(group: ResourceGroup) -> LucideIcon {
    match group {
        ResourceGroup::Spacecraft => LucideIcon::Satellite,
        ResourceGroup::Formations => LucideIcon::Users,
        ResourceGroup::GroundStation => LucideIcon::RadioTower,
        ResourceGroup::Hardware => LucideIcon::Cpu,
        ResourceGroup::Burns => LucideIcon::Flame,
        ResourceGroup::Propagators => LucideIcon::Orbit,
        ResourceGroup::SolarSystem => LucideIcon::Sun,
        ResourceGroup::Solvers => LucideIcon::Calculator,
        ResourceGroup::Output => LucideIcon::ChartLine,
        ResourceGroup::Interfaces => LucideIcon::Plug,
        ResourceGroup::Variables => LucideIcon::Variable,
        ResourceGroup::CoordinateSystems => LucideIcon::Axis3d,
        ResourceGroup::EventLocators => LucideIcon::Crosshair,
        ResourceGroup::Functions => LucideIcon::SquareFunction,
    }
}

/// The accessible name of a row, with the state in words.
pub(super) fn row_label(row: &ResourceRow, resources: &[ResourceItem]) -> String {
    match row {
        ResourceRow::Group {
            group,
            count,
            expanded,
        } => {
            let state = if *expanded { "expanded" } else { "collapsed" };
            format!("{}, {count} resources, {state}", group.title())
        }
        ResourceRow::Item { index, .. } => match resources.get(*index) {
            Some(item) => match &item.error {
                Some(message) => format!("{}, {}, error: {message}", item.name, item.type_name),
                None => format!("{}, {}", item.name, item.type_name),
            },
            None => String::new(),
        },
    }
}

/// Content of a group heading: disclosure arrow, group icon, title and count.
pub(super) fn group_row_content(
    group: ResourceGroup,
    count: usize,
    expanded: bool,
    theme: &Theme,
) -> impl IntoElement + use<> {
    let disclosure = if expanded {
        LucideIcon::ChevronDown
    } else {
        LucideIcon::ChevronRight
    };
    h_flex()
        .w_full()
        .min_w_0()
        .gap(px(SPACE_1))
        .text_size(px(TYPE_DENSE_SIZE))
        .text_color(theme.foreground)
        .child(
            Icon::new(disclosure)
                .with_size(px(ICON_SMALL))
                .text_color(theme.foreground),
        )
        .child(
            Icon::new(group_icon(group))
                .with_size(px(ICON_SMALL))
                .text_color(theme.foreground),
        )
        .child(div().flex_1().min_w_0().truncate().child(group.title()))
        .child(div().child(count.to_string()))
}

/// Content of a resource row: its name and type, and the error icon and word when it has one.
pub(super) fn item_row_content(item: &ResourceItem, theme: &Theme) -> impl IntoElement + use<> {
    let label = format!("{} ({})", item.name, item.type_name);
    let row = h_flex()
        .w_full()
        .min_w_0()
        .gap(px(SPACE_1))
        .pl(px(ICON_SMALL + SPACE_1 * 2.0))
        .text_size(px(TYPE_DENSE_SIZE))
        .text_color(theme.foreground)
        .child(div().flex_1().min_w_0().truncate().child(label));
    match item.error {
        Some(_) => row.child(
            h_flex()
                .flex_none()
                .gap(px(SPACE_1))
                .child(
                    Icon::new(LucideIcon::CircleX)
                        .with_size(px(ICON_SMALL))
                        .text_color(theme.foreground),
                )
                .child("Error"),
        ),
        None => row,
    }
}
