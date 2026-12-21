//! Structured form of a script failure, shared by the MCP server, the CLI and the HTTP server.

/// `{"diagnostics":[..]}` for a script that failed to evaluate, classified from its message.
pub fn diagnostics_json(message: &str) -> String {
    let part = message
        .split_once("invariant violation on '")
        .and_then(|(_, rest)| rest.split_once('\''))
        .map(|(part, _)| part);
    let code = if part.is_some() || message.contains("SCULTA_BOOLEAN_APPROXIMATE") {
        "VALIDATION_FAILED"
    } else if ["work limit", "time limit", "maximum statement limit"]
        .iter()
        .any(|limit| message.contains(limit))
    {
        "RESOURCE_LIMIT"
    } else {
        "INVALID_INPUT"
    };
    // `gate` is the SPEC validation gate that failed.
    let gate = part.map(|_| {
        if message.contains("SCULTA_BOOLEAN_APPROXIMATE") {
            "dimensional"
        } else {
            "topology"
        }
    });
    let number_after = |key: &str| -> Option<u64> {
        let (_, rest) = message.split_once(key)?;
        rest.split(|c: char| !c.is_ascii_digit())
            .next()?
            .parse()
            .ok()
    };
    // For a limit, `expected` is the limit and `observed` what exceeded it, both in `unit`.
    let limit = |key: &str| number_after(key).filter(|_| code == "RESOURCE_LIMIT");
    let expected = limit("(max_work_faces=").or_else(|| limit("(max_eval_ms="));
    let observed = limit(", observed=");
    let unit = observed.map(|_| {
        if message.contains("(max_eval_ms=") {
            "ms"
        } else {
            "faces"
        }
    });
    let text = |v: Option<&str>| v.map_or_else(|| "null".to_string(), quote);
    let number = |v: Option<u64>| v.map_or_else(|| "null".to_string(), |n| n.to_string());
    format!(
        "{{\"diagnostics\":[{{\"code\":{},\"gate\":{},\"expected\":{},\"observed\":{},\"unit\":{},\
         \"severity\":\"error\",\"message\":{},\"entity_ids\":[{}],\"line\":{}}}]}}",
        quote(code),
        text(gate),
        number(expected),
        number(observed),
        text(unit),
        quote(message),
        part.map(quote).unwrap_or_default(),
        number(number_after("line ")),
    )
}

fn quote(s: &str) -> String {
    let mut out = String::from("\"");
    for c in s.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            c if c < ' ' => out.push_str(&format!("\\u{:04x}", u32::from(c))),
            c => out.push(c),
        }
    }
    out.push('"');
    out
}

#[cfg(test)]
mod tests {
    #[test]
    fn a_message_survives_json_escaping() {
        let message = "line 3: \"a\\b\"\n\ttab \u{1} é";
        let value: serde_json::Value =
            serde_json::from_str(&super::diagnostics_json(message)).expect("valid JSON");
        let d = &value["diagnostics"][0];
        assert_eq!(d["message"], message);
        assert_eq!(d["code"], "INVALID_INPUT");
        assert_eq!(d["line"], 3);
    }
}
