//! Notices for values and fields omitted from a bounded resource reply.

use gpui_kit::{Context, IntoElement, ParentElement, Styled, component::Theme, div, px};

use super::ResourcePanel;
use crate::components::{
    field_row::{GROUP_ROW_PX, field_row_height},
    resource_form_model::{Control, FormField, FormRow},
};
use crate::tokens::{SPACE_2, SPACE_4, TYPE_BODY_SIZE, TYPE_LABEL_SIZE};

/// Extra height of the one-line "Cut value" note under a cut value.
/// Changing it moves the row of every cut field.
const CUT_NOTE_ROW_PX: f32 = 20.0;

/// Extra height of the one-line note under a choice whose script value is not in the list.
pub(super) const OFF_LIST_NOTE_ROW_PX: f32 = 22.0;

impl ResourcePanel {
    /// Height of one row, including a notice for a cut value.
    pub(super) fn row_height(&self, row: FormRow) -> f32 {
        match row {
            FormRow::Group(_) | FormRow::Section(_) => GROUP_ROW_PX,
            FormRow::Field(index) => {
                field_row_height(self.form.field(index).and_then(FormField::error))
                    + self.cut_row_height(index)
                    + self.off_list_row_height(index)
            }
        }
    }

    /// Marks values that were cut by the read action and whether later fields were omitted.
    pub fn set_truncation(
        &mut self,
        cut_values: impl IntoIterator<Item = String>,
        fields_truncated: bool,
        cx: &mut Context<Self>,
    ) {
        self.cut_values = cut_values.into_iter().collect();
        self.fields_truncated = fields_truncated;
        cx.notify();
    }

    pub(super) fn is_cut(&self, index: usize) -> bool {
        self.form
            .field(index)
            .is_some_and(|field| self.cut_values.contains(field.name()))
    }

    pub(super) fn cut_row_height(&self, index: usize) -> f32 {
        if self.is_cut(index) {
            CUT_NOTE_ROW_PX
        } else {
            0.0
        }
    }

    fn off_list_row_height(&self, index: usize) -> f32 {
        match self.form.field(index) {
            Some(field)
                if field.control() == Control::Choice
                    && !field.value().is_empty()
                    && !field
                        .spec()
                        .allowed
                        .iter()
                        .any(|value| value == field.value()) =>
            {
                OFF_LIST_NOTE_ROW_PX
            }
            _ => 0.0,
        }
    }

    pub(super) fn render_message(&self, text: String, theme: &Theme) -> impl IntoElement + use<> {
        div()
            .w_full()
            .p(px(SPACE_4))
            .whitespace_normal()
            .text_size(px(TYPE_BODY_SIZE))
            .text_color(theme.muted_foreground)
            .child(text)
    }

    pub(super) fn fields_limit_note(&self, theme: &Theme) -> impl IntoElement + use<> {
        div()
            .w_full()
            .px(px(SPACE_2))
            .text_size(px(TYPE_LABEL_SIZE))
            .text_color(theme.muted_foreground)
            .child("Some fields are missing from this panel. Editing is disabled. Open the script editor to see them all.")
    }
}
