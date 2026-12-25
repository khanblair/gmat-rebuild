//! Which row of a sidebar tree is filled. A tree fills its selected row unless its owner says
//! otherwise: the window lights the row of the document in front, which is not always the
//! selected one. The selection stays the keyboard position and the target of the row's actions.

use gpui_kit::Context;

use super::{
    mission_tree::MissionTree, output_model::OutputSelection, output_tree::OutputTree,
    resource_tree::ResourceTree,
};

macro_rules! lit_row {
    ($tree:ty, $value:ty) => {
        impl $tree {
            /// Fills the row of `lit`, or no row, whatever the selection is.
            pub fn set_lit(&mut self, lit: Option<$value>, cx: &mut Context<Self>) {
                let lit = Some(lit);
                if self.lit != lit {
                    self.lit = lit;
                    cx.notify();
                }
            }

            /// The row that is filled.
            #[must_use]
            pub fn lit(&self) -> Option<&$value> {
                match &self.lit {
                    Some(lit) => lit.as_ref(),
                    None => self.selected.as_ref(),
                }
            }
        }
    };
}

lit_row!(ResourceTree, String);
lit_row!(MissionTree, Vec<usize>);
lit_row!(OutputTree, OutputSelection);
