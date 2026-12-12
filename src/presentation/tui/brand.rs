//! Trvaru terminal brand: the pixel-T mark and wordmark as text.
//!
//! Mirrors the desktop geometry in
//! `desktop/frontend/src/components/brand-geometry.ts` on the same 13x11
//! grid: solid crossbar with chamfered corners, 3-wide stem, and the
//! signature pixel fall down-left from the stem foot. The compact form
//! dissolves one step earlier so it stays legible in a status line.

/// Product display name used by every terminal surface.
pub(crate) const PRODUCT_NAME: &str = "Trvaru";
/// Product tagline used by the CLI about and the TUI help header.
pub(crate) const PRODUCT_TAGLINE: &str = "Trusted Vault Runtime";
/// Environment toggle that opts out of TUI transitions.
pub(crate) const REDUCED_MOTION_ENV: &str = "TRVARU_REDUCED_MOTION";

/// One pixel-T glyph row on the 13-wide grid (`#` filled, `.` empty),
/// full variant. The last two rows are the pixel fall.
pub(crate) const T_ROWS_FULL: [&str; 11] = [
    "  #########  ",
    " ########### ",
    "#############",
    " #####       ",
    "  #####      ",
    "  #####      ",
    "  #####      ",
    "  #####      ",
    "  #####      ",
    "   ###       ",
    "  ##         ",
];

/// Compact variant: the fall starts a row earlier and steps wider, so the
/// mark reads at small sizes (status line, 16px-class surfaces).
pub(crate) const T_ROWS_COMPACT: [&str; 11] = [
    "  #########  ",
    " ########### ",
    "#############",
    " #####       ",
    "  #####      ",
    "  #####      ",
    "  #####      ",
    "  #####      ",
    "  ####       ",
    "  ##         ",
    "  #          ",
];

/// ASCII fallback of the compact mark for `--ascii` terminals: `#`/`+`
/// keep the pixel discipline with printable-only glyphs.
pub(crate) const T_ROWS_ASCII: [&str; 11] = [
    "  +++++++++  ",
    " +++++++++++ ",
    "+++++++++++++",
    " +++++       ",
    "  +++++      ",
    "  +++++      ",
    "  +++++      ",
    "  +++++      ",
    "  ++++       ",
    "  ++         ",
    "  +          ",
];

/// Renders the pixel-T as an 11-line block (trailing spaces trimmed).
/// Used by the too-small-terminal notice so the identity survives even
/// when the workspace cannot fit.
#[must_use]
pub(crate) fn t_block(rows: &[&str; 11]) -> String {
    rows.iter()
        .map(|row| row.trim_end())
        .collect::<Vec<_>>()
        .join("\n")
}

/// One-line terminal identity: the compact mark's crossbar hint plus the
/// wordmark. Used where a full block cannot fit (the navigation row).
pub(crate) const NAV_IDENTITY: &str = "Trvaru";

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn t_rows_are_on_the_shared_13_wide_grid() {
        for rows in [&T_ROWS_FULL, &T_ROWS_COMPACT, &T_ROWS_ASCII] {
            for row in rows {
                assert_eq!(row.chars().count(), 13, "row {row:?} must be 13 cells");
            }
        }
    }

    #[test]
    fn full_t_has_solid_bar_stem_and_pixel_fall() {
        assert_eq!(T_ROWS_FULL[2], "#############");
        assert!(T_ROWS_FULL[4].contains("#####"));
        // The fall steps down-left and never widens again.
        assert!(T_ROWS_FULL[9].contains("###"));
        assert!(T_ROWS_FULL[10].trim_start().starts_with("##"));
    }

    #[test]
    fn compact_dissolves_earlier_than_full() {
        assert_ne!(T_ROWS_COMPACT[8], T_ROWS_FULL[8]);
        assert_eq!(T_ROWS_COMPACT[10].trim(), "#");
    }

    #[test]
    fn ascii_variant_is_printable_only() {
        for row in T_ROWS_ASCII {
            assert!(row.chars().all(|c| c == ' ' || c == '+'));
        }
    }

    #[test]
    fn block_trims_trailing_spaces() {
        let block = t_block(&T_ROWS_FULL);
        assert_eq!(block.lines().count(), 11);
        assert!(block.lines().all(|line| !line.ends_with(' ')));
    }
}
