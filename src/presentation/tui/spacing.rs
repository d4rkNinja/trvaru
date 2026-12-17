//! Gestalt spacing tokens for the TUI.
//!
//! The desktop spacing system uses a 4px base unit
//! (`docs/design/spacing-and-sizing.md`). Terminal cells are the TUI's
//! layout unit, so the same relationships are expressed in whole cells:
//! one cell is the tight proximity step, and every larger step remains a
//! whole multiple of that unit. Screens assign these tokens by logical
//! relationship (proximity, grouping, nesting, section separation), not
//! by copying a nearby literal. A token is added only together with its
//! first consumer; the wider desktop steps (group/stack/columns/panel-lg/
//! page insets) join when a screen first needs that relationship.

/// Tight proximity inside one label/value pair or control; also the
/// single blank row/column between panes.
pub(crate) const GROUP_TIGHT: u16 = 1;
/// Blocks inside one section; also the minimum height a pane region
/// needs to keep its header and one data row.
pub(crate) const SECTION: u16 = 3;
/// Lower bound for a wrapping metadata header one level inside the
/// details pane.
pub(crate) const PANEL: u16 = 3;

#[cfg(test)]
mod tests {
    use super::{GROUP_TIGHT, PANEL, SECTION};

    #[test]
    fn spacing_tokens_are_whole_cell_multiples_in_relationship_order() {
        const {
            assert!(GROUP_TIGHT == 1);
            assert!(SECTION == 3);
            assert!(PANEL == 3);
            assert!(GROUP_TIGHT < SECTION);
            assert!(GROUP_TIGHT < PANEL);
        }
    }
}
