//! Pure row helpers for `ResourceTree`: labels, icons and the content of group and resource rows.

use gpui_kit::{
    App, IntoElement, ParentElement, Styled,
    assets::IconName as LucideIcon,
    component::{ActiveTheme as _, h_flex},
    div, px,
};

use crate::{
    components::{
        outline_row::{RowParts, outline_row_content},
        resource_tree_model::{ResourceGroup, ResourceItem, ResourceRow},
    },
    icons::Glyph,
};

/// Space left of a group heading, and of a resource under it.
const GROUP_PAD: f32 = 6.0;
const ITEM_PAD: f32 = 34.0;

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

/// The icon of each group, in the sidebar and on its resources' tabs.
pub fn resource_group_glyph(group: ResourceGroup) -> Glyph {
    match group {
        ResourceGroup::Spacecraft | ResourceGroup::Formations => Glyph::Sat,
        ResourceGroup::GroundStation | ResourceGroup::CoordinateSystems => Glyph::Map,
        ResourceGroup::Hardware => Glyph::Hw,
        ResourceGroup::Burns => Glyph::Flame,
        ResourceGroup::Propagators => Glyph::Orbit,
        ResourceGroup::SolarSystem => Glyph::Sun,
        ResourceGroup::Solvers | ResourceGroup::Variables => Glyph::Calc,
        ResourceGroup::Output => Glyph::Chart,
        ResourceGroup::Interfaces => Glyph::Bolt,
        ResourceGroup::EventLocators => Glyph::Eye,
        ResourceGroup::Functions => Glyph::List,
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
    query: &str,
    cx: &App,
) -> impl IntoElement + use<> {
    let mut parts = RowParts::new(GROUP_PAD, group.title());
    parts.chevron = Some(expanded);
    parts.glyph = Some((resource_group_glyph(group), None));
    parts.meta = Some(count.to_string().into());
    parts.query = query.to_owned();
    outline_row_content(parts, cx)
}

/// Content of a resource row: its icon and name at the left, its type at the right in the muted
/// colour, and the error icon and word after the type when it has one.
pub(super) fn item_row_content(
    item: &ResourceItem,
    query: &str,
    cx: &App,
) -> impl IntoElement + use<> {
    let danger = cx.theme().danger;
    let mut parts = RowParts::new(ITEM_PAD, item.name.clone());
    parts.glyph = Some((resource_group_glyph(item.group), None));
    parts.meta = Some(item.type_name.clone().into());
    parts.query = query.to_owned();
    if item.error.is_some() {
        parts.color = Some(danger);
        parts.trailing = Some(
            h_flex()
                .gap(px(4.0))
                .text_color(danger)
                .child(Glyph::Err.icon(12.0))
                .child(div().text_size(px(11.0)).child("Error"))
                .into_any_element(),
        );
    }
    outline_row_content(parts, cx)
}
