//! The READMEs' key reference, generated from the key map
//! (`crate::keymap::MAIN`, `crate::keymap::ACTIONS_MENU`) and the language
//! layer, like the help: a test keeps the block between the markers in
//! `README.md` (English) and `docs/README_HU.md` (Hungarian) equal to it.
//! `UPDATE_README=1 cargo test -p tuti-tui readme` rewrites the blocks.

use crate::i18n::{En, Hu, Messages};
use crate::keymap::{Key, Section, ACTIONS_MENU, MAIN};

const BEGIN: &str = "<!-- BEGIN GENERATED KEYS: UPDATE_README=1 cargo test -p tuti-tui readme -->";
const END: &str = "<!-- END GENERATED KEYS -->";

const SECTIONS: [Section; 3] = [Section::Navigation, Section::General, Section::Documents];

/// The words of the generated block that the UI itself does not show
struct Words {
    key: &'static str,
    action: &'static str,
    then: &'static str,
}

fn keys_markdown(keys: &[Key]) -> String {
    keys.iter()
        .map(|key| format!("`{}`", key.label()))
        .collect::<Vec<_>>()
        .join(" / ")
}

/// The key reference of one language, without the markers
fn reference(messages: &dyn Messages, words: &Words) -> String {
    let header = format!("| {} | {} |\n|-----|--------|\n", words.key, words.action);
    let mut out = String::new();
    for section in SECTIONS {
        out.push_str(&format!(
            "### {}\n\n{header}",
            messages.section_title(section)
        ));
        for binding in MAIN.iter().filter(|binding| binding.section == section) {
            out.push_str(&format!(
                "| {} | {} |\n",
                keys_markdown(binding.keys),
                messages.action_label(binding.action)
            ));
        }
        out.push('\n');
    }
    out.push_str(&format!(
        "### {} (`a`)\n\n{header}",
        messages.actions_title()
    ));
    for (key, action) in ACTIONS_MENU {
        out.push_str(&format!(
            "| `a` {} `{}` | {} |\n",
            words.then,
            Key::Char(*key).label(),
            messages.action_label(*action)
        ));
    }
    out.push_str(&format!("\n{}\n", messages.help_menu_note()));
    out
}

/// `text` with the block between the markers replaced by `block`
fn with_block(text: &str, block: &str) -> Option<String> {
    let start = text.find(BEGIN)? + BEGIN.len();
    let end = start + text[start..].find(END)?;
    Some(format!("{}\n\n{block}\n{}", &text[..start], &text[end..]))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::Path;

    fn check(relative: &str, messages: &dyn Messages, words: &Words) {
        let path = Path::new(env!("CARGO_MANIFEST_DIR")).join(relative);
        let text = std::fs::read_to_string(&path).unwrap();
        let expected = with_block(&text, &reference(messages, words))
            .unwrap_or_else(|| panic!("{relative}: no {BEGIN} … {END} block"));
        if std::env::var_os("UPDATE_README").is_some() {
            std::fs::write(&path, &expected).unwrap();
            return;
        }
        // Compared line by line, so a CRLF checkout (Windows) still matches
        assert!(
            text.lines().eq(expected.lines()),
            "{relative}: the key reference differs from the key map; \
             rewrite it with UPDATE_README=1 cargo test -p tuti-tui readme"
        );
    }

    #[test]
    fn test_readme_key_reference_matches_the_key_map() {
        check(
            "README.md",
            &En,
            &Words {
                key: "Key",
                action: "Action",
                then: "then",
            },
        );
        check(
            "docs/README_HU.md",
            &Hu,
            &Words {
                key: "Billentyű",
                action: "Művelet",
                then: "majd",
            },
        );
    }

    /// Every binding and menu entry is in the block, and the block is
    /// replaced, not appended to
    #[test]
    fn test_readme_block_lists_every_binding_once() {
        let words = Words {
            key: "K",
            action: "A",
            then: "then",
        };
        let block = reference(&En, &words);
        for binding in MAIN {
            assert!(block.contains(&format!(
                "| {} | {} |",
                keys_markdown(binding.keys),
                En.action_label(binding.action)
            )));
        }
        for (key, action) in ACTIONS_MENU {
            assert!(block.contains(&format!(
                "`{}` | {} |",
                Key::Char(*key).label(),
                En.action_label(*action)
            )));
        }
        let text = format!("before\n{BEGIN}\nold\n{END}\nafter\n");
        let once = with_block(&text, &block).unwrap();
        assert_eq!(with_block(&once, &block).unwrap(), once);
        assert!(!once.contains("\nold\n") && once.ends_with(&format!("{END}\nafter\n")));
        assert_eq!(with_block("no markers", &block), None);
    }
}
