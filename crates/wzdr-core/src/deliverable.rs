//! What a delivered file is to whoever opens it.

use std::path::Path;

/// The `Content-Type` a delivered file is shown with in a tab, from its name; `None` for every other
/// kind, which is downloaded. SVG is one of those: it is a document that runs scripts.
pub fn shown_as(name: &str) -> Option<&'static str> {
    let extension = Path::new(name).extension()?.to_str()?.to_ascii_lowercase();
    Some(match extension.as_str() {
        "html" | "htm" => "text/html; charset=utf-8",
        "pdf" => "application/pdf",
        "png" => "image/png",
        "jpg" | "jpeg" => "image/jpeg",
        "gif" => "image/gif",
        "webp" => "image/webp",
        "avif" => "image/avif",
        "bmp" => "image/bmp",
        "txt" | "md" | "markdown" | "log" | "csv" => "text/plain; charset=utf-8",
        _ => return None,
    })
}

#[cfg(test)]
mod tests {
    use super::shown_as;

    #[test]
    fn what_a_tab_shows_is_a_short_list_and_svg_is_not_on_it() {
        assert_eq!(shown_as("A.HTML"), Some("text/html; charset=utf-8"));
        assert_eq!(shown_as("guide.md"), Some("text/plain; charset=utf-8"));
        assert_eq!(shown_as("plan.pdf"), Some("application/pdf"));
        for other in
            ["logo.svg", "page.xhtml", "page.xml", "run.js", "archive.zip", "noext", ".html"]
        {
            assert_eq!(shown_as(other), None, "{other}");
        }
    }
}
