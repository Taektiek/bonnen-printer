use super::model::TextBlock;

/// Which style toggle the user just changed, so conflicting SP300 hardware modes
/// can be resolved deterministically in favor of the user's latest choice.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StyleToggle {
    Highlighted,
    Underline,
    Upperline,
    Inverted,
    DoubleHeight,
}

/// Enforce Star SP300 hardware rules on a `TextBlock` (Manual pp. 35, 36, 45).
///
/// Rules enforced:
/// 1. Highlighted (`ESC 4`) is mutually exclusive with Underline (`ESC -`),
///    Upperline (`ESC _`), and Inverted (`<SI>`).
/// 2. Vertical expanded / Double-Height (`ESC h 1`) cannot be combined with Inverted (`<SI>`).
pub fn enforce_text_block_rules(block: &mut TextBlock, changed: Option<StyleToggle>) {
    match changed {
        Some(StyleToggle::Highlighted) if block.style.highlighted => {
            block.style.underline = false;
            block.style.upperline = false;
            block.inverted = false;
        }
        Some(StyleToggle::Underline) if block.style.underline => {
            block.style.highlighted = false;
        }
        Some(StyleToggle::Upperline) if block.style.upperline => {
            block.style.highlighted = false;
        }
        Some(StyleToggle::Inverted) if block.inverted => {
            block.style.highlighted = false;
            block.style.double_height = false;
        }
        Some(StyleToggle::DoubleHeight) if block.style.double_height => {
            block.inverted = false;
        }
        _ => {
            // General invariant cleanup when loading or validating without a specific toggle
            if block.style.highlighted {
                block.style.underline = false;
                block.style.upperline = false;
                block.inverted = false;
            }
            if block.inverted {
                block.style.double_height = false;
            }
        }
    }
}

/// Returns a Dutch explanation if a style toggle is currently disabled/exclusive.
pub fn conflict_hint_nl(block: &TextBlock, target: StyleToggle) -> Option<&'static str> {
    match target {
        StyleToggle::Highlighted
            if block.style.underline || block.style.upperline || block.inverted =>
        {
            Some("Gemarkeerd (ESC 4) kan niet samen met onderstreept, bovenstreept of omgekeerd.")
        }
        StyleToggle::Underline | StyleToggle::Upperline if block.style.highlighted => {
            Some("Kan niet gecombineerd worden met gemarkeerde tekst (ESC 4).")
        }
        StyleToggle::Inverted if block.style.highlighted => {
            Some("Omgekeerd printen (<SI>) kan niet samen met gemarkeerd (ESC 4).")
        }
        StyleToggle::Inverted if block.style.double_height => {
            Some("Omgekeerd printen (<SI>) kan niet samen met dubbel-hoog (ESC h 1).")
        }
        StyleToggle::DoubleHeight if block.inverted => {
            Some("Dubbel-hoog (ESC h 1) kan niet samen met omgekeerd printen (<SI>).")
        }
        _ => None,
    }
}
