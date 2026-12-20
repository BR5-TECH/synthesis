//! FDS-FR-SOHD: the text of a proof page with its markup removed.

/// The text of an HTML page: the content of `script` and `style` elements and
/// each tag are removed, the common entities are decoded, and the blank space
/// is closed up. Pure.
pub fn text_of_html(html: &str) -> String {
    let mut out = String::with_capacity(html.len() / 2);
    let lower = html.to_ascii_lowercase();
    let mut i = 0;
    while i < html.len() {
        let rest = &lower[i..];
        if rest.starts_with("<script") || rest.starts_with("<style") {
            let close = if rest.starts_with("<script") { "</script>" } else { "</style>" };
            i = match rest.find(close) {
                Some(end) => i + end + close.len(),
                None => html.len(),
            };
            continue;
        }
        if rest.starts_with('<') {
            i = match rest.find('>') {
                Some(end) => i + end + 1,
                None => html.len(),
            };
            out.push(' ');
            continue;
        }
        let next = rest.find('<').map_or(html.len(), |n| i + n);
        out.push_str(&html[i..next]);
        i = next;
    }
    let decoded = out
        .replace("&nbsp;", " ")
        .replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&quot;", "\"")
        .replace("&#39;", "'")
        .replace("&amp;", "&");
    decoded
        .lines()
        .map(|l| l.split_whitespace().collect::<Vec<_>>().join(" "))
        .filter(|l| !l.is_empty())
        .collect::<Vec<_>>()
        .join("\n")
}

#[cfg(test)]
mod tests {
    use super::text_of_html;

    /// FDS-FR-SOHD: the proof is text with its markup removed.
    #[test]
    fn markup_scripts_and_styles_are_removed() {
        let html = "<html><head><style>p{color:red}</style><script>var a = 1;</script></head>\
                    <body><h1>Proof</h1>\n<p>Login &amp; logout <b>work</b>.</p></body></html>";
        assert_eq!(text_of_html(html), "Proof\nLogin & logout work .");
    }
}
