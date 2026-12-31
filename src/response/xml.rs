use super::XmlRow;

pub(super) fn xml(text: &str) -> Result<Vec<XmlRow>, String> {
    let options = roxmltree::ParsingOptions {
        allow_dtd: false,
        nodes_limit: 5000,
    };
    let document = roxmltree::Document::parse_with_options(text, options)
        .map_err(|error| error.to_string())?;
    let mut rows = Vec::new();
    let mut indices = std::collections::HashMap::new();
    for node in document
        .descendants()
        .filter(|node| node.is_element() || node.is_text())
    {
        if node.is_text() && node.text().unwrap_or_default().trim().is_empty() {
            continue;
        }
        if rows.len() >= 2000 || node.ancestors().take(81).count() >= 81 {
            return Err("XML exceeds the tree limit of 2,000 nodes or 80 levels.".into());
        }
        let parent = node
            .parent()
            .and_then(|parent| indices.get(&parent.id()))
            .copied();
        let (label, value) = if node.is_element() {
            let tag = node.tag_name();
            let label = qualified(
                node.lookup_prefix(tag.namespace().unwrap_or_default()),
                tag.name(),
            );
            let value = node
                .attributes()
                .map(|attr| {
                    format!(
                        "{}=\"{}\"",
                        qualified(
                            node.lookup_prefix(attr.namespace().unwrap_or_default()),
                            attr.name()
                        ),
                        attr.value()
                    )
                })
                .collect::<Vec<_>>()
                .join("  ");
            (label, value)
        } else {
            ("#text".into(), node.text().unwrap_or_default().into())
        };
        indices.insert(node.id(), rows.len());
        rows.push(XmlRow {
            parent,
            label,
            value,
        });
    }
    Ok(rows)
}

fn qualified(prefix: Option<&str>, name: &str) -> String {
    prefix.map_or_else(|| name.to_owned(), |prefix| format!("{prefix}:{name}"))
}
