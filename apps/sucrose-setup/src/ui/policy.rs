//! The privacy policy section the consent page shows (D-42; the SignPath Foundation rule that the installer displays the policy).
//!
//! The text is the "The new app" section of `.github/PRIVACY_POLICY.md`, embedded at build time, so the page shows what the same build
//! of the repository publishes. It is shown as plain text in English, as the policy file is.

/// The whole privacy policy of the repository.
pub const POLICY: &str = include_str!("../../../../.github/PRIVACY_POLICY.md");

/// The heading line that opens the section of the new app.
const SECTION_HEADING: &str = "## The new app";

/// The section of the new app as plain text: from the line after its heading to the next `## ` heading, without Markdown marks.
#[must_use]
pub fn new_app_section() -> String {
    section_of(POLICY)
}

/// The section of `policy`; empty when it has none.
fn section_of(_policy: &str) -> String {
    String::new()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_policy_section_is_the_new_app_section_without_markdown_marks() {
        let section = new_app_section();
        assert!(
            section.starts_with("This section applies to the new Sucrose app."),
            "the heading is not part of the text: {:?}",
            section.chars().take(60).collect::<String>()
        );
        assert!(section.contains("Nothing is sent before you choose"), "the sub-headings stay as lines");
        assert!(section.contains("two switches, Automatic Error Reporting and Share Usage Statistics"), "bold marks are gone");
        assert!(section.contains("\u{2022} Online heartbeat:"), "a list item has a bullet");
        for mark in ["**", "###", "`", "\n- "] {
            assert!(!section.contains(mark), "{mark:?} is a Markdown mark");
        }
        assert!(!section.contains("Information You Provide"), "the next `## ` section is not part of it");
        assert!(!section.contains("\n\n\n"), "paragraphs are one blank line apart");
        assert!(POLICY.contains("## The new app"), "the section exists in the embedded file");
    }

    #[test]
    fn a_policy_without_the_section_gives_no_text() {
        assert!(section_of("# Privacy Policy\n\nText\n").is_empty());
    }
}
