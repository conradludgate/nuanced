//! MCP stdio subset. Each connection owns its own initialization and request order.
use super::*;
use base64::prelude::{BASE64_STANDARD, Engine as _};
use std::io::{BufRead, Read, Write};

pub enum Target {
    Disk,
    Draft,
}
fn tools(target: &Target) -> Value {
    let string = json!({"type":"string"});
    let tool = |name: &str, description: &str, mut props: Value, write: bool| {
        if write || name == "select" {
            props["view"] = string.clone();
            props["revision"] = json!({"type":"integer","minimum":0});
        }
        if write {
            props["reason"] =
                json!({"type":"string","description":"Brief explanation shown to the user"});
        }
        let description = if write {
            let effect = match target {
                Target::Disk => "Saves immediately to project files.",
                Target::Draft => "Updates the unsaved editor draft.",
            };
            format!("{description} {effect}")
        } else {
            description.to_string()
        };
        let required = props.as_object().unwrap().keys().collect::<Vec<_>>();
        json!({"name":format!("nuanced_{name}"),"description":description,
       "inputSchema":{"type":"object","properties":props,"required":required,"additionalProperties":false}})
    };
    json!([
        tool(
            "inspect",
            "Read the current view, visible components, selections, templates and connections. Use its view and revision for edits. Inspect again after a stale revision.",
            json!({}),
            false
        ),
        tool(
            "render",
            "Render the current view as SVG text or a PNG image.",
            json!({"format":{"type":"string","enum":["svg","png"]}}),
            false
        ),
        tool(
            "select",
            "Show your own selection of visible components. An empty array clears it.",
            json!({"ids":{"type":"array","items":string}}),
            false
        ),
        tool(
            "layout",
            "Move or expand visible components as one edit. Supply x and y together in parent-local coordinates, expanded, or both.",
            json!({"updates":{"type":"array","minItems":1,"maxItems":512,"items":{"type":"object","properties":{"id":string,"x":{"type":"integer"},"y":{"type":"integer"},"expanded":{"type":"boolean"}},"required":["id"],"additionalProperties":false}}}),
            true
        ),
        tool(
            "rename",
            "Change a top-level component label, preserving its ID.",
            json!({"id":string,"label":string}),
            true
        ),
        tool(
            "add",
            "Add a component by new ID and primitive kind (e.g. service) or @template name.",
            json!({"id":string,"kind":string}),
            true
        ),
        tool(
            "port",
            "Add a logical port to a component by ID.",
            json!({"id":string,"name":string,"direction":{"type":"string","enum":["input","output"]}}),
            true
        ),
        tool(
            "connect",
            "Create a named edge (id) from component.output to component.input.",
            json!({"id":string,"from":string,"to":string}),
            true
        )
    ])
}

fn content(reply: Reply) -> Result<Value> {
    let text = match reply {
        Reply::Text(v) => v.to_string(),
        Reply::Render(doc, false) => doc,
        Reply::Render(doc, true) => {
            return Ok(
                json!({"type":"image","mimeType":"image/png","data":BASE64_STANDARD.encode(crate::export::png(&doc)?)}),
            );
        }
    };
    Ok(json!({"type":"text","text":text}))
}

pub fn serve(
    target: Target,
    mut input: impl BufRead,
    mut output: impl Write,
    mut call: impl FnMut(&str, &Value) -> Result<Reply>,
) -> Result<()> {
    let mut joined = false;
    let mut ready = false;
    loop {
        let mut line = String::new();
        if input.by_ref().take(1024 * 1024).read_line(&mut line)? == 0 {
            return Ok(());
        }
        ensure!(line.ends_with('\n'), "Oversized or incomplete message");
        let parsed = serde_json::from_str::<Value>(&line);
        let r = parsed.as_ref().unwrap_or(&Value::Null);
        let method = r["method"].as_str().unwrap_or_default();
        let params = &r["params"];
        let mut response = json!({"jsonrpc":"2.0","id":r["id"]});
        let mut error = |code: i32, message: &str| {
            response["error"] = json!({"code":code,"message":message});
        };
        if parsed.is_err() {
            error(-32700, "Parse error")
        } else if r["jsonrpc"] != "2.0" || method.is_empty() {
            error(-32600, "Invalid Request")
        } else if r.get("id").is_none() {
            if method == "notifications/initialized" && joined {
                ready = true;
            }
            continue;
        } else {
            match method {
                "initialize" if !joined => {
                    joined = true;
                    response["result"] = json!({"protocolVersion":"2025-06-18","capabilities":{"tools":{}},"serverInfo":{"name":"nuanced","version":env!("CARGO_PKG_VERSION")}});
                }
                "ping" => response["result"] = json!({}),
                _ if !ready => error(-32600, "Initialize first"),
                "tools/list" => response["result"] = json!({"tools":tools(&target)}),
                "tools/call"
                    if params["name"].is_string()
                        && (params.get("arguments").is_none()
                            || params["arguments"].is_object()) =>
                {
                    response["result"] = match call(
                        params["name"].as_str().unwrap(),
                        &params["arguments"],
                    )
                    .and_then(content)
                    {
                        Ok(item) => json!({"content":[item]}),
                        Err(e) => {
                            json!({"isError":true,"content":[{"type":"text","text":format!("{e:#}")}]})
                        }
                    };
                }
                "tools/call" => error(-32602, "Invalid params"),
                _ => error(-32601, "Method not found"),
            }
        }
        serde_json::to_writer(&mut output, &response)?;
        output.write_all(b"\n")?;
        output.flush()?;
    }
}
